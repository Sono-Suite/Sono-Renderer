//! Unofficial Windows D3D12 Video Encode backend for Intel and AMD GPUs.
//!
//! # Support status
//!
//! **UNOFFICIALLY SUPPORTED.** This backend targets Windows 11 / WDDM 3.0+
//! drivers implementing `ID3D12VideoDevice3` (Intel Quick Sync / Arc and AMD
//! VCN). It is **not** runtime-validated on Intel or AMD hardware in this
//! environment (development host is NVIDIA-only; NVIDIA GPUs should continue
//! using the primary D3D12 + NVENC backend in `crate::nvenc_d3d12`).
//!
//! All public probe and encoder APIs fail cleanly with descriptive
//! [`D3d12VideoEncodeError`] values when `ID3D12VideoDevice3` or required
//! H.264 capabilities are unavailable.

use std::fmt;
use windows::core::Interface;
use windows::Win32::Graphics::Direct3D12::ID3D12Device;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_NV12;
use windows::Win32::Media::MediaFoundation::{
    ID3D12VideoDevice, ID3D12VideoDevice3, D3D12_FEATURE_DATA_VIDEO_ENCODER_CODEC,
    D3D12_FEATURE_DATA_VIDEO_ENCODER_INPUT_FORMAT, D3D12_FEATURE_DATA_VIDEO_ENCODER_PROFILE_LEVEL,
    D3D12_FEATURE_VIDEO_ENCODER_CODEC, D3D12_FEATURE_VIDEO_ENCODER_INPUT_FORMAT,
    D3D12_FEATURE_VIDEO_ENCODER_PROFILE_LEVEL, D3D12_VIDEO_ENCODER_CODEC_H264,
    D3D12_VIDEO_ENCODER_LEVELS_H264, D3D12_VIDEO_ENCODER_LEVEL_SETTING,
    D3D12_VIDEO_ENCODER_LEVEL_SETTING_0, D3D12_VIDEO_ENCODER_PROFILE_DESC,
    D3D12_VIDEO_ENCODER_PROFILE_DESC_0, D3D12_VIDEO_ENCODER_PROFILE_H264,
    D3D12_VIDEO_ENCODER_PROFILE_H264_HIGH, D3D12_VIDEO_ENCODER_PROFILE_H264_MAIN,
};

/// Human-readable support notice included in diagnostics and error messages.
pub const UNOFFICIAL_SUPPORT_NOTICE: &str =
    "unofficial D3D12 Video Encode backend (Intel/AMD Windows 11 WDDM 3.0+; not runtime-validated on Intel/AMD hardware)";

/// Error returned by the unofficial D3D12 Video Encode probe and encoder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum D3d12VideoEncodeError {
    /// Driver or OS does not expose `ID3D12VideoDevice3` or required H.264 support.
    Unsupported(String),
    /// Invalid caller configuration (dimensions, framerate, GOP, etc.).
    InvalidConfig(String),
    /// Underlying D3D12 / COM call failed.
    D3d12CallFailed { context: &'static str, code: String },
    /// Full GPU encode execution path is not yet validated on this host.
    NotValidated(String),
}

impl fmt::Display for D3d12VideoEncodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported(msg) => write!(
                f,
                "D3D12 Video Encode unsupported ({UNOFFICIAL_SUPPORT_NOTICE}): {msg}"
            ),
            Self::InvalidConfig(msg) => write!(f, "D3D12 Video Encode invalid config: {msg}"),
            Self::D3d12CallFailed { context, code } => {
                write!(f, "D3D12 Video Encode call failed during {context}: {code}")
            }
            Self::NotValidated(msg) => {
                write!(f, "D3D12 Video Encode ({UNOFFICIAL_SUPPORT_NOTICE}): {msg}")
            }
        }
    }
}

impl std::error::Error for D3d12VideoEncodeError {}

