//! One symbol: price, chart, company, news. Ported from OpenStock's
//! `app/(root)/stocks/[symbol]/page.tsx` and `components/stocks/`.

use super::{
    AppError, Ctx, SignedIn,
    shell::{Page, short_symbol, starred},
    site,
    ui::{
        Panel, Widget, back, change_pill, company_logo, empty_state, freshness, icon, widget,
        widget_config,
    },
    watchlist::alert_dialog,
};
use crate::{
    market::{Article, Company, Daily, Quote, adanos, alphai::Story, edgar, edgar::Filing},
    markets::has_finnhub_quotes,
    messages::Lang,
    next_path::stock_path,
    numbers::{self, fixed, price},
    symbols::{from_tradingview, has_chart, qualify, to_tradingview, to_yahoo, tradingview_url},
    tickers::{self, Ticker, index_label},
};
use axum::{
    extract::{Path, Query},
    response::{Redirect, Response},
};
use maud::{Markup, html};
use serde::Deserialize;
use serde_json::json;
use std::{sync::Arc, time::Duration};

/// How long the page waits for facts, sentiment and scored news. A late answer is kept for the next
/// visit.
const EXTRAS: Duration = Duration::from_secs(4);

async fn in_time<T>(answer: impl Future<Output = Option<T>>) -> Option<T> {
    tokio::time::timeout(EXTRAS, answer).await.ok().flatten()
}

#[derive(Deserialize)]
pub struct Clicked {
    #[serde(default)]
    tvwidgetsymbol: String,
}

/// A click on a symbol inside a TradingView box lands here and goes on to our own page.
pub async fn open(Query(clicked): Query<Clicked>) -> Redirect {
    let symbol = from_tradingview(&clicked.tvwidgetsymbol);
    Redirect::temporary(&symbol.map_or_else(|| "/dashboard".into(), |symbol| stock_path(&symbol)))
}

fn is_symbol(symbol: &str) -> bool {
    (1..=41).contains(&symbol.len())
        && symbol.starts_with(|c: char| c.is_ascii_alphanumeric())
        && symbol.chars().all(|c| c.is_ascii_alphanumeric() || ".:&_-".contains(c))
}

