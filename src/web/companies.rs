//! The public directory at `/s` and the preview of each company. Ported from OpenStock's
//! `app/(marketing)/s/` and `components/site-pages/stocks/`.
//!
//! These pages never print a quote provider's figures: the free plans behind them don't allow it.

use super::{
    Ctx, assets,
    compare::GUIDES,
    encode,
    site::{
        self, Button, Fade, SitePage, ascii_field, button, divider, heading, mark_icon,
        marks_above, marks_below, page_head, star_button, text_link,
    },
    ui::{company_logo, logo_file},
};
use crate::{
    market::edgar::{self, Filing},
    messages::Lang,
    next_path::stock_path,
    numbers::short_date,
    symbols::{has_chart, is_international, to_tradingview},
    tickers::{self, TICKERS, Ticker, by_sector, index_label, rank, sector_anchor},
};
use axum::{
    extract::{Path, Query},
    response::Response,
};
use chrono::NaiveDate;
use maud::{Markup, html};
use serde::Deserialize;
use serde_json::{Value, json};
use std::time::Duration;

#[derive(Deserialize)]
pub struct Search {
    #[serde(default)]
    q: String,
    #[serde(default)]
    sector: String,
}

/// Straight to the full page for someone signed in, to the preview for everyone else.
pub fn company_path(ctx: &Ctx, symbol: &str) -> String {
    if ctx.user.is_some() { stock_path(symbol) } else { format!("/s/{}", encode(symbol)) }
}

fn indexes(ticker: &Ticker) -> String {
    ticker.indexes.iter().map(|id| index_label(id)).collect::<Vec<_>>().join(", ")
}

/// One company. Cells are styled by their place, so the rows stay light: there are over 500.
fn row(ctx: &Ctx, ticker: &Ticker, shown: bool, find: &str) -> Markup {
    let (symbol, name) = (&ticker.symbol, &ticker.name);
    html! {
        tr hidden[!shown] data-find=(find) {
            th scope="row" {
                div {
                    @match logo_file(symbol) {
                        Some((file, light)) => img src=(assets::url(&format!("logos/{file}"))) alt="" width="32" height="32" loading="lazy" class=[light.then_some("light")];,
                        None => i aria-hidden="true" { (name.chars().next().unwrap_or('?')) },
                    }
                    p {
                        a href=(company_path(ctx, symbol)) { (name) }
                        span { (symbol) " · " (ticker.exchange) }
                    }
                }
            }
            td { (symbol) }
            td { (ticker.sub_industry) }
            td { (ticker.exchange) }
            td { (indexes(ticker)) }
            td { button type="button" data-star=(symbol) data-name=(name) aria-pressed="false" aria-label=(format!("Add {name} to your list")) {} }
        }
    }
}

