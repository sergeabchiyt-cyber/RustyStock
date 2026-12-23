//! The markets the app covers, and what each of them is doing right now: its hours, its holidays
//! and its own time zone, clock changes included.
//!
//! Ported from OpenStock's `lib/markets.ts`, `lib/market-holidays.ts`, `lib/market-session.ts` and
//! `lib/market-hours.ts`. The data lives in `data/markets.json` and `data/market-holidays.json`.

use crate::symbols::is_international;
use chrono::{DateTime, Datelike, Days, NaiveDate, TimeZone, Timelike, Utc};
use chrono_tz::Tz;
use serde::Deserialize;
use std::{
    collections::{BTreeMap, HashMap},
    sync::LazyLock,
};

pub const DAY: i64 = 24 * 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
pub enum Hours {
    /// Minutes of the local day.
    Session {
        open: i64,
        close: i64,
    },
    Round(RoundTheClock),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum RoundTheClock {
    #[serde(rename = "24/7")]
    Always,
    #[serde(rename = "24/5")]
    Weekdays,
}

#[derive(Debug, Deserialize)]
pub struct Tile {
    pub symbol: String,
    pub label: String,
    /// Set when we show our own tile with a cached quote. Otherwise TradingView draws it.
    pub finnhub: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct Group {
    pub title: String,
    pub symbols: Vec<(String, String)>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Market {
    pub id: String,
    pub name: String,
    pub short: String,
    pub time_zone: Tz,
    pub hours: Hours,
    /// Days it trades, 0 for Sunday. Monday to Friday when unset.
    pub trading_days: Option<Vec<u32>>,
    pub feed: String,
    pub pulse: Vec<Tile>,
    /// Priced from Yahoo, with tiles and tables of our own instead of TradingView's.
    #[serde(default)]
    pub yahoo: bool,
    pub groups: Vec<Group>,
    pub heatmap: Option<String>,
    pub news: String,
}

/// The days an exchange stays closed or closes early, from its own published calendar.
#[derive(Debug, Default, Deserialize)]
struct Calendar {
    closed: Vec<NaiveDate>,
    /// The minute of the day it closes at.
    #[serde(default)]
    early: HashMap<NaiveDate, i64>,
    /// The last day the calendar covers. After it a weekday may still turn out to be a holiday.
    until: NaiveDate,
}

pub static MARKETS: LazyLock<Vec<Market>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../data/markets.json")).expect("data/markets.json")
});

static CALENDARS: LazyLock<BTreeMap<String, Calendar>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../data/market-holidays.json"))
        .expect("data/market-holidays.json")
});

pub fn market(id: Option<&str>) -> &'static Market {
    MARKETS.iter().find(|m| Some(m.id.as_str()) == id).unwrap_or(&MARKETS[0])
}

pub fn market_for_country(country: &str) -> &'static Market {
    let id = country.to_lowercase();
    let known = ["in", "de", "ca", "au", "sa", "pl"].contains(&id.as_str());
    market(known.then_some(id.as_str()))
}

/// Finnhub's free plan can price, and so alert on, US listings and Binance pairs only.
pub fn has_finnhub_quotes(symbol: &str) -> bool {
    let upper = symbol.to_uppercase();
    upper.starts_with("BINANCE:") || (!upper.contains(':') && !is_international(&upper))
}

/// Company data (profile, ratios, company news) is for US listings only.
pub fn has_company_data(symbol: &str) -> bool {
    !symbol.contains(':') && has_finnhub_quotes(symbol)
}

// ---- the clock ----

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Open,
    Closed,
    Holiday,
    /// Inside its usual hours on a day its exchange has published no calendar for.
    Regular,
}

