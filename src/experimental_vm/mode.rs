//! Runtime mode activation matrix and compiler/cache eligibility.

/// Environment variable that enables `FullExperimental` overrides when GUI
/// experimental mode is also enabled.
pub const ENV_EXTENDED_OVERRIDES: &str = "SONO_EXTENDED_OVERRIDES";

/// Active execution mode for a Watch graph.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RuntimeMode {
    /// Strict Sonolus 1.1.5 Watch semantics; eligible for `sono_gcc` and WASM JIT.
    Strict,
    /// Official Sonolus semantics take precedence; registered `Additive`
    /// instructions are permitted via the experimental VM.
    Additive,
    /// Full experimental mode: both `Additive` and `Override` instructions are
    /// permitted and FP64 memory semantics are active.
    FullExperimental,
}

/// Resolves the effective [`RuntimeMode`] from the three activation inputs.
///
/// Activation matrix:
/// - `(false, _, _)` => [`RuntimeMode::Strict`]
/// - `(true, false, false)` => [`RuntimeMode::Strict`]
/// - `(true, false, true)` => [`RuntimeMode::Additive`]
/// - `(true, true, _)` => [`RuntimeMode::FullExperimental`]
pub fn resolve_runtime_mode(
    gui_enabled: bool,
    env_overrides_enabled: bool,
    graph_uses_extended: bool,
) -> RuntimeMode {
    match (gui_enabled, env_overrides_enabled, graph_uses_extended) {
        (false, false, _) | (false, true, _) => RuntimeMode::Strict,
        (true, false, false) => RuntimeMode::Strict,
        (true, false, true) => RuntimeMode::Additive,
        (true, true, _) => RuntimeMode::FullExperimental,
    }
}

/// Returns `true` when `SONO_EXTENDED_OVERRIDES=1` on native targets.
/// Always returns `false` on `wasm32`.
pub fn env_overrides_enabled() -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        false
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::env::var(ENV_EXTENDED_OVERRIDES).as_deref() == Ok("1")
    }
}

impl RuntimeMode {
    /// Returns `true` if `sono_gcc` compiled execution is allowed.
    /// Only [`RuntimeMode::Strict`] is eligible.
    pub fn allows_sono_gcc(&self) -> bool {
        matches!(self, RuntimeMode::Strict)
    }

    /// Returns `true` if the browser Watch-to-WASM JIT is allowed.
    /// Only [`RuntimeMode::Strict`] is eligible.
    pub fn allows_wasm_jit(&self) -> bool {
        matches!(self, RuntimeMode::Strict)
    }

    /// Returns a unique cache namespace string per mode so compiled artifacts
    /// can never be reused across modes.
    pub fn cache_namespace(&self) -> &'static str {
        match self {
            RuntimeMode::Strict => "strict",
            RuntimeMode::Additive => "additive",
            RuntimeMode::FullExperimental => "full_experimental",
        }
    }

    /// Returns `true` if FP64 memory semantics are active.
    pub fn uses_fp64_memory(&self) -> bool {
        matches!(self, RuntimeMode::FullExperimental)
    }
}
