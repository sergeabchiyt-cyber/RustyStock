//! The home page. Ported from OpenStock's `components/landing/`, without its sponsors, prices and
//! testimonials.

use super::{
    Ctx,
    companies::{company_path, start_button},
    encode,
    site::{
        Button, Fade, OPENSTOCK, SitePage, ascii_field, button, button_class, copy_button, divider,
        heading, inline_link, mark, mark_icon, marks_above, marks_below, reveal, second_button,
        star_button, text_link,
    },
    ui::{company_logo, tradingview_locale},
};
use crate::{
    markets::{MARKETS, Market, new_york_session},
    messages::Lang,
};
use axum::response::Response;
use chrono::Utc;
use maud::{Markup, html};
use serde_json::json;

const SECTIONS: u32 = 7;

// ---- the twelve companies ----

struct Company {
    symbol: &'static str,
    name: &'static str,
    kind: &'static str,
    /// The year its shares were first sold to the public.
    listed: u32,
    exchange: &'static str,
}

const fn company(
    symbol: &'static str,
    name: &'static str,
    kind: &'static str,
    listed: u32,
    exchange: &'static str,
) -> Company {
    Company { symbol, name, kind, listed, exchange }
}

/// In the order they were listed. Names and dates only, never a price.
const COMPANIES: [Company; 12] = [
    company("KO", "Coca-Cola", "Drinks", 1919, "NYSE"),
    company("DIS", "Disney", "Films and parks", 1957, "NYSE"),
    company("WMT", "Walmart", "Shops", 1970, "Nasdaq"),
    company("INTC", "Intel", "Chips", 1971, "Nasdaq"),
    company("AAPL", "Apple", "Devices", 1980, "Nasdaq"),
    company("MSFT", "Microsoft", "Software", 1986, "Nasdaq"),
    company("AMZN", "Amazon", "Online shop", 1997, "Nasdaq"),
    company("NVDA", "Nvidia", "Chips", 1999, "Nasdaq"),
    company("NFLX", "Netflix", "Films and series", 2002, "Nasdaq"),
    company("GOOGL", "Alphabet", "Search", 2004, "Nasdaq"),
    company("TSLA", "Tesla", "Cars", 2010, "Nasdaq"),
    company("META", "Meta", "Social networks", 2012, "Nasdaq"),
];

fn find(symbol: &str) -> &'static Company {
    COMPANIES.iter().find(|company| company.symbol == symbol).unwrap_or(&COMPANIES[0])
}

// ---- pieces ----

/// One TradingView mini chart in a box its parent sizes. The script mounts it as it nears the
/// screen. Behind it lies the chart's own frame, which shows while it loads, or if it is blocked.
fn live_chart(symbol: &str, name: &str, range: &str, class: &str) -> Markup {
    let config = json!({
        "symbol": symbol,
        "locale": tradingview_locale(Lang::En),
        "dateRange": range,
        "colorTheme": "dark",
        "isTransparent": true,
        "autosize": true,
        "width": "100%",
        "height": "100%",
        // The site's accent; TradingView can't read CSS variables.
        "trendLineColor": "#47d9bb",
        "underLineColor": "rgba(71, 217, 187, 0.14)",
        "underLineBottomColor": "rgba(71, 217, 187, 0)",
    });
    html! {
        div role="group" aria-label=(format!("{name}, chart by TradingView")) data-live-chart class=(format!("group/chart relative overflow-hidden {class}")) {
            div class="absolute inset-0 flex flex-col justify-between p-4 transition-opacity duration-[var(--dur-base)] group-data-shown/chart:opacity-0 motion-reduce:transition-none" {
                svg aria-hidden="true" viewBox="0 0 100 100" preserveAspectRatio="none" class="absolute inset-0 size-full" {
                    @for y in [40, 60, 80] { path d=(format!("M0 {y}H100")) stroke="var(--line)" vector-effect="non-scaling-stroke" {} }
                }
                p class="os-label relative font-medium" { (name) }
                p class="os-mono relative text-[var(--muted)]" { (symbol) }
            }
            div class="absolute inset-0 opacity-0 transition-opacity duration-[var(--dur-base)] group-data-shown/chart:opacity-100 motion-reduce:transition-none" {
                div class="tradingview-widget-container size-full" data-widget="mini-symbol-overview" data-lazy data-config=(config) {}
            }
        }
    }
}

/// The strip along the top of every view: where you are, and one thing on the right.
fn view_bar(left: &str, right: Markup) -> Markup {
    html! {
        div class="os-mono flex h-12 shrink-0 items-center justify-between gap-4 border-b border-[var(--line)] px-[var(--cell)] text-[var(--muted)]" {
            p class="truncate" { (left) } (right)
        }
    }
}

/// A toggle between a few options. The script presses them; `kind` tells it what they switch.
fn segmented(
    kind: &str,
    label: &str,
    options: &[(&str, &str)],
    picked: &str,
    class: &str,
) -> Markup {
    html! {
        div role="group" aria-label=(label) data-segment=(kind) class=(format!("os-seg {class}")) {
            @for (value, text) in options {
                button type="button" value=(value) aria-pressed=(if *value == picked { "true" } else { "false" }) { (text) }
            }
        }
    }
}

/// A company on a ruled row: logo, name, what it does, star.
fn company_row(ctx: &Ctx, company: &Company, shown: bool, class: &str) -> Markup {
    html! {
        li hidden[!shown] data-find=(format!("{} {} {}", company.symbol, company.name, company.kind).to_lowercase())
            class=(format!("os-row-hover relative flex min-h-14 items-center gap-4 border-[var(--line)] pl-[var(--cell)] pr-1 [&[hidden]]:hidden min-[996px]:min-h-0 min-[996px]:pr-3 {class}")) {
            (company_logo(company.symbol, company.name, 32, ""))
            a href=(company_path(ctx, company.symbol)) class="min-w-0 flex-1 truncate text-[16px] leading-6 after:absolute after:inset-0 min-[996px]:text-[length:var(--text-lead)] min-[996px]:leading-8" { (company.name) }
            span class="os-mono text-[var(--muted)] max-sm:hidden" { (company.kind) }
            span class="os-mono w-14 text-[var(--accent)]" { (company.symbol) }
            span class="relative z-[1]" { (star_button(company.symbol, company.name)) }
        }
    }
}

// ---- first screen ----

const PULSE: [(&str, &str); 4] = [
    ("AMEX:SPY", "S&P 500 fund"),
    ("NASDAQ:QQQ", "Nasdaq 100 fund"),
    ("AMEX:DIA", "Dow 30 fund"),
    ("AMEX:IWM", "Russell 2000 fund"),
];