/// H.264 capability summary returned by [`probe_d3d12_video_encode`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct D3d12VideoEncodeCapabilities {
    pub has_video_device3: bool,
    pub h264_codec_supported: bool,
    pub h264_high_profile_supported: bool,
    pub h264_main_profile_supported: bool,
    pub nv12_input_supported: bool,
    pub max_h264_level: Option<i32>,
}

/// Rate-control configuration for [`D3d12VideoEncoder`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum D3d12RateControl {
    /// Constant quantization parameter (CQP), typically `0..=51`.
    ConstantQp { qp: u8 },
    /// Constant bitrate in bits per second.
    ConstantBitrate { bitrate_bps: u32 },
}

/// High-level encoder session parameters for the unofficial D3D12 Video Encode path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct D3d12VideoEncoderConfig {
    pub width: u32,
    pub height: u32,
    pub fps_num: u32,
    pub fps_den: u32,
    pub gop_length: u32,
    pub rate_control: D3d12RateControl,
}

impl D3d12VideoEncoderConfig {
    pub fn validate(&self) -> Result<(), D3d12VideoEncodeError> {
        if self.width == 0 || self.height == 0 {
            return Err(D3d12VideoEncodeError::InvalidConfig(
                "width and height must be positive".into(),
            ));
        }
        if self.width % 2 != 0 || self.height % 2 != 0 {
            return Err(D3d12VideoEncodeError::InvalidConfig(
                "NV12 requires even width and height".into(),
            ));
        }
        if self.fps_num == 0 || self.fps_den == 0 {
            return Err(D3d12VideoEncodeError::InvalidConfig(
                "fps_num and fps_den must be positive".into(),
            ));
        }
        if self.gop_length == 0 {
            return Err(D3d12VideoEncodeError::InvalidConfig(
                "gop_length must be positive".into(),
            ));
        }
        if let D3d12RateControl::ConstantQp { qp } = self.rate_control {
            if qp > 51 {
                return Err(D3d12VideoEncodeError::InvalidConfig(format!(
                    "H.264 QP {qp} must be in 0..=51"
                )));
            }
        }
        Ok(())
    }
}

/// H.264 SPS/PPS bitstream parameters used by the Annex-B RBSP helpers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct D3d12H264Params {
    pub width: u32,
    pub height: u32,
    pub fps_num: u32,
    pub fps_den: u32,
    /// H.264 `profile_idc` (`100` = High, `77` = Main).
    pub profile_idc: u8,
    /// H.264 `level_idc` (e.g. `42` for Level 4.2, `51` for Level 5.1).
    pub level_idc: u8,
    /// Initial slice QP offset relative to 26 (`pic_init_qp_minus26`).
    pub pic_init_qp_minus26: i8,
}

impl D3d12H264Params {
    /// Construct High-profile H.264 SPS/PPS parameters with an appropriate level for the resolution/fps.
    pub fn high_profile_for(width: u32, height: u32, fps_num: u32, fps_den: u32) -> Self {
        let mb_w = width.div_ceil(16);
        let mb_h = height.div_ceil(16);
        let frame_mbs = mb_w.saturating_mul(mb_h);
        let mb_per_sec = frame_mbs
            .saturating_mul(fps_num)
            .saturating_div(fps_den.max(1));
        let level_idc = if frame_mbs <= 8_192 && mb_per_sec <= 245_760 {
            40
        } else if frame_mbs <= 8_192 && mb_per_sec <= 522_240 {
            42
        } else if frame_mbs <= 22_080 && mb_per_sec <= 589_824 {
            50
        } else {
            51
        };
        Self {
            width,
            height,
            fps_num,
            fps_den,
            profile_idc: 100, // High Profile
            level_idc,
            pic_init_qp_minus26: -6,
        }
    }
}

