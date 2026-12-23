//! The market dashboard and the directory of companies.

use super::{
    Ctx, cookie,
    layout::{self, Nav, Page},
    set_cookie, stock_url,
};
use crate::{
    format,
    i18n::m,
    market::{
        Hit, News, Quote, Spark,
        universe::{self, MarketInfo},
    },
    treemap::{self, Tiles},
};
use axum::{
    extract::{Path, Query},
    http::HeaderMap,
    response::{IntoResponse, Redirect, Response},
};
use maud::{Markup, html};
use serde::Deserialize;
use std::{collections::HashMap, sync::Arc};

pub struct View {
    quotes: HashMap<String, Quote>,
    sparks: Arc<Vec<Spark>>,
    news: Arc<Vec<News>>,
}

/// `None` when there are no prices at all. Missing lines or news only leave gaps.
pub async fn load(ctx: &Ctx, market: &MarketInfo) -> Option<View> {
    let indexes: Vec<&str> = market.indexes.iter().map(|(symbol, _)| *symbol).collect();
    let mut symbols = market.symbols();
    for index in &indexes {
        if !symbols.iter().any(|symbol| symbol == index) {
            symbols.push((*index).to_owned());
        }
    }
    let service = &ctx.app.market;
    let index_list = indexes.join(",");
    let (quotes, sparks, news) = tokio::join!(
        service.quotes(&symbols),
        service.day_sparks(&index_list),
        service.news(market.news, 8),
    );
    let quotes =
        quotes.inspect_err(|error| tracing::warn!(%error, market = market.id, "no quotes")).ok()?;
    Some(View { quotes, sparks: sparks.unwrap_or_default(), news: news.unwrap_or_default() })
}

/// "Open until 16:00, New York time"
fn session_line(ctx: &Ctx, market: &MarketInfo, view: &View) -> Markup {
    if market.always_open {
        return html! { span class="session open" { (ctx.t(m::OPEN_ALWAYS)) } };
    }
    let first = market.indexes[0].0;
    let Some(spark) = view.sparks.iter().find(|spark| spark.symbol == first) else {
        return html! {};
    };
    let Some((start, end)) = spark.session else {
        return html! {};
    };
    let now = crate::db::now();
    let (open, text, time) = match now {
        _ if now < start => (false, m::OPENS_AT, start),
        _ if now < end => (true, m::OPEN_UNTIL, end),
        _ => (false, m::CLOSED_SINCE, end),
    };
    let line = ctx
        .t(text)
        .replace("{time}", &format::clock(&spark.timezone, time))
        .replace("{city}", &format::city(&spark.timezone));
    html! { span class={ "session" @if open { " open" } } { (line) } }
}

pub fn index_strip(ctx: &Ctx, market: &MarketInfo, view: &View) -> Markup {
    html! {
        div class="indexes" {
            @for (symbol, name) in market.indexes {
                @if let Some(quote) = view.quotes.get(*symbol) {
                    a href=(stock_url(symbol)) {
                        span class="name" { (name) }
                        span class="value" { (layout::price(ctx.lang, quote)) }
                        (layout::percent(ctx.lang, quote))
                        @if let Some(spark) = view.sparks.iter().find(|s| s.symbol == *symbol) { (layout::sparkline(spark, quote)) }
                    }
                }
            }
        }
    }
}

pub fn heatmap(ctx: &Ctx, market: &MarketInfo, view: &View) -> Markup {
    let groups: Vec<Tiles> = market
        .groups
        .iter()
        .map(|group| Tiles {
            name: group.name.map(|name| ctx.t(name)),
            quotes: group.symbols.iter().filter_map(|s| view.quotes.get(*s)).collect(),
        })
        .collect();
    let label = ctx.t(m::HEATMAP_LABEL).replace("{}", ctx.t(market.name));
    // Two shapes of the same map, because text in a scaled-down one would be unreadable.
    let draw =
        |size, class| treemap::render(ctx.lang, &groups, size, market.full_scale, &label, class);
    let end = format::number(ctx.lang, market.full_scale, 0);
    html! {
        figure class="heatmap" {
            (draw((1240.0, 560.0), "wide"))
            (draw((390.0, 640.0), "tall"))
            figcaption {
                span { (ctx.t(m::HEATMAP_NOTE)) }
                span class="scale n" aria-hidden="true" {
                    "\u{2212}" (end) "%"
                    @for class in ["heatd4", "heatd3", "heatd2", "heatd1", "heat0", "heatu1", "heatu2", "heatu3", "heatu4"] {
                        svg { rect class=(class) width="100%" height="100%" {} }
                    }
                    "+" (end) "%"
                }
            }
        }
    }
}

