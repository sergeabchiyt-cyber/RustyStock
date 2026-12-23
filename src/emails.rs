//! What the emails say and how they look. Ported from OpenStock's `lib/nodemailer/templates.ts`,
//! with its colours; its pictures were on an image host, so the logo is text here.

use crate::{
    db::Condition,
    mail::Email,
    market::Article,
    messages::{Arg, Lang},
    numbers,
    sma::Side,
};
use chrono::{DateTime, Utc};
use maud::{DOCTYPE, Markup, PreEscaped, html};

const TEXT: &str = "margin:0 0 20px;font-size:16px;line-height:1.6;color:#ccdadc";
const SMALL: &str = "margin:0 0 10px;font-size:14px;line-height:1.5;color:#ccdadc";
const LINK: &str = "color:#ccdadc;text-decoration:underline";
const BOX: &str = "background:#212328;border-radius:8px;padding:20px;margin-bottom:10px";
const TITLE: &str = "margin:0 0 15px;font-size:18px;font-weight:600;color:#ffffff";

/// The frame around every email. Mail clients ignore stylesheets, so styles are inline. Without a
/// `base_url`, as from the desktop app, there is nothing to link to.
fn frame(lang: Lang, title: &str, base_url: &str, body: &Markup, footer: &Markup) -> String {
    html! {
        (DOCTYPE)
        html lang=(lang.code()) dir=(lang.dir()) {
            head {
                meta charset="utf-8";
                meta name="viewport" content="width=device-width, initial-scale=1";
                meta name="color-scheme" content="dark";
                title { (title) }
            }
            body style="margin:0;padding:0;background:#050505;font-family:-apple-system,BlinkMacSystemFont,'Segoe UI',Roboto,sans-serif" {
                table role="presentation" width="100%" cellspacing="0" cellpadding="0" border="0" style="background:#050505" {
                    tr { td align="center" style="padding:40px 16px" {
                        table role="presentation" width="100%" cellspacing="0" cellpadding="0" border="0" style="max-width:600px;background:#141414;border-radius:8px;border:1px solid #30333a" {
                            tr { td style={ "padding:32px 28px;text-align:" (if lang == Lang::Ar { "right" } else { "left" }) } {
                                p style="margin:0 0 24px;font-size:20px;font-weight:700;color:#ffffff" { "RustyStock" }
                                (body)
                                div style="margin-top:32px;text-align:center" {
                                    p style=(SMALL) { (footer) }
                                    @if !base_url.is_empty() {
                                        p style=(SMALL) { a href=(base_url) style=(LINK) { (lang.t("Emails.common.visitApp")) } }
                                    }
                                }
                            } }
                        }
                    } }
                }
            }
        }
    }
    .into_string()
}

fn button(label: &str, url: &str) -> Markup {
    html! {
        a href=(url) style="display:block;background:#e8ba40;color:#000000;text-decoration:none;padding:16px 32px;border-radius:8px;font-size:16px;font-weight:500;line-height:1;text-align:center" { (label) }
    }
}

/// What a language model wrote for an email, reduced to text and `<strong>`.
pub fn intro(written: &str) -> Markup {
    let mut out = String::new();
    let mut open = false;
    let mut rest = written;
    let push = |out: &mut String, text: &str| {
        for c in text.chars() {
            match c {
                '<' => out.push_str("&lt;"),
                '>' => out.push_str("&gt;"),
                _ => out.push(c),
            }
        }
    };
    while let Some(at) = rest.find('<') {
        push(&mut out, &rest[..at]);
        let Some(end) = rest[at..].find('>') else {
            rest = &rest[at + 1..];
            break;
        };
        let tag = rest[at + 1..at + end].to_ascii_lowercase();
        let name = tag.split([' ', '\n', '\t']).next().unwrap_or_default();
        match name {
            "strong" if !open => {
                out.push_str("<strong>");
                open = true;
            }
            "/strong" if open => {
                out.push_str("</strong>");
                open = false;
            }
            _ => {}
        }
        rest = &rest[at + end + 1..];
    }
    push(&mut out, rest);
    if open {
        out.push_str("</strong>");
    }
    // Entities the model wrote stay as they are; a bare ampersand is fine in HTML.
    PreEscaped(out.trim().to_owned())
}

