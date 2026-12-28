//! Time source for the phase watchdog. Production code reads the monotonic
//! system clock; tests advance a [`FakeClock`] so that no test sleeps.

use std::time::Instant;

pub(crate) trait Clock {
    fn now(&self) -> Instant;
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Instant {
        Instant::now()
    }
}

/// A clock that only moves when a test advances it. Clones share the same
/// time, so a test can keep one handle while the watchdog owns another.
#[cfg(test)]
#[derive(Clone, Debug)]
pub(crate) struct FakeClock {
    base: Instant,
    offset: std::sync::Arc<std::sync::Mutex<std::time::Duration>>,
}

#[cfg(test)]
impl FakeClock {
    pub(crate) fn new() -> Self {
        Self {
            base: Instant::now(),
            offset: std::sync::Arc::new(std::sync::Mutex::new(std::time::Duration::ZERO)),
        }
    }

    pub(crate) fn advance(&self, by: std::time::Duration) {
        *self.offset.lock().unwrap() += by;
    }
}

#[cfg(test)]
impl Clock for FakeClock {
    fn now(&self) -> Instant {
        self.base + *self.offset.lock().unwrap()
    }
}
