//! Explicit custom MV: a bounded, timestamp-selected consumer of ExportTimeline.
//! Video audio is never decoded. No looping or chart-end inference lives here.
use crate::export_control::ExportControl;
use crate::stall_watchdog::{
    output_within, reap, recv_within, stall_timeout, status_within, wait_within, HardwareStall,
    Received, StallStage,
};
use crate::{export_timeline::ExportTimeline, ffmpeg::FfmpegInstallation, formats};
use anyhow::{bail, Context, Result};
use std::time::Duration;
use std::{
    cell::Cell,
    io::{BufRead, BufReader, Read},
    path::Path,
    process::{Child, ChildStdout, Command, Stdio},
    sync::{mpsc, Arc},
    thread::JoinHandle,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MvColorMatrix {
    Bt601,
    Bt709,
    Bt2020,
}

impl MvColorMatrix {
    pub(crate) fn id(self) -> u32 {
        match self {
            Self::Bt601 => 0,
            Self::Bt709 => 1,
            Self::Bt2020 => 2,
        }
    }

    /// Untagged streams take BT.601 at every height. That is the matrix the CPU
    /// reference path (ffmpeg swscale, RGBA output) uses for them; measured on
    /// untagged 1280x720 footage, BT.601 matched swscale (max 3) and BT.709 did not (max 26).
    fn from_ffprobe(color_space: Option<&str>) -> Self {
        match color_space.map(|s| s.to_ascii_lowercase()).as_deref() {
            Some("bt709") => Self::Bt709,
            Some("bt2020nc" | "bt2020c" | "bt2020") => Self::Bt2020,
            Some("bt470bg" | "smpte170m" | "smpte240m" | "fcc" | "bt470m") => Self::Bt601,
            _ => Self::Bt601,
        }
    }
}

pub(crate) struct MvNv12Frame {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
    pub brightness: f32,
    pub color_matrix: MvColorMatrix,
    pub full_range: bool,
}

pub(crate) struct MvFrame {
    pub assets: formats::BackgroundAssets,
    pub nv12: Option<MvNv12Frame>,
    pub quad: [[f64; 2]; 4],
    pub identity: crate::gpu_render::AtlasIdentity,
    pub media_pts: f64,
}

struct TimedFrame {
    frame: Arc<MvFrame>,
    duration: f64,
}

thread_local! {
    static HW_MV_DECODE_CONFIG_OVERRIDE: Cell<Option<bool>> = const { Cell::new(None) };
}

pub(crate) fn is_env_opt_out(value: &str) -> bool {
    matches!(
        value.trim().to_ascii_lowercase().as_str(),
        "0" | "false" | "off" | "no"
    )
}

fn resolve_hw_mv_decode_with_env(env_value: Option<&str>, config_enabled: bool) -> bool {
    if let Some(value) = env_value {
        if is_env_opt_out(value) {
            return false;
        }
    }
    config_enabled
}

/// Returns `true` when `SONO_HW_MV_DECODE` explicitly opts out (`0`/`false`/`off`/`no`).
#[cfg(test)]
pub fn hw_mv_decode_env_opt_out() -> bool {
    std::env::var("SONO_HW_MV_DECODE")
        .ok()
        .is_some_and(|v| is_env_opt_out(&v))
}

/// Effective CUDA/NVDEC MV decode policy given the `RenderConfig::hw_mv_decode` value.
/// An explicit `SONO_HW_MV_DECODE` opt-out always disables HW decode; otherwise the
/// config value controls it (default `true`).
pub fn resolve_hw_mv_decode(config_enabled: bool) -> bool {
    resolve_hw_mv_decode_with_env(
        std::env::var("SONO_HW_MV_DECODE").ok().as_deref(),
        config_enabled,
    )
}

/// Run `f` with a thread-local `RenderConfig::hw_mv_decode` override active.
/// Restores the previous override on return or unwind.
pub(crate) fn with_hw_mv_decode_setting<T>(enabled: bool, f: impl FnOnce() -> T) -> T {
    struct Guard(Option<bool>);
    impl Drop for Guard {
        fn drop(&mut self) {
            HW_MV_DECODE_CONFIG_OVERRIDE.with(|cell| cell.set(self.0));
        }
    }
    let prev = HW_MV_DECODE_CONFIG_OVERRIDE.with(|cell| cell.replace(Some(enabled)));
    let _guard = Guard(prev);
    f()
}

/// Returns whether automatic hardware MV decoding is enabled. This covers
/// CUDA/NVDEC, and experimental AMD/Intel decoding through D3D11VA (Windows) or
/// VA-API (Linux). Default is `true`, with automatic fallback to software when
/// a probe fails. Set `SONO_HW_MV_DECODE=0` (or `false`/`off`/`no`), or config
/// `hw_mv_decode = false`, to disable all of it independently of NVENC encoding.
pub fn hw_mv_decode_requested() -> bool {
    let config_enabled = HW_MV_DECODE_CONFIG_OVERRIDE
        .with(|cell| cell.get())
        .unwrap_or(true);
    resolve_hw_mv_decode(config_enabled)
}

/// Probe whether `ffmpeg -hwaccel cuda -hwaccel_output_format cuda` can decode
/// one frame of `path` to NV12 on this host. Returns `false` on any error so
/// callers fall back cleanly to Gate 0 software NV12.
fn probe_cuda_nv12_decode(
    tools: &FfmpegInstallation,
    path: &Path,
    control: &ExportControl,
) -> bool {
    let mut command = Command::new(&tools.ffmpeg);
    let command = crate::export_control::hide_child_window(&mut command)
        .args([
            "-nostdin",
            "-hide_banner",
            "-nostats",
            "-loglevel",
            "error",
            "-hwaccel",
            "cuda",
            "-hwaccel_output_format",
            "cuda",
            "-xerror",
            "-t",
            PROBE_INPUT_SECONDS,
            "-i",
        ])
        .arg(path)
        .args([
            "-map",
            "0:v:0",
            "-an",
            "-sn",
            "-dn",
            "-frames:v",
            "1",
            "-vf",
            "hwdownload,format=nv12",
            "-f",
            "null",
            "-",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    probe_succeeds(command, "CUDA NV12", control)
}

/// A check that fails or does not finish means the decoder is not used.
fn probe_succeeds(command: &mut Command, name: &str, control: &ExportControl) -> bool {
    match status_within(command, DECODE_PROBE_TIMEOUT, control) {
        Ok(Some(status)) => status.success(),
        Ok(None) if !control.is_cancelled() => {
            let message = format!(
                "Hardware decode check ({name}) did not finish in {} seconds; not using it.",
                DECODE_PROBE_TIMEOUT.as_secs()
            );
            control.log(&message);
            eprintln!("{message}");
            false
        }
        _ => false,
    }
}

/// Hardware decoder families probed for MV decoding. AMD and Intel are
/// experimental: they are covered by D3D11VA on Windows and VA-API on Linux.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HwDecodeKind {
    Cuda,
    D3d11va,
    Vaapi,
}

impl HwDecodeKind {
    fn ffmpeg_name(self) -> &'static str {
        match self {
            Self::Cuda => "cuda",
            Self::D3d11va => "d3d11va",
            Self::Vaapi => "vaapi",
        }
    }
}

/// Probe order for `platform` (a `std::env::consts::OS` value). CUDA is always
/// first. D3D11VA is the Windows route for AMD and Intel (NVIDIA too); VA-API is
/// the Linux route for AMD and Intel.
pub(crate) fn hw_decode_probe_order(platform: &str) -> &'static [HwDecodeKind] {
    match platform {
        "windows" => &[HwDecodeKind::Cuda, HwDecodeKind::D3d11va],
        "linux" => &[HwDecodeKind::Cuda, HwDecodeKind::Vaapi],
        _ => &[HwDecodeKind::Cuda],
    }
}