fn hero(ctx: &Ctx) -> Markup {
    let (open, line) = new_york_session(Utc::now());
    let edges = [
        "border-[var(--line)]",
        "border-l border-[var(--line)]",
        "border-[var(--line)] max-[995px]:border-t min-[996px]:border-l",
        "border-l border-[var(--line)] max-[995px]:border-t",
    ];
    html! {
        section aria-label="RustyStock" class="flex flex-col" {
            div class="os-container grid min-[996px]:grid-cols-12" {
                h1 class="os-h1 px-[var(--cell)] pb-4 pt-8 min-[996px]:col-span-8 min-[996px]:self-center min-[996px]:py-8" {
                    "Track stocks for free, with " span class="os-accent" { "code you can read." }
                }
                div class="flex flex-col gap-4 px-[var(--cell)] pb-6 min-[996px]:col-span-4 min-[996px]:justify-center min-[996px]:border-l min-[996px]:border-[var(--line)] min-[996px]:py-6" {
                    p class="os-desc" { b { "Star a company to start your list." } " A free account opens its full page." }
                    div class="flex flex-wrap gap-2" {
                        (start_button(ctx, ""))
                        (second_button("#self-host", html! { "Self-host it" }))
                    }
                }
            }
            div class="os-container os-rule-t" {
                (marks_above())
                h2 class="sr-only" { "Twelve companies, in the order they were listed" }
                div class="relative overflow-clip" {
                    ol class="-mr-px grid grid-cols-4 min-[640px]:grid-cols-6 min-[1144px]:grid-cols-12" {
                        @for (index, company) in COMPANIES.iter().enumerate() {
                            li class="os-rise relative h-[88px] border-b border-r border-[var(--line)]" style=(format!("--delay:{}ms", index * 40)) {
                                a href=(company_path(ctx, company.symbol)) aria-label=(format!("Open {}, listed {}", company.name, company.listed))
                                    class="os-row-hover flex size-full flex-col justify-between py-3 pl-2 focus-visible:-outline-offset-2 min-[640px]:pl-3" {
                                    (company_logo(company.symbol, company.name, 24, ""))
                                    span class="os-label whitespace-nowrap" { (company.name) }
                                }
                                span class="absolute right-0 top-1 [&_.os-star]:size-9" { (star_button(company.symbol, company.name)) }
                            }
                        }
                    }
                }
            }
            div class="os-container os-rise os-rule-b" {
                div class="os-view mx-px" {
                    (view_bar("Indexes", html! {
                        p class="group flex shrink-0 items-center gap-2" data-clock="new-york" data-open[open] {
                            span aria-hidden="true" class="size-1.5 rounded-[var(--radius-pill)] bg-[var(--muted)] group-data-open:bg-[var(--accent)]" {}
                            span data-line { (line) }
                        }
                    }))
                    ul class="grid grid-cols-2 min-[996px]:grid-cols-4" {
                        @for ((symbol, name), edge) in PULSE.iter().zip(edges) {
                            li class=(edge) { (live_chart(symbol, name, "1M", "h-44 min-[996px]:h-64")) }
                        }
                    }
                }
            }
            div class="os-container flex min-h-12 flex-wrap items-center justify-between gap-x-6 gap-y-1 px-[var(--cell)] py-3 text-[var(--muted)]" {
                p { "From the RustyStock dashboard. Charts by " a href="https://www.tradingview.com/" target="_blank" rel="noopener nofollow" class="os-link os-link--ink os-link--inline" { "TradingView" } "." }
                (text_link("/s", "Browse all US stocks"))
            }
        }
    }
}

// ---- markets ----

fn city(id: &str) -> &'static str {
    match id {
        "us" | "fx" => "New York",
        "in" => "Mumbai",
        "de" => "Frankfurt",
        "ca" => "Toronto",
        "au" => "Sydney",
        "sa" => "Riyadh",
        "pl" => "Warsaw",
        _ => "UTC",
    }
}

fn short_name(market: &Market) -> &str {
    if market.id == "us" { "US" } else { &market.name }
}

/// What its chart shows at any hour, in short and in full.
fn chart_note(market: &Market) -> (&'static str, &'static str) {
    match (market.id.as_str(), market.feed.as_str()) {
        ("sa", _) => ("Delayed prices, no chart", "Prices are delayed."),
        ("pl", _) => {
            ("Charts: end of day", "Charts show the last close. Prices in the app are delayed.")
        }
        (_, "End of day") => ("Charts: end of day", "Charts show the last close."),
        (_, "Delayed") => ("Charts: delayed", "Charts are delayed."),
        _ => ("Charts by TradingView", "A delayed chart says so on its label."),
    }
}

fn market_cell(market: &Market) -> Markup {
    let live = market.now(Utc::now());
    let (from, to) = market.session_share();
    let height = |at: u32| {
        if at % 6 == 0 {
            0
        } else if at % 2 == 0 {
            6
        } else {
            9
        }
    };
    let ticks: Vec<_> = (0..13).map(|at| format!("M{} {}V12", at * 10, height(at))).collect();
    let left = |share: f64| format!("left:{:.2}%", share * 100.0);
    html! {
        li data-market=(market.id) data-clock=(market.id) data-open[live.open] data-chosen[market.id == "us"]
            class="group os-row-hover os-rule-l relative flex min-h-[264px] w-[300px] shrink-0 flex-col p-6 data-chosen:bg-[var(--tint)]" {
            span aria-hidden="true" class="absolute -left-px top-6 h-5 w-0.5 origin-top scale-y-0 bg-[var(--accent)] transition-transform duration-[var(--dur-base)] ease-[var(--ease-out)] group-data-chosen:scale-y-100 motion-reduce:transition-none" {}
            div class="flex items-baseline justify-between gap-4" {
                h3 class="os-label" { (short_name(market)) }
                p class="os-mono text-[var(--muted)]" { (city(&market.id)) }
            }
            p class="os-h3 mt-auto tabular-nums" data-time { (live.time) }
            p class="os-mono mt-2 text-[var(--muted)] group-data-open:text-[var(--accent)]" data-line { (live.status) ". " (live.next) }
            // The market's 24 hours: its session in the accent, the moment now in ink.
            div aria-hidden="true" class="relative mt-3 h-3" {
                svg viewBox="0 0 120 12" preserveAspectRatio="none" class="absolute inset-0 size-full overflow-visible" {
                    path d=(ticks.concat()) stroke="var(--line-strong)" vector-effect="non-scaling-stroke" {}
                }
                span class="absolute bottom-0 h-1 bg-[var(--accent)]" style=(format!("{};width:{:.2}%", left(from), (to - from) * 100.0)) {}
                span data-at class="absolute -bottom-1 -top-1 w-0.5 bg-[var(--ink)]" style=(left(live.at)) {}
            }
            p class="os-mono mt-3 text-[var(--muted)]" { (chart_note(market).0) }
        }
    }
}

fn markets() -> Markup {
    let options: Vec<_> =
        MARKETS.iter().map(|market| (market.id.as_str(), short_name(market))).collect();
    let pulse = |market: &Market| {
        market.pulse.iter().map(|tile| tile.label.as_str()).collect::<Vec<_>>().join(", ")
    };
    html! {
        section id="market" aria-label="Markets" class="os-section" {
            (divider(1, "Market", SECTIONS))
            div class="os-rule-b ld-band bg-[var(--paper)]" {
                div class="ld-scroller ld-markets" {
                    div class="ld-track" {
                        div class="flex w-[calc(var(--edge)+308px)] shrink-0 flex-col justify-between gap-6 py-6 pl-[calc(var(--edge)+var(--cell))] pr-6 min-[996px]:w-[calc(var(--edge)+560px)]" {
                            (heading("See what the market is", "doing", "pb-2"))
                            p class="os-read" { b { "Nine markets on one switch." } " Shares in seven countries, plus crypto and currencies." }
                        }
                        ul class="flex" { @for market in MARKETS.iter() { (market_cell(market)) } }
                    }
                }
            }
            div class="os-container os-rule-b" data-market-controls {
                div class="os-cell !py-4" { (segmented("market", "Switch market", &options, "us", "")) }
                @for market in MARKETS.iter() {
                    div data-panel="market" data-for=(market.id) hidden[market.id != "us"] class="os-rule-t grid [&[hidden]]:hidden min-[996px]:grid-cols-12" {
                        div class="os-cell flex flex-col justify-between gap-6 min-[996px]:col-span-4" {
                            div {
                                h3 class="os-h4" { (market.name) }
                                p class="os-desc mt-2" {
                                    b { (market.hours_line()) "." } " "
                                    @if market.id != "crypto" { (city(&market.id)) " time. " }
                                    (chart_note(market).1)
                                }
                            }
                            div {
                                p class="os-label text-[var(--muted)]" { "On its dashboard" }
                                p class="os-desc mt-1 !text-[var(--ink)]" { (pulse(market)) }
                            }
                        }
                        div class="os-view border-[var(--line)] max-[995px]:border-t min-[996px]:col-span-8 min-[996px]:border-l" {
                            @if market.id == "sa" {
                                div class="flex h-72 flex-col justify-end p-[var(--cell)] min-[996px]:h-80" {
                                    p class="os-desc max-w-[420px]" { b { "TradingView doesn’t allow Saudi charts on other sites." } " In the app you get prices for TASI, Aramco and the rest, delayed." }
                                }
                            } @else {
                                (live_chart(&market.pulse[0].symbol, &market.pulse[0].label, "12M", "h-72 min-[996px]:h-80"))
                            }
                        }
                    }
                }
            }
        }
    }
}

