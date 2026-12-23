//! Prices, changes and dates in words. Ported from the formatters in OpenStock's `lib/utils.ts`,
//! which lean on JavaScript's `toFixed` and `Intl`.

use crate::messages::Lang;
use chrono::{DateTime, Datelike, NaiveDate, Timelike, Utc};

/// JavaScript's `toFixed`: rounds the number's exact binary value, halves away from zero.
pub fn fixed(value: f64, digits: usize) -> String {
    let scale = 10f64.powi(digits as i32);
    let scaled = value.abs() * scale;
    // Only a number whose binary form ends right there is a true half; 2.675 isn't.
    let half = scaled.fract() == 0.5 && (value * 2f64.powi(digits as i32 + 1)).fract() == 0.0;
    let value = if half { (scaled.floor() + 1.0).copysign(value) / scale } else { value };
    format!("{value:.digits$}")
}

/// `Intl.NumberFormat`: rounds the number as printed, so 1.005 becomes 1.01 and not 1.00.
fn rounded(value: f64, digits: usize) -> String {
    let printed = format!("{}", value.abs());
    let (whole, fraction) = printed.split_once('.').unwrap_or((&printed, ""));
    let kept = &fraction[..digits.min(fraction.len())];
    let mut text = format!("{whole}{kept:0<digits$}").into_bytes();
    if fraction.as_bytes().get(digits).is_some_and(|next| *next >= b'5') {
        let mut at = text.len();
        loop {
            match at.checked_sub(1) {
                None => {
                    text.insert(0, b'1');
                    break;
                }
                Some(before) if text[before] == b'9' => {
                    text[before] = b'0';
                    at = before;
                }
                Some(before) => {
                    text[before] += 1;
                    break;
                }
            }
        }
    }
    let mut text = String::from_utf8(text).unwrap_or_default();
    if digits > 0 {
        text.insert(text.len() - digits, '.');
    }
    let zero = text.bytes().all(|b| matches!(b, b'0' | b'.'));
    if value < 0.0 && !zero { format!("-{text}") } else { text }
}

fn with_commas(plain: &str) -> String {
    let (sign, plain) = plain.strip_prefix('-').map_or(("", plain), |rest| ("-", rest));
    let (whole, fraction) = plain.split_once('.').map_or((plain, None), |(w, f)| (w, Some(f)));
    let mut text = String::from(sign);
    for (at, digit) in whole.chars().enumerate() {
        if at > 0 && (whole.len() - at) % 3 == 0 {
            text.push(',');
        }
        text.push(digit);
    }
    if let Some(fraction) = fraction {
        text.push('.');
        text.push_str(fraction);
    }
    text
}

/// "1,234.50".
pub fn amount(value: f64, digits: usize) -> String {
    with_commas(&rounded(value, digits))
}

