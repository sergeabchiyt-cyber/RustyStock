//! Answers from other services, shared by everyone who asks. After the first fetch nobody waits:
//! an old answer is served at once and refreshed in the background. Ported from `fetchJSON` in
//! OpenStock's `lib/actions/finnhub.actions.ts`.

use std::{
    collections::HashMap,
    fmt::Display,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

struct Entry<T> {
    /// None after a failure with nothing older to serve.
    value: Option<T>,
    fresh_until: Instant,
}

struct Slot<T> {
    entry: Mutex<Option<Entry<T>>>,
    first_fetch: tokio::sync::Mutex<()>,
    refreshing: AtomicBool,
}

type Slots<T> = HashMap<String, (Instant, Arc<Slot<T>>)>;

pub struct Cache<T> {
    name: &'static str,
    slots: Mutex<Slots<T>>,
    capacity: usize,
    /// How long a failing service is left alone.
    cool_down: Duration,
}

impl<T> Slot<T> {
    fn store(&self, value: Option<T>, ttl: Duration, cool_down: Duration) {
        let mut entry = self.entry.lock().expect("cache entry");
        let now = Instant::now();
        *entry = Some(match value {
            Some(value) => Entry { value: Some(value), fresh_until: now + ttl },
            // Whatever we had stays, and its next refresh waits out the cool-down too.
            None => Entry {
                value: entry.take().and_then(|entry| entry.value),
                fresh_until: now + cool_down,
            },
        });
    }
}

impl<T: Clone + Send + 'static> Cache<T> {
    pub fn new(name: &'static str, capacity: usize, cool_down: Duration) -> Self {
        Self { name, slots: Mutex::default(), capacity, cool_down }
    }

    fn slot(&self, key: &str) -> Arc<Slot<T>> {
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
        let entry = slots.entry(key.to_owned()).or_insert_with(|| {
            let slot = Slot {
                entry: Mutex::new(None),
                first_fetch: tokio::sync::Mutex::default(),
                refreshing: AtomicBool::new(false),
            };
            (now, Arc::new(slot))
        });
        entry.0 = now;
        entry.1.clone()
    }

    /// The answer for `key`, or none while the service is failing. Failures are logged here, once
    /// for each real attempt.
    pub async fn get<E: Display + Send>(
        &self,
        key: &str,
        ttl: Duration,
        fetch: impl Future<Output = Result<T, E>> + Send + 'static,
    ) -> Option<T> {
        let slot = self.slot(key);
        let (name, cool_down) = (self.name, self.cool_down);
        let refresh = {
            let (slot, key) = (slot.clone(), key.to_owned());
            async move {
                let value = fetch.await.map_err(|error| {
                    tracing::warn!(%error, %key, "{name} didn't answer");
                });
                slot.store(value.ok(), ttl, cool_down);
            }
        };
        let look = || {
            let entry = slot.entry.lock().expect("cache entry");
            entry.as_ref().map(|e| (e.value.clone(), e.fresh_until > Instant::now()))
        };
        match look() {
            Some((value, true)) => return value,
            Some((Some(value), false)) => {
                if !slot.refreshing.swap(true, Ordering::AcqRel) {
                    let slot = slot.clone();
                    tokio::spawn(async move {
                        refresh.await;
                        slot.refreshing.store(false, Ordering::Release);
                    });
                }
                return Some(value);
            }
            _ => {}
        }
        // Nothing to serve yet: one request for everyone who asks in the meantime.
        let _guard = slot.first_fetch.lock().await;
        if let Some((value, true)) = look() {
            return value;
        }
        refresh.await;
        look().and_then(|(value, _)| value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicU32;

    const MINUTE: Duration = Duration::from_secs(60);

    #[tokio::test]
    async fn concurrent_callers_share_one_fetch() {
        let cache = Arc::new(Cache::new("test", 8, MINUTE));
        let calls = Arc::new(AtomicU32::new(0));
        let tasks: Vec<_> = (0..10)
            .map(|_| {
                let (cache, calls) = (cache.clone(), calls.clone());
                tokio::spawn(async move {
                    let fetch = async move {
                        calls.fetch_add(1, Ordering::SeqCst);
                        tokio::time::sleep(Duration::from_millis(20)).await;
                        Ok::<_, String>(7)
                    };
                    cache.get("k", MINUTE, fetch).await
                })
            })
            .collect();
        for task in tasks {
            assert_eq!(task.await.unwrap(), Some(7));
        }
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn an_old_answer_is_served_while_a_new_one_is_fetched() {
        let cache = Cache::new("test", 8, MINUTE);
        assert_eq!(cache.get("k", Duration::ZERO, async { Ok::<_, String>(1) }).await, Some(1));
        let slow = async {
            tokio::time::sleep(Duration::from_millis(5)).await;
            Ok::<_, String>(2)
        };
        assert_eq!(cache.get("k", MINUTE, slow).await, Some(1), "nobody waits");
        tokio::time::sleep(Duration::from_millis(30)).await;
        assert_eq!(cache.get("k", MINUTE, async { Ok::<_, String>(3) }).await, Some(2));
    }

    #[tokio::test]
    async fn a_failing_service_is_left_alone_for_a_while() {
        let cache = Cache::new("test", 8, Duration::from_millis(40));
        let down = || async { Err::<i32, _>("down") };
        assert_eq!(cache.get("k", MINUTE, down()).await, None);
        let not_yet = async { panic!("asked again during the cool-down") };
        assert_eq!(cache.get::<String>("k", MINUTE, not_yet).await, None);
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert_eq!(cache.get("k", Duration::ZERO, async { Ok::<_, String>(5) }).await, Some(5));
        assert_eq!(cache.get("k", MINUTE, down()).await, Some(5));
        tokio::time::sleep(Duration::from_millis(5)).await;
        assert_eq!(cache.get("k", MINUTE, down()).await, Some(5), "the last good answer stays");
    }

    #[tokio::test]
    async fn stays_within_capacity() {
        let cache = Cache::new("test", 4, MINUTE);
        for i in 0..50 {
            cache.get(&i.to_string(), MINUTE, async move { Ok::<_, String>(i) }).await;
        }
        assert!(cache.slots.lock().unwrap().len() <= 4);
    }
}
