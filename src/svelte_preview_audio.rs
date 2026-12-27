//! Background-music preview for the experimental Svelte desktop shell.
//!
//! FFmpeg decodes the chart's background-music file from the preview position,
//! applying the same speed and audio-speed mode as export, into interleaved
//! f32 stereo PCM. A cpal output stream plays it. Only the BGM layer is played:
//! sound effects are not previewed here.
//!
//! The playback thread owns the cpal stream and the FFmpeg child (cpal streams
//! are not `Send` on every platform), so the shell state only keeps a command
//! channel. Audio is started from the preview position and runs on its own
//! clock; it is not sample-locked to the preview frames.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::thread::JoinHandle;

use anyhow::{anyhow, bail, Context, Result};

use crate::export_timeline::{self, AudioSpeedMode};

/// Everything the preview audio needs; built from the shell's native config.
#[derive(Debug, Clone)]
pub struct PreviewAudioRequest {
    pub bgm: PathBuf,
    pub start_seconds: f64,
    pub speed: f64,
    pub speed_mode: AudioSpeedMode,
    pub volume: f64,
}

/// Why preview audio cannot start. The shell shows the reason; playback continues silently.
pub fn gate(
    enabled: bool,
    bgm_layer: bool,
    bgm: Option<&Path>,
    speed_mode: AudioSpeedMode,
) -> Result<PathBuf, &'static str> {
    if !enabled {
        return Err("preview audio is turned off");
    }
    if !bgm_layer {
        return Err("the background music layer is turned off");
    }
    if speed_mode == AudioSpeedMode::Mute {
        return Err("audio speed mode is mute");
    }
    match bgm {
        Some(path) => Ok(path.to_path_buf()),
        None => Err("this chart has no background music file"),
    }
}

/// FFmpeg arguments that decode the BGM to raw f32le stereo on stdout, starting at
/// the preview position and applying the export speed filter when speed is not 1x.
pub fn ffmpeg_decode_args(request: &PreviewAudioRequest, sample_rate: u32) -> Result<Vec<String>> {
    if !request.start_seconds.is_finite() || request.start_seconds < 0.0 {
        bail!("preview audio start must be finite and >= 0");
    }
    let mut args = vec![
        "-hide_banner".to_owned(),
        "-loglevel".to_owned(),
        "error".to_owned(),
        "-ss".to_owned(),
        format!("{:.6}", request.start_seconds),
        "-i".to_owned(),
        request.bgm.display().to_string(),
    ];
    if !export_timeline::is_unity_speed(request.speed) {
        let filter = match request.speed_mode {
            AudioSpeedMode::PreservePitch => export_timeline::build_atempo_chain(request.speed),
            AudioSpeedMode::PitchShift => {
                export_timeline::build_varispeed_filter(sample_rate, request.speed)
            }
            AudioSpeedMode::Mute => bail!("audio speed mode mute has no preview audio"),
        };
        args.push("-af".to_owned());
        args.push(filter);
    }
    args.extend(["-vn", "-sn", "-dn", "-ac", "2", "-ar"].map(str::to_owned));
    args.push(sample_rate.to_string());
    args.extend(["-f", "f32le", "pipe:1"].map(str::to_owned));
    Ok(args)
}

/// Stereo samples waiting to be played, pulled by the output callback.
#[derive(Debug, Default)]
pub struct StereoFeed {
    current: Vec<f32>,
    cursor: usize,
}