pub async fn show(
    SignedIn(ctx, user): SignedIn,
    Path(raw): Path<String>,
) -> Result<Response, AppError> {
    let symbol = raw.to_uppercase();
    if !is_symbol(&symbol) {
        return Ok(site::not_found(ctx).await);
    }
    let (market, lang) = (&ctx.app.market, ctx.lang);
    let tradingview = to_tradingview(&symbol);
    let ticker = tickers::find(&symbol).filter(|ticker| !ticker.cik.is_empty());
    let coin = symbol.starts_with("BINANCE:");
    let priced = has_finnhub_quotes(&symbol);

    let alone = [symbol.clone()];
    let (lists, quote, daily, exchange, facts, sentiment, stories) = tokio::join!(
        Page::load_lists(&ctx, &user),
        async { if priced { market.quote(&symbol).await } else { None } },
        market.daily(&alone),
        in_time(market.exchange(&symbol)),
        in_time(async { market.facts(&ticker?.cik).await }),
        in_time(market.sentiment(&symbol)),
        in_time(market.stories(&symbol)),
    );
    let lists = lists?;
    let company = market.company(&symbol, quote.as_ref().map(|quote| quote.price)).await;
    let watched = starred(&lists).iter().any(|(each, _)| *each == symbol);
    let qualified = qualify(&tradingview, exchange.as_deref());
    let boxed = |name, height, config| {
        Panel { body_class: "overflow-hidden", ..Panel::default() }.show(widget(
            name,
            height,
            widget_config(lang, config),
        ))
    };

    let body = html! {
        @if priced {
            (header(&ctx, &symbol, quote.as_ref(), &company, watched))
        } @else {
            (plain_header(&ctx, &symbol, &tradingview, daily.get(&symbol), watched))
        }
        // The chart with the company's facts beside it, then the reading.
        div class=(if ticker.is_some() { "grid gap-4 xl:grid-cols-[320px_minmax(0,1fr)]" } else { "contents" }) {
            @if has_chart(&tradingview) { (chart(lang, &tradingview)) } @else { (no_chart(lang, &tradingview)) }
            @if let Some(ticker) = ticker { (company_facts(lang, ticker, facts.as_ref(), market.has_facts())) }
        }
        div class="flex flex-wrap gap-4 *:min-w-0 *:flex-[1_1_340px]" {
            // TradingView answers a bare US ticker with "Permission denied" here: no box is better.
            @if qualified.contains(':') {
                (boxed("technical-analysis", "h-[440px]", json!({ "symbol": qualified, "interval": "1h", "largeChartUrl": "" })))
            }
            (Panel { body_class: "tv-fade", ..Panel::default() }
                .show(widget("symbol-profile", "h-[440px]", widget_config(lang, json!({ "symbol": tradingview })))))
            // It has headlines for the large US companies and for coins only.
            @if (ticker.is_some() || coin) && qualified.contains(':') {
                (boxed("timeline", "h-[440px]", json!({ "feedMode": "symbol", "symbol": qualified, "displayMode": "regular" })))
            }
        }
        div class="flex flex-wrap items-start gap-4 empty:hidden *:min-w-0 *:flex-[1_1_440px]" {
            @if let Some(sentiment) = &sentiment { (sentiment_card(lang, sentiment)) }
            @if let Some(stories) = stories.filter(|stories| !stories.is_empty()) { (scored_news(lang, &symbol, &stories)) }
        }
        // Coins and funds file no statements: TradingView would show a page of dashes.
        @if !coin && (!priced || company.is_company) {
            (Panel { body_class: "overflow-hidden fin-tv", ..Panel::default() }
                .show(widget("financials", "h-[940px]", widget_config(lang, json!({ "symbol": tradingview, "displayMode": "regular", "largeChartUrl": "" })))))
        }
        @if let Some(ticker) = tickers::find(&symbol) { (more_in_sector(lang, ticker)) }
        @if priced { (alert_dialog(&ctx)) }
    };
    Ok(Page { title: short_symbol(&symbol), user: &user, lists: &lists }.show(&ctx, body))
}

// ---- header ----

/// Adds to or removes from the starred list.
pub fn watch_button(ctx: &Ctx, symbol: &str, company: &str, watched: bool, small: bool) -> Markup {
    let action = if watched { "/watchlist/remove" } else { "/watchlist/add" };
    let label = if watched { "WatchlistButton.removeLabel" } else { "WatchlistButton.addLabel" };
    let label = ctx.f(label, &[("symbol", symbol.into())]);
    let class = match (small, watched) {
        (true, true) => "icon-btn is-on",
        (true, false) => "icon-btn",
        (false, true) => "btn btn-ghost is-on",
        (false, false) => "btn btn-ghost",
    };
    html! {
        form method="post" action=(action) data-quiet class="contents" {
            (back(&ctx.here))
            input type="hidden" name="symbol" value=(symbol);
            input type="hidden" name="company" value=(company);
            button type="submit" class=(class) aria-pressed=(watched) title=[small.then_some(&label)] aria-label=[small.then_some(&label)] {
                (icon("star", if watched { "fill-current" } else { "" }))
                @if !small { (ctx.t(if watched { "WatchlistButton.watching" } else { "WatchlistButton.watch" })) }
            }
        }
    }
}