/// Returns the first candidate whose probe succeeds. Candidates are probed
/// lazily in order, so later probes never run after a success. `None` means
/// no hardware decoder is usable and software decoding applies.
pub(crate) fn select_hw_decode_kind(
    candidates: &[HwDecodeKind],
    mut probe: impl FnMut(HwDecodeKind) -> bool,
) -> Option<HwDecodeKind> {
    candidates.iter().copied().find(|&kind| probe(kind))
}

/// How the MV background is decoded for one export.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MvDecodePath {
    /// CUDA/NVDEC with CUDA-resident frames and NV12 downloaded on the GPU.
    /// Only for NV12-eligible sources that need no scaling.
    CudaNv12,
    /// Hardware decode with ffmpeg's automatic download to system memory.
    HwDownload(HwDecodeKind),
    /// Software decode.
    Software,
}

impl MvDecodePath {
    fn label(self) -> &'static str {
        match self {
            Self::CudaNv12 => "cuda (NVDEC, NV12 zero-scale path)",
            Self::HwDownload(HwDecodeKind::Cuda) => "cuda (NVDEC, automatic download)",
            Self::HwDownload(HwDecodeKind::D3d11va) => "d3d11va (automatic download)",
            Self::HwDownload(HwDecodeKind::Vaapi) => "vaapi (automatic download)",
            Self::Software => "software",
        }
    }
}

/// Pure MV decode selection. Hardware is used whenever `hw_requested` is true
/// and a probe succeeds. The CUDA NV12 path is tried first only when
/// `nv12_cuda_eligible` is true. Otherwise the generic hwaccel candidates are
/// probed in order. Probe closures run only when they are needed.
pub(crate) fn select_mv_decode_path(
    hw_requested: bool,
    nv12_cuda_eligible: bool,
    probe_cuda_nv12: impl FnOnce() -> bool,
    candidates: &[HwDecodeKind],
    probe_generic: impl FnMut(HwDecodeKind) -> bool,
) -> MvDecodePath {
    if !hw_requested {
        return MvDecodePath::Software;
    }
    if nv12_cuda_eligible && probe_cuda_nv12() {
        return MvDecodePath::CudaNv12;
    }
    match select_hw_decode_kind(candidates, probe_generic) {
        Some(kind) => MvDecodePath::HwDownload(kind),
        None => MvDecodePath::Software,
    }
}

/// Probe whether `ffmpeg -hwaccel <kind>` decodes one frame of `path`. Frames
/// are downloaded to system memory automatically. Any failure returns `false`.
fn probe_hwaccel_decode(
    tools: &FfmpegInstallation,
    path: &Path,
    kind: HwDecodeKind,
    control: &ExportControl,
) -> bool {
    let mut command = Command::new(&tools.ffmpeg);
    let command = crate::export_control::hide_child_window(&mut command)
        .args([
            "-nostdin",
            "-hide_banner",
            "-nostats",
            "-loglevel",
            "error",
            "-hwaccel",
        ])
        .arg(kind.ffmpeg_name())
        .args(["-xerror", "-t", PROBE_INPUT_SECONDS, "-i"])
        .arg(path)
        .args([
            "-map",
            "0:v:0",
            "-an",
            "-sn",
            "-dn",
            "-frames:v",
            "1",
            "-f",
            "null",
            "-",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    probe_succeeds(command, kind.ffmpeg_name(), control)
}

enum TimestampSource {
    Channel(mpsc::Receiver<(f64, f64)>),
    Indexed(std::vec::IntoIter<(f64, f64)>),
}

impl TimestampSource {
    fn next_timestamp(&mut self) -> Option<(f64, f64)> {
        match self {
            Self::Channel(rx) => rx.recv().ok(),
            Self::Indexed(iter) => iter.next(),
        }
    }
}

/// Probe container packet presentation timestamps (demux only, no video decode)
/// so `MvDecoder` can omit the expensive per-frame `showinfo` filter.
/// Returns `None` when timestamps are unavailable, incomplete, or unusable,
/// allowing `MvDecoder` to fall back cleanly to `showinfo`.
fn probe_packet_timestamps(
    tools: &FfmpegInstallation,
    path: &Path,
    seek: f64,
    origin: f64,
    time_base: f64,
    control: &ExportControl,
) -> Option<Vec<(f64, f64)>> {
    if !time_base.is_finite() || time_base <= 0.0 {
        return None;
    }
    let mut command = Command::new(&tools.ffprobe);
    crate::export_control::hide_child_window(&mut command)
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "packet=pts,duration,flags",
            "-of",
            "csv=p=0",
        ])
        .arg(path);
    let output = output_within(&mut command, MEDIA_PROBE_TIMEOUT, control).ok()?;
    if !output.status.success() {
        return None;
    }
    let text = std::str::from_utf8(&output.stdout).ok()?;
    let mut packets: Vec<(f64, f64, bool)> = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let mut fields = trimmed.split(',');
        let pts_raw = fields.next()?.trim();
        if pts_raw.is_empty() || pts_raw == "N/A" {
            return None;
        }
        let pts = pts_raw.parse::<f64>().ok()? * time_base;
        let dur_raw = fields.next().unwrap_or("0").trim();
        let dur = if dur_raw.is_empty() || dur_raw == "N/A" {
            0.0
        } else {
            dur_raw.parse::<f64>().ok()? * time_base
        };
        let flags = fields.next().unwrap_or("");
        if !pts.is_finite() || !dur.is_finite() {
            return None;
        }
        packets.push((pts, dur.max(0.0), flags.contains('K')));
    }
    if packets.is_empty() {
        return None;
    }
    let start_idx = if seek <= 1e-6 {
        0
    } else {
        // Match FFmpeg `-ss <seek> -noaccurate_seek`: start at the last keyframe
        // whose presentation time is at or before `seek` (in decode order).
        let mut last_kf = None;
        for (idx, &(pts, _, is_key)) in packets.iter().enumerate() {
            if is_key && pts - origin <= seek + 1e-6 {
                last_kf = Some(idx);
            }
        }
        last_kf?
    };
    let mut slice: Vec<(f64, f64)> = packets[start_idx..]
        .iter()
        .map(|&(pts, dur, _)| (pts - origin, dur))
        .collect();
    // Convert decode order to presentation order (handles B-frame reordering).
    slice.sort_by(|a, b| a.0.total_cmp(&b.0));
    Some(slice)
}

/// How much of the video a decoder check may read. A decoder that cannot
/// handle the codec would otherwise retry on every packet of the file.
const PROBE_INPUT_SECONDS: &str = "1";
/// Limit for the one-frame decoder checks.
const DECODE_PROBE_TIMEOUT: Duration = Duration::from_secs(15);
/// Limit for ffprobe passes, which may read the whole file.
const MEDIA_PROBE_TIMEOUT: Duration = Duration::from_secs(60);

