//! Numbers and dates the way each language writes them. Arabic uses Latin digits,
//! as most Arabic financial sites do.

use crate::{
    i18n::{Lang, m},
    market::{local, zone},
};
use chrono::Datelike;

const MINUS: char = '\u{2212}';

fn separators(lang: Lang) -> (char, char) {
    match lang {
        Lang::Pl => ('\u{a0}', ','),
        _ => (',', '.'),
    }
}

/// `1,234.50`, with a true minus sign.
pub fn number(lang: Lang, value: f64, decimals: u8) -> String {
    let (group, point) = separators(lang);
    let plain = format!("{:.*}", usize::from(decimals), value.abs());
    let (whole, fraction) = plain.split_once('.').unwrap_or((&plain, ""));
    let mut out = String::with_capacity(plain.len() + 6);
    if value < 0.0 && plain.bytes().any(|b| (b'1'..=b'9').contains(&b)) {
        out.push(MINUS);
    }
    for (i, digit) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i) % 3 == 0 {
            out.push(group);
        }
        out.push(digit);
    }
    if !fraction.is_empty() {
        out.push(point);
        out.push_str(fraction);
    }
    out
}

pub fn signed(lang: Lang, value: f64, decimals: u8) -> String {
    let text = number(lang, value, decimals);
    if value > 0.0 && text.chars().any(|c| ('1'..='9').contains(&c)) {
        format!("+{text}")
    } else {
        text
    }
}

/// A move that is already in percent: `+1.23%`.
pub fn percent(lang: Lang, value: f64) -> String {
    signed(lang, value, 2) + "%"
}

/// A fraction as an unsigned percentage: 0.276 becomes `27.6%`.
pub fn share(lang: Lang, fraction: f64) -> String {
    number(lang, fraction * 100.0, 1) + "%"
}

/// `4.96T`, `32.5M`. Three significant digits or so.
pub fn compact(lang: Lang, value: f64) -> String {
    let units = [(1e12, m::UNIT_TRILLION), (1e9, m::UNIT_BILLION), (1e6, m::UNIT_MILLION)];
    match units.iter().find(|(size, _)| value.abs() >= *size) {
        None => number(lang, value, 0),
        Some((size, unit)) => {
            let scaled = value / size;
            let decimals = if scaled.abs() < 100.0 { 2 } else { 0 };
            let scaled = number(lang, scaled, decimals);
            match lang {
                // Isolated, so a minus sign stays in front of the number in right-to-left text.
                Lang::Ar => format!("\u{2066}{scaled}\u{2069}{}", lang.t(*unit)),
                _ => scaled + lang.t(*unit),
            }
        }
    }
}

pub fn month(lang: Lang, month: u32) -> &'static str {
    let names = lang.t(m::MONTHS);
    names.split(' ').nth(month as usize - 1).unwrap_or("")
}

/// `22 Dec 2026` in the exchange's own time zone.
pub fn date(lang: Lang, timezone: &str, t: i64) -> String {
    let date = local(zone(timezone), t);
    format!("{} {} {}", date.day(), month(lang, date.month()), date.year())
}

/// `16:00`
pub fn clock(timezone: &str, t: i64) -> String {
    local(zone(timezone), t).format("%H:%M").to_string()
}

/// `22 Dec, 16:00`
pub fn moment(lang: Lang, timezone: &str, t: i64) -> String {
    let date = local(zone(timezone), t);
    format!("{} {}, {}", date.day(), month(lang, date.month()), date.format("%H:%M"))
}

/// "America/New_York" becomes "New York".
pub fn city(timezone: &str) -> String {
    timezone.rsplit('/').next().unwrap_or(timezone).replace('_', " ")
}

/// How long ago something was published.
pub fn ago(lang: Lang, t: i64, now: i64) -> String {
    let minutes = (now - t).max(0) / 60;
    match minutes {
        0..=59 => lang.t(m::MINUTES_AGO).replace("{}", &minutes.max(1).to_string()),
        60..=1439 => lang.t(m::HOURS_AGO).replace("{}", &(minutes / 60).to_string()),
        _ => date(lang, "UTC", t),
    }
}

/// Up, down or neither, for styling. A change that rounds to 0.00% is neither.
pub fn tone(change_pct: f64) -> &'static str {
    if change_pct >= 0.005 {
        "up"
    } else if change_pct <= -0.005 {
        "down"
    } else {
        "flat"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_and_signs() {
        assert_eq!(number(Lang::En, 1_234_567.891, 2), "1,234,567.89");
        assert_eq!(number(Lang::Pl, 1234.5, 2), "1\u{a0}234,50");
        assert_eq!(number(Lang::En, -999.0, 0), "\u{2212}999");
        assert_eq!(number(Lang::En, 100.0, 0), "100");
        assert_eq!(percent(Lang::En, 1.234), "+1.23%");
        assert_eq!(percent(Lang::En, -0.001), "0.00%", "no minus on a zero");
        assert_eq!(percent(Lang::En, 0.001), "0.00%", "no plus on a zero");
    }

    #[test]
    fn compact_units() {
        assert_eq!(compact(Lang::En, 4_963_321_774_080.0), "4.96T");
        assert_eq!(compact(Lang::En, 132_175_003_648.0), "132B");
        assert_eq!(compact(Lang::En, -2_500_000.0), "\u{2212}2.50M");
        assert_eq!(compact(Lang::En, 167_000.0), "167,000");
    }

    #[test]
    fn dates_use_the_exchange_clock() {
        assert_eq!(moment(Lang::En, "America/New_York", 1_797_973_201), "22 Dec, 16:00");
        assert_eq!(moment(Lang::En, "Asia/Riyadh", 1_797_973_201), "23 Dec, 00:00");
        assert_eq!(city("America/New_York"), "New York");
    }

    #[test]
    fn every_language_has_twelve_months() {
        for lang in Lang::ALL {
            assert_eq!(lang.t(m::MONTHS).split(' ').count(), 12);
        }
    }
}