fn header(
    ctx: &Ctx,
    symbol: &str,
    quote: Option<&Quote>,
    company: &Company,
    watched: bool,
) -> Markup {
    let lang = ctx.lang;
    // US listings are quoted in dollars, whatever the company reports in.
    let money = |value: Option<f64>| match value.filter(|value| *value > 0.0) {
        Some(value) => price(value, "USD"),
        None => "—".into(),
    };
    let or_dash = |text: Option<String>| text.unwrap_or_else(|| "—".into());
    let known = tickers::find(symbol).map(|ticker| ticker.name.as_str());
    let name = company.name.as_deref().or(known).unwrap_or(symbol);
    let ratios = &company.ratios;
    let range =
        quote.and_then(|quote| Some((quote.low?, quote.high?))).filter(|(low, _)| *low > 0.0);
    let mut stats = vec![
        ("StockHeader.open", "calendar-clock", money(quote.and_then(|quote| quote.open))),
        (
            "StockHeader.dayRange",
            "move-vertical",
            or_dash(
                range.map(|(low, high)| format!("{} – {}", money(Some(low)), money(Some(high)))),
            ),
        ),
        ("StockHeader.prevClose", "gauge", money(quote.and_then(|quote| quote.previous_close))),
    ];
    if company.is_company {
        stats.extend([
            (
                "StockHeader.marketCap",
                "landmark",
                or_dash(company.market_cap.and_then(numbers::market_cap)),
            ),
            ("StockHeader.eps", "coins", or_dash(ratios.eps.map(|eps| price(eps, "USD")))),
            ("StockHeader.pe", "scale", or_dash(ratios.pe.map(|pe| fixed(pe, 1)))),
            (
                "StockHeader.dividendYield",
                "percent",
                or_dash(ratios.dividend_yield.map(|y| format!("{}%", fixed(y, 2)))),
            ),
            (
                "StockHeader.nextEarnings",
                "calendar-days",
                or_dash(company.next_earnings.map(|day| numbers::short_date(lang, day))),
            ),
        ]);
    }
    let about: Vec<&str> =
        [company.exchange.as_deref(), company.industry.as_deref()].into_iter().flatten().collect();
    let (mode, finnhub) = (ctx.app.config.data_mode, ctx.app.market.has_finnhub());
    html! {
        section class="hatch" {
            div class="card flex flex-wrap items-center gap-x-8 gap-y-3 px-4 py-3.5" {
                div class="flex min-w-0 flex-1 basis-64 items-center gap-3" {
                    (company_logo(symbol, name, 40, ""))
                    div class="min-w-0" {
                        h1 dir="auto" class="page-title truncate text-[20px] rtl:text-right" {
                            (name) @if name != symbol { " " span class="accent" { (short_symbol(symbol)) } }
                        }
                        p class="truncate text-[12.5px] text-faint" { (about.join(" · ")) }
                    }
                }
                div class="flex items-end gap-3" data-quote=(symbol) {
                    span class="bento-value px-1 text-[32px]" data-part="price" { (money(quote.map(|quote| quote.price))) }
                    div class="flex flex-col items-start gap-1 pb-0.5" {
                        span class="flex items-center gap-2" {
                            (change_pill(quote.and_then(|quote| quote.percent)))
                            span class="num text-[12px] text-faint" data-part="change" { (quote.and_then(|quote| quote.change).map(numbers::signed).unwrap_or_default()) }
                        }
                        (freshness(lang, mode, finnhub, quote))
                    }
                }
                div class="flex flex-wrap items-center gap-2" {
                    div class="contents" data-region="watch" { (watch_button(ctx, symbol, name, watched, false)) }
                    button type="button" class="btn btn-primary" data-alert=(symbol) data-price=[quote.map(|quote| quote.price)] { (icon("bell", "")) " " (lang.t("StockHeader.setAlert")) }
                }
            }
            // Coins and funds have no company figures: those tiles are left out, not filled with dashes.
            dl class=(if company.is_company { "stat-grid mt-1 is-company" } else { "stat-grid mt-1" }) {
                @for (label, name, value) in stats {
                    div class="bento-tile" {
                        dt class="bento-head" { span class="bento-ico" { (icon(name, "")) } (lang.t(label)) }
                        dd class="num" { (value) }
                    }
                }
            }
        }
    }
}

