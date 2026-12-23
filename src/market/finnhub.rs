//! Optional real-time US prices from Finnhub. Several free keys can be pooled;
//! each one is kept under its 60 requests a minute.

use super::Quote;
use futures_util::future::join_all;
use serde::Deserialize;
use std::{
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

const PER_MINUTE: u32 = 55;

struct Key {
    value: String,
    window: Mutex<(Instant, u32)>,
}

pub struct Finnhub {
    http: reqwest::Client,
    base: String,
    keys: Vec<Key>,
    next: AtomicUsize,
}

#[derive(Deserialize)]
struct Tick {
    /// Current price; 0 when Finnhub doesn't know the symbol.
    c: f64,
    d: Option<f64>,
    dp: Option<f64>,
    h: Option<f64>,
    l: Option<f64>,
    t: i64,
}

impl Finnhub {
    pub fn new(base: &str, keys: &[String]) -> Self {
        Self {
            http: reqwest::Client::builder()
                .timeout(Duration::from_secs(5))
                .build()
                .expect("HTTP client"),
            base: base.to_owned(),
            keys: keys
                .iter()
                .map(|value| Key { value: value.clone(), window: Mutex::new((Instant::now(), 0)) })
                .collect(),
            next: AtomicUsize::new(0),
        }
    }

    /// The next key with room left this minute.
    fn key(&self) -> Option<&str> {
        let start = self.next.fetch_add(1, Ordering::Relaxed);
        (0..self.keys.len()).find_map(|offset| {
            let key = &self.keys[(start + offset) % self.keys.len()];
            let mut window = key.window.lock().expect("key lock");
            if window.0.elapsed() >= Duration::from_secs(60) {
                *window = (Instant::now(), 0);
            }
            (window.1 < PER_MINUTE).then(|| {
                window.1 += 1;
                key.value.as_str()
            })
        })
    }

    async fn tick(&self, symbol: &str) -> Option<Tick> {
        let key = self.key()?;
        let response = self
            .http
            .get(format!("{}/quote", self.base))
            .query(&[("symbol", symbol)])
            .header("X-Finnhub-Token", key)
            .send()
            .await
            .and_then(reqwest::Response::error_for_status);
        match response {
            Ok(response) => response.json().await.ok(),
            Err(error) => {
                tracing::warn!(error = %error.without_url(), symbol, "Finnhub quote failed");
                None
            }
        }
    }

    /// Replaces delayed US prices with newer ones. Quotes it can't improve stay as they are.
    pub async fn refresh(&self, quotes: &mut [Quote]) {
        let updates = quotes.iter().map(|quote| async {
            let us_stock = quote.currency == "USD"
                && matches!(quote.kind.as_str(), "EQUITY" | "ETF")
                && !quote.symbol.contains('.');
            if us_stock {
                // Yahoo writes share classes as BRK-B, Finnhub as BRK.B.
                self.tick(&quote.symbol.replace('-', ".")).await
            } else {
                None
            }
        });
        let ticks = join_all(updates).await;
        for (quote, tick) in quotes.iter_mut().zip(ticks) {
            if let Some(tick) = tick.filter(|t| t.c > 0.0 && t.t >= quote.time) {
                quote.price = tick.c;
                quote.change = tick.d.unwrap_or(quote.change);
                quote.change_pct = tick.dp.unwrap_or(quote.change_pct);
                quote.day_high = tick.h.filter(|h| *h > 0.0).or(quote.day_high);
                quote.day_low = tick.l.filter(|l| *l > 0.0).or(quote.day_low);
                quote.time = tick.t;
                quote.delay_minutes = 0;
                quote.source = "Finnhub";
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_take_turns_and_stop_when_spent() {
        let pool = Finnhub::new("http://unused", &["a".into(), "b".into()]);
        assert_ne!(pool.key(), pool.key());
        for _ in 0..(PER_MINUTE * 2 - 2) {
            assert!(pool.key().is_some());
        }
        assert_eq!(pool.key(), None);
    }
}