/// `written` is the opening from a language model, if there is one.
pub fn welcome(lang: Lang, to: String, name: &str, written: Option<&str>, base_url: &str) -> Email {
    let t = |key| lang.t(key);
    let title = t("Emails.welcome.title");
    let opening = written
        .map(intro)
        .filter(|text| !text.0.is_empty())
        .unwrap_or_else(|| html! { (t("Emails.welcome.fallbackIntro")) });
    let body = html! {
        h1 style="margin:0 0 30px;font-size:24px;font-weight:600;color:#fdd458;line-height:1.2" {
            (lang.f("Emails.welcome.heading", &[("name", name.into())]))
        }
        p style=(TEXT) { (opening) }
        p style={ (TEXT) ";font-weight:600" } { (t("Emails.welcome.featuresLabel")) }
        ul style={ (TEXT) ";padding-inline-start:20px" } {
            @for key in ["Emails.welcome.featureWatchlist", "Emails.welcome.featureSearch", "Emails.welcome.featureDashboard"] {
                li style="margin-bottom:12px" { (t(key)) }
            }
        }
        p style=(TEXT) { (t("Emails.welcome.closing")) }
        (button(t("Emails.welcome.cta"), &format!("{base_url}/dashboard")))
    };
    Email {
        to,
        subject: t("Emails.welcome.subject").into(),
        text: format!("{}\n\n{base_url}/dashboard\n", t("Emails.welcome.text")),
        html: frame(lang, title, base_url, &body, &html! {}),
        unsubscribe: None,
    }
}

pub fn reset(lang: Lang, to: String, name: &str, url: &str, base_url: &str) -> Email {
    let t = |key| lang.t(key);
    let greeting = match name.split_whitespace().next() {
        Some(first) => lang.f("Emails.resetPassword.greeting", &[("name", first.into())]),
        None => t("Emails.resetPassword.greetingNoName").into(),
    };
    let heading = t("Emails.resetPassword.heading");
    let body = html! {
        h1 style="margin:0 0 16px;font-size:28px;color:#ffffff" { (heading) }
        p style=(TEXT) { (greeting) }
        p style=(TEXT) { (t("Emails.resetPassword.body")) }
        (button(t("Emails.resetPassword.cta"), url))
    };
    Email {
        to,
        subject: t("Emails.resetPassword.subject").into(),
        text: lang.f("Emails.resetPassword.text", &[("url", url.into())]) + "\n",
        html: frame(lang, heading, base_url, &body, &html! { (t("Emails.resetPassword.ignore")) }),
        unsubscribe: None,
    }
}

/// Binance pairs are quoted in USDT, everything else an alert can be set on in dollars.
pub fn alert_money(symbol: &str, value: f64) -> String {
    if symbol.starts_with("BINANCE:") {
        let digits = if value < 1.0 { 6 } else { 2 };
        let text = numbers::amount(value, digits);
        let short = text.trim_end_matches('0').trim_end_matches('.');
        return format!("{} USDT", if text.contains('.') { short } else { &text });
    }
    numbers::price(value, "USD")
}

