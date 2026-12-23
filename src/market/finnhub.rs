//! Finnhub: US quotes, company data, news and search. Ported from OpenStock's
//! `lib/actions/finnhub.actions.ts`.

use super::{Error, Quote, http_client};
use crate::{
    metrics::Metric,
    symbols::{exact_first, exchange_for_mic},
};
use serde::{Deserialize, de::DeserializeOwned};
use std::{
    collections::HashMap,
    sync::atomic::{AtomicUsize, Ordering},
    time::Duration,
};
use tokio::sync::Semaphore;

/// Finnhub stalls bursts of parallel requests from one key, so calls wait their turn.
const IN_FLIGHT_PER_KEY: usize = 2;

pub struct Finnhub {
    http: reqwest::Client,
    base: String,
    /// Each free key has its own 60 requests a minute, so more keys mean more quota.
    keys: Vec<String>,
    next_key: AtomicUsize,
    slots: Semaphore,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Profile {
    pub country: Option<String>,
    /// The one the company reports in.
    pub currency: Option<String>,
    pub exchange: Option<String>,
    pub name: Option<String>,
    /// In millions, and not always in dollars; see `metrics::dollar_cap`.
    pub market_capitalization: Option<f64>,
    pub share_outstanding: Option<f64>,
    pub finnhub_industry: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Article {
    #[serde(default)]
    pub id: i64,
    #[serde(default)]
    pub headline: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub datetime: i64,
    /// The company it was found under. Empty for the market's own news.
    #[serde(skip)]
    pub related: String,
}

impl Article {
    pub fn complete(&self) -> bool {
        !self.headline.trim().is_empty()
            && !self.summary.trim().is_empty()
            && (self.url.starts_with("https://") || self.url.starts_with("http://"))
            && self.datetime > 0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    pub symbol: String,
    pub name: String,
    pub exchange: String,
    pub kind: String,
}

/// Suffixes a search result's exchange can be read from.
const SUFFIXES: [&str; 44] = [
    "AS", "AT", "AX", "BA", "BK", "BO", "BR", "CO", "DE", "F", "HE", "HK", "IL", "IS", "JK", "JO",
    "KL", "KQ", "KS", "L", "LS", "MC", "MI", "MX", "NS", "NZ", "OL", "PA", "PR", "SA", "SI", "SR",
    "SS", "ST", "SW", "SZ", "T", "TA", "TO", "TW", "TWO", "V", "VI", "WA",
];

fn exchange_label(symbol: &str) -> &str {
    symbol
        .rsplit_once('.')
        .and_then(|(_, suffix)| SUFFIXES.iter().find(|known| **known == suffix))
        .copied()
        .unwrap_or("US")
}

fn encode(symbol: &str) -> String {
    super::encode(symbol)
}

impl Finnhub {
    pub fn new(base: &str, keys: &[String]) -> Self {
        Self {
            http: http_client(Duration::from_secs(5)),
            base: base.to_owned(),
            keys: keys.to_vec(),
            next_key: AtomicUsize::new(0),
            slots: Semaphore::new(IN_FLIGHT_PER_KEY * keys.len().max(1)),
        }
    }

    async fn get<T: DeserializeOwned>(&self, path: &str) -> Result<T, Error> {
        let _slot = self.slots.acquire().await.map_err(|_| Error::Status(503))?;
        let mut answer = Err(Error::Status(429));
        for _ in 0..self.keys.len() {
            let turn = self.next_key.fetch_add(1, Ordering::Relaxed);
            let key = &self.keys[turn % self.keys.len()];
            let url = format!("{}{path}", self.base);
            let response = self.http.get(url).header("X-Finnhub-Token", key).send().await?;
            let status = response.status();
            if status.is_success() {
                return Ok(response.json().await?);
            }
            answer = Err(Error::Status(status.as_u16()));
            // This key is out of quota for the minute; the next one gets a turn.
            if status.as_u16() != 429 {
                break;
            }
        }
        answer
    }

    /// A symbol Finnhub doesn't know comes back as a quote of zero.
    pub async fn quote(&self, symbol: &str) -> Result<Quote, Error> {
        self.get(&format!("/quote?symbol={}", encode(symbol))).await
    }

    pub async fn profile(&self, symbol: &str) -> Result<Profile, Error> {
        self.get(&format!("/stock/profile2?symbol={}", encode(symbol))).await
    }

    pub async fn metric(&self, symbol: &str) -> Result<Metric, Error> {
        #[derive(Deserialize)]
        struct Body {
            #[serde(default)]
            metric: Metric,
        }
        let path = format!("/stock/metric?symbol={}&metric=all", encode(symbol));
        Ok(self.get::<Body>(&path).await?.metric)
    }

    /// The next report's date (YYYY-MM-DD). An estimate until the company confirms it.
    pub async fn next_earnings(&self, symbol: &str) -> Result<Option<String>, Error> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Body {
            #[serde(default)]
            earnings_calendar: Vec<Row>,
        }
        #[derive(Deserialize)]
        struct Row {
            date: Option<String>,
        }
        let today = chrono::Utc::now().date_naive();
        let path = format!(
            "/calendar/earnings?symbol={}&from={today}&to={}",
            encode(symbol),
            today + chrono::Duration::days(120)
        );
        let body: Body = self.get(&path).await?;
        Ok(body.earnings_calendar.into_iter().filter_map(|row| row.date).min())
    }

    pub async fn company_news(&self, symbol: &str) -> Result<Vec<Article>, Error> {
        let today = chrono::Utc::now().date_naive();
        let path = format!(
            "/company-news?symbol={}&from={}&to={today}",
            encode(symbol),
            today - chrono::Duration::days(5)
        );
        self.get(&path).await
    }

    pub async fn market_news(&self) -> Result<Vec<Article>, Error> {
        self.get("/news?category=general").await
    }

    pub async fn search(&self, query: &str) -> Result<Vec<Hit>, Error> {
        #[derive(Deserialize)]
        struct Body {
            #[serde(default)]
            result: Vec<Row>,
        }
        #[derive(Deserialize)]
        struct Row {
            #[serde(default)]
            symbol: String,
            #[serde(default)]
            description: String,
            #[serde(default, rename = "type")]
            kind: String,
        }
        let body: Body = self.get(&format!("/search?q={}", encode(query))).await?;
        let mut hits: Vec<Hit> = body
            .result
            .into_iter()
            .map(|row| {
                let symbol = row.symbol.to_uppercase();
                Hit {
                    name: if row.description.is_empty() { symbol.clone() } else { row.description },
                    exchange: exchange_label(&symbol).to_owned(),
                    kind: if row.kind.is_empty() { "Stock".into() } else { row.kind },
                    symbol,
                }
            })
            .collect();
        exact_first(&mut hits, query, |hit| &hit.symbol);
        hits.truncate(15);
        Ok(hits)
    }

    /// The TradingView exchange of every US listing, ETFs included. A 7 MB file that Finnhub
    /// rebuilds daily, kept as a compact map.
    pub async fn us_listings(&self) -> Result<HashMap<String, &'static str>, Error> {
        #[derive(Deserialize)]
        struct Row {
            symbol: Option<String>,
            mic: Option<String>,
        }
        let rows: Vec<Row> = self.get("/stock/symbol?exchange=US").await?;
        Ok(rows
            .into_iter()
            .filter_map(|row| Some((row.symbol?.to_uppercase(), exchange_for_mic(&row.mic?)?)))
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_the_exchange_of_a_search_result() {
        assert_eq!(exchange_label("SAP.DE"), "DE");
        assert_eq!(exchange_label("AAPL"), "US");
        assert_eq!(exchange_label("BRK.B"), "US");
    }

    #[test]
    fn articles_need_everything_a_row_shows() {
        let article = |url: &str| Article {
            id: 1,
            headline: "Up".into(),
            summary: "It went up".into(),
            source: String::new(),
            url: url.into(),
            datetime: 1,
            related: String::new(),
        };
        assert!(article("https://a.example").complete());
        assert!(!article("javascript:alert(1)").complete());
    }
}
