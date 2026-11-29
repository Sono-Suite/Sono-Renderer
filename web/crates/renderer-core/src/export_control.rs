use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};

#[derive(Clone, Default)]
pub struct ExportControl {
    cancelled: Arc<AtomicBool>,
    messages: Arc<Mutex<Vec<String>>>,
}

impl ExportControl {
    pub fn with_log(_log: impl Fn(String) + Send + Sync + 'static) -> Self {
        Self::default()
    }

    pub fn check(&self) -> anyhow::Result<()> {
        anyhow::ensure!(!self.cancelled.load(Ordering::Acquire), "render cancelled");
        Ok(())
    }

    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Acquire)
    }

    pub fn report_phase(&self, _phase: crate::export_progress::ExportPhase) {}

    pub fn log(&self, message: impl Into<String>) {
        if let Ok(mut messages) = self.messages.lock() {
            messages.push(message.into());
        }
    }

    pub fn log_once(&self, _key: impl Into<String>, message: impl Into<String>) -> bool {
        self.log(message);
        true
    }

    pub fn logged_once_messages(&self) -> Vec<String> {
        self.messages.lock().map(|items| items.clone()).unwrap_or_default()
    }
}
