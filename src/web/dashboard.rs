//! The front page of the app: one market at a glance. Ported from OpenStock's
//! `app/(root)/dashboard/page.tsx`, `IndexPulse`, `PulseTile`, `YahooQuotes` and `MarketSwitcher`.

use super::{
    AppError, SignedIn, add_cookie, cookie, set_cookie,
    shell::{Page, short_symbol},
    ui::{Panel, Widget, change_pill, company_logo, freshness, icon, panel, widget, widget_config},
};
use crate::{
    market::{Daily, Quote},
    markets::{MARKETS, Market, Status, market, market_for_country},
    messages::{Lang, message_key},
    next_path::stock_path,
    numbers::{amount, signed},
    symbols::yahoo_page,
};
use axum::{extract::Query, http::HeaderMap, response::Response};
use chrono::Utc;
use maud::{Markup, html};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::HashMap;

#[derive(Deserialize)]
pub struct Params {
    market: Option<String>,
}

fn market_name(lang: Lang, market: &Market) -> String {
    lang.find(&format!("Markets.names.{}", market.id)).unwrap_or(&market.name).to_owned()
}

fn group_title(lang: Lang, title: &str) -> String {
    lang.find(&format!("Markets.groups.{}", message_key(title))).unwrap_or(title).to_owned()
}

fn symbols_of(market: &Market) -> Vec<(&str, &str)> {
    let mut found: Vec<(&str, &str)> = Vec::new();
    for (symbol, name) in market.groups.iter().flat_map(|group| &group.symbols) {
        if !found.iter().any(|(known, _)| known == symbol) {
            found.push((symbol, name));
        }
    }
    found
}

pub async fn show(
    SignedIn(ctx, user): SignedIn,
    Query(params): Query<Params>,
    headers: HeaderMap,
) -> Result<Response, AppError> {
    let (app, lang) = (&ctx.app, ctx.lang);
    // An explicit choice, then the remembered one, then the market of the user's country.
    let saved = cookie(&headers, "market");
    let market = match params.market.as_deref().or(saved) {
        Some(id) => market(Some(id)),
        None => market_for_country(&user.profile.country),
    };
    let now = Utc::now();
    let status = market.state(now).status;
    let feed = message_key(&market.feed);

    let mut wanted: Vec<String> = market.pulse.iter().map(|tile| tile.symbol.clone()).collect();
    wanted.extend(symbols_of(market).into_iter().map(|(symbol, _)| symbol.to_owned()));
    let native: Vec<String> = market.pulse.iter().filter_map(|tile| tile.finnhub.clone()).collect();
    let (lists, quotes, daily) =
        tokio::join!(Page::load_lists(&ctx, &user), app.market.quotes(&native), async {
            if market.yahoo { app.market.daily(&wanted).await } else { HashMap::new() }
        },);
    let lists = lists?;

    let source = html! {
        p class="section-sub" {
            @if !native.is_empty() {
                (freshness(lang, app.config.data_mode, app.market.has_finnhub(), None))
            } @else if market.yahoo {
                (lang.t("Dashboard.pulseSubYahoo"))
            } @else {
                (lang.f("Dashboard.pulseSubTradingView", &[("feed", feed.as_str().into())]))
            }
        }
    };
    let quotes_box = |class| Panel {
        title: lang.t("Dashboard.quotesTitle"),
        body_class: class,
        ..Panel::default()
    };
    let quotes_widget = || widget("market-quotes", "h-[560px]", market_quotes(lang, market));
    let heatmap = heatmap(lang, market);

    let body = html! {
        header class="page-head ruled" {
            div {
                h1 class="page-title" { (lang.t("Dashboard.title")) " " span class="accent" { (market_name(lang, market)) } }
                p class="page-sub" { (lang.f("Dashboard.sub", &[("status", status.key().into()), ("feed", feed.as_str().into())])) }
            }
        }
        nav aria-label=(lang.t("MarketSwitcher.label")) class="flex gap-1.5 overflow-x-auto pb-1 [scrollbar-width:none]" {
            @for each in MARKETS.iter() {
                @let status = each.state(now).status;
                a href=(format!("/dashboard?market={}", each.id)) aria-current=[(each.id == market.id).then_some("page")]
                    class=(if each.id == market.id { "chip is-active" } else { "chip" }) {
                    span class=(format!("size-1.5 rounded-[1px] {}", if status == Status::Open { "bg-up" } else { "bg-line-strong" }))
                        title=[lang.find(&format!("MarketSwitcher.{}", status.key()))] {}
                    (market_name(lang, each))
                }
            }
        }
        section class="hatch" {
            div class="section-head" {
                h2 class="section-title" { (lang.t("Dashboard.pulseTitle")) }
                (source)
            }
            div class="bento" {
                @for tile in &market.pulse {
                    @if market.yahoo {
                        (yahoo_tile(lang, &tile.symbol, &tile.label, daily.get(&tile.symbol)))
                    } @else if let Some(symbol) = &tile.finnhub {
                        (pulse_tile(lang, symbol, &tile.label, quotes.get(symbol)))
                    } @else {
                        // TradingView's quote tile is a fixed 80px strip, with the full row on phones.
                        div class="bento-tile justify-center p-1 max-sm:col-span-12" {
                            (widget("single-quote", "h-[80px]", widget_config(lang, json!({ "symbol": tile.symbol, "largeChartUrl": "" }))))
                        }
                    }
                }
            }
        }
        div class="flex flex-col gap-4" {
            div class="grid gap-4 xl:grid-cols-[minmax(0,1fr)_minmax(0,2fr)]" {
                @if market.yahoo {
                    (panel(lang.t("Dashboard.moversTitle"), movers(lang, market, &daily)))
                } @else {
                    (panel(lang.t("Dashboard.leadersTitle"), widget("market-overview", "h-[560px]", market_overview(lang, market))))
                }
                @if let Some((name, title, config)) = heatmap.clone() {
                    (Panel { title, body_class: "tv-lighten", ..Panel::default() }
                        .show(Widget { name, config, height: "h-[560px]", expand: Some(lang) }.show()))
                } @else if market.yahoo {
                    (quotes_box("").show(quotes_table(lang, market, &daily)))
                } @else {
                    (quotes_box("tv-fade").show(quotes_widget()))
                }
            }
            div class="grid gap-4 xl:grid-cols-[minmax(0,2fr)_minmax(0,1fr)]" {
                @if heatmap.is_some() { (quotes_box("tv-fade").show(quotes_widget())) }
                // TradingView's timeline carries its own "Top stories" heading.
                (Panel { class: if heatmap.is_some() { "" } else { "xl:col-span-2" }, body_class: "tv-fade", ..Panel::default() }
                    .show(widget("timeline", "h-[560px]", widget_config(lang, json!({ "displayMode": "regular", "feedMode": "market", "market": market.news })))))
            }
        }
    };

    let title = lang.t("Sidebar.overview");
    let mut response = Page { title, user: &user, lists: &lists }.show(&ctx, body);
    if params.market.is_some() {
        add_cookie(&mut response, set_cookie(app, "market", &market.id, 31_536_000));
    }
    Ok(response)
}