// ---- features ----

struct Feature {
    name: &'static str,
    lead: &'static str,
    rest: &'static str,
    /// Its share of the scroll: the alert needs longer.
    share: u32,
    view: fn(&Ctx) -> Markup,
}

const FEATURES: [Feature; 6] = [
    Feature {
        name: "Search",
        lead: "Type a name or a ticker.",
        rest: "⌘K finds any company we cover and opens it as a tab.",
        share: 12,
        view: search_view,
    },
    Feature {
        name: "Watchlist",
        lead: "Star up to 50 stocks.",
        rest: "Sort them into ten named lists if you like.",
        share: 10,
        view: watchlist_view,
    },
    Feature {
        name: "Alerts",
        lead: "Pick a price or an average.",
        rest: "You get an email when it crosses.",
        share: 15,
        view: alert_view,
    },
    Feature {
        name: "Charts",
        lead: "TradingView, full screen.",
        rest: "With candles, technicals, financials and what people say about the stock.",
        share: 10,
        view: chart_view,
    },
    Feature {
        name: "Company pages",
        lead: "Everything on one page.",
        rest: "Chart, financials and SEC filings, with a free account.",
        share: 10,
        view: pages_view,
    },
    Feature {
        name: "Monday email",
        lead: "One email a week.",
        rest: "The news on what you watch, summed up.",
        share: 12,
        view: digest_view,
    },
];

/// One list in the markup. On a laptop each item's view lies over the left two thirds and the one
/// in step shows; on a phone the same items run down the page, each with its view under its name.
fn features(ctx: &Ctx) -> Markup {
    html! {
        section id="features" aria-label="Features" class="os-section" {
            (divider(2, "Features", SECTIONS))
            div class="os-container ld-stage" data-features {
                div aria-hidden="true" class="ld-steps pointer-events-none absolute inset-0 flex-col" {
                    @for feature in &FEATURES { div data-step style=(format!("flex:{} 0 0", feature.share)) {} }
                }
                div class="ld-panel flex flex-col" data-stage-panel {
                    div class="flex flex-1 flex-col min-[996px]:ml-[66.6667%] min-[996px]:border-l min-[996px]:border-[var(--line)]" {
                        (heading("Everything on", "your list", "px-[var(--cell)] pb-8 pt-10 min-[996px]:pb-7 min-[996px]:pt-6"))
                        ul class="[--row:56px] min-[996px]:border-b min-[996px]:border-[var(--line)]" {
                            @for (index, feature) in FEATURES.iter().enumerate() {
                                li data-feature data-on[index == 0] class="group/feature" {
                                    div class="relative border-t border-[var(--line)] max-[995px]:px-[var(--cell)] max-[995px]:py-5" {
                                        h3 class="os-h4 transition-colors duration-[var(--dur-base)] min-[996px]:flex min-[996px]:h-[calc(var(--row)-1px)] min-[996px]:items-center min-[996px]:px-[var(--cell)] min-[996px]:!text-[var(--muted)] min-[996px]:group-data-on/feature:!text-[var(--ink)]" { (feature.name) }
                                        button type="button" aria-label=(format!("Show {}", feature.name)) class="os-row-hover absolute inset-0 hidden cursor-pointer -outline-offset-2! min-[996px]:block" {}
                                        // The accent tick on the right rail, at the name in step.
                                        span aria-hidden="true" class="pointer-events-none absolute right-0 top-0 z-[1] hidden h-[var(--row)] w-0.5 origin-top scale-y-0 bg-[var(--accent)] transition-transform duration-[var(--dur-base)] ease-[var(--ease-out)] group-data-on/feature:scale-y-100 motion-reduce:transition-none min-[996px]:block" {}
                                        div class="grid grid-rows-[1fr] transition-[grid-template-rows] duration-[var(--dur-base)] ease-[var(--ease-out)] motion-reduce:transition-none min-[996px]:grid-rows-[0fr] min-[996px]:group-data-on/feature:grid-rows-[1fr]" {
                                            div class="min-h-0 overflow-hidden" {
                                                p class="os-desc max-[995px]:mt-1 min-[996px]:invisible min-[996px]:px-[var(--cell)] min-[996px]:pb-5 min-[996px]:group-data-on/feature:visible" { b { (feature.lead) } " " (feature.rest) }
                                            }
                                        }
                                    }
                                    div data-view class="border-t border-[var(--line)] min-[996px]:invisible min-[996px]:absolute min-[996px]:inset-y-0 min-[996px]:left-0 min-[996px]:w-2/3 min-[996px]:border-t-0 min-[996px]:data-leaving:visible min-[996px]:data-leaving:z-[1] min-[996px]:group-data-on/feature:visible min-[996px]:group-data-on/feature:z-[2]" {
                                        ((feature.view)(ctx))
                                    }
                                }
                            }
                        }
                        div class="mt-auto border-t border-[var(--line)] px-[var(--cell)] py-5 min-[996px]:border-t-0" { (start_button(ctx, "max-[995px]:w-full")) }
                    }
                }
            }
        }
    }
}

fn search_view(ctx: &Ctx) -> Markup {
    html! {
        div class="os-view flex h-full flex-col" data-narrow {
            label class="flex h-16 shrink-0 items-center gap-4 border-b border-[var(--line-strong)] px-[var(--cell)] min-[996px]:h-20" {
                (mark_icon("search", "size-5 shrink-0 text-[var(--accent)]"))
                span class="sr-only" { "Search the companies on this page" }
                input type="search" autocomplete="off" spellcheck="false" placeholder="Find a company" class="h-12 min-w-0 flex-1 bg-transparent text-[length:var(--text-h4)] leading-[var(--leading-h4)] tracking-[var(--tracking-h4)] text-[var(--ink)] placeholder:text-[var(--muted)]";
                kbd class="os-chip max-[995px]:!hidden" { "⌘K" }
            }
            ul class="min-h-[280px] flex-1 min-[996px]:grid min-[996px]:min-h-0 min-[996px]:grid-rows-[repeat(7,minmax(0,1fr))]" {
                @for (at, company) in COMPANIES.iter().enumerate() { (company_row(ctx, company, at < 7, "border-b")) }
                li data-nothing hidden class="os-desc row-span-3 p-[var(--cell)]" { "No match among the twelve companies here. The app looks through every exchange it covers." }
            }
            p role="status" class="os-mono h-12 shrink-0 px-[var(--cell)] !leading-[48px] text-[var(--muted)]" { span data-count { (COMPANIES.len()) } " of " (COMPANIES.len()) " companies on this page" }
        }
    }
}

fn watchlist_view(ctx: &Ctx) -> Markup {
    html! {
        div class="os-view flex h-full flex-col" {
            (view_bar("Watchlist", html! { p class="shrink-0" { span data-own-count { "0" } " of 50" } }))
            p class="os-h4 shrink-0 px-[var(--cell)] py-5" data-own-title { "Nothing starred yet. Start with one of these." }
            ul class="grid min-h-0 flex-1 min-[996px]:grid-rows-[repeat(6,minmax(0,1fr))]" {
                @for symbol in ["AAPL", "MSFT", "DIS", "KO", "NVDA", "NFLX"] {
                    (company_row(ctx, find(symbol), true, "border-t max-[995px]:[&:nth-child(n+5)]:hidden"))
                }
            }
            p class="os-label shrink-0 border-t border-[var(--line)] px-[var(--cell)] py-3.5 text-[var(--muted)]" { "Sign in, and each one shows its price and the day’s change." }
        }
    }
}

/// Heights in per cent from the top of the chart. The price meets the average at `CROSS_AT`.
const LINE: [f64; 36] = [
    38., 41., 40., 46., 44., 50., 55., 53., 60., 66., 63., 70., 76., 73., 79., 84., 80., 82., 76.,
    78., 71., 73., 66., 61., 64., 52., 43., 46., 38., 40., 33., 29., 32., 25., 27., 20.,
];
const CROSS_AT: usize = 25;

