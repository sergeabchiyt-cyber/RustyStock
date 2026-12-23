//! A small time-based cache. Each key is fetched once at a time, and if the upstream fails
//! the last good value is served for a while instead of an error.

use std::{
    collections::HashMap,
    future::Future,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

struct Entry<T> {
    value: T,
    fetched: Instant,
    /// When to try the upstream again after a failure.
    retry_at: Instant,
}

type Slot<T> = Arc<tokio::sync::Mutex<Option<Entry<T>>>>;

pub struct Cache<T> {
    slots: Mutex<HashMap<String, (Instant, Slot<T>)>>,
    ttl: Duration,
    keep_stale: Duration,
    capacity: usize,
}

const RETRY_AFTER: Duration = Duration::from_secs(20);

impl<T: Clone> Cache<T> {
    pub fn new(ttl: Duration, keep_stale: Duration, capacity: usize) -> Self {
        Self { slots: Mutex::new(HashMap::new()), ttl, keep_stale, capacity }
    }

    fn slot(&self, key: &str) -> Slot<T> {
        let mut slots = self.slots.lock().expect("cache lock");
        let now = Instant::now();
        if !slots.contains_key(key) && slots.len() >= self.capacity {
            // Drop the least recently used quarter in one go so this stays rare.
            let mut by_age: Vec<_> =
                slots.iter().map(|(k, (used, _))| (*used, k.clone())).collect();
            by_age.sort_unstable();
            for (_, old) in by_age.into_iter().take(self.capacity.div_ceil(4)) {
                slots.remove(&old);
            }
        }
        let entry = slots.entry(key.to_owned()).or_insert_with(|| (now, Slot::default()));
        entry.0 = now;
        entry.1.clone()
    }

    pub async fn get<E>(
        &self,
        key: &str,
        fetch: impl Future<Output = Result<T, E>>,
    ) -> Result<T, E> {
        let slot = self.slot(key);
        let mut entry = slot.lock().await;
        let now = Instant::now();
        if let Some(cached) = &*entry {
            if now.duration_since(cached.fetched) < self.ttl || now < cached.retry_at {
                return Ok(cached.value.clone());
            }
        }
        match fetch.await {
            Ok(value) => {
                let now = Instant::now();
                *entry = Some(Entry { value: value.clone(), fetched: now, retry_at: now });
                Ok(value)
            }
            Err(error) => match &mut *entry {
                Some(cached) if now.duration_since(cached.fetched) < self.keep_stale => {
                    cached.retry_at = Instant::now() + RETRY_AFTER;
                    Ok(cached.value.clone())
                }
                _ => Err(error),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    #[tokio::test]
    async fn concurrent_callers_share_one_fetch() {
        let cache = Arc::new(Cache::new(Duration::from_secs(60), Duration::ZERO, 8));
        let calls = Arc::new(AtomicU32::new(0));
        let tasks: Vec<_> = (0..10)
            .map(|_| {
                let (cache, calls) = (cache.clone(), calls.clone());
                tokio::spawn(async move {
                    cache
                        .get::<()>("k", async {
                            calls.fetch_add(1, Ordering::SeqCst);
                            tokio::time::sleep(Duration::from_millis(20)).await;
                            Ok(7)
                        })
                        .await
                })
            })
            .collect();
        for task in tasks {
            assert_eq!(task.await.unwrap(), Ok(7));
        }
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn serves_the_last_value_when_the_upstream_fails() {
        let cache = Cache::new(Duration::ZERO, Duration::from_secs(60), 8);
        assert_eq!(cache.get::<&str>("k", async { Ok(1) }).await, Ok(1));
        assert_eq!(cache.get("k", async { Err("down") }).await, Ok(1));
        assert_eq!(cache.get("other", async { Err("down") }).await, Err("down"));
    }

    #[tokio::test]
    async fn stays_within_capacity() {
        let cache = Cache::new(Duration::from_secs(60), Duration::ZERO, 4);
        for i in 0..50 {
            cache.get::<()>(&i.to_string(), async { Ok(i) }).await.unwrap();
        }
        assert!(cache.slots.lock().unwrap().len() <= 4);
    }
}