/// Every row is always in the page, so the script can filter them as someone types. Without it the
/// form asks the server, which hides the same rows.
pub async fn directory(ctx: Ctx, Query(query): Query<Search>) -> Response {
    let total = TICKERS.len();
    let mut count = 0;
    let sectors: Vec<_> = by_sector()
        .into_iter()
        .map(|(sector, mut companies)| {
            companies.sort_by_key(|ticker| ticker.name.to_lowercase());
            let wanted = query.sector.is_empty() || query.sector == sector;
            let rows: Vec<_> = companies
                .into_iter()
                .map(|ticker| {
                    let text = ticker.search_text();
                    let shown = wanted && rank(&text, &query.q).is_some();
                    count += usize::from(shown);
                    (ticker, text, shown)
                })
                .collect();
            (sector, rows)
        })
        .collect();

    let title = "US stocks: every S&P 500 and Nasdaq-100 company";
    let description = format!(
        "Find any of {total} S&P 500 and Nasdaq-100 companies by name, ticker, industry or sector. Each page has the basics; a free account opens the chart, news, financials and filings."
    );
    let lead = html! { b { "Every S&P 500 and " span class="whitespace-nowrap" { "Nasdaq-100" } " company is here." } " Open one for the basics. A free account opens its chart, news and filings." };
    let body = html! {
        (page_head("Find a", "company.", lead, None))
        section class="os-section -mt-px" data-finder data-total=(total) {
            (divider(1, "Companies", 2))
            div class="os-container grid min-[996px]:grid-cols-12" {
                div class="os-cell max-[995px]:pb-0 min-[996px]:col-span-4 min-[996px]:self-center" { (heading("Search", &format!("all {total}"), "")) }
                form role="search" action="/s" class="os-cell grid content-center gap-x-4 gap-y-3 min-[640px]:grid-cols-[minmax(0,1fr)_240px] min-[996px]:col-span-8 min-[996px]:border-l min-[996px]:border-[var(--line)]" {
                    div class="os-field" {
                        label for="stocks-search" { "Company, ticker or industry" }
                        div class="relative" {
                            (mark_icon("search", "pointer-events-none absolute left-4 top-1/2 size-5 -translate-y-1/2 text-[var(--accent)]"))
                            input id="stocks-search" name="q" type="search" value=(query.q) placeholder="Apple, AAPL or banks" autocomplete="off" spellcheck="false" enterkeyhint="go" aria-describedby="stocks-search-hint" class="os-input !min-h-14 !pl-12 !text-[18px]";
                        }
                    }
                    div class="os-field" {
                        label for="stocks-sector" { "Sector" }
                        select id="stocks-sector" name="sector" class="os-input !min-h-14 cursor-pointer !text-[16px] transition-colors hover:!border-[var(--accent)]" {
                            option value="" { "All sectors" }
                            @for (sector, _) in &sectors { option value=(sector) selected[*sector == query.sector] { (sector) } }
                        }
                    }
                    p id="stocks-search-hint" class="os-desc max-[639px]:hidden" { "Press Enter to search." }
                    p role="status" class="os-mono self-center text-[var(--muted)] min-[640px]:text-right" { span data-count { (count) } " of " (total) " companies" }
                }
            }
            div data-tables hidden[count == 0] data-filtered[count < total] {
                div class="os-container os-rule-b" {
                    (marks_below())
                    @for (sector, rows) in &sectors {
                        table class="sk-table" id=(sector_anchor(sector)) data-sector=(sector) hidden[!rows.iter().any(|row| row.2)] {
                            colgroup { @for _ in 0..6 { col; } }
                            thead {
                                tr {
                                    th scope="col" { h2 { (sector) " " span class="os-mono" { (rows.len()) span class="sr-only" { " companies" } } } }
                                    @for name in ["Ticker", "Industry", "Exchange", "Index"] { th scope="col" { (name) } }
                                    th scope="col" { span class="sr-only" { "Your list" } }
                                }
                            }
                            tbody { @for (ticker, text, shown) in rows { (row(&ctx, ticker, *shown, text)) } }
                        }
                    }
                }
            }
            div data-nothing hidden[count > 0] class="os-container os-cell os-rule-t os-rule-b flex flex-col items-start gap-6 !py-10 [&[hidden]]:hidden" {
                p class="os-read max-w-[720px] [overflow-wrap:anywhere]" {
                    b { "No company here matches that." } " These pages cover the S&P 500 and the Nasdaq-100. The app searches further."
                }
                div class="flex flex-wrap gap-2" {
                    (button("/s", html! { "Clear the search" }))
                    (site::second_button("/dashboard", html! { "Search in the app" }))
                }
            }
        }
        section class="os-section" {
            (divider(2, "Beyond this list", 2))
            div class="os-container os-rule-b grid min-[996px]:grid-cols-12" {
                (marks_below())
                div class="os-cell flex flex-col items-start gap-6 !py-8 min-[996px]:col-span-7" {
                    p class="os-read max-w-[560px]" { b { "The app searches further." } " Sign in, press ⌘K and type a name or a ticker. Watchlists and alerts live there too." }
                    (button("/sign-in", html! { "Get started free" }))
                }
                div class="os-cell flex flex-col items-start gap-6 !py-8 max-[995px]:border-t max-[995px]:border-[var(--line)] min-[996px]:col-span-5 min-[996px]:border-l min-[996px]:border-[var(--line)]" {
                    p class="os-read" { b { "Choosing a tracker?" } " The guides compare RustyStock with the tools you may use now." }
                    span class="mt-auto" { (text_link("/compare", "Read the guides")) }
                }
            }
        }
    };
    let base = &ctx.app.config.base_url;
    let structured = json!({
        "@context": "https://schema.org",
        "@type": "CollectionPage",
        "name": title,
        "description": description,
        "url": format!("{base}/s"),
    });
    SitePage {
        title,
        description: &description,
        canonical: Some("/s"),
        structured: Some(structured),
        translated: false,
    }
    .show(&ctx, body)
}