fn drawn(line: &[f64]) -> String {
    let across = |at: usize| at as f64 / (line.len() - 1) as f64 * 100.0;
    let points = line.iter().enumerate();
    let points = points
        .map(|(at, y)| format!("{}{:.2} {y:.2}", if at == 0 { "M" } else { "L" }, across(at)));
    points.collect::<Vec<_>>().concat()
}

/// An example that says so: it has no figures, and it is nobody's price. The script draws the line
/// up to the crossing, and the email drops from it.
fn alert_view(ctx: &Ctx) -> Markup {
    let average: Vec<f64> = (0..LINE.len()).map(|at| 40.0 + at as f64 * 0.48).collect();
    let price = drawn(&LINE);
    let cross = CROSS_AT as f64 / (LINE.len() - 1) as f64 * 100.0;
    let every = ctx.app.config.alert_interval.as_secs().div_ceil(60);
    let when = match (ctx.app.config.alerts_enabled(), every) {
        (false, _) => "Checked every five minutes on a server in realtime mode.".to_owned(),
        (true, 0 | 1) => "Checked every minute, for US stocks and crypto.".to_owned(),
        (true, every) => format!("Checked every {every} minutes, for US stocks and crypto."),
    };
    let soft =
        "transition-[opacity,transform] duration-[var(--dur-base)] motion-reduce:transition-none";
    html! {
        div class="os-view group/alert flex h-full flex-col" data-alert-view data-phase="crossed" style=(format!("--cross:{:.2}%", 100.0 - cross)) {
            (view_bar("Alerts / Example", html! {
                button type="button" data-again hidden class=(button_class(true, true, "-mr-3 !bg-[var(--control)] font-[family-name:var(--font-body)] [&[hidden]]:hidden")) { "Draw it again" }
            }))
            div role="img" aria-label="An example: a price runs under its 200-day average, then crosses above it, and an email is sent." class="relative min-h-72 flex-1 min-[996px]:min-h-0" {
                svg aria-hidden="true" viewBox="0 0 100 100" preserveAspectRatio="none" class="absolute inset-0 size-full" {
                    @for y in [25, 50, 75] { path d=(format!("M0 {y}H100")) stroke="var(--line)" vector-effect="non-scaling-stroke" {} }
                    path d=(drawn(&average)) fill="none" stroke="var(--ink)" stroke-width="1.5" stroke-dasharray="4 4" vector-effect="non-scaling-stroke" {}
                }
                div data-drawn class="absolute inset-0 group-data-[phase=drawing]/alert:[clip-path:inset(0_var(--cross)_0_0)] group-data-[phase=waiting]/alert:[clip-path:inset(0_100%_0_0)]" {
                    svg aria-hidden="true" viewBox="0 0 100 100" preserveAspectRatio="none" class="absolute inset-0 size-full" {
                        path d=(format!("{price}V100H0Z")) fill="var(--tint)" {}
                        path d=(price) fill="none" stroke="var(--accent)" stroke-width="2" stroke-linejoin="round" vector-effect="non-scaling-stroke" {}
                    }
                }
                p aria-hidden="true" class="os-mono absolute left-[var(--cell)] top-4 flex flex-wrap gap-x-6" {
                    span class="flex items-center gap-2" { span class="w-4 border-t-2 border-[var(--accent)]" {} "Price" }
                    span class="flex items-center gap-2" { span class="w-4 border-t-2 border-dashed border-[var(--ink)]" {} "200-day average" }
                }
                // The crossing, and the line the email hangs from.
                div aria-hidden="true" class="absolute bottom-0" style=(format!("left:{cross:.2}%;top:{}%", LINE[CROSS_AT])) {
                    span class=(format!("absolute inset-y-0 -left-px w-0.5 origin-top scale-y-0 bg-[var(--ink)] group-data-[phase=crossed]/alert:scale-y-100 {soft}")) {}
                    span class=(format!("absolute -left-1.5 -top-1.5 size-3 scale-50 rounded-[var(--radius-pill)] bg-[var(--ink)] opacity-0 group-data-[phase=crossed]/alert:scale-100 group-data-[phase=crossed]/alert:opacity-100 {soft}")) {}
                    span class=(format!("os-mono absolute -top-8 right-3 whitespace-nowrap opacity-0 group-data-[phase=crossed]/alert:opacity-100 {soft}")) { "Crossed" }
                }
            }
            div class="grid shrink-0 border-t border-[var(--line)] min-[996px]:grid-cols-2" {
                div class="flex flex-col justify-between gap-6 p-[var(--cell)]" {
                    p class="os-h4 max-sm:!text-[18px] max-sm:!leading-6" { "Tell me when it goes above its 200-day average." }
                    p class="os-desc" { (when) }
                }
                div class="relative max-[995px]:order-first max-[995px]:border-b max-[995px]:border-[var(--line)] min-[996px]:border-l min-[996px]:border-[var(--line)]" {
                    p aria-hidden="true" class="os-label absolute left-[var(--cell)] top-[var(--cell)] text-[var(--muted)]" { "No email yet. Still under the average." }
                    div class="invisible relative flex h-full flex-col gap-3 bg-[var(--surface)] p-[var(--cell)] text-[var(--ink)] [clip-path:inset(0_0_100%_0)] group-data-[phase=crossed]/alert:visible group-data-[phase=crossed]/alert:transition-[clip-path] group-data-[phase=crossed]/alert:delay-200 group-data-[phase=crossed]/alert:duration-[var(--dur-long)] group-data-[phase=crossed]/alert:ease-[var(--ease-out)] group-data-[phase=crossed]/alert:[clip-path:inset(0)] motion-reduce:!transition-none" {
                        p class="os-mono flex justify-between gap-4" { span { "RustyStock to you" } span { "Just now" } }
                        p class="text-[18px] font-medium leading-6" { "It crossed above its 200-day average" }
                        p class="os-desc" { "The email names the company, its price and the average, and links to its page." }
                    }
                }
            }
        }
    }
}

fn chart_view(_: &Ctx) -> Markup {
    let company = find("GOOGL");
    let symbol = format!("{}:{}", company.exchange.to_uppercase(), company.symbol);
    let spans = [("1M", "1 month"), ("12M", "1 year"), ("60M", "5 years")];
    html! {
        div class="os-view flex h-full flex-col" {
            (view_bar(&format!("Charts / {}", company.symbol), html! { p class="shrink-0" { "TradingView" } }))
            div class="flex shrink-0 flex-wrap items-center justify-between gap-4 p-[var(--cell)]" {
                p class="flex items-center gap-4" { (company_logo(company.symbol, company.name, 40, "")) span class="os-h3" { (company.name) } }
                (segmented("range", "How far back", &spans, "12M", "!bg-[var(--paper)]"))
            }
            div class="relative min-h-72 flex-1 border-t border-[var(--line)] min-[996px]:min-h-0" {
                (live_chart(&symbol, company.name, "12M", "!absolute inset-0"))
            }
        }
    }
}

/// Facts from SEC filings, only ones that don't go stale: symbol, sector, year end, state.
const PAGES: [[&str; 4]; 4] = [
    ["AAPL", "Information Technology", "Late September", "California"],
    ["WMT", "Consumer Staples", "31 January", "Delaware"],
    ["DIS", "Communication Services", "Around 30 September", "Delaware"],
    ["TSLA", "Consumer Discretionary", "31 December", "Texas"],
];