impl StereoFeed {
    /// Fill one device buffer. Missing audio becomes silence; the feed never
    /// skips ahead, so a late chunk resumes exactly where the stream stopped.
    /// Returns the number of stereo frames consumed from the feed.
    pub fn fill(
        &mut self,
        out: &mut [f32],
        channels: usize,
        gain: f32,
        next_chunk: &mut dyn FnMut() -> Option<Vec<f32>>,
    ) -> usize {
        let channels = channels.max(1);
        let mut consumed = 0;
        for frame in out.chunks_mut(channels) {
            if self.cursor + 1 >= self.current.len() {
                if let Some(chunk) = next_chunk() {
                    self.current = chunk;
                    self.cursor = 0;
                }
            }
            if self.cursor + 1 < self.current.len() {
                let left = self.current[self.cursor] * gain;
                let right = self.current[self.cursor + 1] * gain;
                self.cursor += 2;
                consumed += 1;
                for (index, sample) in frame.iter_mut().enumerate() {
                    *sample = if index == 0 { left } else { right };
                }
            } else {
                for sample in frame.iter_mut() {
                    *sample = 0.0;
                }
            }
        }
        consumed
    }
}

enum Control {
    SetPlaying(bool),
    Stop,
}

/// A running preview-audio session. Dropping it stops the stream and FFmpeg.
pub struct PreviewAudio {
    control: mpsc::Sender<Control>,
    thread: Option<JoinHandle<()>>,
}

impl PreviewAudio {
    /// Start decoding and playing from the request position (playing immediately).
    /// Device, FFmpeg and file errors are returned here, before any audio plays.
    pub fn start(request: PreviewAudioRequest) -> Result<Self> {
        if !request.bgm.is_file() {
            bail!("background music file not found: {}", request.bgm.display());
        }
        let (control_tx, control_rx) = mpsc::channel::<Control>();
        let (ready_tx, ready_rx) = mpsc::sync_channel::<Result<(), String>>(1);
        let thread = std::thread::Builder::new()
            .name("sono-svelte-preview-audio".into())
            .spawn(move || run_playback(request, control_rx, ready_tx))
            .context("spawning the preview audio thread")?;
        match ready_rx.recv() {
            Ok(Ok(())) => Ok(Self {
                control: control_tx,
                thread: Some(thread),
            }),
            Ok(Err(message)) => {
                let _ = thread.join();
                Err(anyhow!(message))
            }
            Err(_) => {
                let _ = thread.join();
                Err(anyhow!("preview audio thread exited before it started"))
            }
        }
    }

    pub fn set_playing(&self, playing: bool) {
        let _ = self.control.send(Control::SetPlaying(playing));
    }
}