// ---- tiles ----

fn tile_head(label: &str, symbol: &str) -> Markup {
    html! {
        div class="bento-head" {
            span class="bento-ico" { (icon("chart-line", "")) }
            span class="truncate" { (label) }
            span class="mono ms-auto text-xs text-faint" { (symbol) }
        }
    }
}

const VALUE: &str = "bento-value self-start text-[length:clamp(20px,15cqi,28px)]";
const TILE_LINK: &str = "bento-tile @container transition-colors hover:bg-hover/60";

fn tile_foot(lang: Lang, change: Option<(Option<f64>, f64)>) -> Markup {
    html! {
        div class="bento-foot" {
            @if let Some((percent, change)) = change {
                (change_pill(percent))
                // A narrow tile keeps the figure and drops the words.
                @let marker = "\u{1}";
                @let words = lang.f("PulseTile.vsPrevClose", &[("change", marker.into())]);
                @let (before, after) = words.split_once(marker).unwrap_or(("", ""));
                span class="truncate tabular-nums @max-[230px]:hidden" { (before) span data-part="change" { (signed(change)) } (after) }
                span class="num truncate text-[12px] @min-[230px]:hidden" data-part="change" { (signed(change)) }
            } @else {
                span { (lang.t("PulseTile.unavailable")) }
            }
        }
    }
}