fn pages_view(ctx: &Ctx) -> Markup {
    let options = PAGES.map(|page| (page[0], page[0]));
    let page = |[symbol, sector, year_ends, incorporated]: [&'static str; 4]| {
        let company = find(symbol);
        let listed = company.listed.to_string();
        let full = format!("/stocks/{symbol}");
        let href = match ctx.user {
            Some(_) => full,
            None => format!("/sign-in?next={}", encode(&full)),
        };
        let facts = [
            ("Listed since", listed.as_str()),
            ("Exchange", company.exchange),
            ("Financial year ends", year_ends),
            ("Incorporated in", incorporated),
        ];
        html! {
            div data-panel="page" data-for=(symbol) hidden[symbol != "AAPL"] class="os-wipe-right flex min-h-0 flex-1 flex-col [&[hidden]]:hidden" {
                div class="flex shrink-0 flex-wrap items-center gap-5 px-[var(--cell)] py-8" {
                    (company_logo(symbol, company.name, 56, ""))
                    div class="min-w-[220px] flex-1" {
                        p class="os-h2" { (company.name) }
                        p class="os-label mt-1 text-[var(--muted)]" { (sector) ". Filings from SEC EDGAR." }
                    }
                    (Button { href: &href, secondary: true, class: "!bg-[var(--control)]", ..Button::default() }.show(html! { "Open the " (symbol) " page" }))
                }
                dl class="grid min-h-0 flex-1 grid-cols-2 min-[996px]:grid-rows-2" {
                    @for (index, (name, value)) in facts.iter().enumerate() {
                        div class=(format!("flex flex-col justify-between gap-6 border-t border-[var(--line)] p-[var(--cell)] {}", if index % 2 == 1 { "border-l" } else { "" })) {
                            dt class="os-label text-[var(--muted)]" { (name) }
                            dd class="os-h4 max-sm:!text-[18px] max-sm:!leading-6" { (value) }
                        }
                    }
                }
            }
        }
    };
    html! {
        div class="os-view flex h-full flex-col" {
            div class="shrink-0 border-b border-[var(--line)] px-[var(--cell)] py-3" {
                (segmented("page", "Company", &options, "AAPL", "!bg-[var(--paper)]"))
            }
            @for facts in PAGES { (page(facts)) }
        }
    }
}

fn digest_view(_: &Ctx) -> Markup {
    html! {
        div class="os-view flex h-full flex-col" {
            (view_bar("Inbox / RustyStock", html! { p class="shrink-0" { "Example" } }))
            div class="ml-[var(--cell)] mt-[var(--cell)] flex min-h-0 flex-1 flex-col border-l border-t border-[var(--line-strong)] bg-[var(--paper)] min-[996px]:ml-16 min-[996px]:mt-10" {
                div class="shrink-0 p-[var(--cell)]" {
                    p class="os-h2" { "Your week" }
                    p class="os-desc mt-2" { "The news on what you watch, in a few lines." }
                }
                ul class="grid min-h-0 flex-1 min-[996px]:grid-rows-3" {
                    @for company in ["AAPL", "NVDA", "DIS"].map(find) {
                        li class="flex items-center gap-4 border-t border-[var(--line)] px-[var(--cell)] py-4 min-[996px]:py-0" {
                            (company_logo(company.symbol, company.name, 32, ""))
                            div class="min-w-0" {
                                p class="text-[16px] font-medium leading-6" { (company.name) }
                                p class="os-label text-[var(--muted)]" { "The week’s headlines." }
                            }
                        }
                    }
                }
                p class="os-label shrink-0 border-t border-[var(--line)] px-[var(--cell)] py-3.5 text-[var(--muted)]" { "It arrives on Monday, before the US market opens." }
            }
        }
    }
}

// ---- how fresh a price is ----

const HOUR: u32 = 3600;
const AT: u32 = 47 * 60 + 10;

fn comb(count: u32) -> String {
    (0..count).map(|x| format!("M{x} 0V1")).collect::<Vec<_>>().concat()
}

/// One mode's refreshes over an hour, with the moment being read. The script moves it.
fn hour_strip(every: u32) -> Markup {
    html! {
        div aria-hidden="true" data-every=(every) class="relative h-28 cursor-crosshair touch-pan-y select-none overflow-hidden min-[996px]:h-44" {
            div data-age class="absolute inset-0 origin-left scale-x-0 bg-[var(--tint)]" {}
            @if every < HOUR {
                svg viewBox="0 0 240 1" preserveAspectRatio="none" class="absolute inset-0 size-full opacity-80" {
                    path d=(comb(240)) stroke="var(--accent)" vector-effect="non-scaling-stroke" class="[stroke-width:0.5px] min-[768px]:[stroke-width:1px]" {}
                }
            }
            div data-last class="absolute inset-y-0 w-[3px] bg-[var(--accent)]" {}
            div data-now class="group/now absolute inset-y-0 w-px bg-[var(--ink)]" {
                span data-old class="os-mono absolute bottom-3 left-2 whitespace-nowrap rounded-[var(--radius-chip)] bg-[var(--ink)] px-3 py-1 text-[var(--paper)] empty:hidden group-data-late/now:left-auto group-data-late/now:right-2" {}
            }
        }
    }
}

fn freshness(ctx: &Ctx) -> Markup {
    let live = ctx.app.config.alerts_enabled();
    let bands = [
        (HOUR, "Cached", "1", "update an hour", "Up to 1 hour old", !live),
        (15, "Realtime", "240", "updates an hour", "Up to 15 s old", live),
    ];
    let row =
        |index: usize,
         (every, mode, count, unit, oldest, here): (u32, &str, &str, &str, &str, bool)| {
            let line = if index == 0 { "" } else { "border-t border-[var(--line)]" };
            let tint = if here { "bg-[var(--tint)]" } else { "" };
            html! {
                div class=(format!("grid min-[996px]:grid-cols-[278px_1fr] {line}")) {
                    div class=(format!("relative flex items-baseline justify-between gap-x-4 px-[var(--cell)] py-4 max-[995px]:flex-wrap min-[996px]:flex-col min-[996px]:justify-center min-[996px]:border-r min-[996px]:border-[var(--line)] {tint}")) {
                        @if here { span aria-hidden="true" class="absolute inset-y-0 left-0 w-0.5 bg-[var(--accent)]" {} }
                        p class="os-mono text-[var(--muted)] max-[995px]:w-full" { (mode) @if here { " · " span class="text-[var(--accent)]" { "This server" } } }
                        h3 class="flex items-baseline gap-3 min-[996px]:mt-1" { span class="os-h2" { (count) } span class="os-label whitespace-nowrap" { (unit) } }
                        p class="os-mono min-[996px]:mt-1" { (oldest) }
                    }
                    (hour_strip(every))
                }
            }
        };
    html! {
        section id="data" aria-label="Data" class="os-section" {
            (divider(3, "Data", SECTIONS))
            div class="os-container os-head grid gap-6 min-[996px]:grid-cols-12 min-[996px]:items-end" {
                (heading("How fresh do you need", "a price?", "min-[996px]:col-span-7"))
                p data-kind="rise" class="os-reveal os-read min-[996px]:col-span-5 min-[996px]:col-start-8" {
                    b { "Charts are the same in both modes." } " They come from TradingView, some exchanges are delayed, and each chart shows its own label. The mode decides how often the quotes beside them refresh."
                }
            }
            div class="os-container os-rule-t os-rule-b has-[input:focus-visible]:outline-2 has-[input:focus-visible]:outline-offset-2 has-[input:focus-visible]:outline-[var(--accent)]" data-hour {
                (marks_above()) (marks_below())
                input type="range" min="0" max=(HOUR - 1) step="1" value=(AT) aria-label="Moment in the hour" class="sr-only left-0 top-0";
                @for (index, band) in bands.into_iter().enumerate() { (row(index, band)) }
                div class="grid border-t border-[var(--line-strong)] min-[996px]:grid-cols-[278px_1fr]" {
                    p class="os-mono flex items-center border-r border-[var(--line)] px-[var(--cell)] text-[var(--muted)] max-[995px]:hidden" { "Minutes" }
                    div aria-hidden="true" class="os-mono relative h-10 text-[var(--muted)]" {
                        svg viewBox="0 0 60 1" preserveAspectRatio="none" class="absolute inset-x-0 top-0 h-1.5 w-full" { path d=(comb(60)) stroke="var(--line-strong)" vector-effect="non-scaling-stroke" {} }
                        @for minute in (0..60).step_by(10) {
                            span class=(if minute == 0 { "absolute bottom-1.5 pl-2" } else { "absolute bottom-1.5 -translate-x-1/2" }) style=(format!("left:{:.2}%", f64::from(minute) / 0.6)) { (minute) }
                        }
                        span class="absolute bottom-1.5 right-2" { "60" span class="max-sm:hidden" { " min" } }
                    }
                }
            }
            div class="os-container os-rule-b grid gap-4 p-[var(--cell)] min-[996px]:grid-cols-12 min-[996px]:items-center" {
                h3 class="os-h4 min-[996px]:col-span-3" { "Free, both ways" }
                p class="os-desc min-[996px]:col-span-6" { "Realtime is the default and turns on price alerts. Cached stretches one free Finnhub key over many people. Point at any minute to compare the two." }
                div class="min-[996px]:col-span-3 min-[996px]:justify-self-end" { (second_button("#self-host", html! { "See the setup" })) }
            }
        }
    }
}