pub(crate) struct MvDecoder {
    /// Identifies this decoder's streaming GPU background slot, released on drop.
    stream_id: u64,
    control: ExportControl,
    stall_timeout: Duration,
    /// Set once the decoder process is given up on, so dropping never blocks.
    abandoned: bool,
    timeline: ExportTimeline,
    background_percentage: f64,
    child: Child,
    stdout: Option<ChildStdout>,
    timestamps: Option<TimestampSource>,
    stderr: Option<JoinHandle<String>>,
    prefetched: Option<mpsc::Receiver<Result<Option<TimedFrame>>>>,
    recycle_tx: Option<mpsc::SyncSender<Vec<u8>>>,
    prefetch_thread: Option<JoinHandle<()>>,
    current: Option<TimedFrame>,
    next: Option<TimedFrame>,
    retired: Vec<Arc<MvFrame>>,
    eof: bool,
    width: u32,
    height: u32,
    use_nv12: bool,
    color_matrix: MvColorMatrix,
    full_range: bool,
    quad: [[f64; 2]; 4],
    configuration: formats::BackgroundConfiguration,
    nominal_duration: f64,
    source_end: f64,
    last_time: Option<f64>,
}

impl MvDecoder {
    pub fn set_background_percentage(&mut self, percent: f64) {
        self.background_percentage = percent;
    }

    pub fn new(
        tools: &FfmpegInstallation,
        path: &Path,
        timeline: ExportTimeline,
        width: u32,
        height: u32,
        configuration: formats::BackgroundConfiguration,
    ) -> Result<Self> {
        Self::new_with_format(
            tools,
            path,
            timeline,
            width,
            height,
            configuration,
            false,
            &ExportControl::default(),
        )
    }

