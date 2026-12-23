//! Everything the windows show, from the library the server is built on.

use crate::{chart::Bar, symbols, symbols::yahoo};
use chrono::{DateTime, Datelike, Duration, NaiveDate};
use rustystock::{
    AppState,
    config::Config,
    db::{Added, Alert, Condition, Db, List, NewUser, Profile},
    jobs,
    market::{Article, Bars, Company, Hit, Listing},
    markets::has_company_data,
    messages::Lang,
    sma::{Side, side_of, sma},
    tickers::TICKERS,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, LazyLock},
};

type Failure = Box<dyn std::error::Error + Send + Sync>;

#[derive(Clone)]
pub struct Core {
    app: Arc<AppState>,
    user: i64,
}

/// What to remember between two starts.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Settings {
    pub market: String,
    pub range: Range,
    pub studies: Vec<Study>,
    pub width: f32,
    pub height: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            market: "us".into(),
            range: Range::Year,
            studies: vec![Study::Candles, Study::Volume, Study::Fast, Study::Slow],
            width: 1280.0,
            height: 840.0,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Study {
    Candles,
    Volume,
    Fast,
    Slow,
    Long,
    Bollinger,
    Rsi,
    Macd,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Range {
    Day,
    Week,
    Month,
    HalfYear,
    ThisYear,
    Year,
    FiveYears,
    All,
}

impl Range {
    pub const EVERY: [Self; 8] = [
        Self::Day,
        Self::Week,
        Self::Month,
        Self::HalfYear,
        Self::ThisYear,
        Self::Year,
        Self::FiveYears,
        Self::All,
    ];

    /// What to ask for. More than is shown, so averages have their history and there is
    /// something to scroll back to.
    fn asked(self) -> (&'static str, &'static str) {
        match self {
            Self::Day => ("5d", "5m"),
            Self::Week => ("1mo", "15m"),
            Self::Month => ("3mo", "1h"),
            Self::HalfYear | Self::ThisYear | Self::Year => ("2y", "1d"),
            Self::FiveYears => ("10y", "1wk"),
            Self::All => ("max", "1mo"),
        }
    }

    pub fn is_intraday(self) -> bool {
        matches!(self, Self::Day | Self::Week | Self::Month)
    }

    pub fn is_daily(self) -> bool {
        matches!(self, Self::HalfYear | Self::ThisYear | Self::Year)
    }

    /// The first bar in view.
    pub fn start(self, bars: &[Bar]) -> usize {
        let Some(last) = bars.last().and_then(|bar| day(bar.time)) else { return 0 };
        let first = |from: NaiveDate| {
            bars.iter().position(|bar| day(bar.time).is_some_and(|day| day >= from)).unwrap_or(0)
        };
        let ago = |days: i64| first(last - Duration::days(days));
        match self {
            Self::Day => first(last),
            // Five days of trading, however many days apart.
            Self::Week => {
                let mut days: Vec<_> = bars.iter().filter_map(|bar| day(bar.time)).collect();
                days.dedup();
                days.iter().rev().nth(4).map_or(0, |from| first(*from))
            }
            Self::Month => ago(31),
            Self::HalfYear => ago(183),
            Self::ThisYear => first(last.with_ordinal(1).unwrap_or(last)),
            Self::Year => ago(365),
            Self::FiveYears => ago(5 * 365 + 1),
            Self::All => 0,
        }
    }
}

fn day(time: i64) -> Option<NaiveDate> {
    DateTime::from_timestamp(time, 0).map(|at| at.date_naive())
}

/// Yahoo's bars on the exchange's own clock, one for each day where they are days.
fn on_the_clock(found: Bars, intraday: bool) -> Vec<Bar> {
    let mut bars: Vec<Bar> = vec![];
    for bar in found.bars {
        let local = bar.time + found.offset;
        let time = if intraday { local } else { local - local.rem_euclid(86_400) };
        let bar = Bar {
            time,
            open: bar.open,
            high: bar.high,
            low: bar.low,
            close: bar.close,
            volume: bar.volume,
        };
        match bars.last_mut() {
            // Today can come twice: the day so far, and the price right now.
            Some(last) if last.time >= time => {
                *last = Bar {
                    open: last.open,
                    high: last.high.max(bar.high),
                    low: last.low.min(bar.low),
                    close: bar.close,
                    volume: last.volume.max(bar.volume),
                    time: last.time,
                };
            }
            _ => bars.push(bar),
        }
    }
    bars
}

/// The S&P 500, by Yahoo's symbols. Shared by the heatmap and the day's best and worst.
pub static INDEX: LazyLock<Vec<(String, &'static rustystock::tickers::Ticker)>> =
    LazyLock::new(|| {
        TICKERS
            .iter()
            .filter(|ticker| ticker.indexes.iter().any(|index| index == "SP500"))
            .filter_map(|ticker| Some((yahoo(&ticker.symbol)?, ticker)))
            .collect()
    });

/// Beside the program when a database is already there, as the console version keeps it.
/// Otherwise where the system wants programs to keep their data.
pub fn folder() -> PathBuf {
    let beside = std::env::current_exe().ok().and_then(|path| Some(path.parent()?.to_owned()));
    if let Some(folder) = beside.filter(|folder| folder.join("rustystock.db").exists()) {
        return folder;
    }
    let var =
        |name: &str| std::env::var_os(name).filter(|value| !value.is_empty()).map(PathBuf::from);
    let home = || var("HOME").unwrap_or_else(|| ".".into());
    if let Some(folder) = var("RUSTYSTOCK_DATA") {
        folder
    } else if cfg!(windows) {
        var("LOCALAPPDATA").unwrap_or_else(|| ".".into()).join("RustyStock")
    } else if cfg!(target_os = "macos") {
        home().join("Library/Application Support/RustyStock")
    } else {
        var("XDG_DATA_HOME").unwrap_or_else(|| home().join(".local/share")).join("rustystock")
    }
}

pub fn settings(folder: &Path) -> Settings {
    let saved = std::fs::read(folder.join("settings.json")).ok();
    saved.and_then(|text| serde_json::from_slice(&text).ok()).unwrap_or_default()
}

pub fn save_settings(folder: &Path, settings: &Settings) {
    let text = serde_json::to_vec_pretty(settings).expect("plain settings");
    if let Err(error) = std::fs::write(folder.join("settings.json"), text) {
        eprintln!("settings not saved: {error}");
    }
}

/// An alert somebody asked for, before it is known to be possible.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Wish {
    Price(Side, f64),
    Average(Side, u32),
}

/// Why something wasn't done, as the key of a message.
pub type Refusal = &'static str;

impl Core {
    /// Opens the database and whose lists to show. The language is kept with them.
    pub async fn open(folder: &Path) -> Result<(Self, Lang), Failure> {
        std::fs::create_dir_all(folder)?;
        let database = folder.join("rustystock.db");
        let db = Db::open(&database)?;
        let (user, lang) = match db.first_user().await? {
            Some(user) => (user.id, user.lang),
            None => {
                let new = NewUser {
                    email: "me@this-computer".into(),
                    name: "RustyStock".into(),
                    password_hash: None,
                    lang: Lang::En,
                    digest_token: "this-computer".into(),
                    profile: Profile::default(),
                };
                (db.create_user(new).await?.ok_or("no user")?, Lang::En)
            }
        };
        let app = AppState::new(Config { database, ..Config::default() }, db)?;
        Ok((Self { app, user }, lang))
    }

    pub async fn set_lang(self, lang: Lang) {
        if let Err(error) = self.app.db.set_lang(self.user, lang).await {
            eprintln!("language not saved: {error}");
        }
    }

    // ---- prices ----

    pub async fn board(self, symbols: Vec<String>) -> Option<Vec<Listing>> {
        self.app.market.board(&symbols).await.inspect_err(|error| eprintln!("prices: {error}")).ok()
    }

    pub async fn courses(self, symbols: Vec<String>) -> HashMap<String, Vec<f64>> {
        let mut all = HashMap::new();
        for batch in symbols.chunks(20) {
            all.extend(self.app.market.courses(batch).await.unwrap_or_default());
        }
        all
    }

    pub async fn bars(self, symbol: String, range: Range) -> Option<Vec<Bar>> {
        let (span, interval) = range.asked();
        let found = self.app.market.bars(&symbol, span, interval).await;
        let found = found.inspect_err(|error| eprintln!("history: {error}")).ok()?;
        Some(on_the_clock(found, range.is_intraday())).filter(|bars| !bars.is_empty())
    }

    pub async fn company(self, symbol: String, price: Option<f64>) -> Option<Company> {
        if !has_company_data(&symbol) {
            return None;
        }
        Some(self.app.market.company(&symbol, price).await)
    }

    /// About a company, or else the first of the searches that finds something.
    pub async fn news(self, symbol: Option<String>, searches: Vec<String>) -> Vec<Article> {
        let mut found = vec![];
        if let Some(symbol) = symbol.filter(|symbol| has_company_data(symbol)) {
            found = self.app.market.news(Lang::En, &[symbol]).await;
        } else {
            for words in searches {
                if found.is_empty() {
                    found = self.app.market.news_about(&words).await;
                }
            }
        }
        found.retain(|article| article.url.starts_with("https://"));
        found
    }

    pub async fn search(self, query: String) -> Vec<Hit> {
        let mut hits: Vec<Hit> = symbols::indices(&query).collect();
        hits.extend(self.app.market.search(&query).await);
        hits
    }

    // ---- lists ----

    pub async fn lists(self) -> Vec<List> {
        self.app.db.lists(self.user).await.unwrap_or_default()
    }

    pub async fn add(self, list: Option<i64>, symbol: String, name: String) -> Result<(), Refusal> {
        let name = rustystock::lists::company(&name);
        match self.app.db.add_item(self.user, list, symbol, name).await {
            Ok(Added::Yes | Added::Duplicate) => Ok(()),
            Ok(Added::Full) => Err("Errors.listFull"),
            Ok(Added::Missing) => Err("Errors.listNotFound"),
            Err(_) => Err("Errors.tryAgain"),
        }
    }

    pub async fn remove(self, list: Option<i64>, symbol: String) -> Result<(), Refusal> {
        let removed = self.app.db.remove_item(self.user, list, symbol).await;
        removed.map(|_| ()).map_err(|_| "Errors.tryAgain")
    }

    pub async fn create_list(self, name: String) -> Result<i64, Refusal> {
        let name = rustystock::lists::list_name(&name).ok_or("Errors.listNameInvalid")?;
        match self.app.db.create_list(self.user, name).await {
            Ok((Added::Yes, id)) => Ok(id),
            Ok((Added::Full, _)) => Err("Errors.listLimit"),
            Ok((Added::Duplicate, _)) => Err("Errors.listExists"),
            _ => Err("Errors.tryAgain"),
        }
    }

    pub async fn delete_list(self, id: i64) -> Result<(), Refusal> {
        self.app.db.delete_list(self.user, id).await.map(|_| ()).map_err(|_| "Errors.tryAgain")
    }

    // ---- alerts ----

    pub async fn alerts(self) -> Vec<Alert> {
        self.app.db.alerts(self.user).await.unwrap_or_default()
    }

    pub async fn set_alert(self, symbol: String, wish: Wish) -> Result<(), Refusal> {
        let symbol = rustystock::lists::alert_symbol(&symbol).ok_or("Errors.alertSymbol")?;
        let (condition, last) = match wish {
            Wish::Price(side, price) => (Condition::Price(side, price), None),
            Wish::Average(side, period) => {
                let history = self.app.market.closes(&symbol).await;
                let history = history.map_err(|()| "CreateAlertModal.smaHistoryUnavailable")?;
                let history = history.ok_or("CreateAlertModal.smaHistoryUnavailable")?;
                let (closes, price) = &*history;
                let average = sma(closes, period).ok_or("Errors.tryAgain")?;
                (Condition::Average(side, period, average), side_of(*price, average))
            }
        };
        match self.app.db.add_alert(self.user, symbol, condition, last).await {
            Ok(Added::Yes) => Ok(()),
            Ok(_) => Err("Errors.alertLimit"),
            Err(_) => Err("Errors.tryAgain"),
        }
    }

    pub async fn delete_alert(self, id: i64) -> Result<(), Refusal> {
        self.app.db.delete_alert(self.user, id).await.map(|_| ()).map_err(|_| "Errors.tryAgain")
    }

    /// How many alerts went off just now.
    pub async fn check_alerts(self) -> usize {
        jobs::check_alerts(&self.app).await.unwrap_or_else(|error| {
            eprintln!("alerts: {error}");
            0
        })
    }
}

/// True for what an alert can watch: US stocks and coins.
pub fn can_alert(symbol: &str) -> bool {
    rustystock::lists::alert_symbol(symbol).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustystock::market;

    fn bar(time: i64, close: f64) -> market::Bar {
        market::Bar { time, open: close, high: close + 1.0, low: close - 1.0, close, volume: 5.0 }
    }

    const DAY: i64 = 86_400;

    #[test]
    fn a_day_that_comes_twice_is_one_bar() {
        // 09:30 in New York on two days, then the price at 15:00 of the second.
        let found = Bars {
            bars: vec![
                bar(DAY * 10 + 52_200, 5.0),
                bar(DAY * 11 + 52_200, 6.0),
                bar(DAY * 11 + 72_000, 9.0),
            ],
            offset: -18_000,
        };
        let bars = on_the_clock(found, false);
        let seen: Vec<_> =
            bars.iter().map(|bar| (bar.time, bar.open, bar.high, bar.close)).collect();
        assert_eq!(seen, [(DAY * 10, 5.0, 6.0, 5.0), (DAY * 11, 6.0, 10.0, 9.0)]);
    }

    #[test]
    fn ranges_start_where_they_say() {
        let daily =
            Bars { bars: (0..700).map(|i| bar(DAY * (19_000 + i), 5.0)).collect(), offset: 0 };
        let bars = on_the_clock(daily, false);
        assert_eq!(Range::Year.start(&bars), 699 - 365);
        assert_eq!(Range::All.start(&bars), 0);
        let first = bars[Range::ThisYear.start(&bars)].time;
        assert_eq!(day(first).unwrap().ordinal(), 1);

        // Three bars on each of ten days, with a weekend between.
        let days = [1, 2, 3, 4, 5, 8, 9, 10, 11, 12];
        let bars: Vec<_> =
            days.iter().flat_map(|d| (0..3).map(move |i| bar(DAY * d + i * 3600, 5.0))).collect();
        let bars = on_the_clock(Bars { bars, offset: 0 }, true);
        assert_eq!(Range::Day.start(&bars), 27);
        assert_eq!(Range::Week.start(&bars), 15);
        assert_eq!(Range::Day.start(&[]), 0);
    }

    #[test]
    fn the_index_is_whole() {
        assert!((495..=510).contains(&INDEX.len()), "{}", INDEX.len());
    }
}