// ---- self-host ----

fn terminal_line(number: u32, copy: &str, what: &str, prompt: bool, body: Markup) -> Markup {
    html! {
        li class="os-row-hover grid min-h-14 grid-cols-[32px_minmax(0,1fr)_40px] items-center border-t border-[var(--line)] py-1 pl-4 pr-2 min-[768px]:grid-cols-[40px_minmax(0,1fr)_40px] min-[768px]:pl-[var(--cell)]" {
            span aria-hidden="true" class="os-mono select-none text-[var(--muted)]" { (number) }
            span class="flex min-w-0 gap-2" {
                @if prompt { span aria-hidden="true" class="os-code select-none text-[var(--accent)]" { "$" } }
                code class="os-code block min-w-0 [overflow-wrap:anywhere]" { (body) }
            }
            (copy_button(copy, what))
        }
    }
}

/// The lines that start RustyStock. The keys line answers the visitor: each free Finnhub key added
/// to it adds 60 requests a minute.
fn terminal(source: Option<&str>) -> Markup {
    let clone = source.map(|url| format!("git clone {}.git", url.trim_end_matches(".git")));
    let first = u32::from(clone.is_some());
    let keys = "key_one,key_two,key_three";
    let step = "grid size-10 cursor-pointer place-items-center rounded-[var(--radius-chip)] bg-[var(--control)] text-[var(--ink)] transition-[background-color,transform] duration-[var(--dur-short)] hover:bg-[var(--tint-strong)] active:scale-95 disabled:cursor-not-allowed disabled:opacity-40 motion-reduce:transition-none [&[hidden]]:hidden";
    html! {
        div class="os-view flex h-full flex-col" data-keys="key_one,key_two,key_three,key_four,key_five" {
            div class="flex min-h-14 items-center justify-between gap-4 px-4 min-[768px]:px-[var(--cell)]" {
                h3 class="os-mono" { "Terminal" }
                span class="os-mono text-[var(--muted)]" { "Cargo" }
            }
            ol class="flex flex-col" {
                @if let Some(clone) = &clone { (terminal_line(1, clone, "the clone command", true, html! { (clone) })) }
                (terminal_line(first + 1, "cd RustyStock", "the folder command", true, html! { "cd RustyStock" }))
                (terminal_line(first + 2, &format!("FINNHUB_API_KEYS={keys}"), "the Finnhub keys line for .env", false, html! {
                    span class="text-[var(--muted)]" { "FINNHUB_API_KEYS=" } span data-key-list class="text-[var(--accent)]" { (keys) }
                }))
                li class="border-t border-[var(--line)] bg-[var(--tint)] pb-4 pl-4 pr-2 pt-3 min-[768px]:pl-[calc(var(--cell)+40px)]" {
                    div class="flex min-h-10 items-center justify-between gap-4" {
                        p aria-live="polite" class="os-label" { span data-key-count { "3 free keys" } ", " span class="text-[var(--accent)]" { span data-key-rate { "180" } " requests a minute" } }
                        div role="group" aria-label="Finnhub keys" class="flex shrink-0 gap-1" {
                            button type="button" data-step-key="-1" hidden aria-label="Remove a key" class=(step) { (mark_icon("minus", "")) }
                            button type="button" data-step-key="1" hidden aria-label="Add a key" class=(step) { (mark_icon("plus", "")) }
                        }
                    }
                    div aria-hidden="true" class="mt-3 flex h-6 items-end justify-between pr-2" {
                        @for index in 0..30 { span data-tick data-on[index < 18] class="h-full w-0.5 origin-bottom scale-y-[0.34] bg-[var(--line-strong)] transition-[scale,background-color] duration-[var(--dur-base)] ease-[var(--ease-out)] data-on:scale-y-100 data-on:bg-[var(--accent)] motion-reduce:transition-none" {} }
                    }
                }
                (terminal_line(first + 3, "cargo run --release", "the start command", true, html! { "cargo run --release" }))
            }
            p class="mt-auto border-t border-[var(--line)] px-4 py-4 text-[length:var(--text-body)] text-[var(--muted)] min-[768px]:pl-[calc(var(--cell)+40px)] min-[996px]:min-h-14" {
                "The keys line goes in a file called .env, and is optional. Without a key, prices come from Yahoo Finance."
            }
        }
    }
}

/// The crates that do the work, with the versions from this build's own `Cargo.toml`.
fn dependencies() -> Vec<(&'static str, &'static str, &'static str)> {
    const DOES: [(&str, &str); 8] = [
        ("argon2", "Passwords"),
        ("axum", "Pages and server"),
        ("chrono-tz", "Market hours"),
        ("lettre", "Sending email"),
        ("maud", "Interface"),
        ("reqwest", "Market data"),
        ("rusqlite", "Database"),
        ("tokio", "Alerts and digests"),
    ];
    let manifest = include_str!("../../Cargo.toml");
    let version = |name: &str| {
        let line = manifest.lines().find(|line| line.split(" =").next() == Some(name))?;
        let after = line.split_once("version = ").map_or(line, |(_, after)| after);
        after.split('"').nth(1)
    };
    DOES.iter().filter_map(|(name, does)| Some((*name, version(name)?, *does))).collect()
}

fn self_host(ctx: &Ctx) -> Markup {
    let source = ctx.app.config.source_url.as_deref();
    html! {
        section id="self-host" aria-label="Self-host" class="os-section" {
            (divider(4, "Self-host", SECTIONS))
            div class="os-container grid min-[996px]:min-h-[320px] min-[996px]:grid-cols-[5fr_7fr]" {
                (reveal("wipe-right", 0, "relative h-32 overflow-hidden max-[995px]:border-b max-[995px]:border-[var(--line)] min-[996px]:h-auto", ascii_field(60, 30, Fade::Right, "absolute inset-0")))
                div class="os-cell flex flex-col justify-end py-12 min-[996px]:border-l min-[996px]:border-[var(--line)] min-[996px]:pb-10" {
                    (heading("Run it on", "your own machine", ""))
                    p data-kind="rise" class="os-reveal os-read mt-6 max-w-[520px]" { b { "Your server, your keys, live quotes." } " Add as many free Finnhub keys as you like. Each one adds 60 requests a minute." }
                }
            }
            div class="os-container os-rule-t os-rule-b grid min-[996px]:grid-cols-[7fr_5fr]" {
                (marks_above()) (marks_below())
                div class="os-rule-l min-w-0" { (terminal(source)) }
                div class="flex min-w-0 flex-col max-[995px]:border-t max-[995px]:border-[var(--line)] min-[996px]:border-l min-[996px]:border-[var(--line)]" {
                    div class="flex min-h-14 items-center px-4 min-[768px]:px-[var(--cell)]" { h3 class="os-mono" { "Cargo.toml" } }
                    ul class="flex flex-1 flex-col" {
                        @for (name, version, does) in dependencies() {
                            li class="os-row-hover flex min-h-12 items-center justify-between gap-4 border-t border-[var(--line)] px-4 py-2 min-[768px]:px-[var(--cell)] min-[996px]:min-h-14" {
                                code class="os-code whitespace-nowrap" { (name) span class="text-[var(--muted)]" { " = " } span class="text-[var(--accent)]" { "\"" (version) "\"" } }
                                span class="os-label text-right text-[var(--muted)]" { (does) }
                            }
                        }
                    }
                }
            }
            div class="os-container os-cell os-rule-b flex flex-col gap-6 min-[768px]:flex-row min-[768px]:items-center min-[768px]:justify-between" {
                p class="os-desc max-w-[620px]" { b { "Then open localhost:3000 in your browser." } " It’s the same app, and it’s yours. The README covers every step, and there’s a Dockerfile for servers." }
                @if let Some(url) = source { (button(url, html! { "Full setup in the README" })) }
            }
        }
    }
}