// ---- one company ----

type Inside = (&'static str, &'static str);

const CHART: Inside = ("Chart and indicators", "Candles or a line, eight indicators");
const TECHNICALS: Inside = ("Technicals", "Oscillators and moving averages");
const FINANCIALS: Inside = ("Financials", "Income, margins and cash flow");
const WATCHLIST: Inside = ("Your watchlist", "Up to 50 companies, in named lists");

/// What the signed-in page has for this company. Other exchanges get no headlines, filings or
/// alerts there, and no chart where TradingView refuses it.
fn inside(us: bool, chart: bool, alerts: bool) -> Vec<Inside> {
    if us {
        let when = if alerts {
            "At your price or a moving average"
        } else {
            "On a server in realtime mode"
        };
        return vec![
            CHART,
            ("Price and key figures", "Market cap, P/E, EPS, dividend yield"),
            TECHNICALS,
            ("News", "Recent headlines"),
            FINANCIALS,
            WATCHLIST,
            ("SEC filings", "The latest reports, one click away"),
            ("Price alerts", when),
        ];
    }
    let mut found = vec![
        ("Price", "Delayed or end of day"),
        TECHNICALS,
        ("Company profile", "What the company does"),
        FINANCIALS,
        WATCHLIST,
    ];
    if chart {
        found.insert(0, CHART);
    }
    found
}

/// A ticker outside the list is shown when it ends in an exchange we know (`PKN.WA`).
fn elsewhere(raw: &str) -> Option<String> {
    let symbol = raw.trim().to_uppercase();
    let (ticker, suffix) = symbol.rsplit_once('.')?;
    let fits = (1..=15).contains(&ticker.len())
        && ticker.starts_with(|c: char| c.is_ascii_alphanumeric())
        && ticker.chars().all(|c| c.is_ascii_alphanumeric() || "&-".contains(c))
        && (1..=3).contains(&suffix.len());
    (fits && is_international(&symbol)).then_some(symbol)
}

fn day(filing: &Filing) -> String {
    let filed = NaiveDate::parse_from_str(&filing.filed, "%Y-%m-%d");
    let when = filed.map_or_else(|_| filing.filed.clone(), |day| short_date(Lang::En, day));
    format!("{}, {when}", filing.form)
}