impl Status {
    /// The key of its words in `messages/*.json`.
    pub fn key(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Closed => "closed",
            Self::Holiday => "holiday",
            Self::Regular => "regular",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct State {
    pub status: Status,
    /// Minutes of its local day.
    pub minutes: i64,
    pub closes_in: Option<i64>,
    /// Unset when a day without a published calendar comes first.
    pub opens_in: Option<i64>,
}

fn weekday(day: NaiveDate) -> u32 {
    day.weekday().num_days_from_sunday()
}

/// The moment a clock in that zone shows this day and minute.
fn instant_of(zone: Tz, day: NaiveDate, minutes: i64) -> Option<DateTime<Utc>> {
    let wall = day.and_hms_opt(0, 0, 0)? + chrono::Duration::minutes(minutes);
    zone.from_local_datetime(&wall).earliest().map(|t| t.with_timezone(&Utc))
}

impl Market {
    pub fn trades_on(&self, weekday: u32) -> bool {
        match &self.trading_days {
            Some(days) => days.contains(&weekday),
            None => (1..=5).contains(&weekday),
        }
    }

    pub fn state(&self, now: DateTime<Utc>) -> State {
        let local = now.with_timezone(&self.time_zone);
        let today = local.date_naive();
        let minutes = i64::from(local.hour() * 60 + local.minute());
        let weekday_now = weekday(today);
        let plain = |status| State { status, minutes, closes_in: None, opens_in: None };

        let (open, close) = match self.hours {
            Hours::Round(RoundTheClock::Always) => return plain(Status::Open),
            Hours::Round(RoundTheClock::Weekdays) => {
                // Currencies trade from Sunday 17:00 to Friday 17:00, New York time.
                let closed = weekday_now == 6
                    || (weekday_now == 0 && minutes < 17 * 60)
                    || (weekday_now == 5 && minutes >= 17 * 60);
                return plain(if closed { Status::Closed } else { Status::Open });
            }
            Hours::Session { open, close } => (open, close),
        };

        let none = Calendar::default();
        let calendar = CALENDARS.get(&self.id).unwrap_or(&none);
        let closes = calendar.early.get(&today).copied().unwrap_or(close);
        let holiday = self.trades_on(weekday_now) && calendar.closed.contains(&today);
        if self.trades_on(weekday_now) && !holiday && minutes >= open && minutes < closes {
            let status = if today > calendar.until { Status::Regular } else { Status::Open };
            return State { closes_in: Some(closes - minutes), ..plain(status) };
        }

        let status = if holiday { Status::Holiday } else { Status::Closed };
        let this_minute = now.timestamp().div_euclid(60);
        let opens_in = (0..14).find_map(|ahead| {
            let next = today.checked_add_days(Days::new(ahead))?;
            if !self.trades_on(weekday(next)) || calendar.closed.contains(&next) {
                return None;
            }
            let wait = instant_of(self.time_zone, next, open)?.timestamp().div_euclid(60);
            let wait = wait - this_minute;
            // The first opening ahead decides, even when it can't be promised.
            (wait > 0).then_some((next <= calendar.until).then_some(wait))
        });
        State { opens_in: opens_in.flatten(), ..plain(status) }
    }

    /// When it trades, in words: "09:30 to 16:00, Monday to Friday".
    pub fn hours_line(&self) -> String {
        match self.hours {
            Hours::Round(RoundTheClock::Always) => "Every hour of every day".into(),
            Hours::Round(RoundTheClock::Weekdays) => "Day and night, Monday to Friday".into(),
            Hours::Session { open, close } => {
                let days =
                    if self.trades_on(0) { "Sunday to Thursday" } else { "Monday to Friday" };
                format!("{} to {}, {days}", clock(open), clock(close))
            }
        }
    }

    /// The part of its day it trades, as shares of 24 hours.
    pub fn session_share(&self) -> (f64, f64) {
        match self.hours {
            Hours::Round(_) => (0.0, 1.0),
            Hours::Session { open, close } => (open as f64 / DAY as f64, close as f64 / DAY as f64),
        }
    }

    /// What it is doing now, in the words of the landing page.
    pub fn now(&self, now: DateTime<Utc>) -> Now {
        let state = self.state(now);
        let open = state.status == Status::Open;
        let next = match (self.hours, state.closes_in, state.opens_in) {
            (Hours::Round(RoundTheClock::Always), ..) => "Never closes".into(),
            (Hours::Round(RoundTheClock::Weekdays), ..) if open => {
                "Open until Friday, 17:00".into()
            }
            (Hours::Round(RoundTheClock::Weekdays), ..) => "Opens Sunday, 17:00".into(),
            (_, Some(minutes), _) => format!("Closes in {}", format_span(minutes)),
            (_, None, Some(minutes)) => format!("Opens in {}", format_span(minutes)),
            // No countdown to a day that may turn out to be a holiday.
            (Hours::Session { open, .. }, None, None) => {
                format!("Usually opens at {}", clock(open))
            }
        };
        let status = match state.status {
            Status::Open => "Open",
            Status::Closed => "Closed",
            Status::Holiday => "Holiday",
            Status::Regular => "Regular hours",
        };
        Now {
            open,
            time: clock(state.minutes),
            at: state.minutes as f64 / DAY as f64,
            status,
            next,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Now {
    pub open: bool,
    pub time: String,
    pub at: f64,
    pub status: &'static str,
    pub next: String,
}

pub fn clock(minutes: i64) -> String {
    format!("{:02}:{:02}", minutes / 60, minutes % 60)
}

pub fn format_span(total: i64) -> String {
    let (d, h, m) = (total / DAY, (total % DAY) / 60, total % 60);
    match (d, h) {
        (1.., _) => format!("{d}d {h}h"),
        (_, 1..) => format!("{h}h {m:02}m"),
        _ => format!("{m}m"),
    }
}

/// New York's session in words, with the hours before and after it.
pub fn new_york_session(now: DateTime<Utc>) -> (bool, String) {
    const PRE_MARKET: i64 = 4 * 60;
    const AFTER_HOURS: i64 = 4 * 60;
    let us = market(Some("us"));
    let state = us.state(now);
    if let Some(minutes) = state.closes_in {
        let open = state.status == Status::Open;
        let word = if open { "Market open" } else { "Regular hours" };
        return (open, format!("{word} · closes in {}", format_span(minutes)));
    }
    let opens =
        state.opens_in.map(|m| format!(" · opens in {}", format_span(m))).unwrap_or_default();
    if state.status == Status::Holiday {
        return (false, format!("Closed for a holiday{opens}"));
    }
    if let Hours::Session { open, close } = us.hours {
        if state.minutes >= PRE_MARKET && state.opens_in.is_some_and(|m| state.minutes + m == open)
        {
            return (false, format!("Pre-market{opens}"));
        }
        let today = now.with_timezone(&us.time_zone).date_naive();
        // An early close moves the after-hours session with it.
        let ended = CALENDARS.get("us").and_then(|c| c.early.get(&today)).copied().unwrap_or(close);
        let left = ended + AFTER_HOURS - state.minutes;
        if us.trades_on(weekday(today)) && state.minutes >= ended && left > 0 {
            return (false, format!("After hours · ends in {}", format_span(left)));
        }
    }
    (false, format!("Market closed{opens}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(iso: &str) -> DateTime<Utc> {
        iso.parse().unwrap()
    }

    fn state(id: &str, iso: &str) -> State {
        market(Some(id)).state(at(iso))
    }

    #[test]
    fn matches_openstock_minute_by_minute() {
        // Every line was printed by OpenStock's own lib/market-session.ts and market-hours.ts.
        let expected = include_str!("../tests/fixtures/market-clock.txt");
        let mut lines = 0;
        for line in expected.lines() {
            let mut parts = line.splitn(3, '|');
            let (id, iso) = (parts.next().unwrap(), parts.next().unwrap());
            let when = at(iso);
            let got = if id == "ny" {
                let (open, words) = new_york_session(when);
                format!("{open}|{words}")
            } else {
                let now = market(Some(id)).now(when);
                format!("{}|{}|{}|{}", now.open, now.time, now.status, now.next)
            };
            assert_eq!(got, parts.next().unwrap(), "{id} at {iso}");
            lines += 1;
        }
        assert!(lines > 3000, "{lines}");
    }

    #[test]
    fn a_holiday_is_not_an_opening() {
        let christmas = state("us", "2026-12-25T15:00:00Z");
        assert_eq!(christmas.status, Status::Holiday);
        // Friday 10:00 in New York to Monday 09:30.
        assert_eq!(christmas.opens_in, Some(2 * DAY + 23 * 60 + 30));
    }

    #[test]
    fn no_countdown_past_the_published_calendar() {
        assert_eq!(state("in", "2027-01-05T05:00:00Z").status, Status::Regular);
        assert_eq!(state("in", "2027-01-05T12:00:00Z").opens_in, None);
    }

    #[test]
    fn countries_open_their_own_market() {
        assert_eq!(market_for_country("PL").id, "pl");
        assert_eq!(market_for_country("LB").id, "us");
        assert_eq!(market(Some("nope")).id, "us");
    }

    #[test]
    fn what_finnhub_can_price() {
        assert!(has_finnhub_quotes("AAPL") && has_finnhub_quotes("BRK.B"));
        assert!(has_finnhub_quotes("BINANCE:BTCUSDT") && !has_company_data("BINANCE:BTCUSDT"));
        assert!(!has_finnhub_quotes("SAP.DE") && !has_finnhub_quotes("FX:EURUSD"));
    }
}