pub fn alert(
    lang: Lang,
    to: String,
    symbol: &str,
    condition: Condition,
    price: f64,
    now: DateTime<Utc>,
    base_url: &str,
) -> Email {
    let up = condition.side() == Side::Above;
    let (target, period) = match condition {
        Condition::Price(_, target) => (target, None),
        Condition::Average(_, period, average) => (average, Some(period)),
    };
    let args: [(&str, Arg); 4] = [
        ("symbol", symbol.into()),
        ("price", alert_money(symbol, price).into()),
        ("target", alert_money(symbol, target).into()),
        ("period", Arg::Number(i64::from(period.unwrap_or(0)))),
    ];
    let f = |key| lang.f(key, &args);
    // The subject, title, text and trigger name the average; the rest is shared.
    macro_rules! pick {
        ($name:literal) => {
            f(match (period.is_some(), up) {
                (false, true) => concat!("Emails.stockAlert.", $name, "Above"),
                (false, false) => concat!("Emails.stockAlert.", $name, "Below"),
                (true, true) => concat!("Emails.stockAlert.", $name, "SmaAbove"),
                (true, false) => concat!("Emails.stockAlert.", $name, "SmaBelow"),
            })
        };
    }
    let by_side = |above, below| f(if up { above } else { below });
    let label = f(if period.is_some() {
        "Emails.stockAlert.smaLabel"
    } else {
        "Emails.stockAlert.targetPriceLabel"
    });
    let url = format!("{base_url}{}", crate::next_path::stock_path(symbol));
    let body = html! {
        div style={ "text-align:center;border-radius:8px;padding:20px;margin-bottom:20px;color:#ffffff;background:" (if up { "#059669" } else { "#dc2626" }) } {
            h1 style="margin:0 0 10px;font-size:24px;line-height:1.2" {
                (by_side("Emails.stockAlert.headingAbove", "Emails.stockAlert.headingBelow"))
            }
            p style="margin:0;font-size:16px" { (numbers::stamp(lang, now)) }
        }
        div style={ (BOX) ";text-align:center" } {
            h2 style="margin:0 0 20px;font-size:28px;color:#ffffff" { (symbol) }
            p style="margin:0 0 5px;font-size:14px;color:#9ca3af" { (f("Emails.stockAlert.currentPrice")) }
            p dir="ltr" style={ "margin:0;font-size:36px;font-weight:700;color:" (if up { "#10b981" } else { "#ef4444" }) } {
                (alert_money(symbol, price))
            }
        }
        div style=(BOX) {
            h3 style=(TITLE) { (f("Emails.stockAlert.details")) }
            p style=(TEXT) { strong { (label) } " " bdi { (alert_money(symbol, target)) } }
            p style=(TEXT) { strong { (f("Emails.stockAlert.triggerLabel")) } " " (pick!("trigger")) }
        }
        div style="border:1px solid #374151;border-radius:8px;padding:20px;margin:20px 0 30px" {
            h3 style="margin:0 0 8px;font-size:18px;color:#e8ba40" {
                (by_side("Emails.stockAlert.calloutTitleAbove", "Emails.stockAlert.calloutTitleBelow"))
            }
            p style=(SMALL) {
                (by_side("Emails.stockAlert.calloutBodyAbove", "Emails.stockAlert.calloutBodyBelow"))
            }
        }
        @if !base_url.is_empty() { (button(&f("Emails.stockAlert.cta"), &url)) }
    };
    Email {
        to,
        subject: pick!("subject"),
        text: if base_url.is_empty() {
            format!("{}\n", pick!("text"))
        } else {
            format!("{}\n\n{url}\n", pick!("text"))
        },
        html: frame(
            lang,
            &pick!("title"),
            base_url,
            &body,
            &html! { (f("Emails.stockAlert.footer")) },
        ),
        unsubscribe: None,
    }
}

pub struct Digest<'a> {
    pub summary: Option<&'a str>,
    pub stories: &'a [Article],
    pub now: DateTime<Utc>,
}