pub async fn company(ctx: Ctx, Path(raw): Path<String>) -> Response {
    let ticker = tickers::find(&raw);
    let Some(symbol) = ticker.map(|ticker| ticker.symbol.clone()).or_else(|| elsewhere(&raw))
    else {
        return site::not_found(ctx).await;
    };
    // The page doesn't wait long for the SEC. Without an answer it doesn't mention reports at all.
    let facts = match ticker {
        Some(ticker) => {
            let ask = ctx.app.market.facts(&ticker.cik);
            tokio::time::timeout(Duration::from_secs(4), ask).await.ok().flatten()
        }
        None => None,
    };
    let tradingview = to_tradingview(&symbol);
    let venue = tradingview.split_once(':').map_or("", |(exchange, _)| exchange);
    let chart = has_chart(&tradingview);
    let name = ticker.map_or(symbol.as_str(), |ticker| ticker.name.as_str());
    let intro = match ticker {
        Some(ticker) => ticker.intro(facts.is_some()),
        None => format!(
            "{symbol} is listed on {}. Its {}technicals, company profile and financials open with a free RustyStock account. This page does not include a price quote.",
            if venue.is_empty() { "an exchange outside the US" } else { venue },
            if chart { "chart, " } else { "" },
        ),
    };
    let title = match ticker {
        Some(_) => format!(
            "{name} ({symbol}) stock: {}",
            if facts.is_some() {
                "sector, index and latest SEC reports"
            } else {
                "exchange, sector and index"
            }
        ),
        None => format!("{symbol} stock"),
    };

    let sector_link = |ticker: &Ticker| html! { a href=(format!("/s#{}", sector_anchor(&ticker.sector))) class="os-link os-link--ink" { (ticker.sector) } };
    let exchange = ticker.map_or(venue, |ticker| ticker.exchange.as_str());
    let mut about =
        vec![("Exchange", html! { (if exchange.is_empty() { "Not listed" } else { exchange }) })];
    match ticker {
        Some(ticker) => {
            about.push(("Sector", sector_link(ticker)));
            about.push(("Industry", html! { (ticker.sub_industry) }));
            about.push(("Index", html! { (indexes(ticker)) }));
        }
        None => about.push(("Ticker", html! { (symbol) })),
    }
    if let Some(facts) = &facts {
        let filing =
            |filing: &Option<Filing>| html! { (filing.as_ref().map_or("Not listed".into(), day)) };
        about.push(("Annual report", filing(&facts.annual)));
        about.push(("Quarterly report", filing(&facts.quarterly)));
    }
    let total = if ticker.is_some() { 2 } else { 1 };

    let body = html! {
        article {
            div class="os-container flex flex-col gap-3 px-[var(--cell)] pb-4 pt-3" {
                nav aria-label="Breadcrumb" {
                    ol class="os-mono flex flex-wrap items-center gap-x-2 text-[var(--muted)]" {
                        li { a href="/s" class="os-link os-link--ink" { (if ticker.is_some() { "US stocks" } else { "Stocks" }) } }
                        @if let Some(ticker) = ticker { li aria-hidden="true" { "/" } li { (sector_link(ticker)) } }
                        li aria-hidden="true" { "/" }
                        li aria-current="page" { (symbol) }
                    }
                }
                div class="flex min-w-0 items-center gap-3" {
                    (company_logo(&symbol, name, 44, ""))
                    h1 class="os-h3 min-w-0 [overflow-wrap:anywhere]" {
                        @if ticker.is_some() { (name) " " }
                        span class="os-accent" { (symbol) }
                    }
                }
            }
            section aria-label="Company facts and the full page" class="os-container os-rule-t os-rule-b grid min-[996px]:grid-cols-12" {
                (marks_above()) (marks_below())
                div class="flex min-w-0 flex-col min-[996px]:col-span-4" {
                    dl class="flex flex-1 flex-col" {
                        @for (name, value) in &about {
                            div class="flex min-h-12 flex-1 items-center justify-between gap-4 border-b border-[var(--line)] px-[var(--cell)] py-2" {
                                dt class="os-label shrink-0 text-[var(--muted)]" { (name) }
                                dd class="text-right text-[15px] leading-5" { (value) }
                            }
                        }
                    }
                    div class="flex min-h-14 items-center gap-1 px-1 min-[768px]:px-3" {
                        (star_button(&symbol, name))
                        p class="os-desc" data-star-note=(symbol) data-on="On your list, kept in this browser." { "Star it to add it to your list." }
                    }
                }
                div class="min-w-0 max-[995px]:border-t max-[995px]:border-[var(--line)] min-[996px]:col-span-8 min-[996px]:border-l min-[996px]:border-[var(--line)]" {
                    (locked(&ctx, &symbol, &inside(ticker.is_some(), chart, ctx.app.config.alerts_enabled())))
                }
            }
            (section(1, total, "About", "About", &symbol, about_cells(ticker, &symbol, &intro, chart, facts.is_some())))
            @if let Some(ticker) = ticker { (section(2, total, "Companies", "More in", &ticker.sector, peers(&ctx, ticker))) }
        }
    };
    let path = format!("/s/{}", encode(&symbol));
    let structured = structured(&ctx, ticker, &symbol, name, &path);
    SitePage {
        title: &title,
        description: &intro,
        canonical: ticker.map(|_| path.as_str()),
        structured: Some(structured),
        translated: false,
    }
    .show(&ctx, body)
}