fn movers(ctx: &Ctx, title: &str, quotes: &[&Quote]) -> Markup {
    html! {
        div {
            h3 { (title) }
            @if quotes.is_empty() { p class="dim" { (ctx.t(m::NOBODY)) } }
            ol class="movers" {
                @for quote in quotes {
                    li {
                        a href=(stock_url(&quote.symbol)) { (quote.name) }
                        (layout::percent(ctx.lang, quote))
                    }
                }
            }
        }
    }
}

/// Goes to the market looked at last.
pub async fn current(headers: HeaderMap) -> Redirect {
    let id = cookie(&headers, "market").and_then(universe::market).map_or("us", |market| market.id);
    Redirect::to(&format!("/markets/{id}"))
}

pub async fn show(ctx: Ctx, Path(id): Path<String>) -> Response {
    let Some(market) = universe::market(&id) else {
        return layout::not_found(ctx).await;
    };
    let Some(view) = load(&ctx, market).await else {
        return layout::feed_down(&ctx);
    };
    let t = |message| ctx.t(message);

    let mut rows: Vec<&Quote> = market
        .groups
        .iter()
        .flat_map(|group| &group.symbols)
        .filter_map(|symbol| view.quotes.get(*symbol))
        .collect();
    let mut by_move = rows.clone();
    by_move.sort_by(|a, b| b.change_pct.total_cmp(&a.change_pct));
    let gainers: Vec<&Quote> =
        by_move.iter().filter(|q| q.change_pct > 0.0).take(5).copied().collect();
    let losers: Vec<&Quote> =
        by_move.iter().rev().filter(|q| q.change_pct < 0.0).take(5).copied().collect();
    rows.sort_by(|a, b| b.market_cap.unwrap_or(0.0).total_cmp(&a.market_cap.unwrap_or(0.0)));
    let has_caps = rows.iter().any(|q| q.market_cap.is_some());
    let has_volume = rows.iter().any(|q| q.volume.is_some());

    let body = html! {
        nav class="market-links" aria-label=(t(m::MARKETS)) {
            @for other in universe::MARKETS.iter() {
                a href=(format!("/markets/{}", other.id)) aria-current=[(other.id == market.id).then_some("page")] { (t(other.name)) }
            }
        }
        div class="page-head" {
            h1 { (t(market.name)) }
            (session_line(&ctx, market, &view))
        }
        (index_strip(&ctx, market, &view))
        (heatmap(&ctx, market, &view))
        div class="columns" {
            section {
                h2 { (t(m::QUOTES)) }
                div class="scroll" tabindex="0" role="region" aria-label=(t(m::QUOTES)) {
                    table data-sortable {
                        thead { tr {
                            th scope="col" { (t(m::NAME)) }
                            th scope="col" class="num" { (t(m::PRICE)) }
                            th scope="col" class="num" { (t(m::DAY)) }
                            @if has_caps { th scope="col" class="num cap" aria-sort="descending" { (t(m::MARKET_CAP)) } }
                            @if has_volume { th scope="col" class="num wide-only" { (t(m::VOLUME)) } }
                        } }
                        tbody {
                            @for quote in &rows {
                                tr {
                                    td data-v=(quote.name) {
                                        a class="who-cell" href=(stock_url(&quote.symbol)) {
                                            span { (quote.name) }
                                            small dir="ltr" { (quote.symbol) }
                                        }
                                    }
                                    td class="num" data-v=(quote.price) { (layout::price(ctx.lang, quote)) }
                                    td class="num" data-v=(quote.change_pct) { (layout::percent(ctx.lang, quote)) }
                                    @if has_caps { td class="num cap" data-v=(quote.market_cap.unwrap_or(0.0)) { bdi { @if let Some(cap) = quote.market_cap { (format::compact(ctx.lang, cap)) } } } }
                                    @if has_volume { td class="num wide-only" data-v=(quote.volume.unwrap_or(0.0)) { bdi { @if let Some(volume) = quote.volume { (format::compact(ctx.lang, volume)) } } } }
                                }
                            }
                        }
                    }
                }
            }
            aside {
                section class="pair" {
                    h2 class="sr" { (t(m::MOVERS)) }
                    (movers(&ctx, t(m::GAINERS), &gainers))
                    (movers(&ctx, t(m::LOSERS), &losers))
                }
                @if !view.news.is_empty() {
                    section {
                        h2 { (t(m::NEWS)) }
                        (layout::news_list(ctx.lang, &view.news))
                    }
                }
            }
        }
    };
    (
        [set_cookie(&ctx.app, "market", market.id, 31_536_000, true)],
        Page::new(t(market.name), Nav::Markets).render(&ctx, body),
    )
        .into_response()
}