/// Everything our quote services can't price, so TradingView's panel stands in. It blocks Tadawul
/// and has Warsaw at the end of the day only, so those show Yahoo's delayed price instead.
fn plain_header(
    ctx: &Ctx,
    symbol: &str,
    tradingview: &str,
    quote: Option<&Daily>,
    watched: bool,
) -> Markup {
    let lang = ctx.lang;
    let from_yahoo = to_yahoo(symbol).is_some();
    let hide_panel = quote.is_some() || (from_yahoo && !has_chart(tradingview));
    let source =
        if from_yahoo { "StockHeader.quoteViaYahoo" } else { "StockHeader.quoteViaTradingView" };
    let name = quote.map(|quote| quote.name.as_str()).filter(|name| !name.is_empty());
    html! {
        section class="hatch" {
            div class="card flex flex-wrap items-center justify-between gap-x-6 gap-y-3 px-4 py-3.5" {
                div class="flex min-w-0 items-center gap-3" {
                    (company_logo(symbol, name.unwrap_or(symbol), 40, ""))
                    div class="min-w-0" {
                        h1 class="page-title truncate text-[20px]" {
                            @if let Some(name) = name { (name) " " span class="accent" { (symbol) } } @else { (short_symbol(symbol)) }
                        }
                        p class="truncate text-[12.5px] text-faint" { (tradingview.split(':').next().unwrap_or_default()) " · " (lang.t(source)) }
                    }
                }
                @if let Some(quote) = quote {
                    div class="flex items-center gap-3 lg:ms-auto" {
                        p class="bento-value text-[30px]" { (price(quote.price, &quote.currency)) }
                        (change_pill(Some(quote.percent)))
                    }
                }
                div class="flex flex-wrap items-center gap-2" {
                    div class="contents" data-region="watch" { (watch_button(ctx, symbol, name.unwrap_or(symbol), watched, false)) }
                    span class="inline-flex h-[34px] items-center gap-1.5 rounded-[6px] px-3 text-[12.5px] text-faint shadow-[inset_0_0_0_1px_var(--line)]" title=(lang.t("StockHeader.alertsHint")) {
                        (icon("bell", "size-3.5")) " " (lang.t("StockHeader.alertsScope"))
                    }
                }
            }
            @if !hide_panel {
                div class="card mt-1 overflow-hidden" { (widget("symbol-info", "h-[180px]", widget_config(lang, json!({ "symbol": tradingview })))) }
            }
        }
    }
}

// ---- chart ----

/// The free embed can't save indicators added inside it, so the ones picked here are kept in the
/// browser and passed in on every chart.
const INDICATORS: [(&str, &str); 8] = [
    ("STD;SMA", "StockChart.indicators.sma"),
    ("STD;EMA", "StockChart.indicators.ema"),
    ("STD;Bollinger_Bands", "StockChart.indicators.bollingerBands"),
    ("STD;VWAP", "StockChart.indicators.vwap"),
    ("STD;RSI", "StockChart.indicators.rsi"),
    ("STD;MACD", "StockChart.indicators.macd"),
    ("STD;Stochastic", "StockChart.indicators.stochastic"),
    ("STD;Average_True_Range", "StockChart.indicators.atr"),
];

/// Our ranges, each with the bars TradingView gives it.
const FRAMES: [(&str, &str, &str); 6] = [
    ("1D", "5", "1D"),
    ("5D", "30", "5D"),
    ("1M", "60", "1M"),
    ("3M", "60", "3M"),
    ("1Y", "D", "12M"),
    ("5Y", "W", "60M"),
];

/// Daily bars, so the chart's own change is the day's, as in the price above it.
const FIRST_FRAME: &str = "1Y";

/// Exchanges TradingView serves at the end of the day only: ranges under a year use hourly bars and
/// show "Only D, W, M intervals". OpenStock checked each on a live embed on 2026-12-20.
const END_OF_DAY: [&str; 11] =
    ["GPW", "BSE", "XETR", "FWB", "MIL", "SIX", "VIE", "PSECZ", "IDX", "SSE", "SZSE"];

