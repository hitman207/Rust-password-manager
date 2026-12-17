use std::time::{Duration, Instant};

use crate::storage::SessionData;

pub struct Session {
    data: Option<SessionData>,
    last_activity: Instant,
}

impl Session {
    pub fn new() -> Self {
        Self {
            data: None,
            last_activity: Instant::now(),
        }
    }

    pub fn is_unlocked(&self) -> bool {
        self.data.is_some()
    }

    pub fn unlock(&mut self, data: SessionData) {
        self.data = Some(data);
        self.touch();
    }

    pub fn lock(&mut self) {
        self.data = None;
        self.touch();
    }

    pub fn data(&self) -> Option<&SessionData> {
        self.data.as_ref()
    }

    pub fn data_mut(&mut self) -> Option<&mut SessionData> {
        self.data.as_mut()
    }

    pub fn touch(&mut self) {
        self.last_activity = Instant::now();
    }

    pub fn idle_elapsed(&self, now: Instant) -> Duration {
        now.saturating_duration_since(self.last_activity)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn starts_locked() {
        let s = Session::new();
        assert!(!s.is_unlocked());
        assert!(s.data().is_none());
    }

    #[test]
    fn lock_drops_session_data() {
        let mut s = Session::new();
        let d = crate::storage::SessionData {
            params: crate::crypto::KdfParams::recommended(),
            key: zeroize::Zeroizing::new([0u8; 32]),
            data: crate::models::VaultData::default(),
        };
        s.unlock(d);
        assert!(s.is_unlocked());
        s.lock();
        assert!(!s.is_unlocked());
        assert!(s.data().is_none());
    }

    #[test]
    fn touch_resets_idle_clock() {
        let mut s = Session::new();
        let t0 = Instant::now();
        std::thread::sleep(Duration::from_millis(20));
        s.touch();
        assert!(s.idle_elapsed(t0) < Duration::from_millis(20));
    }
}