// ---- why it is free, and who wrote it ----

const MANIFESTO: &str = "Following your own money, or your coursework, should not need a subscription. So it all starts with a free account. The code is public: check what it does, change it, or run it yourself.";

/// Everyone with a merged pull request in the credits of OpenStock's changelog when it was ported,
/// with how many. The maintainer's double cell sits second.
const CODERS: [(&str, usize); 32] = [
    ("keshav-005", 7),
    ("ravixalgorithm", 59),
    ("ahmaddirar-ios", 3),
    ("gugamorato-svg", 3),
    ("octo-patch", 3),
    ("pawisoon", 3),
    ("akoweicollinxx", 2),
    ("alexander-schneider", 1),
    ("BambaSatoru", 1),
    ("Bortlesboat", 1),
    ("chinnsenn", 1),
    ("Chukwuebuka-2003", 1),
    ("cosark", 1),
    ("cosmind-rusu", 1),
    ("CrixusWen", 1),
    ("dajiaohuang", 1),
    ("ettoreciolli", 1),
    ("fuxicodex", 1),
    ("inshu5757", 1),
    ("kuishou68", 1),
    ("makeev", 1),
    ("mhatipog", 1),
    ("mjmcg", 1),
    ("Mubashirrrr", 1),
    ("muskanbandta23", 1),
    ("nb-src", 1),
    ("NicolasBohn", 1),
    ("parmeetkxur", 1),
    ("samki6576", 1),
    ("simon-vasconcelos-lee", 1),
    ("TPTBusiness", 1),
    ("Yi-111-a", 1),
];

fn coder(index: usize, handle: &str, pulls: usize) -> Markup {
    let lead = pulls > 20;
    let label =
        format!("{handle}, {pulls} merged pull request{}", if pulls == 1 { "" } else { "s" });
    html! {
        li class=(if lead { "ld-lead" } else { "ld-cell" }) {
            a href=(format!("https://github.com/{handle}")) rel="noopener" aria-label=(label) class="os-row-hover ld-person" {
                span data-kind="fade" class="os-reveal ld-inner" style=(format!("--delay:{}ms", index % 6 * 80)) {
                    span aria-hidden="true" class="ld-pluses" { @for _ in 0..pulls { i { "+" } } }
                    span class="os-mono ld-name" { span { (handle) } @if lead { span class="text-[var(--muted)]" { "Maintainer, " (pulls) " merged" } } }
                }
            }
        }
    }
}

fn community(ctx: &Ctx) -> Markup {
    let words: Vec<&str> = MANIFESTO.split(' ').collect();
    html! {
        section id="community" aria-label="Community" class="os-section" {
            (divider(5, "Community", SECTIONS))
            div class="os-container" {
                div class="os-head" { (heading("Why nothing here is", "locked", "pb-2 min-[996px]:w-2/3")) }
                // Every line below is the 1px gap between cells, so none is ever drawn twice.
                div class="relative mx-px flex flex-col gap-px bg-[var(--line)] py-px" {
                    (mark("-left-[7px] -top-1.5")) (mark("-right-[7px] -top-1.5"))
                    div class="grid grid-cols-2 gap-px min-[996px]:grid-cols-6" {
                        div class="flex items-end bg-[var(--paper)] p-4" { p class="os-mono text-[var(--muted)]" { "[ AGPL-3.0 ]" } }
                        div class="col-span-2 bg-[var(--paper)] px-[var(--cell)] py-10 max-[995px]:-order-1 min-[996px]:col-span-4 min-[996px]:py-12" {
                            p class="os-h4 ld-manifesto !text-pretty" {
                                @for (index, word) in words.iter().enumerate() {
                                    @let from = 18.0 + index as f64 / words.len() as f64 * 32.0;
                                    span class="ld-word" style=(format!("--from:{from:.1}%;--to:{:.1}%", from + 6.0)) { (word) " " }
                                }
                            }
                        }
                        div class="flex items-end bg-[var(--paper)] p-4" { span class="os-label" { (text_link("/license", "Read the licence")) } }
                    }
                    div class="flex flex-wrap items-center justify-between gap-x-10 gap-y-4 bg-[var(--paper)] p-[var(--cell)]" {
                        p data-kind="rise" class="os-reveal os-read" {
                            b { "Ported from OpenStock, which " (CODERS.len()) " people wrote." } " Each " span class="os-accent" { "+" } " is one pull request merged there."
                        }
                        span class="os-label" { (text_link(OPENSTOCK, "OpenStock on GitHub")) }
                    }
                    ul class="grid grid-flow-dense grid-cols-2 gap-px min-[640px]:grid-cols-4 min-[996px]:grid-cols-6" {
                        @for (index, (handle, pulls)) in CODERS.iter().enumerate() { (coder(index, handle, *pulls)) }
                        // One cell, which makes the last row full at every width.
                        li class="bg-[var(--paper)]" {
                            div class="flex size-full flex-col justify-between gap-2 bg-[var(--tint)] p-4" {
                                span class="text-[16px] font-medium leading-5" { "Add your own" }
                                span class="os-label" {
                                    (text_link(ctx.app.config.source_url.as_deref().unwrap_or(OPENSTOCK), "Read the code"))
                                }
                            }
                        }
                    }
                    (mark("-bottom-1.5 -left-[7px]")) (mark("-bottom-1.5 -right-[7px]"))
                }
            }
        }
    }
}

// ---- questions ----

/// Every row gives its short answer away while it is still closed.
fn questions(ctx: &Ctx) -> Markup {
    let live = ctx.app.config.alerts_enabled();
    let fresh = match (live, ctx.app.market.has_finnhub()) {
        (false, _) => "Quotes on this server refresh every hour.",
        (true, true) => "Quotes on this server refresh every 15 seconds.",
        (true, false) => "Quotes on this server come from Yahoo Finance and can be delayed.",
    };
    let (short, email) = match (live, ctx.app.mailer.is_some()) {
        (false, _) => (
            "Not on this server",
            "This server runs in cached mode, where alerts are off. In realtime mode they work like this.",
        ),
        (true, false) => (
            "Not on this server",
            "This server can’t send email, so alerts show on your watchlist page.",
        ),
        (true, true) => ("Yes", "Yes, once you have an account."),
    };
    let rows = [
        (
            "What does it cost?",
            "Nothing",
            html! { b { "RustyStock is free." } " There is no paid plan. Run your own copy and it costs whatever your server does." },
        ),
        (
            "How fresh are the prices?",
            if live { "Seconds" } else { "Hourly" },
            html! { b { (fresh) } " Charts come from TradingView. Some exchanges are delayed, and each chart shows its own label." },
        ),
        (
            "Which markets can I follow?",
            "Nine",
            html! { b { "Seven stock markets, plus crypto and forex." } " India, Germany and Poland have end-of-day charts. Saudi Arabia has delayed prices but no chart, because TradingView doesn’t allow it on other sites. Polish prices are delayed too." },
        ),
        (
            "Can it email me about a price?",
            short,
            html! { b { (email) } " Prices are checked every few minutes against your target or a moving average. Alerts work for US stocks and crypto." },
        ),
        (
            "Do I need an account?",
            "A free one",
            html! { b { "Yes, and it’s free." } " Look through " (inline_link("/s", "every S&P 500 and Nasdaq-100 company")) " first. Your account opens the full pages, and keeps a watchlist of up to 50 stocks and ten named lists." },
        ),
        (
            "Which languages does it speak?",
            "Three",
            html! { b { "English, Polish and Arabic." } " That covers the app, the sign-in pages and the emails, with Arabic laid out right to left." },
        ),
        (
            "What happens to my data?",
            "It stays here",
            html! { b { "Your account and lists sit in one file on this server." } " Whoever runs the server can read it, so pick one you trust, or run your own. You can delete your account at any time." },
        ),
    ];
    html! {
        section id="questions" aria-label="Questions" class="os-section" {
            (divider(6, "Questions", SECTIONS))
            div class="os-container grid min-[996px]:grid-cols-12" {
                div class="min-[996px]:col-span-4" {
                    div class="px-[var(--cell)] pb-10 pt-12 min-[996px]:sticky min-[996px]:top-[var(--nav-h)] min-[996px]:pt-6" {
                        (heading("Before you", "sign up", "pb-2"))
                        p class="os-desc mt-4 pb-1" { b { "Something else?" } " The " (inline_link("/help", "help page")) " has more." }
                    }
                }
                div class="relative max-[995px]:border-t max-[995px]:border-[var(--line)] min-[996px]:col-span-8 min-[996px]:border-l min-[996px]:border-[var(--line)]" {
                    @for (index, (ask, short, answer)) in rows.iter().enumerate() {
                        details name="questions" open[index == 0] class="os-rule-b group/ask relative" {
                            summary class="os-row-hover grid min-h-[76px] cursor-pointer list-none grid-cols-[1fr_auto] items-center gap-x-4 gap-y-1 px-[var(--cell)] py-5 -outline-offset-2! min-[768px]:grid-cols-[1fr_auto_auto] min-[768px]:gap-x-6 [&::-webkit-details-marker]:hidden" {
                                span class="os-h4" { (ask) }
                                span class="os-mono text-[var(--muted)] transition-colors duration-[var(--dur-short)] group-open/ask:text-[var(--accent)] max-[767px]:col-start-1 max-[767px]:row-start-2" { (short) }
                                span class="grid size-10 place-items-center rounded-[var(--radius-control)] bg-[var(--control)] text-[var(--ink)] group-open/ask:bg-[var(--tint)] group-open/ask:text-[var(--accent)] max-[767px]:col-start-2 max-[767px]:row-span-2 max-[767px]:row-start-1" {
                                    (mark_icon("plus", "size-4 transition-[rotate] duration-[var(--dur-base)] ease-[var(--ease-out)] group-open/ask:rotate-[135deg] motion-reduce:transition-none"))
                                }
                            }
                            p class="os-desc max-w-[620px] px-[var(--cell)] pb-8 pt-1" { (answer) }
                        }
                    }
                }
            }
        }
    }
}