fn chart(lang: Lang, tradingview: &str) -> Markup {
    let exchange = tradingview.split(':').next().unwrap_or_default();
    let daily_only = END_OF_DAY.contains(&exchange);
    let frames = FRAMES.iter().filter(|(id, ..)| !daily_only || matches!(*id, "1Y" | "5Y"));
    let controls = html! {
        div class="flex min-w-0 items-center justify-end gap-1.5 max-sm:w-full max-sm:justify-between" {
            div class="seg" role="group" aria-label=(lang.t("StockChart.timeframe")) {
                @for (id, interval, range) in frames {
                    button type="button" class="num" data-interval=(interval) data-range=(range) aria-pressed=(*id == FIRST_FRAME) { (id) }
                }
            }
            button type="button" popovertarget="indicators" id="indicators-button" class="btn btn-ghost h-[30px] px-2.5 text-[13px] max-sm:px-2" {
                (icon("sliders-horizontal", "")) " " span class="max-sm:sr-only" { (lang.t("StockChart.indicatorsButton")) }
                span class="num text-[12px]" data-count {}
            }
            div popover id="indicators" data-slot="dropdown-menu-content" class="menu w-56 rounded-md border p-1 shadow-md" {
                p class="px-2 py-1.5 text-[12px] text-faint" { (lang.t("StockChart.keptNote")) }
                @for (id, label) in INDICATORS {
                    label class="menu-item" {
                        input type="checkbox" value=(id) class="peer sr-only";
                        (icon("check", "size-4 opacity-0 peer-checked:opacity-100"))
                        (lang.t(label))
                    }
                }
            }
        }
    };
    let config = json!({
        "symbol": tradingview,
        "theme": "dark",
        "style": 1,
        "interval": "D",
        "range": "12M",
        "timezone": "exchange",
        "locale": super::ui::tradingview_locale(lang),
        "allow_symbol_change": false,
        "calendar": false,
        "hotlist": false,
        "hide_side_toolbar": false,
        "hide_top_toolbar": false,
        "hide_legend": false,
        "hide_volume": false,
        "save_image": false,
        "withdateranges": false,
        "backgroundColor": "#1f1e1a",
        "gridColor": "rgba(239, 238, 234, 0.06)",
        "watchlist": [],
        "compareSymbols": [],
        "studies": [],
    });
    Panel {
        title: lang.t("StockChart.title"),
        action: Some(controls),
        body_class: "tv-lighten overflow-hidden",
        ..Panel::default()
    }
    .show(Widget { name: "advanced-chart", config, height: "h-[600px]", expand: Some(lang) }.show())
}

/// TradingView refuses this exchange's chart in embeds; say so instead of showing its error.
fn no_chart(lang: Lang, tradingview: &str) -> Markup {
    let exchange = tradingview.split(':').next().unwrap_or_default();
    let text = lang.f("StockPage.chartUnavailableBody", &[("exchange", exchange.into())]);
    let link = html! {
        a href=(tradingview_url(tradingview)) target="_blank" rel="noopener noreferrer" class="btn btn-ghost mt-2" { (lang.t("StockPage.openOnTradingView")) }
    };
    Panel {
        title: lang.t("StockPage.chartTitle"),
        sub: Some(html! { (lang.t("StockPage.chartUnavailableSub")) }),
        ..Panel::default()
    }
    .show(empty_state(
        "chart-candlestick",
        lang.t("StockPage.chartUnavailableTitle"),
        &text,
        "py-14",
        link,
    ))
}

// ---- company ----