/// Probe whether a D3D12 device exposes `ID3D12VideoDevice3` and H.264 NV12 encode support.
///
/// Accepts `&ID3D12Device` directly so callers stay completely decoupled from
/// `crate::nvenc_d3d12`.
pub fn probe_d3d12_video_encode(
    device: &ID3D12Device,
) -> Result<D3d12VideoEncodeCapabilities, D3d12VideoEncodeError> {
    let video_device3: ID3D12VideoDevice3 = device.cast().map_err(|err| {
        D3d12VideoEncodeError::Unsupported(format!(
            "device does not implement ID3D12VideoDevice3 (requires WDDM 3.0+ / Windows 11): {err}"
        ))
    })?;
    let video_device: ID3D12VideoDevice = video_device3.cast().map_err(|err| {
        D3d12VideoEncodeError::Unsupported(format!(
            "ID3D12VideoDevice3 failed cast to ID3D12VideoDevice: {err}"
        ))
    })?;

    let mut codec_data = D3D12_FEATURE_DATA_VIDEO_ENCODER_CODEC {
        NodeIndex: 0,
        Codec: D3D12_VIDEO_ENCODER_CODEC_H264,
        IsSupported: false.into(),
    };
    let h264_codec_supported = unsafe {
        video_device.CheckFeatureSupport(
            D3D12_FEATURE_VIDEO_ENCODER_CODEC,
            (&mut codec_data as *mut D3D12_FEATURE_DATA_VIDEO_ENCODER_CODEC).cast(),
            core::mem::size_of::<D3D12_FEATURE_DATA_VIDEO_ENCODER_CODEC>() as u32,
        )
    }
    .is_ok()
        && codec_data.IsSupported.as_bool();

    if !h264_codec_supported {
        return Err(D3d12VideoEncodeError::Unsupported(
            "adapter reports H.264 D3D12 Video Encode is not supported".into(),
        ));
    }

    let (h264_high_profile_supported, max_high_level) =
        query_h264_profile_level(&video_device, D3D12_VIDEO_ENCODER_PROFILE_H264_HIGH);
    let (h264_main_profile_supported, max_main_level) =
        query_h264_profile_level(&video_device, D3D12_VIDEO_ENCODER_PROFILE_H264_MAIN);

    let active_profile = if h264_high_profile_supported {
        D3D12_VIDEO_ENCODER_PROFILE_H264_HIGH
    } else if h264_main_profile_supported {
        D3D12_VIDEO_ENCODER_PROFILE_H264_MAIN
    } else {
        return Err(D3d12VideoEncodeError::Unsupported(
            "adapter reports neither H.264 High nor Main profile is supported".into(),
        ));
    };

    let nv12_input_supported = query_h264_nv12_input(&video_device, active_profile);
    if !nv12_input_supported {
        return Err(D3d12VideoEncodeError::Unsupported(
            "adapter reports DXGI_FORMAT_NV12 is not supported for H.264 D3D12 Video Encode".into(),
        ));
    }

    Ok(D3d12VideoEncodeCapabilities {
        has_video_device3: true,
        h264_codec_supported,
        h264_high_profile_supported,
        h264_main_profile_supported,
        nv12_input_supported,
        max_h264_level: max_high_level.or(max_main_level),
    })
}

