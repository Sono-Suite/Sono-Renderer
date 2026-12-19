#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum ExportPhase {
    Preparing,
    Validating,
    Compiling,
    AudioMixing,
    AudioEncoding,
    Rendering,
    Finalizing,
    Complete,
}