fn company_facts(
    lang: Lang,
    ticker: &Ticker,
    company: Option<&edgar::Company>,
    asked: bool,
) -> Markup {
    let none = || html! { (lang.t("StockSections.none")) };
    let text = |text: &str| {
        if text.is_empty() {
            none()
        } else {
            html! { (text) }
        }
    };
    let report = |filing: Option<&Filing>| match filing {
        None => none(),
        Some(filing) => html! {
            a href=(filing.url) target="_blank" rel="noopener noreferrer" class="underline decoration-[var(--os-line-strong)] underline-offset-4 hover:decoration-current" {
                bdi { (filing.form) } ", " bdi { (filing.filed.parse().map_or_else(|_| filing.filed.clone(), |day| numbers::long_date(lang, day))) }
            }
        },
    };
    let indexes: Vec<&str> = ticker.indexes.iter().map(|id| index_label(id)).collect();
    let mut facts = vec![
        ("StockSections.sector", text(&ticker.sector)),
        ("StockSections.industry", text(&ticker.sub_industry)),
        ("StockSections.index", text(&indexes.join(", "))),
    ];
    if let Some(company) = company {
        let year_end =
            company.fiscal_year_end.map(|(month, day)| numbers::month_day(lang, month, day));
        let code: Vec<&str> = [company.sic.as_str(), company.sic_description.as_str()]
            .into_iter()
            .filter(|text| !text.is_empty())
            .collect();
        facts.extend([
            ("StockSections.annual", report(company.annual.as_ref())),
            ("StockSections.quarterly", report(company.quarterly.as_ref())),
            ("StockSections.fiscalYear", text(&year_end.unwrap_or_default())),
            ("StockSections.incorporated", text(&company.state)),
            ("StockSections.industryCode", text(&code.join(", "))),
        ]);
    }
    facts.push(("StockSections.cik", text(&ticker.cik)));
    let filings = html! {
        a href=(edgar::browse_url(&ticker.cik)) target="_blank" rel="noopener noreferrer" class="btn btn-ghost h-[30px] shrink-0 px-2.5 text-[13px]" { (lang.t("StockSections.allFilings")) }
    };
    Panel {
        title: lang.t("StockSections.factsTitle"),
        action: Some(filings),
        class: "flex flex-col xl:order-first",
        body_class: "flex flex-1 flex-col overflow-hidden",
        ..Panel::default()
    }
    .show(html! {
        dl class="flex flex-1 flex-col divide-y divide-[var(--os-line)]" {
            @for (name, value) in facts {
                // With all nine rows they share the chart's height. Without the SEC's five they'd be too tall.
                div class={ "flex items-center justify-between gap-4 px-4 py-2.5 text-[13px]" @if company.is_some() { " flex-1" } } {
                    dt class="shrink-0 text-muted-foreground" { (lang.t(name)) }
                    dd class="text-end text-foreground [overflow-wrap:anywhere]" { bdi { (value) } }
                }
            }
        }
        @if asked && company.is_none() {
            p class="border-t border-[var(--os-line)] px-4 py-3 text-[13px] text-faint" { (lang.t("StockSections.edgarDown")) }
        }
    })
}

fn more_in_sector(lang: Lang, ticker: &Ticker) -> Markup {
    Panel {
        title: lang.t("StockSections.moreTitle"),
        sub: Some(html! { (ticker.sector) }),
        body_class: "overflow-hidden",
        ..Panel::default()
    }
    .show(html! {
        ul class="grid grid-cols-2 gap-px bg-[var(--os-line)] lg:grid-cols-4" {
            @for peer in ticker.related(8) {
                li class="bg-card" {
                    a href=(stock_path(&peer.symbol)) class="flex h-full items-center gap-3 p-4 transition-colors hover:bg-hover focus-visible:-outline-offset-2" {
                        (company_logo(&peer.symbol, &peer.name, 32, ""))
                        span class="min-w-0" {
                            span class="block text-[15px] font-medium leading-5" { bdi { (peer.name) } }
                            span class="num text-[13px] text-faint" { (peer.symbol) }
                        }
                    }
                }
            }
        }
    })
}

// ---- opinions ----