fn query_h264_profile_level(
    video_device: &ID3D12VideoDevice,
    mut profile: D3D12_VIDEO_ENCODER_PROFILE_H264,
) -> (bool, Option<i32>) {
    let mut min_level = D3D12_VIDEO_ENCODER_LEVELS_H264(0);
    let mut max_level = D3D12_VIDEO_ENCODER_LEVELS_H264(0);
    let mut data = D3D12_FEATURE_DATA_VIDEO_ENCODER_PROFILE_LEVEL {
        NodeIndex: 0,
        Codec: D3D12_VIDEO_ENCODER_CODEC_H264,
        Profile: D3D12_VIDEO_ENCODER_PROFILE_DESC {
            DataSize: core::mem::size_of::<D3D12_VIDEO_ENCODER_PROFILE_H264>() as u32,
            Anonymous: D3D12_VIDEO_ENCODER_PROFILE_DESC_0 {
                pH264Profile: &mut profile,
            },
        },
        IsSupported: false.into(),
        MinSupportedLevel: D3D12_VIDEO_ENCODER_LEVEL_SETTING {
            DataSize: core::mem::size_of::<D3D12_VIDEO_ENCODER_LEVELS_H264>() as u32,
            Anonymous: D3D12_VIDEO_ENCODER_LEVEL_SETTING_0 {
                pH264LevelSetting: &mut min_level,
            },
        },
        MaxSupportedLevel: D3D12_VIDEO_ENCODER_LEVEL_SETTING {
            DataSize: core::mem::size_of::<D3D12_VIDEO_ENCODER_LEVELS_H264>() as u32,
            Anonymous: D3D12_VIDEO_ENCODER_LEVEL_SETTING_0 {
                pH264LevelSetting: &mut max_level,
            },
        },
    };
    let ok = unsafe {
        video_device.CheckFeatureSupport(
            D3D12_FEATURE_VIDEO_ENCODER_PROFILE_LEVEL,
            (&mut data as *mut D3D12_FEATURE_DATA_VIDEO_ENCODER_PROFILE_LEVEL).cast(),
            core::mem::size_of::<D3D12_FEATURE_DATA_VIDEO_ENCODER_PROFILE_LEVEL>() as u32,
        )
    }
    .is_ok()
        && data.IsSupported.as_bool();
    (ok, ok.then_some(max_level.0))
}

fn query_h264_nv12_input(
    video_device: &ID3D12VideoDevice,
    profile: D3D12_VIDEO_ENCODER_PROFILE_H264,
) -> bool {
    let mut profile_copy = profile;
    let mut data = D3D12_FEATURE_DATA_VIDEO_ENCODER_INPUT_FORMAT {
        NodeIndex: 0,
        Codec: D3D12_VIDEO_ENCODER_CODEC_H264,
        Profile: D3D12_VIDEO_ENCODER_PROFILE_DESC {
            DataSize: core::mem::size_of::<D3D12_VIDEO_ENCODER_PROFILE_H264>() as u32,
            Anonymous: D3D12_VIDEO_ENCODER_PROFILE_DESC_0 {
                pH264Profile: &mut profile_copy,
            },
        },
        Format: DXGI_FORMAT_NV12,
        IsSupported: false.into(),
    };
    unsafe {
        video_device.CheckFeatureSupport(
            D3D12_FEATURE_VIDEO_ENCODER_INPUT_FORMAT,
            (&mut data as *mut D3D12_FEATURE_DATA_VIDEO_ENCODER_INPUT_FORMAT).cast(),
            core::mem::size_of::<D3D12_FEATURE_DATA_VIDEO_ENCODER_INPUT_FORMAT>() as u32,
        )
    }
    .is_ok()
        && data.IsSupported.as_bool()
}

/// Unofficial D3D12 Video Encode session wrapper holding `ID3D12VideoDevice3`,
/// probed capabilities, and GOP/rate-control parameters.
///
/// NOTE: Full frame-submission encoding via `ID3D12VideoEncoder` /
/// `ID3D12VideoEncoderHeap` / `ID3D12VideoEncodeCommandList2` requires Intel
/// or AMD Windows 11 hardware for runtime validation and is not yet enabled.
pub struct D3d12VideoEncoder {
    #[allow(dead_code)]
    video_device3: ID3D12VideoDevice3,
    pub capabilities: D3d12VideoEncodeCapabilities,
    pub config: D3d12VideoEncoderConfig,
    pub h264_params: D3d12H264Params,
    bitstream: Vec<u8>,
    finished: bool,
}