#[derive(Deserialize)]
pub struct CompanyQuery {
    q: Option<String>,
}

pub async fn companies(ctx: Ctx, Query(query): Query<CompanyQuery>) -> Response {
    let q = query.q.unwrap_or_default().trim().to_lowercase();
    let found: Vec<_> = universe::US_COMPANIES
        .iter()
        .filter(|company| {
            q.is_empty()
                || company.symbol.to_lowercase().starts_with(&q)
                || company.name.to_lowercase().contains(&q)
        })
        .collect();
    // Without scripts this page is the search, so look beyond the directory too.
    let mut elsewhere: Vec<Hit> = vec![];
    if !q.is_empty() {
        let q: String = q.chars().take(60).collect();
        let hits = ctx.app.market.search(&q).await.unwrap_or_default();
        elsewhere
            .extend(hits.iter().filter(|h| universe::us_company(&h.symbol).is_none()).cloned());
    }
    let mut letters: Vec<(char, Vec<_>)> = Vec::new();
    for company in &found {
        let letter = company.symbol.chars().next().unwrap_or('?');
        match letters.last_mut() {
            Some((last, group)) if *last == letter => group.push(company),
            _ => letters.push((letter, vec![company])),
        }
    }
    let t = |message| ctx.t(message);
    let count = format::number(ctx.lang, universe::US_COMPANIES.len() as f64, 0);
    let intro = t(m::COMPANIES_TEXT).replace("{}", &count);
    let body = html! {
        div class="page-head" { h1 { (t(m::COMPANIES)) } }
        p class="lead" { (intro) }
        form class="filter" method="get" action="/companies" role="search" {
            input type="search" name="q" value=(q) aria-label=(t(m::FILTER)) placeholder=(t(m::FILTER)) maxlength="60";
            button type="submit" class="button" { (t(m::SEARCH)) }
        }
        @if q.is_empty() {
            nav class="letters" aria-label=(t(m::BY_LETTER)) dir="ltr" {
                @for (letter, _) in &letters { a href=(format!("#{letter}")) { (letter) } }
            }
        }
        @if found.is_empty() && elsewhere.is_empty() {
            p { (t(m::NO_RESULTS)) }
        }
        div class="directory" dir="ltr" {
            @for (letter, group) in &letters {
                section id=(letter) {
                    h2 { (letter) }
                    ul { @for company in group { li { a href=(stock_url(company.symbol)) { b { (company.symbol) } " " (company.name) } } } }
                }
            }
            @if !elsewhere.is_empty() {
                section {
                    h2 dir=(ctx.lang.dir()) { (t(m::ELSEWHERE)) }
                    ul { @for hit in &elsewhere { li { a href=(stock_url(&hit.symbol)) { b { (hit.symbol) } " " (hit.name) small class="dim" { (hit.exchange) } } } } }
                }
            }
        }
    };
    let page = Page { description: Some(&intro), ..Page::new(t(m::COMPANIES), Nav::Companies) };
    page.render(&ctx, body).into_response()
}