    pub fn new_with_format(
        tools: &FfmpegInstallation,
        path: &Path,
        timeline: ExportTimeline,
        width: u32,
        height: u32,
        configuration: formats::BackgroundConfiguration,
        prefer_nv12: bool,
        control: &ExportControl,
    ) -> Result<Self> {
        let mut probe_command = Command::new(&tools.ffprobe);
        crate::export_control::hide_child_window(&mut probe_command)
            .args(["-v", "error", "-select_streams", "v:0", "-show_entries",
                "stream=width,height,sample_aspect_ratio,avg_frame_rate,time_base,start_time,duration,color_space,color_range:stream_side_data=rotation:format=start_time,duration", "-of", "json"])
            .arg(path);
        let probe = output_within(&mut probe_command, MEDIA_PROBE_TIMEOUT, control)
            .context("probing MV")?;
        if !probe.status.success() {
            bail!(
                "MV probe failed: {}",
                String::from_utf8_lossy(&probe.stderr)
            );
        }
        let value: serde_json::Value = serde_json::from_slice(&probe.stdout)?;
        let stream = &value["streams"][0];
        let mut sw = stream["width"].as_u64().context("MV has no video width")? as f64;
        let mut sh = stream["height"]
            .as_u64()
            .context("MV has no video height")? as f64;
        let mut sar =
            ratio(stream["sample_aspect_ratio"].as_str().unwrap_or("1:1"), ':').unwrap_or(1.0);
        let rotation = stream["side_data_list"]
            .as_array()
            .and_then(|values| values.iter().find_map(|v| v["rotation"].as_f64()))
            .unwrap_or(0.0);
        if (rotation.rem_euclid(180.0) - 90.0).abs() < 1e-6 {
            std::mem::swap(&mut sw, &mut sh);
            sar = 1.0 / sar;
        } else if rotation.rem_euclid(90.0).abs() > 1e-6 {
            bail!("MV display rotation must be a multiple of 90 degrees");
        }
        let aspect = sw * sar / sh;
        if !aspect.is_finite() || aspect <= 0.0 {
            bail!("MV has invalid dimensions");
        }
        let viewport_aspect = f64::from(width) / f64::from(height);
        let scale = (f64::from(width) / (sw * sar)).min(f64::from(height) / sh);
        let width = (sw * sar * scale).round().max(1.0) as u32;
        let height = (sh * scale).round().max(1.0) as u32;
        let data = formats::BackgroundData {
            aspect_ratio: None,
            fit: "contain".into(),
            color: "#000".into(),
            scale_x: None,
            scale_y: None,
        };
        let quad = data.runtime_quad(viewport_aspect, f64::from(width) / f64::from(height))?;
        let fps = ratio(stream["avg_frame_rate"].as_str().unwrap_or("0/0"), '/').unwrap_or(30.0);
        let video_duration = stream["duration"]
            .as_str()
            .and_then(|s| s.parse::<f64>().ok())
            .filter(|t| t.is_finite() && *t > 0.0);
        let container_duration = value["format"]["duration"]
            .as_str()
            .and_then(|s| s.parse::<f64>().ok())
            .filter(|t| t.is_finite() && *t > 0.0);
        let origin = value["format"]["start_time"]
            .as_str()
            .and_then(|s| s.parse::<f64>().ok())
            .filter(|t| t.is_finite())
            .unwrap_or(0.0);
        let stream_start = stream["start_time"]
            .as_str()
            .and_then(|s| s.parse::<f64>().ok())
            .filter(|t| t.is_finite())
            .unwrap_or(origin);
        let source_end = video_duration
            .map(|duration| duration + stream_start - origin)
            .or(container_duration)
            .filter(|t| t.is_finite() && *t > 0.0)
            .context("MV has no finite positive duration")?;
        // Seek to a preceding keyframe and retain source PTS. Never reset the
        // first *decoded* frame to zero, which would misalign a nonzero export.
        let seek = (timeline.output_to_media(0.0) - 1.0 / fps)
            .max(0.0)
            .min(source_end);
        let color_matrix = MvColorMatrix::from_ffprobe(stream["color_space"].as_str());
        let full_range = matches!(
            stream["color_range"]
                .as_str()
                .map(|s| s.to_ascii_lowercase())
                .as_deref(),
            Some("pc" | "jpeg" | "full")
        );
        let source_pix_fmt = stream["pix_fmt"]
            .as_str()
            .map(str::to_ascii_lowercase)
            .unwrap_or_default();
        // Bypass 4:2:0 NV12 only for higher-chroma or RGB sources (4:2:2, 4:4:4,
        // gbrp/rgb/bgr) to avoid unintended chroma subsampling loss; ordinary
        // 4:2:0 sources stay on the fast NV12 path with zero extra overhead.
        let source_has_higher_chroma = source_pix_fmt.starts_with("yuv422")
            || source_pix_fmt.starts_with("yuvj422")
            || source_pix_fmt.starts_with("yuv444")
            || source_pix_fmt.starts_with("yuvj444")
            || source_pix_fmt.starts_with("gbr")
            || source_pix_fmt.starts_with("rgb")
            || source_pix_fmt.starts_with("bgr")
            || source_pix_fmt == "rgba"
            || source_pix_fmt == "bgra";
        let use_nv12 =
            prefer_nv12 && !source_has_higher_chroma && width % 2 == 0 && height % 2 == 0;
        let time_base =
            ratio(stream["time_base"].as_str().unwrap_or("0/0"), '/').unwrap_or(f64::NAN);
        let indexed_timestamps =
            probe_packet_timestamps(tools, path, seek, origin, time_base, control);
        let use_showinfo = indexed_timestamps.is_none();
        let pix_fmt = if use_nv12 { "nv12" } else { "rgba" };
        let needs_scale = (sw - f64::from(width)).abs() > 0.5
            || (sh - f64::from(height)).abs() > 0.5
            || (sar - 1.0).abs() > 1e-4;
        // Hardware decode is used whenever available (policy: GPU output need
        // not match CPU pixels exactly). An eligible NV12 source without
        // scaling keeps the CUDA zero-scale NV12 path (505.8 FPS vs 423.3 FPS
        // Gate 0 SW NV12, +19.5%). Every other source, including scaled and
        // CPU-backend exports, uses -hwaccel with ffmpeg's automatic download.
        // Any failed probe falls back to software and never fails the export.
        let decode_path = select_mv_decode_path(
            hw_mv_decode_requested(),
            use_nv12 && !needs_scale,
            || probe_cuda_nv12_decode(tools, path, control),
            hw_decode_probe_order(std::env::consts::OS),
            |kind| probe_hwaccel_decode(tools, path, kind, control),
        );
        control.check()?;
        let message = format!("MV decoder: {}", decode_path.label());
        control.log(&message);
        eprintln!("{message}");
        let use_cuda = decode_path == MvDecodePath::CudaNv12;
        let vf = match (use_cuda, needs_scale, use_showinfo) {
            (true, _, true) => "hwdownload,format=nv12,showinfo".to_string(),
            (true, _, false) => "hwdownload,format=nv12".to_string(),
            (false, true, true) => {
                format!("scale={width}:{height},setsar=1,format={pix_fmt},showinfo")
            }
            (false, true, false) => format!("scale={width}:{height},setsar=1,format={pix_fmt}"),
            (false, false, true) => format!("setsar=1,format={pix_fmt},showinfo"),
            (false, false, false) => format!("setsar=1,format={pix_fmt}"),
        };
        // Hardware-downloaded 8-bit yuv420p frames are normalized to yuv420p
        // first; this was measured to match software decoding output.
        let vf =
            if matches!(decode_path, MvDecodePath::HwDownload(_)) && source_pix_fmt == "yuv420p" {
                format!("format=yuv420p,{vf}")
            } else {
                vf
            };
        let mut ffmpeg_cmd = Command::new(&tools.ffmpeg);
        let cmd = crate::export_control::hide_child_window(&mut ffmpeg_cmd);
        cmd.args([
            "-nostdin",
            "-hide_banner",
            "-nostats",
            "-loglevel",
            if use_showinfo { "info" } else { "error" },
            "-ss",
            &seek.to_string(),
            "-noaccurate_seek",
            "-copyts",
        ]);
        match decode_path {
            MvDecodePath::CudaNv12 => {
                cmd.args(["-hwaccel", "cuda", "-hwaccel_output_format", "cuda"]);
            }
            MvDecodePath::HwDownload(kind) => {
                cmd.args(["-hwaccel", kind.ffmpeg_name()]);
            }
            MvDecodePath::Software => {}
        }
        let mut child = cmd
            .arg("-i")
            .arg(path)
            .args(["-map", "0:v:0", "-an", "-sn", "-dn", "-vf"])
            .arg(vf)
            .args([
                "-fps_mode",
                "passthrough",
                "-f",
                "rawvideo",
                "-pix_fmt",
                pix_fmt,
                "pipe:1",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .context("starting MV decoder")?;
        let stdout = child.stdout.take();
        let stderr_pipe = child
            .stderr
            .take()
            .context("MV decoder stderr unavailable")?;
        let (timestamp_source, stderr) = if let Some(indexed) = indexed_timestamps {
            let stderr = std::thread::spawn(move || {
                let mut tail = std::collections::VecDeque::new();
                for line in BufReader::new(stderr_pipe).lines() {
                    let Ok(line) = line else { break };
                    if tail.len() == 32 {
                        tail.pop_front();
                    }
                    tail.push_back(line);
                }
                tail.into_iter().collect::<Vec<_>>().join("\n")
            });
            (TimestampSource::Indexed(indexed.into_iter()), stderr)
        } else {
            let (sender, receiver) = mpsc::sync_channel(8);
            let stderr = std::thread::spawn(move || {
                let mut tail = std::collections::VecDeque::new();
                let mut time_base = f64::NAN;
                for line in BufReader::new(stderr_pipe).lines() {
                    let Ok(line) = line else { break };
                    if line.contains("Parsed_showinfo") {
                        if let Some((_, rest)) = line.split_once("config in time_base:") {
                            time_base = ratio(rest.split(',').next().unwrap_or("").trim(), '/')
                                .unwrap_or(f64::NAN);
                        }
                        if let Some(pts) = field(&line, "pts:") {
                            if sender
                                .send((
                                    pts * time_base - origin,
                                    field(&line, "duration:").unwrap_or(0.0) * time_base,
                                ))
                                .is_err()
                            {
                                break;
                            }
                        }
                    }
                    if tail.len() == 32 {
                        tail.pop_front();
                    }
                    tail.push_back(line);
                }
                tail.into_iter().collect::<Vec<_>>().join("\n")
            });
            (TimestampSource::Channel(receiver), stderr)
        };
        Ok(Self {
            stream_id: crate::gpu_render::next_streaming_stream_id(),
            control: control.clone(),
            stall_timeout: stall_timeout(),
            abandoned: false,
            timeline,
            background_percentage: 100.0,
            child,
            stdout,
            timestamps: Some(timestamp_source),
            stderr: Some(stderr),
            prefetched: None,
            recycle_tx: None,
            prefetch_thread: None,
            current: None,
            next: None,
            retired: Vec::new(),
            eof: false,
            width,
            height,
            use_nv12,
            color_matrix,
            full_range,
            quad,
            configuration,
            nominal_duration: 1.0 / fps,
            source_end,
            last_time: None,
        })
    }

    fn abandon(&mut self) {
        self.abandoned = true;
        let _ = self.child.kill();
    }

    fn stalled(&mut self) -> anyhow::Error {
        self.abandon();
        HardwareStall {
            stage: StallStage::VideoDecoder,
            waited: self.stall_timeout,
        }
        .into()
    }

    fn retire_frame(&mut self, frame: Arc<MvFrame>) {
        if let Some(recycle_tx) = &self.recycle_tx {
            let take_buffer = |owned: &mut MvFrame| -> Vec<u8> {
                owned
                    .nv12
                    .take()
                    .map(|n| n.data)
                    .filter(|b| !b.is_empty())
                    .unwrap_or_else(|| std::mem::take(&mut owned.assets.rgba))
            };
            let mut idx = 0;
            while idx < self.retired.len() {
                if Arc::strong_count(&self.retired[idx]) == 1 {
                    let entry = self.retired.swap_remove(idx);
                    if let Ok(mut owned) = Arc::try_unwrap(entry) {
                        let buf = take_buffer(&mut owned);
                        if !buf.is_empty() {
                            let _ = recycle_tx.try_send(buf);
                        }
                    }
                } else {
                    idx += 1;
                }
            }
            match Arc::try_unwrap(frame) {
                Ok(mut owned) => {
                    let buf = take_buffer(&mut owned);
                    if !buf.is_empty() {
                        let _ = recycle_tx.try_send(buf);
                    }
                }
                Err(shared) => {
                    if self.retired.len() < 8 {
                        self.retired.push(shared);
                    }
                }
            }
            return;
        }
        if self.retired.len() < 8 {
            self.retired.push(frame);
        }
    }

    fn ensure_prefetch_started(&mut self) -> Result<()> {
        if self.prefetch_thread.is_some() {
            return Ok(());
        }
        let mut stdout = self
            .stdout
            .take()
            .context("MV decoder output unavailable")?;
        let mut timestamps = self
            .timestamps
            .take()
            .context("MV timestamps unavailable")?;
        let (frame_tx, frame_rx) = mpsc::sync_channel::<Result<Option<TimedFrame>>>(4);
        let stream_id = self.stream_id;
        let (recycle_tx, recycle_rx) = mpsc::sync_channel::<Vec<u8>>(8);
        let width = self.width;
        let height = self.height;
        let use_nv12 = self.use_nv12;
        let color_matrix = self.color_matrix;
        let full_range = self.full_range;
        let expected_len = if use_nv12 {
            width as usize * height as usize * 3 / 2
        } else {
            width as usize * height as usize * 4
        };
        let background_percentage = self.background_percentage;
        let quad = self.quad;
        let configuration = self.configuration.clone();
        let nominal_duration = self.nominal_duration;
        let handle = std::thread::Builder::new()
            .name("sono-mv-decode".into())
            .spawn(move || loop {
                let mut buf = match recycle_rx.try_recv() {
                    Ok(buf) if buf.len() == expected_len => buf,
                    _ => vec![0; expected_len],
                };
                match stdout.read(&mut buf[..1]) {
                    Ok(0) => {
                        let _ = frame_tx.send(Ok(None));
                        break;
                    }
                    Ok(_) => {}
                    Err(err) => {
                        let _ = frame_tx.send(Err(
                            anyhow::Error::from(err).context("reading MV frame header")
                        ));
                        break;
                    }
                }
                if let Err(err) = stdout.read_exact(&mut buf[1..]) {
                    let _ =
                        frame_tx.send(Err(anyhow::Error::from(err).context("truncated MV frame")));
                    break;
                }
                let (media_pts, duration) = match timestamps.next_timestamp() {
                    Some(pair) => pair,
                    None => {
                        let _ = frame_tx.send(Err(anyhow::anyhow!("MV frame has no timestamp")));
                        break;
                    }
                };
                if !media_pts.is_finite() {
                    let _ = frame_tx.send(Err(anyhow::anyhow!("invalid MV timestamp")));
                    break;
                }
                let (rgba, nv12) = if use_nv12 {
                    let brightness = (background_percentage.clamp(0.0, 100.0) / 100.0) as f32;
                    (
                        Vec::new(),
                        Some(MvNv12Frame {
                            width,
                            height,
                            data: buf,
                            brightness,
                            color_matrix,
                            full_range,
                        }),
                    )
                } else {
                    scale_background(&mut buf, background_percentage);
                    (buf, None)
                };
                let identity = crate::gpu_render::next_streaming_atlas_identity(stream_id);
                let timed = TimedFrame {
                    frame: Arc::new(MvFrame {
                        assets: formats::BackgroundAssets {
                            width,
                            height,
                            rgba,
                            data: formats::BackgroundData {
                                aspect_ratio: None,
                                fit: "contain".into(),
                                color: "#000".into(),
                                scale_x: None,
                                scale_y: None,
                            },
                            configuration: configuration.clone(),
                        },
                        nv12,
                        quad,
                        identity,
                        media_pts,
                    }),
                    duration: if duration > 0.0 {
                        duration
                    } else {
                        nominal_duration
                    },
                };
                if frame_tx.send(Ok(Some(timed))).is_err() {
                    break;
                }
            })
            .context("spawning MV prefetch decoder thread")?;
        self.prefetched = Some(frame_rx);
        self.recycle_tx = Some(recycle_tx);
        self.prefetch_thread = Some(handle);
        Ok(())
    }

    fn read_frame(&mut self) -> Result<Option<TimedFrame>> {
        self.ensure_prefetch_started()?;
        let rx = self
            .prefetched
            .as_ref()
            .context("MV prefetch channel unavailable")?;
        let item = match recv_within(rx, self.stall_timeout, Some(&self.control)) {
            Received::Item(item) => item?,
            Received::Disconnected => bail!("MV prefetch decoder thread exited unexpectedly"),
            Received::TimedOut => return Err(self.stalled()),
            Received::Cancelled => {
                self.abandon();
                self.control.check()?;
                bail!("MV decoding cancelled");
            }
        };
        if item.is_none() {
            self.eof = true;
            if let Some(handle) = self.prefetch_thread.take() {
                let _ = handle.join();
            }
            let Some(status) = wait_within(&mut self.child, self.stall_timeout)? else {
                return Err(self.stalled());
            };
            let errors = self
                .stderr
                .take()
                .and_then(|h| h.join().ok())
                .unwrap_or_default();
            if !status.success() {
                bail!("MV decode failed: {errors}");
            }
            return Ok(None);
        }
        Ok(item)
    }

    pub fn at_watch_time(&mut self, watch_time: f64) -> Result<Option<Arc<MvFrame>>> {
        let time = self.timeline.watch_to_media(watch_time);
        if !time.is_finite() || self.last_time.is_some_and(|last| time < last) {
            bail!("MV time must advance monotonically");
        }
        self.last_time = Some(time);
        if time < 0.0 || time >= self.source_end {
            return Ok(None);
        }
        if self.next.is_none() && !self.eof {
            self.next = self.read_frame()?;
        }
        while self
            .next
            .as_ref()
            .is_some_and(|f| f.frame.media_pts <= time + 1e-9)
        {
            let next = self.next.take().unwrap();
            if self
                .current
                .as_ref()
                .is_some_and(|f| next.frame.media_pts < f.frame.media_pts)
            {
                bail!("MV presentation timestamps are not ordered");
            }
            if let Some(old) = self.current.replace(next) {
                self.retire_frame(old.frame);
            }
            self.next = self.read_frame()?;
        }
        Ok(self
            .current
            .as_ref()
            .filter(|f| !self.eof || time < f.frame.media_pts + f.duration - 1e-9)
            .map(|f| f.frame.clone()))
    }
}

impl Drop for MvDecoder {
    fn drop(&mut self) {
        crate::gpu_render::release_shared_streaming_mv_stream(self.stream_id);
        self.prefetched.take();
        self.recycle_tx.take();
        let _ = self.child.kill();
        self.stdout.take();
        self.timestamps.take();
        if !reap(&mut self.child) && self.abandoned {
            // The pipes may never close; leave the reader threads to the OS.
            return;
        }
        if let Some(thread) = self.prefetch_thread.take() {
            let _ = thread.join();
        }
        if let Some(thread) = self.stderr.take() {
            let _ = thread.join();
        }
    }
}

fn field(line: &str, key: &str) -> Option<f64> {
    line.split_once(key)?
        .1
        .split_whitespace()
        .next()?
        .parse()
        .ok()
}
fn ratio(value: &str, separator: char) -> Option<f64> {
    let (a, b) = value.split_once(separator)?;
    let result = a.parse::<f64>().ok()? / b.parse::<f64>().ok()?;
    (result.is_finite() && result > 0.0).then_some(result)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn video_presentation_ignores_decoded_alpha_and_dims_only_rgb() {
        let source = [201, 77, 129, 0, 20, 80, 160, 128, 255, 1, 3, 255];
        for percent in [100.0, 50.0, 0.0] {
            let mut rgba = source;
            scale_background(&mut rgba, percent);
            for (a, b) in rgba.chunks_exact(4).zip(source.chunks_exact(4)) {
                assert_eq!(a[3], 255);
                for c in 0..3 {
                    assert_eq!(a[c], (f64::from(b[c]) * percent / 100.0).round() as u8);
                }
            }
        }
    }
    #[test]
    fn opaque_video_and_partial_gameplay_follow_source_over_on_cpu_and_wgpu() {
        let gpu = crate::gpu_render::GpuRenderer::shared().unwrap();
        let transform = std::array::from_fn(|i| if i % 5 == 0 { 1.0 } else { 0.0 });
        let mut sprite_transform = [[0.0; 8]; 8];
        for (i, row) in sprite_transform.iter_mut().enumerate() {
            row[i] = 1.0;
        }
        let skin = formats::SkinAssets {
            width: 1,
            height: 1,
            interpolation: false,
            rgba: vec![201, 77, 129, 128],
            sprites: [(
                "partial".into(),
                formats::SkinSpriteAsset {
                    x: 0,
                    y: 0,
                    width: 1,
                    height: 1,
                    transform: sprite_transform,
                },
            )]
            .into(),
        };
        let bindings = [(0, "partial".into())].into();
        let full = [[-1.0, -1.0], [-1.0, 1.0], [1.0, 1.0], [1.0, -1.0]];
        let list = crate::runtime::DisplayList {
            sprites: vec![crate::runtime::SpriteDraw {
                sprite_id: 0,
                corners: full,
                z: [0.0; 4],
                alpha: 0.5,
                source_uv: [0.0, 0.0, 1.0, 1.0],
                provenance: None,
                trace: None,
            }],
        };
        for percent in [None, Some(100.0), Some(50.0), Some(0.0)] {
            let mut presented = vec![40, 100, 220, 0];
            scale_background(&mut presented, percent.unwrap_or(0.0));
            let bg = formats::BackgroundAssets {
                width: 1,
                height: 1,
                rgba: presented.clone(),
                data: formats::BackgroundData {
                    aspect_ratio: None,
                    fit: "contain".into(),
                    color: "#000".into(),
                    scale_x: None,
                    scale_y: None,
                },
                configuration: formats::BackgroundConfiguration {
                    blur: 0.0,
                    mask: "#0000".into(),
                },
            };
            let cpu = list
                .render_skin_rgb_with_runtime_transform_and_background(
                    4,
                    4,
                    1.0,
                    &skin,
                    &bindings,
                    &transform,
                    percent.map(|_| (&bg, full)),
                )
                .unwrap();
            let render = |list: &crate::runtime::DisplayList| {
                crate::gpu_render::render_display_list_rgb(
                    &gpu,
                    list,
                    4,
                    4,
                    1.0,
                    &skin,
                    crate::gpu_render::atlas_identity(&skin.rgba, 1, 1),
                    &bindings,
                    &transform,
                    percent.map(|_| (&bg, full, crate::gpu_render::atlas_identity(&bg.rgba, 1, 1))),
                    None,
                    None,
                )
                .unwrap()
            };
            let (_, background_rgba) =
                crate::gpu_render::capture_rgba(|| render(&crate::runtime::DisplayList::default()));
            assert!(background_rgba.chunks_exact(4).all(|p| p[3] == 255));
            let (rgb, rgba) = crate::gpu_render::capture_rgba(|| render(&list));
            assert!(rgba.chunks_exact(4).all(|p| p[3] == 255));
            let alpha = 128.0 / 255.0 * 0.5;
            let expected: [u8; 3] = std::array::from_fn(|c| {
                (f64::from(presented[c]) * (1.0 - alpha) + f64::from(skin.rgba[c]) * alpha).round()
                    as u8
            });
            assert!(cpu.chunks_exact(3).all(|p| p == expected));
            assert!(rgb
                .chunks_exact(3)
                .all(|p| p.iter().zip(expected).all(|(&a, b)| a.abs_diff(b) <= 1)));
            assert_eq!(list.sprites[0].alpha, 0.5);
            assert_eq!(skin.rgba[3], 128);
        }
    }

    pub fn tools() -> Option<FfmpegInstallation> {
        match crate::ffmpeg::inspect_existing() {
            Ok(Some(tools)) => {
                eprintln!(
                    "MV integration tests using {:?}: ffmpeg={} ffprobe={}",
                    tools.source,
                    tools.ffmpeg.display(),
                    tools.ffprobe.display()
                );
                Some(tools)
            }
            Ok(None) => {
                eprintln!("MV integration test skipped: no usable FFmpeg/FFprobe pair found");
                None
            }
            Err(error) => {
                eprintln!("MV integration test skipped: FFmpeg inspection failed: {error:#}");
                None
            }
        }
    }

    // Each source frame carries an exact PTS label and a distinct color. FFV1
    // preserves pixels, so decoder/frame-selection assertions need no codec tolerance.
    pub fn fixture(tools: &FfmpegInstallation, variable: bool) -> tempfile::TempDir {
        fixture_at_fps(tools, variable, 4)
    }

    pub(crate) fn fixture_yuv420p(tools: &FfmpegInstallation, variable: bool) -> tempfile::TempDir {
        fixture_at_fps_with_pix_fmt_and_labels(tools, variable, 4, Some("yuv420p"), true)
    }

    /// Native 4:2:0 timestamped fixture with smooth flat colors (no 1px
    /// high-contrast bitmap edges) so bilinear GPU NV12 upsampling and FFmpeg
    /// `swscale` multi-tap upsampling agree within <= 2 LSB.
    pub(crate) fn fixture_yuv420p_smooth(
        tools: &FfmpegInstallation,
        variable: bool,
    ) -> tempfile::TempDir {
        fixture_at_fps_with_pix_fmt_and_labels(tools, variable, 4, Some("yuv420p"), false)
    }

    fn fixture_at_fps(tools: &FfmpegInstallation, variable: bool, fps: u32) -> tempfile::TempDir {
        fixture_at_fps_with_pix_fmt_and_labels(tools, variable, fps, None, true)
    }

    fn fixture_at_fps_with_pix_fmt_and_labels(
        tools: &FfmpegInstallation,
        variable: bool,
        fps: u32,
        output_pix_fmt: Option<&str>,
        draw_labels: bool,
    ) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(if fps == 30 {
            "timestamped.mov"
        } else {
            "timestamped.mkv"
        });
        let mut command = Command::new(&tools.ffmpeg);
        crate::export_control::hide_child_window(&mut command);
        command.args([
            "-v",
            "error",
            "-y",
            "-f",
            "rawvideo",
            "-pixel_format",
            "rgba",
            "-video_size",
            "32x16",
            "-framerate",
            &fps.to_string(),
            "-i",
            "pipe:0",
            "-an",
        ]);
        if variable {
            command.args([
                "-vf",
                r"settb=1/1000,setpts=if(eq(N\,0)\,0\,if(eq(N\,1)\,125\,if(eq(N\,2)\,500\,875)))",
                "-enc_time_base",
                "1:1000",
            ]);
        }
        command.args(["-fps_mode", "passthrough"]);
        if fps == 30 {
            command.args(["-c:v", "png", "-video_track_timescale", "30000"]);
        } else {
            command.args(["-c:v", "ffv1"]);
        }
        if let Some(pix_fmt) = output_pix_fmt {
            command.args([
                "-pix_fmt",
                pix_fmt,
                "-color_range",
                "tv",
                "-colorspace",
                "smpte170m",
            ]);
        }
        let mut child = command
            .arg(path)
            .stdin(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let digits = [
            [7, 5, 5, 5, 7],
            [2, 6, 2, 2, 7],
            [7, 1, 7, 4, 7],
            [7, 1, 7, 1, 7],
            [5, 5, 7, 1, 1],
            [7, 4, 7, 1, 7],
            [7, 4, 7, 5, 7],
            [7, 1, 1, 1, 1],
            [7, 5, 7, 5, 7],
            [7, 5, 7, 1, 7],
        ];
        let mut stdin = child.stdin.take().unwrap();
        for (i, pts) in (if variable {
            [0, 125, 500, 875]
        } else {
            [0, 1000 / fps, 2000 / fps, 3000 / fps]
        })
        .into_iter()
        .enumerate()
        {
            let color = [
                [220, 20, 30, 255],
                [20, 220, 30, 255],
                [20, 30, 220, 255],
                [220, 220, 20, 255],
            ][i];
            let mut rgba = color.repeat(32 * 16);
            if draw_labels {
                for (n, digit) in format!("{pts:03}").bytes().enumerate() {
                    for y in 0..5 {
                        for x in 0..3 {
                            if digits[(digit - b'0') as usize][y] & (1 << (2 - x)) != 0 {
                                let at = ((y + 4) * 32 + 4 + n * 4 + x) * 4;
                                rgba[at..at + 4].copy_from_slice(&[255, 255, 255, 255]);
                            }
                        }
                    }
                }
            }
            stdin.write_all(&rgba).unwrap();
        }
        drop(stdin);
        let output = child.wait_with_output().unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        dir
    }

    #[test]
    fn mv_percentage_composes_before_opaque_gameplay_on_cpu_and_wgpu() {
        let Some(tools) = tools() else { return };
        let fixture = fixture(&tools, false);
        let gpu = crate::gpu_render::GpuRenderer::shared().unwrap();
        let transform = [
            1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
        ];
        let mut sprite_transform = [[0.0; 8]; 8];
        for (i, row) in sprite_transform.iter_mut().enumerate() {
            row[i] = 1.0;
        }
        let skin = formats::SkinAssets {
            width: 1,
            height: 1,
            interpolation: false,
            rgba: vec![19, 83, 227, 255],
            sprites: [(
                "test".into(),
                formats::SkinSpriteAsset {
                    x: 0,
                    y: 0,
                    width: 1,
                    height: 1,
                    transform: sprite_transform,
                },
            )]
            .into(),
        };
        let bindings = [(0, "test".into())].into();
        let display = crate::runtime::DisplayList {
            sprites: vec![crate::runtime::SpriteDraw {
                sprite_id: 0,
                corners: [[-0.5, -0.5], [-0.5, 0.5], [0.5, 0.5], [0.5, -0.5]],
                z: [0.0; 4],
                alpha: 1.0,
                source_uv: [0.0, 0.0, 1.0, 1.0],
                provenance: None,
                trace: None,
            }],
        };
        let mut original_pixel = None;
        for percent in [100.0, 40.0, 0.0] {
            let range = crate::offline::FrameRange::new(0.0, 0.25, 8).unwrap();
            let mut decoder = MvDecoder::new(
                &tools,
                &fixture.path().join("timestamped.mkv"),
                ExportTimeline::new(0.0, range, 0.0).unwrap(),
                8,
                8,
                formats::BackgroundConfiguration {
                    blur: 0.0,
                    mask: "#0000".into(),
                },
            )
            .unwrap();
            decoder.set_background_percentage(percent);
            let frame = decoder.at_watch_time(0.0).unwrap().unwrap();
            let cpu = display
                .render_skin_rgb_with_runtime_transform_and_background(
                    8,
                    8,
                    1.0,
                    &skin,
                    &bindings,
                    &transform,
                    Some((&frame.assets, frame.quad)),
                )
                .unwrap();
            let gpu = crate::gpu_render::render_display_list_rgb(
                &gpu,
                &display,
                8,
                8,
                1.0,
                &skin,
                crate::gpu_render::atlas_identity(&skin.rgba, 1, 1),
                &bindings,
                &transform,
                Some((&frame.assets, frame.quad, frame.identity)),
                None,
                None,
            )
            .unwrap();
            assert_eq!(&cpu[(4 * 8 + 4) * 3..(4 * 8 + 4) * 3 + 3], &[19, 83, 227]);
            assert_eq!(&gpu[(4 * 8 + 4) * 3..(4 * 8 + 4) * 3 + 3], &[19, 83, 227]);
            for (&a, &b) in cpu.iter().zip(&gpu) {
                assert!(a.abs_diff(b) <= 2);
            }
            // Left edge away from skin is the dimmed MV, never the gameplay layer.
            let pixel = &cpu[(4 * 8) * 3..(4 * 8) * 3 + 3];
            if let Some(base) = &original_pixel {
                let base: &Vec<u8> = base;
                for (&a, &b) in pixel.iter().zip(base) {
                    assert!(a.abs_diff((f64::from(b) * percent / 100.0).round() as u8) <= 1);
                }
            } else {
                original_pixel = Some(pixel.to_vec());
            }
        }
    }

    #[test]
    fn mv_brightness_preserves_pts_alpha_quad_and_selected_frames() {
        let Some(tools) = tools() else { return };
        let fixture = fixture(&tools, false);
        let range = crate::offline::FrameRange::new(0.0, 1.25, 8).unwrap();
        let timeline = ExportTimeline::new(0.0, range, -0.125).unwrap();
        let mut baseline = None;
        for percent in [100.0, 40.0, 0.0] {
            let mut decoder = MvDecoder::new(
                &tools,
                &fixture.path().join("timestamped.mkv"),
                timeline,
                64,
                36,
                formats::BackgroundConfiguration {
                    blur: 0.0,
                    mask: "#0000".into(),
                },
            )
            .unwrap();
            decoder.set_background_percentage(percent);
            let frames: Vec<_> = (0..range.frame_count)
                .map(|i| {
                    decoder
                        .at_watch_time(range.time(range.index(i).unwrap()))
                        .unwrap()
                })
                .collect();
            if let Some(reference) = &baseline {
                let reference: &Vec<Option<Arc<MvFrame>>> = reference;
                for (a, b) in frames.iter().zip(reference) {
                    assert_eq!(a.is_some(), b.is_some());
                    if let (Some(a), Some(b)) = (a, b) {
                        assert_eq!(a.media_pts, b.media_pts);
                        assert_eq!(a.quad, b.quad);
                        for (x, y) in a
                            .assets
                            .rgba
                            .chunks_exact(4)
                            .zip(b.assets.rgba.chunks_exact(4))
                        {
                            assert_eq!(x[3], y[3]);
                            for c in 0..3 {
                                assert_eq!(x[c], (f64::from(y[c]) * percent / 100.0).round() as u8);
                            }
                        }
                    }
                }
            } else {
                baseline = Some(frames);
            }
        }
    }

    #[test]
    fn mv_samples_canonical_media_time_with_offset_preroll_and_fps_mismatch() {
        let Some(tools) = tools() else { return };
        let fixture = fixture(&tools, false);
        for (start, offset, fps) in [
            (0.0, 0.0, 8),
            (0.0, -0.125, 8),
            (0.0, 0.125, 8),
            (0.13, 0.125, 8),
            (0.0, 0.0, 2),
            (2.0, 0.0, 8),
            (0.0, -2.0, 8),
        ] {
            let range = crate::offline::FrameRange::new(start, 1.5, fps).unwrap();
            let timeline = ExportTimeline::new(start, range, offset).unwrap();
            let mut decoder = MvDecoder::new(
                &tools,
                &fixture.path().join("timestamped.mkv"),
                timeline,
                64,
                36,
                formats::BackgroundConfiguration {
                    blur: 0.0,
                    mask: "#0000".into(),
                },
            )
            .unwrap();
            for n in 0..range.frame_count {
                let watch = range.time(range.index(n).unwrap());
                let media = timeline.output_to_media(n as f64 / f64::from(fps));
                let frame = decoder.at_watch_time(watch).unwrap();
                if !(0.0..1.0).contains(&media) {
                    assert!(frame.is_none());
                    continue;
                }
                let frame = frame.unwrap();
                let i = (media * 4.0).floor() as usize;
                assert_eq!(frame.media_pts, i as f64 / 4.0);
                assert_eq!(
                    &frame.assets.rgba[..4],
                    &[
                        [220, 20, 30, 255],
                        [20, 220, 30, 255],
                        [20, 30, 220, 255],
                        [220, 220, 20, 255]
                    ][i]
                );
                assert_eq!(frame.assets.width, 64);
                assert_eq!(frame.assets.height, 32);
                assert_eq!(frame.quad[0], [-64.0 / 36.0, -32.0 / 36.0]);
            }
        }
    }

    #[test]
    fn mv_selects_by_presentation_timestamp_not_frame_index() {
        let Some(tools) = tools() else { return };
        let fixture = fixture(&tools, true);
        let range = crate::offline::FrameRange::new(0.0, 1.25, 8).unwrap();
        let timeline = ExportTimeline::new(0.0, range, 0.0).unwrap();
        let mut decoder = MvDecoder::new(
            &tools,
            &fixture.path().join("timestamped.mkv"),
            timeline,
            64,
            36,
            formats::BackgroundConfiguration {
                blur: 0.0,
                mask: "#0000".into(),
            },
        )
        .unwrap();
        for (time, expected) in [
            (0.0, 0.0),
            (0.124, 0.0),
            (0.125, 0.125),
            (0.375, 0.125),
            (0.5, 0.5),
            (0.874, 0.5),
            (0.875, 0.875),
            (1.124, 0.875),
        ] {
            assert_eq!(
                decoder.at_watch_time(time).unwrap().unwrap().media_pts,
                expected
            );
        }
        assert!(decoder.at_watch_time(1.125).unwrap().is_none());
        assert!(decoder.at_watch_time(1.0).is_err());
        // Preserve rational PTS: rounding 2/30 upward to microseconds would
        // incorrectly keep frame 1 when the requested time is exactly 2/30.
        let fixture = fixture_at_fps(&tools, false, 30);
        let range = crate::offline::FrameRange::new(0.0, 0.2, 30).unwrap();
        let mut decoder = MvDecoder::new(
            &tools,
            &fixture.path().join("timestamped.mov"),
            ExportTimeline::new(0.0, range, 0.0).unwrap(),
            64,
            36,
            formats::BackgroundConfiguration {
                blur: 0.0,
                mask: "#0000".into(),
            },
        )
        .unwrap();
        for n in 0..4 {
            let time = n as f64 / 30.0;
            let pts = time;
            assert!((decoder.at_watch_time(pts).unwrap().unwrap().media_pts - pts).abs() < 1e-9);
        }
    }

    #[test]
    fn hw_mv_decode_policy_respects_env_opt_out_and_config_override() {
        assert!(resolve_hw_mv_decode_with_env(None, true));
        assert!(!resolve_hw_mv_decode_with_env(None, false));
        for opt_out in ["0", "false", "OFF", " no "] {
            assert!(!resolve_hw_mv_decode_with_env(Some(opt_out), true));
            assert!(!resolve_hw_mv_decode_with_env(Some(opt_out), false));
        }
        assert!(resolve_hw_mv_decode_with_env(Some("1"), true));
        assert!(!resolve_hw_mv_decode_with_env(Some("1"), false));

        let env_opt_out = hw_mv_decode_env_opt_out();
        assert_eq!(
            with_hw_mv_decode_setting(true, hw_mv_decode_requested),
            !env_opt_out
        );
        assert!(!with_hw_mv_decode_setting(false, hw_mv_decode_requested));
    }

    #[test]
    fn hw_decode_probe_order_is_platform_specific_with_cuda_first() {
        assert_eq!(
            hw_decode_probe_order("windows"),
            &[HwDecodeKind::Cuda, HwDecodeKind::D3d11va]
        );
        assert_eq!(
            hw_decode_probe_order("linux"),
            &[HwDecodeKind::Cuda, HwDecodeKind::Vaapi]
        );
        assert_eq!(hw_decode_probe_order("macos"), &[HwDecodeKind::Cuda]);
    }

    #[test]
    fn select_hw_decode_kind_returns_first_success_and_stops_probing() {
        let candidates = [HwDecodeKind::Cuda, HwDecodeKind::D3d11va];
        let mut probed = Vec::new();
        let chosen = select_hw_decode_kind(&candidates, |kind| {
            probed.push(kind);
            kind == HwDecodeKind::D3d11va
        });
        assert_eq!(chosen, Some(HwDecodeKind::D3d11va));
        assert_eq!(probed, candidates.to_vec());

        let mut probed = Vec::new();
        let chosen = select_hw_decode_kind(&candidates, |kind| {
            probed.push(kind);
            true
        });
        assert_eq!(chosen, Some(HwDecodeKind::Cuda));
        assert_eq!(probed, vec![HwDecodeKind::Cuda]);

        assert_eq!(select_hw_decode_kind(&candidates, |_| false), None);
        assert_eq!(select_hw_decode_kind(&[], |_| true), None);
    }

    #[test]
    fn select_mv_decode_path_policy() {
        let candidates = [HwDecodeKind::Cuda, HwDecodeKind::Vaapi];
        let no_probe = || -> bool { panic!("probe must not run") };
        let no_generic = |_: HwDecodeKind| -> bool { panic!("generic probe must not run") };

        // Opt-out disables every probe.
        assert_eq!(
            select_mv_decode_path(false, true, no_probe, &candidates, no_generic),
            MvDecodePath::Software
        );

        // Eligible source with a working CUDA NV12 probe keeps the zero-scale path.
        assert_eq!(
            select_mv_decode_path(true, true, || true, &candidates, no_generic),
            MvDecodePath::CudaNv12
        );

        // Ineligible (scaled or not NV12) skips the NV12 probe and uses generic hwaccel.
        assert_eq!(
            select_mv_decode_path(true, false, no_probe, &candidates, |kind| {
                kind == HwDecodeKind::Vaapi
            }),
            MvDecodePath::HwDownload(HwDecodeKind::Vaapi)
        );

        // Failed NV12 probe falls through to the generic candidates.
        assert_eq!(
            select_mv_decode_path(
                true,
                true,
                || false,
                &candidates,
                |kind| kind == HwDecodeKind::Cuda
            ),
            MvDecodePath::HwDownload(HwDecodeKind::Cuda)
        );

        // Every probe failing falls back to software without failing.
        assert_eq!(
            select_mv_decode_path(true, true, || false, &candidates, |_| false),
            MvDecodePath::Software
        );
    }
}

/// Present video as an opaque RGB background, dimmed toward black.
/// Decoded alpha is not a presentation opacity or a gameplay blend input.
fn scale_background(rgba: &mut [u8], percent: f64) {
    if percent == 100.0 {
        for pixel in rgba.chunks_exact_mut(4) {
            pixel[3] = 255;
        }
        return;
    }
    let lut: [u8; 256] =
        std::array::from_fn(|v| (f64::from(v as u8) * percent / 100.0).round() as u8);
    for pixel in rgba.chunks_exact_mut(4) {
        pixel[0] = lut[pixel[0] as usize];
        pixel[1] = lut[pixel[1] as usize];
        pixel[2] = lut[pixel[2] as usize];
        pixel[3] = 255;
    }
}