impl D3d12VideoEncoder {
    /// Probe the device and initialize an unofficial D3D12 Video Encode session.
    pub fn new(
        device: &ID3D12Device,
        config: D3d12VideoEncoderConfig,
    ) -> Result<Self, D3d12VideoEncodeError> {
        config.validate()?;
        let capabilities = probe_d3d12_video_encode(device)?;
        let video_device3: ID3D12VideoDevice3 =
            device
                .cast()
                .map_err(|err| D3d12VideoEncodeError::D3d12CallFailed {
                    context: "cast ID3D12Device to ID3D12VideoDevice3",
                    code: err.to_string(),
                })?;
        let mut h264_params = D3d12H264Params::high_profile_for(
            config.width,
            config.height,
            config.fps_num,
            config.fps_den,
        );
        if !capabilities.h264_high_profile_supported {
            h264_params.profile_idc = 77; // Main Profile fallback
        }
        if let D3d12RateControl::ConstantQp { qp } = config.rate_control {
            h264_params.pic_init_qp_minus26 = (i16::from(qp) - 26).clamp(-26, 25) as i8;
        }
        let mut bitstream = Vec::new();
        bitstream.extend_from_slice(&build_h264_sps_nal(&h264_params));
        bitstream.extend_from_slice(&build_h264_pps_nal(&h264_params));

        Ok(Self {
            video_device3,
            capabilities,
            config,
            h264_params,
            bitstream,
            finished: false,
        })
    }

    /// Return the pre-built Annex-B SPS + PPS parameter sets for this session.
    pub fn parameter_sets_annex_b(&self) -> &[u8] {
        &self.bitstream
    }

    /// Flush and finalize the encode session.
    ///
    /// Returns [`D3d12VideoEncodeError::NotValidated`] until runtime frame
    /// encoding is verified on Intel/AMD Windows 11 hardware.
    pub fn finish(&mut self) -> Result<Vec<u8>, D3d12VideoEncodeError> {
        if self.finished {
            return Err(D3d12VideoEncodeError::InvalidConfig(
                "encoder already finished".into(),
            ));
        }
        self.finished = true;
        Err(D3d12VideoEncodeError::NotValidated(
            "D3D12 Video Encode command-list frame submission is scaffolded but not runtime-validated on Intel/AMD hardware; use the NVIDIA NVENC backend or FFmpeg fallback".into(),
        ))
    }
}

// ---------------------------------------------------------------------------
// Minimal Annex-B H.264 RBSP / SPS / PPS / slice-header helpers
// ---------------------------------------------------------------------------

/// Insert H.264 emulation-prevention bytes (`0x03`) so that no `0x00 0x00 0x00`,
/// `0x00 0x00 0x01`, `0x00 0x00 0x02`, or `0x00 0x00 0x03` sequence appears
/// inside a NAL unit payload.
pub fn add_emulation_prevention(rbsp: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(rbsp.len() + rbsp.len() / 16);
    let mut zeros = 0usize;
    for &byte in rbsp {
        if zeros >= 2 && byte <= 0x03 {
            out.push(0x03);
            zeros = 0;
        }
        out.push(byte);
        if byte == 0x00 {
            zeros += 1;
        } else {
            zeros = 0;
        }
    }
    out
}

/// Wrap an RBSP payload in a 4-byte Annex-B start code (`00 00 00 01`) and NAL header.
pub fn write_annex_b_nal(nal_header: u8, rbsp: &[u8]) -> Vec<u8> {
    let escaped = add_emulation_prevention(rbsp);
    let mut out = Vec::with_capacity(5 + escaped.len());
    out.extend_from_slice(&[0x00, 0x00, 0x00, 0x01, nal_header]);
    out.extend_from_slice(&escaped);
    out
}