fn sentiment_card(lang: Lang, found: &adanos::Sentiment) -> Markup {
    let score = |value: Option<f64>, unit: &str| {
        value.map_or_else(|| "—".into(), |value| format!("{}{unit}", fixed(value, 1)))
    };
    let sources = found.sources.len() as i64;
    let summary = [
        (lang.t("StockSentiment.avgBuzz"), score(Some(found.buzz), "/100")),
        (lang.t("StockSentiment.bullishAvg"), score(found.bullish, "%")),
        (
            lang.t("StockSentiment.coverage"),
            lang.f(
                "StockSentiment.coverageValue",
                &[("count", sources.into()), ("total", 4i64.into())],
            ),
        ),
    ];
    let alignment = match found.alignment {
        "bullishAlignment" => "text-up",
        "bearishAlignment" | "wideDivergence" => "text-down",
        "mixed" => "text-warn",
        _ => "text-muted-foreground",
    };
    let words =
        lang.find(&format!("StockSentiment.alignment.{}", found.alignment)).unwrap_or_default();
    let row = |source: &adanos::Insight| {
        let polymarket = source.source == adanos::Source::Polymarket;
        let metric = if polymarket {
            "StockSentiment.metric.trades"
        } else {
            "StockSentiment.metric.mentions"
        };
        let label = match source.source {
            adanos::Source::News => lang.t("StockSentiment.newsSource"),
            other => other.label(),
        };
        let pill = match (source.bullish, source.trend) {
            (Some(bullish), _) => {
                lang.f("StockSentiment.bullPct", &[("pct", fixed(bullish, 0).into())])
            }
            (None, Some(trend)) => {
                lang.find(&format!("StockSentiment.trend.{trend}")).unwrap_or(trend).to_owned()
            }
            (None, None) => lang.t("StockSentiment.noTrend").to_owned(),
        };
        let direction = match source.trend {
            Some("rising") => "is-up",
            Some("falling") => "is-down",
            _ => "",
        };
        html! {
            li class="grid grid-cols-[minmax(0,1fr)_auto_auto] items-center gap-3 px-3 py-2.5" {
                div class="min-w-0" {
                    p class="truncate font-semibold text-foreground" { (label) }
                    p class="num truncate text-[12px] text-faint" {
                        (lang.f(metric, &[("value", numbers::compact(source.count).into()), ("count", source.count.into())]))
                    }
                }
                div class="num text-end text-[12.5px]" {
                    p class="font-semibold text-foreground" { (fixed(source.buzz, 1)) }
                    p class="text-faint" { (lang.t("StockSentiment.buzz")) }
                }
                span class=(format!("pill w-[74px] justify-center capitalize {direction}")) { (pill) }
            }
        }
    };
    Panel {
        title: lang.t("StockPage.sentimentTitle"),
        sub: Some(html! { (lang.t("StockPage.sentimentSub")) }),
        body_class: "overflow-hidden",
        ..Panel::default()
    }
    .show(html! {
        div class="flex flex-col" {
            div class="grid grid-cols-3 gap-2 p-3" {
                @for (label, value) in summary {
                    div class="min-w-0" {
                        p class="kicker" { (label) }
                        p class="num mt-1 truncate font-bold text-foreground" { (value) }
                    }
                }
            }
            p class="border-t border-line px-3 py-2.5 text-[12.5px] text-faint" {
                (lang.rich("StockSentiment.sourceAlignment", &[("alignment", words.into())], |_, inside| html! {
                    span class=(format!("font-semibold {alignment}")) { (inside) }
                }))
            }
            ul class="row-list border-t border-line" { @for source in &found.sources { (row(source)) } }
        }
    })
}