/// Stands where the chart is on the full page: what is inside, and the way in.
fn locked(ctx: &Ctx, symbol: &str, inside: &[Inside]) -> Markup {
    let full = stock_path(symbol);
    let next = encode(&full);
    let (line, accent) = if ctx.user.is_some() {
        ("The full page", "is in your dashboard.")
    } else {
        ("The full page is free.", "Sign in to open it.")
    };
    html! {
        div class="relative isolate flex h-full flex-col justify-between gap-6 overflow-hidden p-[var(--cell)] min-[996px]:min-h-[516px]" {
            (ascii_field(34, 9, Fade::Left, "absolute right-0 top-0 -z-10 max-[767px]:hidden"))
            h2 data-kind="rise" class="os-reveal os-h2 max-w-[560px] pb-2" { (line) br; span class="os-accent" { (accent) } }
            // On a phone the buttons come first: the list has nothing to press.
            ul class="grid gap-x-8 border-b border-[var(--line)] bg-[var(--paper)] max-[639px]:order-last min-[640px]:grid-cols-2" {
                @for (name, what) in inside {
                    li class="border-t border-[var(--line)] py-2.5" {
                        p class="text-[16px] font-medium leading-6" { (name) }
                        p class="os-label text-[var(--muted)]" { (what) }
                    }
                }
            }
            div class="flex flex-wrap gap-2" {
                @if ctx.user.is_some() {
                    (button(&full, html! { "Open " (symbol) " in your dashboard" }))
                } @else {
                    a href=(format!("/sign-in?next={next}")) rel="nofollow" class="os-btn os-btn--primary" { "Sign in to open " (symbol) }
                    @if ctx.app.config.allow_signups {
                        a href=(format!("/sign-up?next={next}")) rel="nofollow" class="os-btn os-btn--secondary" { "Create a free account" }
                    }
                }
            }
        }
    }
}

fn section(index: u32, total: u32, label: &str, title: &str, accent: &str, body: Markup) -> Markup {
    html! {
        section class=(if index == 1 { "os-section pt-8" } else { "os-section" }) {
            (divider(index, label, total))
            div class="os-container os-cell !pb-4 !pt-6 min-[996px]:!pb-6 min-[996px]:!pt-8" { (heading(title, accent, "pb-2")) }
            div class="os-container os-rule-t os-rule-b" { (marks_above()) (marks_below()) (body) }
        }
    }
}

fn about_cells(
    ticker: Option<&Ticker>,
    symbol: &str,
    intro: &str,
    chart: bool,
    reports: bool,
) -> Markup {
    let mut questions = vec![(
        format!("Where is the {symbol} {}price?", if chart { "chart and " } else { "" }),
        format!(
            "On its full page, inside the app. Sign in, or create a free account, and it opens there with the technicals, {} and financials. This public page does not print a quote.",
            if ticker.is_some() { "news" } else { "company profile" }
        ),
    )];
    if let Some(ticker) = ticker.filter(|_| reports) {
        questions.push((
            "Where do the report dates come from?".into(),
            format!("From the SEC’s EDGAR submissions feed for CIK {}. The annual report is a Form 10-K, or a 20-F or 40-F for a foreign issuer. RustyStock is not affiliated with the SEC.", ticker.cik),
        ));
    }
    html! {
        div class="grid min-[996px]:grid-cols-12" {
            div class="os-cell min-[996px]:col-span-5" {
                p class="os-desc" { (intro) }
                h3 class="os-label mt-8" { "Guides" }
                ul class="mt-2" { @for guide in &GUIDES[..4] { li class="py-2" { (text_link(&format!("/compare/{}", guide.slug), &guide.title)) } } }
            }
            dl class="max-[995px]:border-t max-[995px]:border-[var(--line)] min-[996px]:col-span-7 min-[996px]:border-l min-[996px]:border-[var(--line)]" {
                @for (at, (question, answer)) in questions.iter().enumerate() {
                    div class=(if at == 0 { "os-cell" } else { "os-cell border-t border-[var(--line)]" }) {
                        dt class="text-[18px] font-medium leading-[26px] tracking-[-0.012em]" { (question) }
                        dd class="os-desc mt-2" { (answer) }
                    }
                }
            }
        }
    }
}