/// Build an Annex-B H.264 Sequence Parameter Set (SPS, NAL type 7) for progressive 4:2:0 video.
pub fn build_h264_sps_nal(params: &D3d12H264Params) -> Vec<u8> {
    let mut bw = BitWriter::new();
    bw.write_bits(u32::from(params.profile_idc), 8);
    bw.write_bits(0, 8); // constraint_set0..5_flag + reserved_zero_2bits
    bw.write_bits(u32::from(params.level_idc), 8);
    bw.write_ue(0); // seq_parameter_set_id

    if matches!(
        params.profile_idc,
        100 | 110 | 122 | 244 | 44 | 83 | 86 | 118 | 128
    ) {
        bw.write_ue(1); // chroma_format_idc = 1 (4:2:0)
        bw.write_ue(0); // bit_depth_luma_minus8
        bw.write_ue(0); // bit_depth_chroma_minus8
        bw.write_bits(0, 1); // qpprime_y_zero_transform_bypass_flag
        bw.write_bits(0, 1); // seq_scaling_matrix_present_flag
    }

    bw.write_ue(0); // log2_max_frame_num_minus4 (max_frame_num = 16)
    bw.write_ue(0); // pic_order_cnt_type = 0
    bw.write_ue(0); // log2_max_pic_order_cnt_lsb_minus4 (max = 16)
    bw.write_ue(1); // max_num_ref_frames = 1
    bw.write_bits(0, 1); // gaps_in_frame_num_value_allowed_flag

    let mb_w = params.width.div_ceil(16);
    let mb_h = params.height.div_ceil(16);
    bw.write_ue(mb_w.saturating_sub(1)); // pic_width_in_mbs_minus1
    bw.write_ue(mb_h.saturating_sub(1)); // pic_height_in_map_units_minus1
    bw.write_bits(1, 1); // frame_mbs_only_flag = 1 (progressive)
    bw.write_bits(1, 1); // direct_8x8_inference_flag = 1

    let crop_right = (mb_w * 16).saturating_sub(params.width) / 2;
    let crop_bottom = (mb_h * 16).saturating_sub(params.height) / 2;
    if crop_right > 0 || crop_bottom > 0 {
        bw.write_bits(1, 1); // frame_cropping_flag
        bw.write_ue(0); // frame_crop_left_offset
        bw.write_ue(crop_right);
        bw.write_ue(0); // frame_crop_top_offset
        bw.write_ue(crop_bottom);
    } else {
        bw.write_bits(0, 1); // frame_cropping_flag
    }

    // Minimal VUI with timing_info_present_flag for container muxers.
    bw.write_bits(1, 1); // vui_parameters_present_flag
    bw.write_bits(0, 1); // aspect_ratio_info_present_flag
    bw.write_bits(0, 1); // overscan_info_present_flag
    bw.write_bits(0, 1); // video_signal_type_present_flag
    bw.write_bits(0, 1); // chroma_loc_info_present_flag
    bw.write_bits(1, 1); // timing_info_present_flag
    bw.write_bits(params.fps_den.max(1), 32); // num_units_in_tick
    bw.write_bits(params.fps_num.max(1).saturating_mul(2), 32); // time_scale
    bw.write_bits(1, 1); // fixed_frame_rate_flag
    bw.write_bits(0, 1); // nal_hrd_parameters_present_flag
    bw.write_bits(0, 1); // vcl_hrd_parameters_present_flag
    bw.write_bits(0, 1); // pic_struct_present_flag
    bw.write_bits(0, 1); // bitstream_restriction_flag

    bw.write_trailing_bits();
    write_annex_b_nal(0x67, &bw.bytes) // nal_ref_idc=3, nal_unit_type=7 (SPS)
}