/// Priced from our own shared quotes, and kept up to date on screen.
fn pulse_tile(lang: Lang, symbol: &str, label: &str, quote: Option<&Quote>) -> Markup {
    html! {
        a href=(stock_path(symbol)) class=(TILE_LINK) data-quote=(symbol) {
            (tile_head(label, short_symbol(symbol)))
            span class=(VALUE) {
                @match quote {
                    Some(quote) => {
                        @let coin = symbol.starts_with("BINANCE:");
                        @if !coin { small { "$" } }
                        span data-part="price" data-plain { (amount(quote.price, if quote.price < 1.0 { 4 } else { 2 })) }
                        @if coin { small { " USDT" } }
                    }
                    None => "—",
                }
            }
            (tile_foot(lang, quote.map(|quote| (quote.percent, quote.change.unwrap_or(0.0)))))
        }
    }
}

/// Tadawul and Warsaw, which TradingView blocks or shows only at the end of the day.
fn yahoo_tile(lang: Lang, symbol: &str, label: &str, quote: Option<&Daily>) -> Markup {
    // Indices are in points, not a currency, and have no page.
    let page = yahoo_page(symbol);
    let body = html! {
        (tile_head(label, symbol.rsplit(':').next().unwrap_or(symbol)))
        p class=(VALUE) {
            @match quote {
                Some(quote) => {
                    @if page.is_some() { small { (quote.currency) "\u{a0}" } }
                    (amount(quote.price, 2))
                }
                None => "—",
            }
        }
        (tile_foot(lang, quote.map(|quote| (Some(quote.percent), quote.change))))
    };
    match page {
        Some(page) => html! { a href=(stock_path(&page)) class=(TILE_LINK) { (body) } },
        None => html! { div class="bento-tile @container" { (body) } },
    }
}

// ---- Yahoo's markets ----

fn quotes_table(lang: Lang, market: &Market, quotes: &HashMap<String, Daily>) -> Markup {
    let currency = quotes.values().next().map(|quote| quote.currency.as_str());
    html! {
        div class="overflow-x-auto" {
            table class="w-full text-[13px]" {
                thead {
                    tr class="kicker" {
                        th class="px-3 py-2 text-start font-medium" { (lang.t("WatchlistTable.headers.company")) }
                        th class="px-3 py-2 text-end font-medium" { (lang.t("WatchlistTable.headers.price")) }
                        th class="px-3 py-2 text-end font-medium max-sm:hidden" { (lang.t("WatchlistTable.headers.change")) }
                        th class="whitespace-nowrap px-3 py-2 text-end font-medium" { (lang.t("YahooQuotes.changePercent")) }
                    }
                }
                @for group in &market.groups {
                    tbody {
                        tr { td colspan="4" class="kicker px-3 pt-3 pb-1" { (group_title(lang, &group.title)) } }
                        @for (symbol, name) in &group.symbols {
                            @let quote = quotes.get(symbol);
                            @let page = yahoo_page(symbol).unwrap_or_else(|| symbol.clone());
                            tr class="border-t border-line/60 transition-colors hover:bg-hover/40" {
                                td class="px-3 py-2" {
                                    a href=(stock_path(&page)) class="flex items-center gap-2.5 font-semibold hover:text-brand-ink" {
                                        (company_logo(&page, name, 20, "rounded-[4px]"))
                                        span { (name) " " span class="mono text-[11.5px] text-faint" { (page) } }
                                    }
                                }
                                td class="num px-3 py-2 text-end font-semibold" { (quote.map_or("—".into(), |q| amount(q.price, 2))) }
                                td class=(format!("num px-3 py-2 text-end max-sm:hidden {}", if quote.is_some_and(|q| q.change < 0.0) { "text-down" } else { "text-up" })) {
                                    (quote.map_or("—".into(), |q| signed(q.change)))
                                }
                                td class="px-3 py-2 text-end" { (change_pill(quote.map(|q| q.percent))) }
                            }
                        }
                    }
                }
            }
            p class="px-3 py-2 text-[11.5px] text-faint" {
                @match currency {
                    Some(currency) => (lang.f("YahooQuotes.source", &[("currency", currency.into())])),
                    None => (lang.t("YahooQuotes.sourceNoCurrency")),
                }
            }
        }
    }
}

