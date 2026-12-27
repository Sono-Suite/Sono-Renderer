//! Browser presentation asset surface.
//!
//! Re-exports the upstream presentation asset types unchanged and adds the
//! member lookup that the shared root chart presentation renderer
//! (`src/chart_presentation/render.rs`) uses for its PNG resources. The desktop
//! build reads those members from the embedded pack; the browser build reads
//! them from the presentation package the user loaded, which
//! `BrowserRenderer::load_presentation` copies into this thread-local store.
#[path = "upstream/presentation_assets.rs"]
mod upstream;
pub use upstream::*;

use std::{
    cell::RefCell,
    collections::BTreeMap,
    sync::atomic::{AtomicU64, Ordering},
};

thread_local! {
    static CHART_MEMBERS: RefCell<BTreeMap<String, Vec<u8>>> = RefCell::new(BTreeMap::new());
}

/// Bumped on every chart member replacement so decoded-PNG caches notice a new package.
static CHART_GENERATION: AtomicU64 = AtomicU64::new(0);

/// Replace the chart PNG members (keyed by their canonical `assets/...` names).
pub(crate) fn set_chart_members(members: BTreeMap<String, Vec<u8>>) {
    CHART_MEMBERS.with(|store| *store.borrow_mut() = members);
    CHART_GENERATION.fetch_add(1, Ordering::Relaxed);
}

/// Generation of the chart members currently installed.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub(crate) fn chart_members_generation() -> u64 {
    CHART_GENERATION.load(Ordering::Relaxed)
}

/// Return a copy of a chart PNG member by canonical name, if one was loaded.
pub(crate) fn read_embedded_pack_member(name: &str) -> Option<Vec<u8>> {
    CHART_MEMBERS.with(|store| store.borrow().get(name).cloned())
}