/// At most this many significant digits, without trailing zeros.
fn significant(value: f64, digits: i32) -> String {
    let places = (digits - 1 - value.abs().log10().floor() as i32).max(0) as usize;
    let text = rounded(value, places);
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

fn currency_sign(currency: &str) -> String {
    match currency {
        "USD" => "$".into(),
        "EUR" => "€".into(),
        "GBP" => "£".into(),
        "JPY" => "¥".into(),
        "INR" => "₹".into(),
        "CAD" => "CA$".into(),
        "AUD" => "A$".into(),
        "KRW" => "₩".into(),
        "BRL" => "R$".into(),
        "HKD" => "HK$".into(),
        other => format!("{other}\u{a0}"),
    }
}

/// "$1,234.50". Under a cent (small coins and their averages) it keeps four significant digits.
pub fn price(value: f64, currency: &str) -> String {
    let small = value != 0.0 && value.abs() < 0.01;
    let digits = if small { significant(value.abs(), 4) } else { amount(value.abs(), 2) };
    let sign = if value.is_sign_negative() && value != 0.0 { "-" } else { "" };
    format!("{sign}{}{digits}", currency_sign(currency))
}

/// "+1.25%".
pub fn percent(value: f64) -> String {
    format!("{}{}%", if value > 0.0 { "+" } else { "" }, fixed(value, 2))
}

/// A price change with its sign: "+12,666.63".
pub fn signed(value: f64) -> String {
    let text = amount(value.abs(), 2);
    match text.chars().all(|c| "0.".contains(c)) {
        true => text,
        false if value < 0.0 => format!("-{text}"),
        false => format!("+{text}"),
    }
}

/// "1.2K", "3M", and plain numbers under a thousand.
pub fn compact(count: i64) -> String {
    let (value, unit) = match count {
        999_950.. => (count as f64 / 1e6, "M"),
        1000.. => (count as f64 / 1e3, "K"),
        _ => return count.to_string(),
    };
    let text = rounded(value, 1);
    format!("{}{unit}", text.trim_end_matches(".0"))
}

/// A market cap in dollars: "$3.10T", "$25.00M".
pub fn market_cap(dollars: f64) -> Option<String> {
    if !dollars.is_finite() || dollars <= 0.0 {
        return None;
    }
    let (divisor, unit) = match dollars {
        d if d >= 1e12 => (1e12, "T"),
        d if d >= 1e9 => (1e9, "B"),
        d if d >= 1e6 => (1e6, "M"),
        _ => (1.0, ""),
    };
    Some(format!("${}{unit}", fixed(dollars / divisor, 2)))
}

// ---- dates ----

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
const MONTHS_PL: [&str; 12] = [
    "stycznia",
    "lutego",
    "marca",
    "kwietnia",
    "maja",
    "czerwca",
    "lipca",
    "sierpnia",
    "września",
    "października",
    "listopada",
    "grudnia",
];
/// The form used without a day: "grudzień 2026".
const MONTHS_PL_ALONE: [&str; 12] = [
    "styczeń",
    "luty",
    "marzec",
    "kwiecień",
    "maj",
    "czerwiec",
    "lipiec",
    "sierpień",
    "wrzesień",
    "październik",
    "listopad",
    "grudzień",
];
const MONTHS_AR: [&str; 12] = [
    "يناير",
    "فبراير",
    "مارس",
    "أبريل",
    "مايو",
    "يونيو",
    "يوليو",
    "أغسطس",
    "سبتمبر",
    "أكتوبر",
    "نوفمبر",
    "ديسمبر",
];
const MONTHS_PL_SHORT: [&str; 12] =
    ["sty", "lut", "mar", "kwi", "maj", "cze", "lip", "sie", "wrz", "paź", "lis", "gru"];

/// "20 December 2026" in the order each language uses.
pub fn long_date(lang: Lang, day: NaiveDate) -> String {
    let (d, m, y) = (day.day(), day.month0() as usize, day.year());
    match lang {
        Lang::En => format!("{} {d}, {y}", MONTHS[m]),
        Lang::Pl => format!("{d} {} {y}", MONTHS_PL[m]),
        Lang::Ar => format!("{d} {} {y}", MONTHS_AR[m]),
    }
}

/// "December 2026".
pub fn month_year(lang: Lang, day: NaiveDate) -> String {
    let (m, y) = (day.month0() as usize, day.year());
    match lang {
        Lang::En => format!("{} {y}", MONTHS[m]),
        Lang::Pl => format!("{} {y}", MONTHS_PL_ALONE[m]),
        Lang::Ar => format!("{} {y}", MONTHS_AR[m]),
    }
}

/// "December 31", the day a fiscal year ends.
pub fn month_day(lang: Lang, month0: usize, day: u32) -> String {
    match lang {
        Lang::En => format!("{} {day}", MONTHS[month0]),
        Lang::Pl => format!("{day} {}", MONTHS_PL[month0]),
        Lang::Ar => format!("{day} {}", MONTHS_AR[month0]),
    }
}

/// "Dec 20".
pub fn short_day(lang: Lang, day: NaiveDate) -> String {
    let (d, m) = (day.day(), day.month0() as usize);
    match lang {
        Lang::En => format!("{} {d}", &MONTHS[m][..3]),
        Lang::Pl => format!("{d} {}", MONTHS_PL_SHORT[m]),
        Lang::Ar => format!("{d} {}", MONTHS_AR[m]),
    }
}

/// "Dec 20, 2026".
pub fn short_date(lang: Lang, day: NaiveDate) -> String {
    let year = day.year();
    let comma = if lang == Lang::En { "," } else { "" };
    format!("{}{comma} {year}", short_day(lang, day))
}

/// The moment an email was written: "Sun, Dec 20, 2026, 14:30 UTC".
pub fn stamp(lang: Lang, at: DateTime<Utc>) -> String {
    const DAYS: [[&str; 7]; 3] = [
        ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"],
        ["pon.", "wt.", "śr.", "czw.", "pt.", "sob.", "niedz."],
        ["الاثنين", "الثلاثاء", "الأربعاء", "الخميس", "الجمعة", "السبت", "الأحد"],
    ];
    let day = DAYS[lang as usize][at.weekday().num_days_from_monday() as usize];
    let comma = if lang == Lang::Ar { "،" } else { "," };
    let date = short_date(lang, at.date_naive());
    format!("{day}{comma} {date}{comma} {:02}:{:02} UTC", at.hour(), at.minute())
}

/// "3 hours ago", rounded to the nearest whole unit.
pub fn ago(lang: Lang, seconds: i64) -> String {
    let seconds = seconds.max(0);
    let (length, unit) = match seconds {
        0..60 => (1, 0),
        60..3600 => (60, 1),
        3600..86_400 => (3600, 2),
        86_400..604_800 => (86_400, 3),
        604_800..2_628_000 => (604_800, 4),
        2_628_000..31_536_000 => (2_628_000, 5),
        _ => (31_536_000, 6),
    };
    let n = (seconds + length / 2) / length;
    match lang {
        Lang::En => {
            let unit = ["second", "minute", "hour", "day", "week", "month", "year"][unit];
            format!("{n} {unit}{} ago", if n == 1 { "" } else { "s" })
        }
        Lang::Pl => {
            const UNITS: [[&str; 3]; 7] = [
                ["sekundę", "sekundy", "sekund"],
                ["minutę", "minuty", "minut"],
                ["godzinę", "godziny", "godzin"],
                ["dzień", "dni", "dni"],
                ["tydzień", "tygodnie", "tygodni"],
                ["miesiąc", "miesiące", "miesięcy"],
                ["rok", "lata", "lat"],
            ];
            let form = match n {
                1 => 0,
                _ if (2..=4).contains(&(n % 10)) && !(12..=14).contains(&(n % 100)) => 1,
                _ => 2,
            };
            format!("{n} {} temu", UNITS[unit][form])
        }
        Lang::Ar => {
            // One, two, a few (3 to 10), and more.
            const UNITS: [[&str; 4]; 7] = [
                ["ثانية واحدة", "ثانيتين", "ثوانٍ", "ثانية"],
                ["دقيقة واحدة", "دقيقتين", "دقائق", "دقيقة"],
                ["ساعة واحدة", "ساعتين", "ساعات", "ساعة"],
                ["يوم واحد", "يومين", "أيام", "يومًا"],
                ["أسبوع واحد", "أسبوعين", "أسابيع", "أسبوعًا"],
                ["شهر واحد", "شهرين", "أشهر", "شهرًا"],
                ["سنة واحدة", "سنتين", "سنوات", "سنة"],
            ];
            match n {
                1 => format!("قبل {}", UNITS[unit][0]),
                2 => format!("قبل {}", UNITS[unit][1]),
                3..=10 => format!("قبل {n} {}", UNITS[unit][2]),
                _ => format!("قبل {n} {}", UNITS[unit][3]),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_counts_are_shortened() {
        let cases = [(0, "0"), (999, "999"), (1000, "1K"), (1234, "1.2K"), (12_350, "12.4K")];
        for (count, text) in cases {
            assert_eq!(compact(count), text);
        }
        assert_eq!(compact(999_999), "1M");
        assert_eq!(compact(2_500_000), "2.5M");
    }

    #[test]
    fn matches_openstocks_formatters() {
        type Row = (f64, String, String, String, String, String, String, String, String);
        let rows: Vec<Row> =
            serde_json::from_str(include_str!("../tests/fixtures/numbers.json")).unwrap();
        for (n, usd, pln, eur, cad, pct, sign, _in_millions, cap) in rows {
            assert_eq!(price(n, "USD"), usd, "{n}");
            assert_eq!(price(n, "PLN"), pln, "{n}");
            assert_eq!(price(n, "EUR"), eur, "{n}");
            assert_eq!(price(n, "CAD"), cad, "{n}");
            assert_eq!(percent(n), pct, "{n}");
            assert_eq!(signed(n), sign, "{n}");
            assert_eq!(market_cap(n).unwrap_or_else(|| "N/A".into()), cap, "{n}");
        }
    }

    #[test]
    fn dates_follow_each_language() {
        let day = NaiveDate::from_ymd_opt(2026, 12, 5).unwrap();
        assert_eq!(long_date(Lang::En, day), "December 5, 2026");
        assert_eq!(long_date(Lang::Pl, day), "5 grudnia 2026");
        assert_eq!(month_year(Lang::Pl, day), "grudzień 2026");
        assert_eq!(short_date(Lang::En, day), "Dec 5, 2026");
        assert_eq!(short_date(Lang::Pl, day), "5 gru 2026");
    }

    #[test]
    fn says_how_long_ago() {
        assert_eq!(ago(Lang::En, 3600), "1 hour ago");
        assert_eq!(ago(Lang::Pl, 5 * 3600), "5 godzin temu");
        assert_eq!(ago(Lang::Pl, 22 * 60), "22 minuty temu");
        assert_eq!(ago(Lang::Ar, 2 * 86_400), "قبل يومين");
        assert_eq!(ago(Lang::En, -5), "0 seconds ago");
    }
}
