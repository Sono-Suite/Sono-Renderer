//! Shared clap value enums and conversions for the `Sono-Renderer` CLI.

#[derive(Debug, Clone, Copy, clap::ValueEnum)]
pub(crate) enum BackendArg {
    Cpu,
    Wgpu,
}

#[derive(Debug, Clone, Copy, clap::ValueEnum)]
pub(crate) enum VideoPresetArg {
    Ultrafast,
    Superfast,
    Veryfast,
    Faster,
    Fast,
    Medium,
    Slow,
    Slower,
    Veryslow,
}

#[derive(Debug, Clone, Copy, Default, clap::ValueEnum)]
pub(crate) enum AudioSpeedModeArg {
    #[default]
    PreservePitch,
    PitchShift,
    Mute,
}

impl From<AudioSpeedModeArg> for renderer::export_timeline::AudioSpeedMode {
    fn from(value: AudioSpeedModeArg) -> Self {
        match value {
            AudioSpeedModeArg::PreservePitch => Self::PreservePitch,
            AudioSpeedModeArg::PitchShift => Self::PitchShift,
            AudioSpeedModeArg::Mute => Self::Mute,
        }
    }
}

impl From<VideoPresetArg> for renderer::render::VideoPreset {
    fn from(value: VideoPresetArg) -> Self {
        match value {
            VideoPresetArg::Ultrafast => Self::Ultrafast,
            VideoPresetArg::Superfast => Self::Superfast,
            VideoPresetArg::Veryfast => Self::Veryfast,
            VideoPresetArg::Faster => Self::Faster,
            VideoPresetArg::Fast => Self::Fast,
            VideoPresetArg::Medium => Self::Medium,
            VideoPresetArg::Slow => Self::Slow,
            VideoPresetArg::Slower => Self::Slower,
            VideoPresetArg::Veryslow => Self::Veryslow,
        }
    }
}

#[derive(Debug, Clone, Copy, clap::ValueEnum)]
pub(crate) enum ExecutionModeArg {
    Interpreter,
    SonoGcc,
}

#[derive(Debug, Clone, Copy, clap::ValueEnum)]
pub(crate) enum WatchCompatibilityPolicyArg {
    Permissive,
    Strict,
}

impl From<WatchCompatibilityPolicyArg> for renderer::runtime::WatchCompatibilityPolicy {
    fn from(value: WatchCompatibilityPolicyArg) -> Self {
        match value {
            WatchCompatibilityPolicyArg::Permissive => Self::Permissive,
            WatchCompatibilityPolicyArg::Strict => Self::Strict,
        }
    }
}

#[derive(Debug, Clone, Copy, clap::ValueEnum)]
pub(crate) enum JobPriorityArg {
    High,
    Normal,
    Low,
}
