//! What the browser script asks for: prices to keep on screen, search results, market clocks.
//! Ported from OpenStock's `app/api/quotes/` and `searchStocks`.

use super::{Ctx, SignedIn, problem, shell::search_hit};
use crate::{
    config::DataMode,
    market::{Quote, popular},
    markets::{MARKETS, new_york_session},
    numbers,
};
use axum::{
    Json,
    extract::Query,
    http::{StatusCode, header},
    response::{IntoResponse, Response},
};
use chrono::Utc;
use maud::html;
use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::{collections::BTreeSet, time::Duration};

#[derive(Deserialize)]
pub struct Symbols {
    #[serde(default)]
    symbols: String,
}

const MAX_SYMBOLS: usize = 50;

fn wanted(raw: &str) -> Vec<String> {
    let fits = |symbol: &String| {
        (1..=20).contains(&symbol.len())
            && symbol.chars().all(|c| c.is_ascii_alphanumeric() || ".:-".contains(c))
    };
    let symbols: BTreeSet<String> =
        raw.split(',').map(|symbol| symbol.trim().to_uppercase()).filter(fits).collect();
    symbols.into_iter().take(MAX_SYMBOLS).collect()
}

/// `/api/quotes?symbols=AAPL,BINANCE:BTCUSDT`, from the same cache as the pages. The limit counts
/// symbols, because each of them can cost a request to the quote service.
pub async fn quotes(SignedIn(ctx, user): SignedIn, Query(query): Query<Symbols>) -> Response {
    let symbols = wanted(&query.symbols);
    if symbols.is_empty() {
        return problem(StatusCode::BAD_REQUEST, "no symbols");
    }
    let key = format!("quotes {}", user.id);
    if !ctx.app.limiter.spend(key, symbols.len() as u32, 300, Duration::from_secs(60)) {
        return problem(StatusCode::TOO_MANY_REQUESTS, "too many quotes, try again in a minute");
    }
    let quotes = ctx.app.market.quotes(&symbols).await;
    let quotes: Map<_, _> =
        quotes.into_iter().map(|(symbol, quote)| (symbol, written(&quote))).collect();
    let age = if ctx.app.config.data_mode == DataMode::Realtime { 5 } else { 60 };
    ([(header::CACHE_CONTROL, format!("private, max-age={age}"))], Json(quotes)).into_response()
}

/// A quote as the pages write it, so the script has nothing to format.
fn written(quote: &Quote) -> Value {
    json!({
        "value": quote.price,
        "price": numbers::price(quote.price, "USD"),
        "plain": numbers::amount(quote.price, if quote.price < 1.0 { 4 } else { 2 }),
        "change": quote.change.map(numbers::signed),
        "percent": quote.percent.map(numbers::percent),
        "way": quote.percent.map(|percent| if percent > 0.0 { "up" } else if percent < 0.0 { "down" } else { "" }),
    })
}

#[derive(Deserialize)]
pub struct Search {
    #[serde(default)]
    q: String,
}

/// The palette's results as HTML. The popular stocks when nothing is typed.
pub async fn search(SignedIn(ctx, user): SignedIn, Query(search): Query<Search>) -> Response {
    let query: String = search.q.trim().chars().take(60).collect();
    let hits = if query.is_empty() {
        popular()
    } else {
        if !ctx.app.limiter.allow(format!("search {}", user.id), 60, Duration::from_secs(60)) {
            return too_many(&ctx);
        }
        ctx.app.market.search(&query).await
    };
    html! { @for (at, hit) in hits.iter().enumerate() { (search_hit(hit, at)) } }.into_response()
}

/// What each market is doing now, for the clocks on the home page.
pub async fn markets() -> Response {
    let now = Utc::now();
    let mut clocks: Map<_, _> = MARKETS
        .iter()
        .map(|market| {
            let live = market.now(now);
            let line = format!("{}. {}", live.status, live.next);
            let clock =
                json!({ "open": live.open, "time": live.time, "line": line, "at": live.at });
            (market.id.clone(), clock)
        })
        .collect();
    let (open, line) = new_york_session(now);
    clocks.insert("new-york".into(), json!({ "open": open, "line": line }));
    ([(header::CACHE_CONTROL, "public, max-age=15")], Json(clocks)).into_response()
}

fn too_many(ctx: &Ctx) -> Response {
    (StatusCode::TOO_MANY_REQUESTS, ctx.t("Errors.tooManyAttempts")).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asks_for_each_symbol_once() {
        assert_eq!(
            wanted("msft, aapl,AAPL,,<b>,BINANCE:BTCUSDT"),
            ["AAPL", "BINANCE:BTCUSDT", "MSFT"]
        );
        let many: Vec<String> = (0..80).map(|n| format!("A{n}")).collect();
        assert_eq!(wanted(&many.join(",")).len(), 50);
    }
}
