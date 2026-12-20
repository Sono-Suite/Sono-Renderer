use std::{
    collections::BTreeMap,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
};

#[derive(Clone, Default)]
pub struct ExportControl {
    cancelled: Arc<AtomicBool>,
    log: Option<Arc<dyn Fn(String) + Send + Sync>>,
    logged_once: Arc<Mutex<BTreeMap<String, String>>>,
}

impl ExportControl {
    #[allow(dead_code)]
    pub fn with_log(log: impl Fn(String) + Send + Sync + 'static) -> Self {
        Self {
            log: Some(Arc::new(log)),
            ..Self::default()
        }
    }

    pub fn check(&self) -> anyhow::Result<()> {
        anyhow::ensure!(!self.cancelled.load(Ordering::Acquire), "render cancelled");
        Ok(())
    }

    #[allow(dead_code)]
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Acquire)
    }

    pub fn report_phase(&self, _phase: crate::export_progress::ExportPhase) {}

    pub fn log(&self, message: impl Into<String>) {
        if let Some(sink) = &self.log {
            sink(message.into());
        }
    }

    pub fn log_once(&self, key: impl Into<String>, message: impl Into<String>) -> bool {
        let key = key.into();
        let message = message.into();
        let should_log = match self.logged_once.lock() {
            Ok(mut logged) if !logged.contains_key(&key) => {
                logged.insert(key, message.clone());
                true
            }
            Ok(_) => false,
            Err(_) => true,
        };
        if should_log {
            self.log(message);
        }
        should_log
    }

    pub fn logged_once_messages(&self) -> Vec<String> {
        self.logged_once
            .lock()
            .map(|messages| messages.values().cloned().collect())
            .unwrap_or_default()
    }
}
