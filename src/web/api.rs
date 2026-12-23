//! The JSON API behind the pages, and its documentation.

use super::{
    App, Ctx,
    layout::{Nav, Page},
};
use crate::{
    i18n::m,
    market::{Candle, MarketError, Range, clean_symbol, local, zone},
    ta,
};
use axum::{
    Json,
    extract::{Path, Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use chrono::Datelike;
use maud::{Markup, html};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::HashSet, time::Duration};

pub const INDICATORS: [&str; 12] = [
    "sma20", "sma50", "sma100", "sma200", "ema20", "ema50", "bb", "vwap", "rsi", "macd", "stoch",
    "atr",
];

pub fn problem(status: StatusCode, message: &str) -> Response {
    (status, Json(json!({"error": message}))).into_response()
}

fn feed_problem(error: &MarketError) -> Response {
    match error {
        MarketError::NotFound => problem(StatusCode::NOT_FOUND, "no such symbol"),
        MarketError::Upstream(_) => {
            tracing::warn!(%error);
            problem(StatusCode::BAD_GATEWAY, "the market data provider isn't answering")
        }
    }
}

/// These calls can reach the data provider, so they have a lower limit than pages do.
fn too_fast(ctx: &Ctx) -> Option<Response> {
    (!ctx.app.limiter.allow(format!("api {}", ctx.ip), 120, Duration::from_secs(60)))
        .then(|| problem(StatusCode::TOO_MANY_REQUESTS, "slow down"))
}

#[derive(Deserialize)]
pub struct QuotesQuery {
    symbols: String,
}

pub async fn quotes(
    State(app): State<App>,
    ctx: Ctx,
    Query(query): Query<QuotesQuery>,
) -> Response {
    if let Some(response) = too_fast(&ctx) {
        return response;
    }
    let mut seen = HashSet::new();
    let symbols: Vec<String> = query
        .symbols
        .split(',')
        .filter_map(clean_symbol)
        .filter(|symbol| seen.insert(symbol.clone()))
        .take(100)
        .collect();
    if symbols.is_empty() {
        return problem(StatusCode::BAD_REQUEST, "symbols: a comma-separated list");
    }
    match app.market.quotes(&symbols).await {
        Ok(mut quotes) => {
            let quotes: Vec<_> = symbols.iter().filter_map(|s| quotes.remove(s)).collect();
            Json(json!({"quotes": quotes})).into_response()
        }
        Err(error) => feed_problem(&error),
    }
}

#[derive(Deserialize)]
pub struct SearchQuery {
    q: String,
}

pub async fn search(
    State(app): State<App>,
    ctx: Ctx,
    Query(query): Query<SearchQuery>,
) -> Response {
    if let Some(response) = too_fast(&ctx) {
        return response;
    }
    let q: String = query.q.trim().chars().take(60).collect();
    if q.is_empty() {
        return problem(StatusCode::BAD_REQUEST, "q: what to search for");
    }
    let starred: HashSet<String> = match &ctx.user {
        None => HashSet::new(),
        Some(user) => app
            .db
            .lists(user.id)
            .await
            .unwrap_or_default()
            .into_iter()
            .filter(|list| list.starred)
            .flat_map(|list| list.symbols)
            .collect(),
    };
    match app.market.search(&q).await {
        Ok(hits) => {
            let results: Vec<Value> = hits
                .iter()
                .map(|hit| {
                    json!({"symbol": hit.symbol, "name": hit.name, "exchange": hit.exchange,
                           "kind": hit.kind, "starred": starred.contains(&hit.symbol)})
                })
                .collect();
            Json(json!({"results": results})).into_response()
        }
        Err(error) => feed_problem(&error),
    }
}

#[derive(Deserialize)]
pub struct CandlesQuery {
    range: Option<String>,
    indicators: Option<String>,
}

pub async fn candles(
    State(app): State<App>,
    ctx: Ctx,
    Path(raw): Path<String>,
    Query(query): Query<CandlesQuery>,
) -> Response {
    if let Some(response) = too_fast(&ctx) {
        return response;
    }
    let Some(symbol) = clean_symbol(&raw) else {
        return problem(StatusCode::NOT_FOUND, "no such symbol");
    };
    let Some(range) = Range::parse(query.range.as_deref().unwrap_or("1y")) else {
        return problem(StatusCode::BAD_REQUEST, "range: 1d, 5d, 1m, 6m, ytd, 1y, 5y or max");
    };
    let wanted: Vec<&str> =
        query.indicators.as_deref().unwrap_or("").split(',').filter(|id| !id.is_empty()).collect();
    if let Some(unknown) = wanted.iter().find(|id| !INDICATORS.contains(id)) {
        return problem(StatusCode::BAD_REQUEST, &format!("indicators: no \"{unknown}\""));
    }
    match app.market.series(&symbol, range).await {
        Err(error) => feed_problem(&error),
        Ok(series) => {
            let bars = &series.candles;
            let pick = |f: fn(&Candle) -> f64| bars.iter().map(f).collect::<Vec<f64>>();
            let indicators: serde_json::Map<String, Value> = INDICATORS
                .iter()
                .filter(|id| wanted.contains(id))
                .map(|id| ((*id).to_owned(), indicator(id, bars, range, &series.timezone)))
                .collect();
            Json(json!({
                "symbol": series.symbol,
                "currency": series.currency,
                "timezone": series.timezone,
                "decimals": series.decimals,
                "intraday": range.intraday(),
                "visible": range.visible(&series),
                "t": bars.iter().map(|c| c.t).collect::<Vec<_>>(),
                "o": pick(|c| c.o), "h": pick(|c| c.h), "l": pick(|c| c.l),
                "c": pick(|c| c.c), "v": pick(|c| c.v),
                "indicators": indicators,
            }))
            .into_response()
        }
    }
}

fn indicator(id: &str, bars: &[Candle], range: Range, timezone: &str) -> Value {
    let closes: Vec<f64> = bars.iter().map(|c| c.c).collect();
    match id {
        "bb" => {
            let band = ta::bollinger(&closes, 20, 2.0);
            json!({"upper": band.upper, "middle": band.middle, "lower": band.lower})
        }
        "vwap" if range.intraday() => {
            let tz = zone(timezone);
            json!(ta::vwap_sessions(bars, |c| i64::from(local(tz, c.t).num_days_from_ce())))
        }
        "vwap" => json!(ta::vwap_rolling(bars, 20)),
        "rsi" => json!(ta::rsi(&closes, 14)),
        "macd" => {
            let macd = ta::macd(&closes, 12, 26, 9);
            json!({"line": macd.line, "signal": macd.signal, "histogram": macd.histogram})
        }
        "stoch" => {
            let (k, d) = ta::stochastic(bars, 14, 3, 3);
            json!({"k": k, "d": d})
        }
        "atr" => json!(ta::atr(bars, 14)),
        average => {
            let (kind, period) = average.split_at(3);
            let period = period.parse().unwrap_or(20);
            json!(if kind == "sma" { ta::sma(&closes, period) } else { ta::ema(&closes, period) })
        }
    }
}

fn endpoint(path: &str, example: &str, about: &str, rows: &[(&str, &str)]) -> Markup {
    html! {
        section {
            h2 { code { "GET " (path) } }
            p { (about) }
            @if !rows.is_empty() {
                table { tbody { @for (name, text) in rows { tr { th scope="row" { code { (name) } } td { (text) } } } } }
            }
            p { a href=(example) { code { (example) } } }
        }
    }
}

pub async fn docs(ctx: Ctx) -> Response {
    // Reference documentation, in English like the field names it describes.
    let body = html! {
        div class="narrow docs" lang="en" dir="ltr" {
            h1 { "API" }
            p { "The pages use these three endpoints, and so can you. They return JSON and need no key." }
            (endpoint(
                "/api/quotes", "/api/quotes?symbols=AAPL,BTC-USD",
                "Current prices. Symbols nobody knows are left out of the answer.",
                &[("symbols", "Up to 100, separated by commas")],
            ))
            (endpoint(
                "/api/candles/{symbol}", "/api/candles/AAPL?range=1y&indicators=sma50,rsi",
                "Price bars, oldest first, as one array per field. There are more bars than the range asks for, so that averages are complete; \"visible\" says how many of the last ones to show.",
                &[
                    ("range", "1d, 5d, 1m, 6m, ytd, 1y, 5y or max. The default is 1y"),
                    ("indicators", "Any of sma20, sma50, sma100, sma200, ema20, ema50, bb, vwap, rsi, macd, stoch and atr. Values are null until there is enough history"),
                ],
            ))
            (endpoint(
                "/api/search", "/api/search?q=apple",
                "Finds stocks, funds, indexes, coins and currencies by name or ticker.",
                &[("q", "Up to 60 characters")],
            ))
            section {
                h2 { "Limits and errors" }
                p { "120 requests a minute from one address. Errors have a matching HTTP status and an \"error\" field that says what went wrong." }
            }
        }
    };
    Page::new(ctx.t(m::API), Nav::None).render(&ctx, body).into_response()
}