/// Today's biggest moves, up or down.
fn movers(lang: Lang, market: &Market, quotes: &HashMap<String, Daily>) -> Markup {
    let mut ranked: Vec<_> = symbols_of(market)
        .into_iter()
        .filter_map(|(symbol, name)| Some((symbol, name, quotes.get(symbol)?.percent)))
        .collect();
    ranked.sort_by(|a, b| b.2.abs().total_cmp(&a.2.abs()));
    ranked.truncate(12);
    let most = ranked.first().map_or(0.01, |(.., percent)| percent.abs().max(0.01));
    if ranked.is_empty() {
        return html! { p class="search-list-indicator" { (lang.t("YahooQuotes.unavailable")) } };
    }
    html! {
        // Stacked above the quotes table, eight are enough; beside it, the rest fill the column.
        ul class="flex flex-col gap-1 p-1 max-xl:[&>li:nth-child(n+9)]:hidden" {
            @for (symbol, name, percent) in ranked {
                @let page = yahoo_page(symbol).unwrap_or_else(|| symbol.to_owned());
                li {
                    a href=(stock_path(&page)) class="flex items-center gap-3 rounded-[6px] px-3 py-2 transition-colors hover:bg-hover/60" {
                        (company_logo(&page, name, 30, ""))
                        span class="min-w-0 flex-1" {
                            span dir="auto" class="block truncate text-[13.5px] font-semibold rtl:text-right" { (name) }
                            span class="mono block text-[11.5px] text-faint" { (symbol.rsplit(':').next().unwrap_or(symbol)) }
                        }
                        span class="relative h-1.5 w-20 overflow-hidden rounded-full bg-hover" {
                            span class=(format!("absolute inset-y-0 rounded-full {}", if percent >= 0.0 { "left-0 bg-up" } else { "right-0 bg-down" }))
                                style=(format!("width:{:.0}%", percent.abs() / most * 100.0)) {}
                        }
                        (change_pill(Some(percent)))
                    }
                }
            }
        }
    }
}

// ---- TradingView's settings ----

fn market_overview(lang: Lang, market: &Market) -> Value {
    let tabs: Vec<Value> = market
        .groups
        .iter()
        .map(|group| {
            let symbols: Vec<_> =
                group.symbols.iter().map(|(s, d)| json!({ "s": s, "d": d })).collect();
            json!({ "title": group_title(lang, &group.title), "symbols": symbols })
        })
        .collect();
    let config = json!({
        "dateRange": "12M",
        "largeChartUrl": "",
        "showFloatingTooltip": true,
        "plotLineColorGrowing": "#47d9bb",
        "plotLineColorFalling": "#47d9bb",
        "gridLineColor": "rgba(240, 243, 250, 0)",
        "scaleFontColor": "#adaba3",
        "belowLineFillColorGrowing": "rgba(71, 217, 187, 0.12)",
        "belowLineFillColorFalling": "rgba(71, 217, 187, 0.12)",
        "belowLineFillColorGrowingBottom": "rgba(71, 217, 187, 0)",
        "belowLineFillColorFallingBottom": "rgba(71, 217, 187, 0)",
        "symbolActiveColor": "rgba(71, 217, 187, 0.08)",
        "tabs": tabs,
        "support_host": "https://www.tradingview.com",
        "showSymbolLogo": true,
        "showChart": true,
    });
    widget_config(lang, config)
}

fn market_quotes(lang: Lang, market: &Market) -> Value {
    let groups: Vec<Value> = market
        .groups
        .iter()
        .map(|group| {
            let symbols: Vec<_> = group
                .symbols
                .iter()
                .map(|(name, d)| json!({ "name": name, "displayName": d }))
                .collect();
            json!({ "name": group_title(lang, &group.title), "symbols": symbols })
        })
        .collect();
    let config = json!({ "largeChartUrl": "", "showSymbolLogo": true, "symbolsGroups": groups });
    widget_config(lang, config)
}

fn heatmap(lang: Lang, market: &Market) -> Option<(&'static str, &'static str, Value)> {
    let config = |more: Value| {
        let mut config = widget_config(lang, more);
        for (key, value) in [
            ("blockColor", json!("change")),
            ("symbolUrl", json!("")),
            ("hasTopBar", json!(false)),
            ("isDataSetEnabled", json!(false)),
            ("isZoomEnabled", json!(true)),
            ("hasSymbolTooltip", json!(true)),
            ("isMonoSize", json!(false)),
        ] {
            config[key] = value;
        }
        config
    };
    match market.heatmap.as_deref()? {
        "stocks" => Some((
            "stock-heatmap",
            lang.t("Dashboard.stockHeatmapTitle"),
            config(json!({
                "dataSource": "SPX500", "blockSize": "market_cap_basic", "grouping": "sector", "exchanges": [],
            })),
        )),
        _ => Some((
            "crypto-coins-heatmap",
            lang.t("Dashboard.cryptoHeatmapTitle"),
            config(json!({ "dataSource": "Crypto", "blockSize": "market_cap_calc" })),
        )),
    }
}