// ---- start your list ----

const LIST_ROW: &str = "grid grid-cols-[48px_32px_minmax(0,1fr)_auto] gap-x-3 pr-[var(--cell)] sm:grid-cols-[56px_32px_minmax(0,1fr)_56px] sm:gap-x-4";

/// The list from the bar unfolds here as a ruled table, and the heading answers it. The script
/// fills it, a row for each starred company.
fn start(ctx: &Ctx) -> Markup {
    html! {
        section id="start" aria-label="Start your list" class="relative" data-start {
            (divider(7, "Start", SECTIONS))
            div class="relative overflow-clip" {
                (reveal("fade", 0, "absolute inset-y-0 left-0", ascii_field(72, 56, Fade::Right, "")))
                (reveal("fade", 90, "absolute inset-y-0 right-0 max-[995px]:hidden", ascii_field(72, 56, Fade::Left, "")))
                div class="os-container grid min-[996px]:grid-cols-12" {
                    div class="flex flex-col justify-center pt-12 min-[996px]:col-span-7 min-[996px]:py-16" {
                        div class="os-rule-t os-rule-b os-rule-l relative bg-[var(--paper)] max-[995px]:border-r max-[995px]:border-[var(--line)]" {
                            (mark("-left-[7px] -top-[7px]")) (mark("-right-[7px] -top-[7px]")) (mark("-bottom-[7px] -left-[7px]")) (mark("-bottom-[7px] -right-[7px]"))
                            div class="os-label flex h-12 items-center justify-between gap-4 px-[var(--cell)]" {
                                p class="font-medium" { "Your list" }
                                p class="text-[var(--muted)]" { "Kept in this browser" }
                            }
                            ul data-rows aria-label="Your list" class="[&>li]:border-t [&>li]:border-[var(--line)] [&_:is(a,button):focus-visible]:-outline-offset-2" {}
                            template data-row {
                                li {
                                    div class=(format!("os-row-hover relative h-16 items-center {LIST_ROW}")) {
                                        span class="relative z-[1] justify-self-end" { (star_button("", "")) }
                                        span data-logo class="[&>*]:size-8" {}
                                        a class="truncate text-[16px] font-medium leading-6 after:absolute after:inset-0" {}
                                        p class="os-mono text-right text-[var(--muted)]" {}
                                    }
                                }
                            }
                            details class="group/add border-t border-[var(--line)]" data-add {
                                summary class=(format!("os-row-hover h-16 cursor-pointer list-none items-center [&::-webkit-details-marker]:hidden {LIST_ROW}")) {
                                    span class="grid size-10 place-items-center justify-self-end text-[var(--accent)] transition-transform duration-[var(--dur-base)] ease-[var(--ease-out)] group-open/add:rotate-45 motion-reduce:transition-none" { (mark_icon("plus", "")) }
                                    span class="col-span-3 text-[16px] leading-6" { "Add a company" }
                                }
                                div class="overflow-hidden" {
                                    div class="-ml-px grid grid-cols-2 sm:grid-cols-3" {
                                        @for company in &COMPANIES {
                                            button type="button" data-pick=(company.symbol) data-name=(company.name) aria-label=(format!("Add {}", company.name))
                                                class="os-row-hover os-rule-l os-rule-t flex min-h-12 cursor-pointer items-center justify-between gap-2 px-4 text-left [&[hidden]]:hidden" {
                                                span class="os-label flex items-center gap-3" { (company_logo(company.symbol, company.name, 24, "")) (company.name) }
                                                span class="os-mono text-[var(--muted)]" { (company.symbol) }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    div class="flex flex-col min-[996px]:col-span-5 min-[996px]:border-l min-[996px]:border-[var(--line)]" {
                        div class="min-h-16 flex-1 max-[995px]:hidden" {}
                        div class="os-rule-r relative border-[var(--line)] bg-[var(--paper)] px-[var(--cell)] py-12 max-[995px]:border-l min-[996px]:border-t min-[996px]:pb-12 min-[996px]:pt-8" {
                            (mark("-left-[7px] -top-[7px] max-[995px]:hidden")) (mark("-right-1.5 -top-[7px] max-[995px]:hidden"))
                            h2 class="os-h2 pb-2" { "Start with " span class="os-accent" data-start-name { "one company" } }
                            p class="os-desc mt-4" { b data-start-note data-ready="Your list is ready." { "Pick one you already know." } " An account is free." }
                            div class="mt-6 flex flex-wrap gap-2" { (start_button(ctx, "")) (second_button("/s", html! { "Browse all US stocks" })) }
                        }
                    }
                }
            }
        }
    }
}

pub async fn home(ctx: Ctx) -> Response {
    let body = html! {
        (hero(&ctx)) (markets()) (features(&ctx)) (freshness(&ctx)) (self_host(&ctx)) (community(&ctx)) (questions(&ctx)) (start(&ctx))
    };
    SitePage {
        title: "RustyStock: track stocks for free, with code you can read",
        description: "A free, open-source stock tracker with TradingView charts, watchlists, price alerts and nine markets. Run it yourself as one Rust program.",
        canonical: Some("/"),
        ..SitePage::default()
    }
    .show(&ctx, body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_example_crosses_where_the_email_hangs() {
        let average = |at: usize| 40.0 + at as f64 * 0.48;
        // Lower on the chart is a higher number, so under the average means greater.
        assert!((LINE[CROSS_AT] - average(CROSS_AT)).abs() < 0.01);
        assert!((5..CROSS_AT).all(|at| LINE[at] > average(at)));
        assert!((CROSS_AT + 1..LINE.len()).all(|at| LINE[at] < average(at)));
    }

    #[test]
    fn versions_come_from_the_manifest() {
        let found = dependencies();
        assert_eq!(found.len(), 8);
        assert!(found.contains(&("rusqlite", "0.32", "Database")), "{found:?}");
        assert!(found.contains(&("argon2", "0.5", "Passwords")), "{found:?}");
    }
}