fn peers(ctx: &Ctx, ticker: &Ticker) -> Markup {
    let (before, after) = ticker.neighbours();
    html! {
        nav aria-label=(format!("Companies in {}", ticker.sector)) {
            ul class="mx-px grid grid-cols-2 gap-px bg-[var(--line)] min-[996px]:grid-cols-4" {
                @for peer in ticker.related(8) {
                    li class="bg-[var(--paper)]" {
                        a href=(company_path(ctx, &peer.symbol)) class="os-row-hover flex h-full min-h-20 items-center gap-3 p-4 focus-visible:-outline-offset-2" {
                            (company_logo(&peer.symbol, &peer.name, 32, ""))
                            span class="min-w-0" {
                                span class="block text-[15px] font-medium leading-5" { (peer.name) }
                                span class="os-mono text-[var(--muted)]" { (peer.symbol) }
                            }
                        }
                    }
                }
            }
            p class="os-cell flex flex-wrap gap-x-6 gap-y-3 border-t border-[var(--line)]" {
                @if let Some(before) = before { (text_link(&before.path(), &format!("Previous: {}", before.symbol))) }
                @if let Some(after) = after { (text_link(&after.path(), &format!("Next: {}", after.symbol))) }
                (text_link("/s", "All US stocks"))
            }
        }
    }
}

fn structured(ctx: &Ctx, ticker: Option<&Ticker>, symbol: &str, name: &str, path: &str) -> Value {
    let base = &ctx.app.config.base_url;
    let mut steps = vec![("RustyStock".to_owned(), "/".to_owned())];
    if let Some(ticker) = ticker {
        steps.push(("US stocks".into(), "/s".into()));
        steps.push((ticker.sector.clone(), format!("/s#{}", sector_anchor(&ticker.sector))));
    }
    steps.push((format!("{name} ({symbol})"), path.to_owned()));
    let steps: Vec<_> = steps
        .iter()
        .enumerate()
        .map(|(at, (name, path))| {
            json!({ "@type": "ListItem", "position": at + 1, "name": name, "item": format!("{base}{path}") })
        })
        .collect();
    let url =
        ticker.map_or_else(|| format!("{base}{path}"), |ticker| edgar::browse_url(&ticker.cik));
    json!({
        "@context": "https://schema.org",
        "@graph": [
            { "@type": "BreadcrumbList", "itemListElement": steps },
            { "@type": "Corporation", "name": name, "tickerSymbol": symbol, "url": url },
        ],
    })
}

/// "Get started", or the app itself for someone who has.
pub fn start_button(ctx: &Ctx, class: &str) -> Markup {
    let (href, label) = match ctx.user {
        Some(_) => ("/dashboard", "Open your dashboard"),
        None => ("/sign-in", "Get started free"),
    };
    Button { href, class, ..Button::default() }.show(html! { (label) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_known_exchanges_have_a_preview() {
        assert_eq!(elsewhere("pkn.wa").as_deref(), Some("PKN.WA"));
        assert_eq!(elsewhere("2222.SR").as_deref(), Some("2222.SR"));
        for bad in ["NOPE", "x.zz", ".WA", "<b>.WA", "ABCDEFGHIJKLMNOP.WA"] {
            assert_eq!(elsewhere(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_refused_chart_is_not_promised() {
        assert!(!inside(false, false, true).contains(&CHART));
        assert_eq!(inside(false, true, true)[0], CHART);
        assert_eq!(inside(true, true, true).len(), 8);
    }
}
