//! Price alerts: the form, the list, and what has gone off.

use super::{
    App, AppError, Ctx, SignedIn, describe_condition, done,
    layout::{self, Nav, Page},
    stock, stock_url,
};
use crate::{
    db::{Added, Alert, Condition},
    format,
    i18n::{Lang, m},
    jobs,
    market::{Quote, clean_symbol},
};
use axum::{
    Form,
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use maud::{Markup, html};
use serde::Deserialize;

const PERIODS: [u32; 4] = [20, 50, 100, 200];

/// The form on stock pages (with a quote) and on the alerts page (without).
pub fn form(ctx: &Ctx, quote: Option<&Quote>) -> Markup {
    let t = |message| ctx.t(message);
    if ctx.user.is_none() {
        return html! {
            p { (t(m::ALERT_SIGNED_OUT)) }
            p { a class="button quiet" href=(layout::sign_in_url(ctx)) { (t(m::SIGN_IN)) } }
        };
    }
    html! {
        form method="post" action="/alerts" class="stack" data-alert-form {
            input type="hidden" name="next" value=(ctx.here);
            @match quote {
                Some(quote) => { input type="hidden" name="symbol" value=(quote.symbol); }
                None => {
                    label for="alert-symbol" { (t(m::SYMBOL)) }
                    input id="alert-symbol" name="symbol" required maxlength="24" autocapitalize="characters" autocomplete="off" spellcheck="false" placeholder="AAPL" dir="ltr";
                }
            }
            label for="alert-kind" { (t(m::ALERT_WHEN)) }
            select id="alert-kind" name="kind" {
                option value="above" { (t(m::ALERT_ABOVE)) }
                option value="below" { (t(m::ALERT_BELOW)) }
                @for period in PERIODS {
                    option value=(format!("sma{period}")) { (t(m::ALERT_AVERAGE).replace("{}", &period.to_string())) }
                }
            }
            div data-target {
                label for="alert-target" { (t(m::TARGET)) @if let Some(quote) = quote { " " span class="dim" { (quote.currency) } } }
                input id="alert-target" name="target" inputmode="decimal" autocomplete="off" dir="ltr"
                    value=[quote.map(|q| typed_price(ctx.lang, q))];
            }
            button type="submit" class="button" { (t(m::SET_ALERT)) }
            p class="dim" { (t(if ctx.app.mailer.is_some() { m::ALERT_BY_EMAIL } else { m::ALERT_IN_APP })) }
        }
    }
}

#[derive(Deserialize)]
pub struct NewAlert {
    symbol: String,
    kind: String,
    target: Option<String>,
    next: Option<String>,
}

/// Reads `1,234.50`, `1 234,50` and `1234.5`. A lone comma is ambiguous: `1,234` is a
/// thousand and something in English, but one and a bit in Polish.
fn read_price(lang: Lang, raw: &str) -> Option<f64> {
    let text: String = raw.chars().filter(|c| !c.is_whitespace()).collect();
    let last = text.rfind(['.', ',']);
    let decimal = last.filter(|&at| {
        let grouping = text[at..].starts_with(',')
            && text.len() - at == 4
            && !text.starts_with('0')
            && (lang != Lang::Pl || text.matches(',').count() > 1);
        !grouping
    });
    let plain: String = text
        .char_indices()
        .filter_map(|(i, c)| match c {
            '.' | ',' if Some(i) == decimal => Some('.'),
            '.' | ',' => None,
            _ => Some(c),
        })
        .collect();
    let value: f64 = plain.parse().ok()?;
    (value.is_finite() && value > 0.0 && value < 1e12).then_some(value)
}

/// The current price as someone would type it, without thousands separators.
fn typed_price(lang: Lang, quote: &Quote) -> String {
    let text = format!("{:.*}", usize::from(quote.decimals), quote.price);
    if lang == Lang::Pl { text.replace('.', ",") } else { text }
}

fn refuse(ctx: &Ctx, text: &str) -> Response {
    layout::message_page(ctx, StatusCode::UNPROCESSABLE_ENTITY, ctx.t(m::ALERT_NOT_SET), text)
}

pub async fn create(
    State(app): State<App>,
    SignedIn(ctx, user): SignedIn,
    Form(form): Form<NewAlert>,
) -> Result<Response, AppError> {
    let next = form.next.as_deref();
    let quote = match clean_symbol(&form.symbol) {
        Some(symbol) => app.market.quote(&symbol).await.ok(),
        None => None,
    };
    let Some(quote) = quote else {
        return Ok(done(&ctx, next, "unknown"));
    };
    let price = format::number(ctx.lang, quote.price, quote.decimals);
    let (condition, side) = match form.kind.as_str() {
        kind @ ("above" | "below") => {
            let Some(target) = form.target.as_deref().and_then(|raw| read_price(ctx.lang, raw))
            else {
                return Ok(refuse(&ctx, ctx.t(m::ALERT_BAD_PRICE)));
            };
            // An alert that is already true would go off at once and tell nobody anything.
            if kind == "above" {
                if quote.price >= target {
                    return Ok(refuse(&ctx, &ctx.t(m::ALERT_ALREADY_ABOVE).replace("{}", &price)));
                }
                (Condition::Above(target), None)
            } else {
                if quote.price <= target {
                    return Ok(refuse(&ctx, &ctx.t(m::ALERT_ALREADY_BELOW).replace("{}", &price)));
                }
                (Condition::Below(target), None)
            }
        }
        kind => {
            let period = kind.strip_prefix("sma").and_then(|p| p.parse().ok());
            let Some(period) = period.filter(|p| PERIODS.contains(p)) else {
                return Ok(refuse(&ctx, ctx.t(m::ALERT_BAD_KIND)));
            };
            let Some(average) = jobs::moving_average(&app, &quote.symbol, period).await else {
                return Ok(refuse(&ctx, ctx.t(m::ALERT_NO_HISTORY)));
            };
            let side = if quote.price >= average { 1 } else { -1 };
            (Condition::Average(period), Some(side))
        }
    };
    let code = match app.db.add_alert(user.id, quote.symbol, condition, side).await? {
        Added::Full => "alerts-full",
        _ => "alert",
    };
    Ok(done(&ctx, next, code))
}

pub async fn delete(
    State(app): State<App>,
    SignedIn(ctx, user): SignedIn,
    Path(id): Path<i64>,
) -> Result<Response, AppError> {
    app.db.delete_alert(user.id, id).await?;
    Ok(done(&ctx, Some("/alerts"), "removed"))
}

pub async fn show(
    State(app): State<App>,
    SignedIn(ctx, user): SignedIn,
) -> Result<Response, AppError> {
    let alerts = app.db.alerts(user.id).await?;
    if ctx.unseen_alerts > 0 {
        app.db.mark_alerts_seen(user.id).await?;
    }
    let mut symbols: Vec<String> = alerts.iter().map(|a| a.symbol.clone()).collect();
    symbols.sort();
    symbols.dedup();
    let quotes = if symbols.is_empty() {
        Default::default()
    } else {
        app.market.quotes(&symbols).await.unwrap_or_default()
    };
    let (past, active): (Vec<&Alert>, Vec<&Alert>) =
        alerts.iter().partition(|alert| alert.triggered.is_some());
    let lang = ctx.lang;
    let t = |message| ctx.t(message);
    let decimals = |alert: &Alert| quotes.get(&alert.symbol).map_or(2, |q| q.decimals);
    let who = |alert: &Alert| {
        let name = quotes
            .get(&alert.symbol)
            .map(|q| q.name.as_str())
            .or_else(|| stock::known_name(&alert.symbol));
        html! {
            a class="who-cell" href=(stock_url(&alert.symbol)) {
                @if let Some(name) = name { span { (name) } }
                small dir="ltr" { (alert.symbol) }
            }
        }
    };
    let remove = |alert: &Alert| {
        html! {
            form method="post" action=(format!("/alerts/{}/delete", alert.id)) {
                button type="submit" class="icon-button" title=(t(m::REMOVE)) aria-label=(format!("{}: {}", t(m::REMOVE), alert.symbol)) { (layout::icon_close()) }
            }
        }
    };

    let body = html! {
        div class="page-head" { h1 { (t(m::ALERTS)) } }
        div class="columns" {
            div {
                @if alerts.is_empty() {
                    section class="empty" {
                        h2 { (t(m::ALERTS_EMPTY)) }
                        p { (t(m::ALERTS_EMPTY_TEXT)) }
                    }
                }
                @if !past.is_empty() {
                    section {
                        h2 { (t(m::ALERTS_PAST)) }
                        table {
                            tbody {
                                @for alert in &past {
                                    @if let Some((at, price)) = alert.triggered {
                                        tr {
                                            td { (who(alert)) }
                                            td {
                                                (describe_condition(lang, alert.condition, decimals(alert)))
                                                br;
                                                span class="dim" {
                                                    (t(m::ALERT_HIT)
                                                        .replace("{price}", &format::number(lang, price, decimals(alert)))
                                                        .replace("{time}", &format::moment(lang, "UTC", at)))
                                                }
                                            }
                                            td class="row-tools" { (remove(alert)) }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                @if !active.is_empty() {
                    section {
                        h2 { (t(m::ALERTS_ACTIVE)) }
                        table {
                            tbody {
                                @for alert in &active {
                                    tr {
                                        td { (who(alert)) }
                                        td { (describe_condition(lang, alert.condition, decimals(alert))) }
                                        td class="num" { @if let Some(quote) = quotes.get(&alert.symbol) { (layout::price(lang, quote)) } }
                                        td class="row-tools" { (remove(alert)) }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            aside {
                section {
                    h2 { (t(m::NEW_ALERT)) }
                    (form(&ctx, None))
                }
            }
        }
    };
    Ok(Page::new(t(m::ALERTS), Nav::Alerts).render(&ctx, body).into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prices_are_read_in_every_style() {
        for (lang, text, value) in [
            (Lang::En, "341.54", 341.54),
            (Lang::En, "1,234.50", 1234.5),
            (Lang::En, "1,234", 1234.0),
            (Lang::En, "1,234,567", 1_234_567.0),
            (Lang::En, "0,125", 0.125),
            (Lang::En, "0.00001", 0.00001),
            (Lang::Pl, "341,54", 341.54),
            (Lang::Pl, "1,234", 1.234),
            (Lang::Pl, "1 234,50", 1234.5),
            (Lang::Pl, "1\u{a0}234,50", 1234.5),
            (Lang::Ar, "250", 250.0),
        ] {
            assert_eq!(read_price(lang, text), Some(value), "{text}");
        }
        for bad in ["", "abc", "-5", "0", "NaN", "inf", "1e99", ",", "."] {
            assert_eq!(read_price(Lang::En, bad), None, "{bad}");
        }
    }
}