impl Drop for PreviewAudio {
    fn drop(&mut self) {
        let _ = self.control.send(Control::Stop);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn run_playback(
    request: PreviewAudioRequest,
    control: mpsc::Receiver<Control>,
    ready: mpsc::SyncSender<Result<(), String>>,
) {
    let session = match open_session(&request) {
        Ok(session) => session,
        Err(err) => {
            let _ = ready.send(Err(format!("{err:#}")));
            return;
        }
    };
    let _ = ready.send(Ok(()));
    // Commands arrive in order; the stream and child are torn down on Stop or when
    // the owner drops the sender.
    while let Ok(command) = control.recv() {
        match command {
            Control::SetPlaying(playing) => session.playing.store(playing, Ordering::Release),
            Control::Stop => break,
        }
    }
    drop(session);
}

/// Owns the FFmpeg child, reader thread and cpal stream for one preview session.
struct Session {
    playing: Arc<AtomicBool>,
    stream: Option<cpal::Stream>,
    child: std::process::Child,
    reader_stop: Arc<AtomicBool>,
    reader: Option<JoinHandle<()>>,
}

impl Drop for Session {
    fn drop(&mut self) {
        use cpal::traits::StreamTrait;
        // Drop the stream first: its callback owns the chunk receiver, so a reader
        // blocked on a full channel must see the receiver close before we join it.
        if let Some(stream) = self.stream.take() {
            let _ = stream.pause();
        }
        self.reader_stop.store(true, Ordering::Release);
        let _ = self.child.kill();
        let _ = self.child.wait();
        if let Some(reader) = self.reader.take() {
            let _ = reader.join();
        }
    }
}

fn open_session(request: &PreviewAudioRequest) -> Result<Session> {
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

    let host = cpal::default_host();
    let device = host
        .default_output_device()
        .context("no system audio output device is available")?;
    let supported = device
        .default_output_config()
        .context("the default audio output has no usable configuration")?;
    if supported.sample_format() != cpal::SampleFormat::F32 {
        bail!("the default audio output does not use 32-bit float samples");
    }
    let config: cpal::StreamConfig = supported.into();
    let channels = usize::from(config.channels).max(1);
    let sample_rate = config.sample_rate;

    let ffmpeg = crate::ffmpeg::resolve().context("FFmpeg is required for preview audio")?;
    let args = ffmpeg_decode_args(request, sample_rate)?;
    let mut command = std::process::Command::new(&ffmpeg.ffmpeg);
    command
        .args(&args)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null());
    crate::export_control::hide_child_window(&mut command);
    let mut child = command
        .spawn()
        .context("starting FFmpeg for preview audio")?;
    let stdout = child
        .stdout
        .take()
        .context("FFmpeg preview audio has no output pipe")?;

    let reader_stop = Arc::new(AtomicBool::new(false));
    let (chunk_tx, chunk_rx) = mpsc::sync_channel::<Vec<f32>>(24);
    let reader_flag = Arc::clone(&reader_stop);
    let reader = std::thread::Builder::new()
        .name("sono-svelte-preview-audio-decode".into())
        .spawn(move || read_pcm(stdout, chunk_tx, reader_flag))
        .context("spawning the preview audio decoder thread")?;

    let playing = Arc::new(AtomicBool::new(true));
    let gain = request.volume.clamp(0.0, 1.0) as f32;
    let callback_playing = Arc::clone(&playing);
    let mut feed = StereoFeed::default();
    let stream = device
        .build_output_stream(
            config,
            move |data: &mut [f32], _| {
                if !callback_playing.load(Ordering::Acquire) {
                    data.iter_mut().for_each(|sample| *sample = 0.0);
                    return;
                }
                feed.fill(data, channels, gain, &mut || chunk_rx.try_recv().ok());
            },
            |err| log::warn!("preview audio stream error: {err}"),
            None,
        )
        .context("opening the preview audio output stream")?;
    stream.play().context("starting the preview audio output")?;

    Ok(Session {
        playing,
        stream: Some(stream),
        child,
        reader_stop,
        reader: Some(reader),
    })
}

/// Read FFmpeg's f32le stdout into aligned chunks until EOF, error or stop.
fn read_pcm(
    mut stdout: std::process::ChildStdout,
    chunks: mpsc::SyncSender<Vec<f32>>,
    stop: Arc<AtomicBool>,
) {
    use std::io::Read;
    let mut raw = vec![0u8; 4096 * 2 * 4];
    while !stop.load(Ordering::Acquire) {
        match stdout.read(&mut raw) {
            Ok(0) => break,
            Ok(n) => {
                // Whole stereo f32 frames only (8 bytes).
                let aligned = n - (n % 8);
                if aligned == 0 {
                    continue;
                }
                let samples: Vec<f32> = raw[..aligned]
                    .chunks_exact(4)
                    .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
                    .collect();
                if chunks.send(samples).is_err() {
                    break;
                }
            }
            Err(err) if err.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(speed: f64, mode: AudioSpeedMode) -> PreviewAudioRequest {
        PreviewAudioRequest {
            bgm: PathBuf::from("bgm.mp3"),
            start_seconds: 1.5,
            speed,
            speed_mode: mode,
            volume: 1.0,
        }
    }

    #[test]
    fn gate_reports_each_reason_and_only_allows_a_real_bgm_file() {
        let bgm = PathBuf::from("music.mp3");
        assert_eq!(
            gate(false, true, Some(&bgm), AudioSpeedMode::PreservePitch),
            Err("preview audio is turned off")
        );
        assert_eq!(
            gate(true, false, Some(&bgm), AudioSpeedMode::PreservePitch),
            Err("the background music layer is turned off")
        );
        assert_eq!(
            gate(true, true, Some(&bgm), AudioSpeedMode::Mute),
            Err("audio speed mode is mute")
        );
        assert_eq!(
            gate(true, true, None, AudioSpeedMode::PreservePitch),
            Err("this chart has no background music file")
        );
        assert_eq!(
            gate(true, true, Some(&bgm), AudioSpeedMode::PitchShift),
            Ok(bgm.clone())
        );
    }

    #[test]
    fn decode_args_start_at_position_and_skip_filter_at_unity_speed() {
        let args =
            ffmpeg_decode_args(&request(1.0, AudioSpeedMode::PreservePitch), 48_000).expect("args");
        let joined = args.join(" ");
        assert!(joined.contains("-ss 1.500000 -i bgm.mp3"), "{joined}");
        assert!(!args.iter().any(|a| a == "-af"), "{joined}");
        assert!(
            joined.ends_with("-ac 2 -ar 48000 -f f32le pipe:1"),
            "{joined}"
        );
    }

    #[test]
    fn decode_args_apply_the_export_speed_filter_per_mode() {
        let atempo =
            ffmpeg_decode_args(&request(2.0, AudioSpeedMode::PreservePitch), 48_000).expect("args");
        let pos = atempo.iter().position(|a| a == "-af").expect("filter");
        assert_eq!(atempo[pos + 1], export_timeline::build_atempo_chain(2.0));

        let varispeed =
            ffmpeg_decode_args(&request(0.5, AudioSpeedMode::PitchShift), 44_100).expect("args");
        let pos = varispeed.iter().position(|a| a == "-af").expect("filter");
        assert_eq!(
            varispeed[pos + 1],
            export_timeline::build_varispeed_filter(44_100, 0.5)
        );

        assert!(ffmpeg_decode_args(&request(2.0, AudioSpeedMode::Mute), 48_000).is_err());
        let mut bad = request(1.0, AudioSpeedMode::PreservePitch);
        bad.start_seconds = f64::NAN;
        assert!(ffmpeg_decode_args(&bad, 48_000).is_err());
    }

    #[test]
    fn stereo_feed_duplicates_left_and_right_and_resumes_across_chunks() {
        let mut feed = StereoFeed::default();
        let mut chunks = vec![vec![0.25, 0.5, 1.0, -1.0]].into_iter();
        let mut next = || chunks.next();
        let mut out = [0.0f32; 4];
        let consumed = feed.fill(&mut out, 2, 1.0, &mut next);
        assert_eq!(consumed, 2);
        assert_eq!(out, [0.25, 0.5, 1.0, -1.0]);

        // Feed drained and no new chunk: silence, nothing consumed.
        let mut silent = [9.0f32; 2];
        assert_eq!(feed.fill(&mut silent, 2, 1.0, &mut next), 0);
        assert_eq!(silent, [0.0, 0.0]);
    }

    #[test]
    fn stereo_feed_applies_gain_and_mixes_down_to_mono() {
        let mut feed = StereoFeed::default();
        let mut once = Some(vec![1.0, 0.5, 2.0, 4.0]);
        let mut next = || once.take();
        let mut mono = [0.0f32; 2];
        let consumed = feed.fill(&mut mono, 1, 0.5, &mut next);
        // Mono output takes the left channel of each stereo frame.
        assert_eq!(consumed, 2);
        assert_eq!(mono, [0.5, 1.0]);
    }

    #[test]
    fn stereo_feed_pads_an_odd_trailing_sample_with_silence() {
        let mut feed = StereoFeed::default();
        let mut once = Some(vec![0.5, 0.25, 0.75]);
        let mut next = || once.take();
        let mut out = [7.0f32; 4];
        let consumed = feed.fill(&mut out, 2, 1.0, &mut next);
        assert_eq!(consumed, 1);
        assert_eq!(out, [0.5, 0.25, 0.0, 0.0]);
    }
}