fn scored_news(lang: Lang, symbol: &str, stories: &Arc<Vec<Story>>) -> Markup {
    let now = chrono::Utc::now().timestamp();
    let feeling = |sentiment: Option<&str>| match sentiment {
        Some("positive") => Some(("text-up", lang.t("AlphaiNews.sentiment.positive"))),
        Some("negative") => Some(("text-down", lang.t("AlphaiNews.sentiment.negative"))),
        Some(_) => Some(("text-muted-foreground", lang.t("AlphaiNews.sentiment.neutral"))),
        None => None,
    };
    let sub = Some(html! { (lang.t("StockPage.alphaiNewsSub")) });
    Panel { title: lang.t("StockPage.alphaiNewsTitle"), sub, ..Panel::default() }.show(html! {
        ul class="row-list" {
            @for story in stories.iter() {
                li {
                    a href=(story.url) target="_blank" rel="noopener noreferrer" class="group flex items-start gap-3 px-3 py-2.5 transition-colors hover:bg-hover/50" {
                        span class=(format!("pill num mt-0.5 w-12 flex-none justify-center {}", if story.relevance >= 7 { "font-bold text-foreground" } else { "" }))
                            title=(lang.f("AlphaiNews.relevanceHint", &[("score", story.relevance.into())])) {
                            (lang.f("AlphaiNews.relevanceValue", &[("score", story.relevance.into())]))
                        }
                        span class="min-w-0 flex-1" {
                            span dir="auto" class="line-clamp-2 font-semibold text-foreground transition-colors group-hover:text-brand-ink" { (story.title) }
                            @if let Some(impact) = &story.impact {
                                span dir="auto" class="mt-1 line-clamp-2 block text-[12.5px] text-muted-foreground" {
                                    @if let Some((class, words)) = feeling(story.sentiment) { span class=(format!("font-semibold {class}")) { (words) ": " } }
                                    // Written in English: isolated, so its punctuation stays put after an Arabic label.
                                    bdi { (impact) }
                                }
                            }
                            span class="mt-1 block truncate text-[12px] text-faint" {
                                (story.source)
                                @if let Some(at) = story.published { " · " (numbers::ago(lang, now - at)) }
                                @if story.outlets > 1 { " · " (lang.f("AlphaiNews.outlets", &[("count", story.outlets.into())])) }
                            }
                        }
                    }
                }
            }
        }
        p class="border-t border-line px-3 py-2.5 text-[12.5px] text-faint" {
            (lang.rich("AlphaiNews.scoredBy", &[], |_, inside| html! {
                a href=(format!("https://alphai.io/stock/{}", super::encode(symbol))) target="_blank" rel="noopener" class="font-semibold text-foreground transition-colors hover:text-brand-ink" { (inside) }
            }))
        }
    })
}

/// A plain list of headlines, on the watchlist page.
pub fn news_list(lang: Lang, news: &[Article]) -> Markup {
    let now = chrono::Utc::now().timestamp();
    if news.is_empty() {
        return empty_state(
            "newspaper",
            lang.t("NewsList.emptyTitle"),
            lang.t("NewsList.emptyBody"),
            "",
            html! {},
        );
    }
    html! {
        ul class="row-list" {
            @for item in news {
                li {
                    a href=(item.url) target="_blank" rel="noopener noreferrer" class="group flex items-start gap-3 px-3.5 py-3 transition-colors hover:bg-white/[0.03]" {
                        span class="mono mt-0.5 inline-flex h-[22px] w-16 flex-none items-center justify-center rounded-[6px] bg-hover text-[11.5px] text-muted-foreground shadow-[inset_0_0_0_1px_var(--line)]" {
                            (if item.related.is_empty() { "MKT" } else { &item.related })
                        }
                        span class="min-w-0 flex-1" {
                            span dir="auto" class="line-clamp-2 font-semibold text-foreground group-hover:text-brand-ink transition-colors rtl:text-right" { (item.headline) }
                            span class="mt-1 block truncate text-[12.5px] text-faint" {
                                (item.source) @if item.datetime > 0 { " · " (numbers::ago(lang, now - item.datetime)) }
                            }
                        }
                    }
                }
            }
        }
    }
}
