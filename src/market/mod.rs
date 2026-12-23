//! Market data: the types the rest of the app uses, and a cached service over the providers.

mod finnhub;
mod sec;
pub mod universe;
mod yahoo;

use crate::{cache::Cache, config::Config};
use chrono::{Datelike, TimeZone};
use serde::Serialize;
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

#[derive(Debug, Clone, thiserror::Error)]
pub enum MarketError {
    #[error("the market data provider didn't answer: {0}")]
    Upstream(String),
    #[error("no such symbol")]
    NotFound,
}

impl From<reqwest::Error> for MarketError {
    fn from(error: reqwest::Error) -> Self {
        // Finnhub takes its key in a header, but strip URLs anyway: Yahoo's carry a crumb.
        Self::Upstream(error.without_url().to_string())
    }
}

type Result<T> = std::result::Result<T, MarketError>;

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Candle {
    pub t: i64,
    pub o: f64,
    pub h: f64,
    pub l: f64,
    pub c: f64,
    pub v: f64,
}

impl Candle {
    pub fn typical(&self) -> f64 {
        (self.h + self.l + self.c) / 3.0
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Quote {
    pub symbol: String,
    pub name: String,
    pub price: f64,
    pub change: f64,
    pub change_pct: f64,
    pub currency: String,
    pub exchange: String,
    pub timezone: String,
    pub kind: String,
    pub market_cap: Option<f64>,
    pub volume: Option<f64>,
    pub day_low: Option<f64>,
    pub day_high: Option<f64>,
    pub year_low: Option<f64>,
    pub year_high: Option<f64>,
    /// When the price was last traded, in Unix seconds.
    pub time: i64,
    pub open: bool,
    pub delay_minutes: u32,
    pub decimals: u8,
    pub source: &'static str,
}

/// A short intraday line plus today's session times.
#[derive(Debug, Clone, Serialize)]
pub struct Spark {
    pub symbol: String,
    pub closes: Vec<f64>,
    pub previous_close: Option<f64>,
    pub price: f64,
    pub timezone: String,
    pub session: Option<(i64, i64)>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Series {
    pub symbol: String,
    pub timezone: String,
    pub currency: String,
    pub decimals: u8,
    pub candles: Vec<Candle>,
}

#[derive(Debug, Clone, Serialize)]
pub struct News {
    pub title: String,
    pub publisher: String,
    pub url: String,
    pub time: i64,
    pub symbols: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Hit {
    pub symbol: String,
    pub name: String,
    pub exchange: String,
    pub kind: String,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Period {
    pub label: String,
    pub revenue: f64,
    pub earnings: f64,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Company {
    pub sector: Option<String>,
    pub industry: Option<String>,
    pub summary: Option<String>,
    pub website: Option<String>,
    pub country: Option<String>,
    pub city: Option<String>,
    pub employees: Option<f64>,
    pub trailing_pe: Option<f64>,
    pub forward_pe: Option<f64>,
    pub eps: Option<f64>,
    pub beta: Option<f64>,
    pub price_to_book: Option<f64>,
    pub average_volume: Option<f64>,
    pub shares: Option<f64>,
    pub dividend_rate: Option<f64>,
    /// As a fraction: 0.0033 is 0.33%.
    pub dividend_yield: Option<f64>,
    pub ex_dividend: Option<i64>,
    pub payout_ratio: Option<f64>,
    pub next_earnings: Option<i64>,
    pub gross_margin: Option<f64>,
    pub operating_margin: Option<f64>,
    pub net_margin: Option<f64>,
    pub return_on_equity: Option<f64>,
    pub debt_to_equity: Option<f64>,
    pub free_cash_flow: Option<f64>,
    pub cash: Option<f64>,
    pub debt: Option<f64>,
    pub target_low: Option<f64>,
    pub target_mean: Option<f64>,
    pub target_high: Option<f64>,
    pub analysts: Option<f64>,
    /// Strong buy, buy, hold, sell, strong sell.
    pub ratings: Option<[u32; 5]>,
    pub financial_currency: Option<String>,
    pub yearly: Vec<Period>,
    pub quarterly: Vec<Period>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Filing {
    pub form: String,
    pub description: String,
    pub date: String,
    pub url: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Range {
    Day,
    Week,
    Month,
    HalfYear,
    YearToDate,
    Year,
    FiveYears,
    Max,
}

impl Range {
    pub const ALL: [(Range, &'static str); 8] = [
        (Range::Day, "1d"),
        (Range::Week, "5d"),
        (Range::Month, "1m"),
        (Range::HalfYear, "6m"),
        (Range::YearToDate, "ytd"),
        (Range::Year, "1y"),
        (Range::FiveYears, "5y"),
        (Range::Max, "max"),
    ];

    pub fn parse(id: &str) -> Option<Self> {
        Self::ALL.iter().find(|(_, name)| *name == id).map(|(range, _)| *range)
    }

    /// The bar size, and how much history to fetch. More than is shown, so that averages
    /// are complete from the first visible bar and there is something to scroll back to.
    fn fetch(self) -> (Interval, &'static str) {
        match self {
            Self::Day => (Interval::Minutes(5), "5d"),
            Self::Week => (Interval::Minutes(15), "1mo"),
            Self::Month => (Interval::Minutes(60), "3mo"),
            Self::HalfYear | Self::YearToDate | Self::Year => (Interval::Day, "2y"),
            Self::FiveYears => (Interval::Week, "10y"),
            Self::Max => (Interval::Month, "max"),
        }
    }

    pub fn intraday(self) -> bool {
        matches!(self.fetch().0, Interval::Minutes(_))
    }

    /// How many of the last bars the chart should show at first.
    pub fn visible(self, series: &Series) -> usize {
        let Some(last) = series.candles.last() else {
            return 0;
        };
        let tz = zone(&series.timezone);
        let day = |t: i64| local(tz, t).num_days_from_ce();
        let days_back = |days: i64| {
            let from = last.t - days * 86_400;
            series.candles.iter().filter(|c| c.t > from).count()
        };
        let sessions = |count: usize| {
            let mut seen = Vec::new();
            series
                .candles
                .iter()
                .rev()
                .take_while(|c| {
                    let id = day(c.t);
                    if seen.last() != Some(&id) {
                        seen.push(id);
                    }
                    seen.len() <= count
                })
                .count()
        };
        match self {
            Self::Day => sessions(1),
            Self::Week => sessions(5),
            Self::Month => days_back(30),
            Self::HalfYear => days_back(182),
            Self::Year => days_back(365),
            Self::FiveYears => days_back(5 * 365),
            Self::Max => series.candles.len(),
            Self::YearToDate => {
                let year = local(tz, last.t).year();
                series.candles.iter().filter(|c| local(tz, c.t).year() == year).count()
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Interval {
    Minutes(i64),
    Day,
    Week,
    Month,
}

impl Interval {
    fn yahoo(self) -> &'static str {
        match self {
            Self::Minutes(5) => "5m",
            Self::Minutes(15) => "15m",
            Self::Minutes(_) => "60m",
            Self::Day => "1d",
            Self::Week => "1wk",
            Self::Month => "1mo",
        }
    }
}

pub fn zone(name: &str) -> chrono_tz::Tz {
    name.parse().unwrap_or(chrono_tz::UTC)
}

pub fn local(tz: chrono_tz::Tz, t: i64) -> chrono::DateTime<chrono_tz::Tz> {
    tz.timestamp_opt(t, 0).single().unwrap_or_else(|| tz.timestamp_nanos(0))
}

/// Yahoo adds a separate row for the live price. Fold it into the bar it belongs to.
fn merge_bars(candles: Vec<Candle>, interval: Interval, tz: chrono_tz::Tz) -> Vec<Candle> {
    let key = |t: i64| match interval {
        Interval::Minutes(minutes) => t.div_euclid(minutes * 60),
        Interval::Day => i64::from(local(tz, t).num_days_from_ce()),
        // Days since a Monday, in weeks.
        Interval::Week => i64::from((local(tz, t).num_days_from_ce() - 1).div_euclid(7)),
        Interval::Month => {
            let date = local(tz, t);
            i64::from(date.year()) * 12 + i64::from(date.month())
        }
    };
    let mut merged: Vec<Candle> = Vec::with_capacity(candles.len());
    for candle in candles {
        match merged.last_mut() {
            Some(last) if key(last.t) == key(candle.t) => {
                last.h = last.h.max(candle.h);
                last.l = last.l.min(candle.l);
                last.c = candle.c;
                last.v = last.v.max(candle.v);
            }
            _ => merged.push(candle),
        }
    }
    merged
}

/// Accepts what exchanges use in tickers and nothing else. Returns the upper-case form.
pub fn clean_symbol(raw: &str) -> Option<String> {
    let symbol = raw.trim().to_ascii_uppercase();
    let fits = (1..=24).contains(&symbol.len())
        && symbol.chars().all(|c| c.is_ascii_alphanumeric() || ".-^=&".contains(c))
        && symbol.chars().any(|c| c.is_ascii_alphanumeric());
    fits.then_some(symbol)
}

pub struct Market {
    yahoo: yahoo::Yahoo,
    finnhub: Option<finnhub::Finnhub>,
    sec: Option<sec::Sec>,
    quote_ttl: Duration,
    quotes: Mutex<HashMap<String, (Instant, Quote)>>,
    quote_fetch: tokio::sync::Mutex<()>,
    sparks: Cache<Arc<Vec<Spark>>>,
    intraday: Cache<Arc<Series>>,
    daily: Cache<Arc<Series>>,
    news: Cache<Arc<Vec<News>>>,
    search: Cache<Arc<Vec<Hit>>>,
    companies: Cache<Arc<Company>>,
    filings: Cache<Arc<Vec<Filing>>>,
}

const HOUR: Duration = Duration::from_secs(3600);
const MINUTE: Duration = Duration::from_secs(60);

impl Market {
    pub fn new(config: &Config) -> Self {
        Self {
            yahoo: yahoo::Yahoo::new(&config.upstreams),
            finnhub: (!config.finnhub_keys.is_empty())
                .then(|| finnhub::Finnhub::new(&config.upstreams.finnhub, &config.finnhub_keys)),
            sec: config
                .sec_contact
                .as_deref()
                .map(|contact| sec::Sec::new(&config.upstreams.sec, contact)),
            quote_ttl: config.quote_ttl,
            quotes: Mutex::default(),
            quote_fetch: tokio::sync::Mutex::default(),
            sparks: Cache::new(2 * MINUTE, HOUR, 64),
            intraday: Cache::new(MINUTE, HOUR, 200),
            daily: Cache::new(10 * MINUTE, 24 * HOUR, 200),
            news: Cache::new(10 * MINUTE, 6 * HOUR, 400),
            search: Cache::new(24 * HOUR, 72 * HOUR, 2000),
            companies: Cache::new(HOUR, 72 * HOUR, 500),
            filings: Cache::new(HOUR, 72 * HOUR, 200),
        }
    }

    fn cached_quotes(&self, symbols: &[String], max_age: Duration) -> HashMap<String, Quote> {
        let quotes = self.quotes.lock().expect("quotes lock");
        symbols
            .iter()
            .filter_map(|symbol| quotes.get(symbol))
            .filter(|(at, _)| at.elapsed() < max_age)
            .map(|(_, quote)| (quote.symbol.clone(), quote.clone()))
            .collect()
    }

    /// Quotes for `symbols`, in no particular order. Symbols nobody knows are left out.
    pub async fn quotes(&self, symbols: &[String]) -> Result<HashMap<String, Quote>> {
        let fresh = self.cached_quotes(symbols, self.quote_ttl);
        if fresh.len() == symbols.len() {
            return Ok(fresh);
        }
        // One refresh at a time. Anyone else gets slightly older prices rather than waiting.
        let _guard = match self.quote_fetch.try_lock() {
            Ok(guard) => guard,
            Err(_) => {
                let stale = self.cached_quotes(symbols, 10 * MINUTE);
                if stale.len() == symbols.len() {
                    return Ok(stale);
                }
                self.quote_fetch.lock().await
            }
        };
        let mut found = self.cached_quotes(symbols, self.quote_ttl);
        let missing: Vec<String> =
            symbols.iter().filter(|symbol| !found.contains_key(*symbol)).cloned().collect();
        if missing.is_empty() {
            return Ok(found);
        }
        match self.yahoo.quotes(&missing).await {
            Ok(mut quotes) => {
                // Finnhub's free tier is per symbol, so save it for short lists.
                if let Some(finnhub) = self.finnhub.as_ref().filter(|_| quotes.len() <= 20) {
                    finnhub.refresh(&mut quotes).await;
                }
                let mut cache = self.quotes.lock().expect("quotes lock");
                if cache.len() > 5000 {
                    cache.retain(|_, (at, _)| at.elapsed() < 10 * MINUTE);
                }
                for quote in quotes {
                    cache.insert(quote.symbol.clone(), (Instant::now(), quote.clone()));
                    found.insert(quote.symbol.clone(), quote);
                }
                Ok(found)
            }
            Err(error) => {
                let stale = self.cached_quotes(symbols, 24 * HOUR);
                if stale.is_empty() {
                    return Err(error);
                }
                tracing::warn!(%error, "serving older quotes");
                Ok(stale)
            }
        }
    }

    pub async fn quote(&self, symbol: &str) -> Result<Quote> {
        self.quotes(&[symbol.to_owned()]).await?.remove(symbol).ok_or(MarketError::NotFound)
    }

    /// Today's line for up to 20 symbols.
    pub async fn day_sparks(&self, symbols: &str) -> Result<Arc<Vec<Spark>>> {
        let fetch = async { self.yahoo.sparks(symbols, "1d", "15m").await.map(Arc::new) };
        self.sparks.get(symbols, fetch).await
    }

    /// The last five sessions for up to 20 symbols, one close a day.
    pub async fn week_sparks(&self, symbols: &str) -> Result<Arc<Vec<Spark>>> {
        let fetch = async { self.yahoo.sparks(symbols, "5d", "1d").await.map(Arc::new) };
        self.sparks.get(&format!("5d {symbols}"), fetch).await
    }

    pub async fn series(&self, symbol: &str, range: Range) -> Result<Arc<Series>> {
        let (interval, span) = range.fetch();
        let cache = if range.intraday() { &self.intraday } else { &self.daily };
        let key = format!("{symbol} {} {span}", interval.yahoo());
        let fetch = async { self.yahoo.series(symbol, interval, span).await.map(Arc::new) };
        cache.get(&key, fetch).await
    }

    pub async fn news(&self, query: &str, count: usize) -> Result<Arc<Vec<News>>> {
        let fetch = async { self.yahoo.news(query, count).await.map(Arc::new) };
        self.news.get(&format!("{count} {query}"), fetch).await
    }

    pub async fn search(&self, query: &str) -> Result<Arc<Vec<Hit>>> {
        let query = query.trim().to_lowercase();
        let fetch = async { self.yahoo.search(&query).await.map(Arc::new) };
        self.search.get(&query, fetch).await
    }

    pub async fn company(&self, symbol: &str) -> Result<Arc<Company>> {
        let fetch = async { self.yahoo.company(symbol).await.map(Arc::new) };
        self.companies.get(symbol, fetch).await
    }

    /// Recent SEC filings. Empty for companies that don't file, or with no contact address set.
    pub async fn filings(&self, symbol: &str) -> Result<Arc<Vec<Filing>>> {
        let (Some(sec), Some(listed)) = (&self.sec, universe::us_company(symbol)) else {
            return Ok(Arc::default());
        };
        let fetch = async { sec.filings(listed.cik).await.map(Arc::new) };
        self.filings.get(symbol, fetch).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bar(t: i64, c: f64) -> Candle {
        Candle { t, o: c, h: c, l: c, c, v: 1.0 }
    }

    fn series(candles: Vec<Candle>, timezone: &str) -> Series {
        Series {
            symbol: "X".into(),
            timezone: timezone.into(),
            currency: "USD".into(),
            decimals: 2,
            candles,
        }
    }

    #[test]
    fn symbols_are_cleaned() {
        assert_eq!(clean_symbol(" brk-b "), Some("BRK-B".into()));
        assert_eq!(clean_symbol("m&m.ns"), Some("M&M.NS".into()));
        assert_eq!(clean_symbol("^gspc"), Some("^GSPC".into()));
        for bad in ["", "../etc", "A B", "a/b", "<x>", "^", "AAPL?x=1", "é"] {
            assert_eq!(clean_symbol(bad), None, "{bad}");
        }
    }

    #[test]
    fn the_live_row_joins_its_day() {
        // 09:30 and 16:00 in New York on the same day, then 09:30 the next day.
        let bars =
            vec![bar(1_797_949_800, 10.0), bar(1_797_973_200, 12.0), bar(1_798_036_200, 9.0)];
        let merged = merge_bars(bars, Interval::Day, chrono_tz::America::New_York);
        assert_eq!(merged.len(), 2);
        assert_eq!((merged[0].o, merged[0].h, merged[0].c), (10.0, 12.0, 12.0));
    }

    #[test]
    fn weekly_bars_survive_a_clock_change() {
        // Mondays at midnight in New York around the end of daylight saving in 2026.
        let tz = chrono_tz::America::New_York;
        let mondays: Vec<Candle> = [(10, 19), (10, 26), (11, 2), (11, 9)]
            .iter()
            .map(|&(month, day)| {
                let t = tz.with_ymd_and_hms(2026, month, day, 0, 0, 0).unwrap();
                bar(t.timestamp(), 1.0)
            })
            .collect();
        assert_eq!(merge_bars(mondays, Interval::Week, tz).len(), 4);
    }

    #[test]
    fn a_day_view_shows_only_the_last_session() {
        let tz = chrono_tz::America::New_York;
        let mut candles = Vec::new();
        for day in [21, 22] {
            for hour in 10..16 {
                let t = tz.with_ymd_and_hms(2026, 12, day, hour, 0, 0).unwrap();
                candles.push(bar(t.timestamp(), 1.0));
            }
        }
        let series = series(candles, "America/New_York");
        assert_eq!(Range::Day.visible(&series), 6);
        assert_eq!(Range::Week.visible(&series), 12);
        assert_eq!(Range::YearToDate.visible(&series), 12);
    }
}
