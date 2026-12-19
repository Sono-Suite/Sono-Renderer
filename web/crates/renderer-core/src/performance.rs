#[derive(Debug, Clone, Default)]
#[allow(dead_code)]
pub struct SonoGccCompilationMetrics {
    pub cache_state: String,
    pub cache_lookup_ms: f64,
    pub compilation_ms: f64,
    pub native_load_ms: f64,
    pub graph_identity_ms: f64,
    pub disk_validation_ms: f64,
    pub metadata_reconstruction_ms: f64,
    pub cache_write_ms: f64,
}
