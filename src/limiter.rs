//! Fixed-window rate limits, kept in memory.

use std::{
    collections::HashMap,
    sync::Mutex,
    time::{Duration, Instant},
};

#[derive(Default)]
pub struct Limiter(Mutex<HashMap<String, (Instant, Duration, u32)>>);

impl Limiter {
    /// Counts one attempt. Returns false once `max` attempts were made within `window`.
    pub fn allow(&self, key: String, max: u32, window: Duration) -> bool {
        self.spend(key, 1, max, window)
    }

    /// Counts `cost` attempts at once.
    pub fn spend(&self, key: String, cost: u32, max: u32, window: Duration) -> bool {
        let mut windows = self.0.lock().expect("limiter lock");
        let now = Instant::now();
        if windows.len() > 20_000 {
            windows.retain(|_, (start, length, _)| now.duration_since(*start) < *length);
        }
        let entry = windows.entry(key).or_insert((now, window, 0));
        if now.duration_since(entry.0) >= entry.1 {
            *entry = (now, window, 0);
        }
        entry.2 = entry.2.saturating_add(cost);
        entry.2 <= max
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_after_the_limit_and_resets() {
        let limiter = Limiter::default();
        let window = Duration::from_millis(40);
        assert!(limiter.allow("a".into(), 2, window));
        assert!(limiter.allow("a".into(), 2, window));
        assert!(!limiter.allow("a".into(), 2, window));
        assert!(limiter.allow("b".into(), 2, window), "keys are separate");
        std::thread::sleep(window);
        assert!(limiter.allow("a".into(), 2, window));
    }
}