/// Build an Annex-B H.264 Picture Parameter Set (PPS, NAL type 8) using CABAC.
pub fn build_h264_pps_nal(params: &D3d12H264Params) -> Vec<u8> {
    let mut bw = BitWriter::new();
    bw.write_ue(0); // pic_parameter_set_id
    bw.write_ue(0); // seq_parameter_set_id
    bw.write_bits(1, 1); // entropy_coding_mode_flag = 1 (CABAC)
    bw.write_bits(0, 1); // bottom_field_pic_order_in_frame_present_flag
    bw.write_ue(0); // num_slice_groups_minus1
    bw.write_ue(0); // num_ref_idx_l0_default_active_minus1
    bw.write_ue(0); // num_ref_idx_l1_default_active_minus1
    bw.write_bits(0, 1); // weighted_pred_flag
    bw.write_bits(0, 2); // weighted_bipred_idc
    bw.write_se(i32::from(params.pic_init_qp_minus26)); // pic_init_qp_minus26
    bw.write_se(0); // pic_init_qs_minus26
    bw.write_se(0); // chroma_qp_index_offset
    bw.write_bits(1, 1); // deblocking_filter_control_present_flag
    bw.write_bits(0, 1); // constrained_intra_pred_flag
    bw.write_bits(0, 1); // redundant_pic_cnt_present_flag
    bw.write_trailing_bits();
    write_annex_b_nal(0x68, &bw.bytes) // nal_ref_idc=3, nal_unit_type=8 (PPS)
}

/// Build a minimal H.264 slice header RBSP for IDR (I) or P slices.
pub fn build_h264_slice_header_rbsp(
    is_idr: bool,
    idr_pic_id: u32,
    frame_num: u32,
    pic_order_cnt_lsb: u32,
    slice_qp_delta: i32,
) -> Vec<u8> {
    let mut bw = BitWriter::new();
    bw.write_ue(0); // first_mb_in_slice
    bw.write_ue(if is_idr { 7 } else { 5 }); // slice_type: I=7, P=5
    bw.write_ue(0); // pic_parameter_set_id
    bw.write_bits(frame_num & 0x0f, 4); // frame_num (log2_max_frame_num_minus4 = 0 -> 4 bits)
    if is_idr {
        bw.write_ue(idr_pic_id);
    }
    bw.write_bits(pic_order_cnt_lsb & 0x0f, 4); // pic_order_cnt_lsb (4 bits)
    if is_idr {
        // dec_ref_pic_marking for IDR: no_output_of_prior_pics_flag, long_term_reference_flag
        bw.write_bits(0, 1);
        bw.write_bits(0, 1);
    } else {
        // ref_pic_list_modification_flag_l0 = 0
        bw.write_bits(0, 1);
        // adaptive_ref_pic_marking_mode_flag = 0
        bw.write_bits(0, 1);
        // cabac_init_idc = 0 for P slice
        bw.write_ue(0);
    }
    bw.write_se(slice_qp_delta);
    bw.write_ue(0); // disable_deblocking_filter_idc = 0
    bw.write_se(0); // slice_alpha_c0_offset_div2
    bw.write_se(0); // slice_beta_offset_div2
    bw.write_trailing_bits();
    bw.bytes
}

struct BitWriter {
    bytes: Vec<u8>,
    acc: u8,
    bits_used: u8,
}

impl BitWriter {
    fn new() -> Self {
        Self {
            bytes: Vec::new(),
            acc: 0,
            bits_used: 0,
        }
    }

    fn write_bit(&mut self, bit: bool) {
        self.acc = (self.acc << 1) | u8::from(bit);
        self.bits_used += 1;
        if self.bits_used == 8 {
            self.bytes.push(self.acc);
            self.acc = 0;
            self.bits_used = 0;
        }
    }

    fn write_bits(&mut self, value: u32, count: u8) {
        for shift in (0..count).rev() {
            self.write_bit(((value >> shift) & 1) != 0);
        }
    }

    fn write_ue(&mut self, value: u32) {
        let code_num = value.saturating_add(1);
        let bit_len = 32 - code_num.leading_zeros();
        let leading_zeros = bit_len.saturating_sub(1);
        for _ in 0..leading_zeros {
            self.write_bit(false);
        }
        self.write_bits(code_num, bit_len as u8);
    }

    fn write_se(&mut self, value: i32) {
        let code_num = if value <= 0 {
            ((-value) * 2) as u32
        } else {
            (value * 2 - 1) as u32
        };
        self.write_ue(code_num);
    }