pub fn digest(
    lang: Lang,
    to: String,
    digest: &Digest,
    unsubscribe: String,
    base_url: &str,
) -> Email {
    let t = |key| lang.t(key);
    let date = numbers::long_date(lang, digest.now.date_naive());
    let subject = lang.f("Emails.digest.subject", &[("date", date.as_str().into())]);
    let summary = digest.summary.unwrap_or_else(|| t("Emails.digest.fallback"));
    let source = |story: &Article| {
        let ago = numbers::ago(lang, digest.now.timestamp() - story.datetime);
        if story.source.is_empty() { ago } else { format!("{} · {ago}", story.source) }
    };
    let body = html! {
        h1 style="margin:0 0 8px;font-size:24px;color:#fdd458" { (t("Emails.digest.heading")) }
        p style=(SMALL) { (date) }
        @for paragraph in summary.split("\n\n").filter(|text| !text.trim().is_empty()) {
            p style=(TEXT) { (paragraph.trim()) }
        }
        h2 style={ (TITLE) ";margin-top:30px" } { (t("Emails.digest.stories")) }
        @for story in digest.stories {
            div style=(BOX) {
                h3 dir="auto" style="margin:0 0 8px;font-size:17px;line-height:1.4" {
                    a href=(story.url) style="color:#fdd458;text-decoration:none" { (story.headline) }
                }
                @if !story.summary.is_empty() {
                    p dir="auto" style=(TEXT) { (story.summary) }
                }
                p style=(SMALL) { (source(story)) }
            }
        }
    };
    let mut text = format!("{subject}\n\n{summary}\n");
    for story in digest.stories {
        text += &format!("\n{}\n{}\n", story.headline, story.url);
    }
    text += &format!("\n{}: {unsubscribe}\n", t("Emails.common.unsubscribe"));
    let footer = html! {
        (t("Emails.digest.footer")) br;
        a href=(unsubscribe) style=(LINK) { (t("Emails.common.unsubscribe")) }
    };
    Email {
        to,
        html: frame(lang, &subject, base_url, &body, &footer),
        subject,
        text,
        unsubscribe: Some(unsubscribe),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_models_html_is_reduced_to_bold_text() {
        let written = "<p class=\"x\">Hi <strong style='a'>growth</strong> <script>alert(1)</script> 1 > 0</p>";
        assert_eq!(intro(written).0, "Hi <strong>growth</strong> alert(1) 1 &gt; 0");
        assert_eq!(intro("<strong>open").0, "<strong>open</strong>");
        assert_eq!(intro("</strong>a <b").0, "a b");
    }

    #[test]
    fn alerts_name_the_price_or_the_average() {
        let now = DateTime::from_timestamp(1_797_777_000, 0).unwrap();
        let send = |lang, symbol: &str, condition| {
            alert(lang, "a@b.c".into(), symbol, condition, 251.5, now, "https://s.example")
        };
        let price = send(Lang::En, "AAPL", Condition::Price(Side::Above, 250.0));
        assert_eq!(price.subject, "🔔 Price Alert: AAPL is above $250.00");
        assert!(price.html.contains("https://s.example/stocks/AAPL"));
        let average =
            send(Lang::En, "BINANCE:BTCUSDT", Condition::Average(Side::Below, 50, 260.25));
        assert!(average.text.contains("below its 50-day simple moving average of 260.25 USDT"));
        let arabic = send(Lang::Ar, "AAPL", Condition::Price(Side::Below, 260.0));
        assert!(arabic.html.contains("dir=\"rtl\"") && !arabic.html.contains('{'));
    }

    #[test]
    fn coin_prices_lose_their_trailing_zeros() {
        assert_eq!(alert_money("BINANCE:BTCUSDT", 97_000.0), "97,000 USDT");
        assert_eq!(alert_money("BINANCE:DOGEUSDT", 0.1234), "0.1234 USDT");
        assert_eq!(alert_money("AAPL", 1200.0), "$1,200.00");
    }

    #[test]
    fn names_are_escaped() {
        let email = welcome(Lang::En, "a@b.c".into(), "<i>Eve", None, "https://s.example");
        assert!(email.html.contains("&lt;i&gt;Eve") && !email.html.contains("<i>Eve"));
    }
}