    fn write_trailing_bits(&mut self) {
        self.write_bit(true); // rbsp_stop_one_bit
        while self.bits_used != 0 {
            self.write_bit(false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emulation_prevention_escapes_start_code_sequences() {
        assert_eq!(
            add_emulation_prevention(&[0x00, 0x00, 0x00]),
            vec![0x00, 0x00, 0x03, 0x00]
        );
        assert_eq!(
            add_emulation_prevention(&[0x00, 0x00, 0x01]),
            vec![0x00, 0x00, 0x03, 0x01]
        );
        assert_eq!(
            add_emulation_prevention(&[0x00, 0x00, 0x02]),
            vec![0x00, 0x00, 0x03, 0x02]
        );
        assert_eq!(
            add_emulation_prevention(&[0x00, 0x00, 0x03]),
            vec![0x00, 0x00, 0x03, 0x03]
        );
        assert_eq!(
            add_emulation_prevention(&[0x00, 0x00, 0x04]),
            vec![0x00, 0x00, 0x04]
        );
        // Ensure wrapped NAL starts with Annex-B start code and contains no forbidden 00 00 01 inside payload.
        let nal = write_annex_b_nal(0x67, &[0x00, 0x00, 0x01, 0xaa, 0x00, 0x00, 0x00]);
        assert_eq!(&nal[..5], &[0x00, 0x00, 0x00, 0x01, 0x67]);
        assert!(!nal[5..].windows(3).any(|w| w == [0x00, 0x00, 0x01]));
        assert!(!nal[5..].windows(3).any(|w| w == [0x00, 0x00, 0x00]));
    }

    #[test]
    fn sps_and_pps_annex_b_headers_for_1080p60() {
        let params = D3d12H264Params::high_profile_for(1920, 1080, 60, 1);
        assert_eq!(params.profile_idc, 100);
        assert_eq!(params.level_idc, 42);

        let sps = build_h264_sps_nal(&params);
        let pps = build_h264_pps_nal(&params);
        assert_eq!(&sps[..5], &[0x00, 0x00, 0x00, 0x01, 0x67]);
        assert_eq!(sps[5], 100); // High profile
        assert_eq!(sps[7], 42); // Level 4.2
        assert_eq!(&pps[..5], &[0x00, 0x00, 0x00, 0x01, 0x68]);
        assert!(sps.len() > 16);
        assert!(pps.len() >= 8);
        assert!(!sps[5..].windows(3).any(|w| w == [0x00, 0x00, 0x01]));
        assert!(!pps[5..].windows(3).any(|w| w == [0x00, 0x00, 0x01]));
    }

    #[test]
    fn slice_header_rbsp_encodes_idr_and_p_frames() {
        let idr = build_h264_slice_header_rbsp(true, 0, 0, 0, 0);
        let p = build_h264_slice_header_rbsp(false, 0, 1, 2, -1);
        assert!(!idr.is_empty());
        assert!(!p.is_empty());
        assert_ne!(idr, p);
    }

    #[test]
    fn live_probe_d3d12_video_encode_on_dx12_device() {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::DX12,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        let Some(adapter) =
            pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: None,
                force_fallback_adapter: false,
                apply_limit_buckets: false,
            }))
            .ok()
        else {
            eprintln!("d3d12_video_encode probe: no DX12 adapter available on this host");
            return;
        };
        let Ok((device, _queue)) =
            pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))
        else {
            eprintln!("d3d12_video_encode probe: failed to create wgpu DX12 device");
            return;
        };
        let Some(raw_device) =
            (unsafe { device.as_hal::<wgpu_hal::api::Dx12>() }).map(|d| d.raw_device().clone())
        else {
            eprintln!("d3d12_video_encode probe: device does not expose DX12 HAL");
            return;
        };
        match probe_d3d12_video_encode(&raw_device) {
            Ok(caps) => eprintln!("d3d12_video_encode probe: SUPPORTED {caps:?}"),
            Err(err) => eprintln!("d3d12_video_encode probe: UNAVAILABLE -> {err}"),
        }
    }
}
