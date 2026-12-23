//! About, help, how it works, and what search engines read. Ported from OpenStock's
//! `app/(marketing)/about/`, `components/site-pages/info/` and `lib/seo/`; the facts are
//! RustyStock's.

use super::{
    Ctx,
    companies::start_button,
    compare::{GUIDES, cell_grid, cell_link},
    site::{
        Fade, OPENSTOCK, SitePage, ascii_field, button, divider, heading, inline_link, marks_below,
        page_head, reveal, second_button, text_link,
    },
};
use crate::tickers::TICKERS;
use axum::{
    http::header,
    response::{IntoResponse, Response},
};
use maud::{Markup, html};
use std::fmt::Write;

fn read(text: Markup) -> Markup {
    html! { p data-kind="rise" class="os-reveal os-read max-w-[760px]" { (text) } }
}

fn code(text: &str) -> Markup {
    html! { code class="os-code text-[var(--ink)]" { (text) } }
}

// ---- about ----

pub async fn about(ctx: Ctx) -> Response {
    let source = ctx.app.config.source_url.as_deref();
    let principles = [
        (
            "Open access",
            "Charts, watchlists and research come with a free account. There is no paid plan and nothing to unlock.",
            Some(("Browse the stock pages", "/s")),
        ),
        (
            "Open source",
            "Every rule behind a price, an alert or an email can be read, checked and changed.",
            source.map(|url| ("Read the code", url)),
        ),
        (
            "Yours to run",
            "One program and one database file, on your own computer or a small server, with your own keys.",
            Some(("See the setup", "/#self-host")),
        ),
    ];
    let facts = [
        ("Rust", "The whole server"),
        ("SQLite", "One file for accounts and lists"),
        ("AGPL-3.0", "The licence on the code"),
        ("3 languages", "English, Polish, Arabic"),
    ];
    let lead = html! { b { "We believe financial intelligence shouldn’t be locked behind paywalls." } " RustyStock is OpenStock, written again in Rust." };
    let actions = html! {
        @if let Some(url) = source { (button(url, html! { "See the code" })) }
        (second_button(OPENSTOCK, html! { "See OpenStock" }))
    };
    let body = html! {
        (page_head("Tools for", "everyone.", lead, Some(actions)))
        section class="os-section" {
            (divider(1, "Principles", 2))
            div class="os-container os-head" { (heading("What we won’t", "compromise on.", "pb-2 min-[996px]:w-2/3")) }
            ul class="os-container os-rule-t" {
                @for (index, (title, text, link)) in principles.iter().enumerate() {
                    li class="os-rule-b relative grid min-[768px]:grid-cols-[5fr_7fr]" {
                        (marks_below())
                        h3 class="os-h3 px-[var(--cell)] pb-2 pt-8 min-[768px]:py-10" { (title) }
                        (reveal("rise", index as u32 * 60, "flex flex-col items-start gap-5 px-[var(--cell)] pb-8 min-[768px]:border-l min-[768px]:border-[var(--line)] min-[768px]:py-10", html! {
                            p class="os-desc max-w-[560px]" { (text) }
                            @if let Some((label, href)) = link { (text_link(href, label)) }
                        }))
                    }
                }
            }
        }
        section class="os-section" {
            (divider(2, "Where it comes from", 2))
            div class="os-container os-rule-b grid min-[996px]:grid-cols-[5fr_7fr]" {
                div class="relative grid min-h-[280px] place-items-center overflow-hidden max-[995px]:border-b max-[995px]:border-[var(--line)]" {
                    (ascii_field(70, 36, Fade::Up, "absolute inset-0"))
                    (reveal("wipe-up", 0, "relative border border-[var(--line-strong)] bg-[var(--paper)] p-10", html! { p class="os-h2" { "OpenStock" } }))
                }
                div class="flex flex-col items-start gap-6 px-[var(--cell)] py-12 min-[996px]:border-l min-[996px]:border-[var(--line)] min-[996px]:py-20" {
                    (heading("A port of", "OpenStock.", "pb-2"))
                    div class="flex max-w-[600px] flex-col gap-4" {
                        p class="os-read" { b { "The product, the rules and the design are OpenStock’s." } " This is the same app on a different engine." }
                        p class="os-desc" {
                            "OpenStock is made by the " (inline_link("https://opendevsociety.org", "Open Dev Society"))
                            " and its contributors, and first went online in October 2025. RustyStock is a separate project. It is not run or endorsed by them, and its mistakes are its own."
                        }
                    }
                    (second_button("https://github.com/Open-Dev-Society", html! { "Open Dev Society on GitHub" }))
                }
            }
            ul class="os-container os-rule-b grid grid-cols-2 min-[996px]:grid-cols-4" {
                @for (index, (value, label)) in facts.iter().enumerate() {
                    li class=(format!("os-cell border-[var(--line)] {}", ["", "border-l", "max-[995px]:border-t min-[996px]:border-l", "border-l max-[995px]:border-t"][index])) {
                        p class="os-h4" { (value) }
                        p class="mt-2 text-base text-[var(--muted)]" { (label) }
                    }
                }
            }
        }
    };
    SitePage {
        title: "About",
        description: "What RustyStock is, and the project it comes from.",
        canonical: Some("/about"),
        ..SitePage::default()
    }
    .show(&ctx, body)
}

// ---- help ----

pub async fn help(ctx: Ctx) -> Response {
    let source = ctx.app.config.source_url.as_deref();
    let issues = source.filter(|url| url.contains("github.com")).map(|url| format!("{url}/issues"));
    let mut places = vec![
        (
            "How it works",
            "Data sources, background jobs and the AI behind the emails.",
            "Read the details",
            "/api-docs",
        ),
        (
            "The guides",
            "What RustyStock does well, and what it leaves out.",
            "Read the guides",
            "/compare",
        ),
    ];
    places.push(match &issues {
        Some(url) => (
            "Report a bug",
            "Found something broken? Say so where the code lives.",
            "Open an issue",
            url,
        ),
        None => (
            "Every company",
            "The S&P 500 and the Nasdaq-100, with a short page each.",
            "Browse the stocks",
            "/s",
        ),
    });
    let live = ctx.app.config.alerts_enabled();
    let text = |text: &str| html! { (text) };
    let faqs = [
        (
            "Is RustyStock really free?",
            text(
                "Yes. Charts, watchlists and research are free with an account; without one, a company page is a short preview. There is no paid plan.",
            ),
        ),
        (
            "How do I add a stock to my watchlist?",
            text(
                "Press ⌘K (or Search stocks in the sidebar), open the company, then press Watch. It shows up in your watchlist and in the sidebar.",
            ),
        ),
        (
            "Can I sort stocks into lists?",
            text(
                "Yes. Next to your starred watchlist of up to 50 stocks, you can make up to 10 named lists of 50 each. Add a stock to one with the list button on any watchlist row, or straight from search.",
            ),
        ),
        (
            "Is RustyStock in my language?",
            text(
                "The app, the sign-in pages and the emails are in English, Polish and Arabic, with Arabic laid out right to left. RustyStock follows your browser’s language, or pick one from Language in the sidebar. This public site is in English.",
            ),
        ),
        (
            "Where does the market data come from?",
            text(
                "Charts come from TradingView. Some exchanges are delayed, and each chart shows its own label. Quotes, watchlist prices and alerts come from Finnhub, or from Yahoo Finance on a server without a Finnhub key.",
            ),
        ),
        (
            "Which markets are supported?",
            text(
                "Stocks in the US, Canada, Australia, India (through BSE), Germany, Poland and Saudi Arabia, plus crypto and forex. India, Germany and Poland have end-of-day charts. Saudi Arabia has no chart, because TradingView doesn’t allow it on other sites. Saudi and Polish prices are delayed, from Yahoo Finance. Alerts work for US stocks and crypto.",
            ),
        ),
        (
            "My alert hasn’t fired.",
            html! {
                @if live { "Alerts are checked every few minutes, and fire once" } @else { "This server runs in cached mode, where alerts are paused. In realtime mode they are checked every few minutes, and fire once" }
                " when the price crosses your target, or the 20, 50, 100 or 200-day moving average you picked. Check the alert’s status on the " (inline_link("/watchlist", "watchlist page")) "."
            },
        ),
        (
            "How do I delete my account?",
            html! { "On your " (inline_link("/profile", "profile page")) ", at the bottom. Your profile, lists and alerts go with it, at once and for good." },
        ),
    ];
    let lead = html! { b { "Short answers to the common questions." } " For anything else, read how it works." };
    let body = html! {
        (page_head("How can we", "help?", lead, Some(start_button(&ctx, ""))))
        section class="os-section" {
            (divider(1, "Where to go", 2))
            div class="os-container os-head" { (heading("Three places to", "start.", "pb-2")) }
            ul class="os-container os-rule-t os-rule-b grid min-[768px]:grid-cols-3" {
                @for (title, text, link, href) in &places {
                    li class="border-[var(--line)] max-[767px]:[&+li]:border-t min-[768px]:[&+li]:border-l" {
                        (cell_link(href, html! {
                            span class="flex flex-col gap-2" { span class="os-h4" { (title) } span class="os-desc" { (text) } }
                            span class="mt-auto pt-6 font-medium text-[var(--accent)] underline-offset-4 group-hover:underline group-focus-visible:underline" { (link) }
                        }))
                    }
                }
            }
        }
        section id="faq" class="os-section" {
            (divider(2, "FAQ", 2))
            div class="os-container os-head" { (heading("Common", "questions.", "pb-2")) }
            ul class="os-container os-rule-t" {
                @for (index, (question, answer)) in faqs.iter().enumerate() {
                    li id=(format!("faq-{}", index + 1)) class="os-rule-b relative grid min-[768px]:grid-cols-[5fr_7fr]" {
                        (marks_below())
                        h3 class="os-h4 px-[var(--cell)] pt-6 min-[768px]:pb-6" { (question) }
                        (reveal("rise", 0, "px-[var(--cell)] pb-6 pt-2 min-[768px]:border-l min-[768px]:border-[var(--line)] min-[768px]:pt-7", html! { p class="os-desc max-w-[600px]" { (answer) } }))
                    }
                }
            }
        }
    };
    SitePage {
        title: "Help",
        description: "Answers to common questions about RustyStock.",
        canonical: Some("/help"),
        ..SitePage::default()
    }
    .show(&ctx, body)
}

// ---- how it works ----

const COVERAGE: [[&str; 3]; 6] = [
    ["US stocks, crypto", "See the chart’s label", "Yes"],
    ["Forex", "See the chart’s label", "No"],
    ["Canada, Australia", "Delayed", "No"],
    ["India (BSE), Germany", "End of day", "No"],
    ["Poland", "End of day", "Delayed, from Yahoo Finance; no alerts"],
    ["Saudi Arabia", "Not allowed in embeds", "Delayed, from Yahoo Finance; no alerts"],
];

const FLOW: [&str; 5] = [
    "Someone signs up, or Monday comes",
    "A task on the server starts",
    "The first AI provider writes the text",
    "The next one takes over if it fails",
    "The email goes out over SMTP",
];

const JOBS: [[&str; 3]; 3] = [
    [
        "On sign-up",
        "Welcome email",
        "A short intro written for the country, goal, risk and industry picked at sign-up. Without an AI provider it uses a standard text.",
    ],
    [
        "Mon 09:00 UTC",
        "Weekly news",
        "Sums up the week’s news for everyone who asked for it, with a one-click way to stop.",
    ],
    [
        "Every 5 min",
        "Price alerts",
        "Checks every active alert against the latest quotes, and moving-average alerts against daily closes from Yahoo Finance, then emails the owner when one fires. Realtime mode only.",
    ],
];

const STACK: [[&str; 3]; 9] = [
    [
        "Finnhub",
        "Quotes, company profiles, search and news. A pool of keys, rotated per request.",
        "https://finnhub.io",
    ],
    [
        "TradingView",
        "Charts, heatmaps, technicals and market widgets, embedded.",
        "https://www.tradingview.com/widget/",
    ],
    [
        "Yahoo Finance",
        "Saudi and Polish quotes, daily closes, and everything Finnhub does when no key is set.",
        "https://finance.yahoo.com",
    ],
    [
        "SEC EDGAR",
        "Company facts and filings for the S&P 500 and the Nasdaq-100.",
        "https://www.sec.gov/edgar",
    ],
    [
        "Adanos",
        "Optional: the sentiment card, from Reddit, X, news and Polymarket.",
        "https://adanos.org",
    ],
    ["AlphAI", "Optional: the scored news card on stock pages.", "https://alphai.io"],
    [
        "Axum and Tokio",
        "The web server and its background jobs, in one process.",
        "https://github.com/tokio-rs/axum",
    ],
    [
        "SQLite",
        "Accounts, watchlists, named lists and alerts, in one file.",
        "https://www.sqlite.org",
    ],
    [
        "Lettre",
        "Alerts, resets and the weekly email, through your own SMTP server.",
        "https://lettre.rs",
    ],
];

pub async fn api_docs(ctx: Ctx) -> Response {
    let modes = [
        (
            "Realtime",
            "Every 15 seconds",
            html! { "The default. Prices on screen refresh live, and price alerts are on." },
        ),
        (
            "Cached",
            "Hourly",
            html! { "Set " (code("DATA_MODE=cached")) " and quotes are fetched once an hour and shared by every user, so cost grows with symbols, not people. Price alerts are off." },
        ),
    ];
    let lead =
        html! { b { "A transparent look at what happens behind your market data and emails." } };
    let actions = html! {
        @if let Some(url) = &ctx.app.config.source_url { (button(url, html! { "Read the code" })) }
        ul class="flex w-full flex-wrap gap-2 pt-2" {
            @for chip in [concat!("v", env!("CARGO_PKG_VERSION")), "One binary", "Open source · AGPL-3.0"] { li class="os-chip" { (chip) } }
        }
    };
    let body = html! {
        (page_head("How RustyStock", "works.", lead, Some(actions)))
        section id="market-data" class="os-section" {
            (divider(1, "Market data", 4))
            div class="os-container os-head flex flex-col gap-5" {
                (heading("Two data modes,", "one cache.", "pb-2"))
                (read(html! { b { "Charts always stream from TradingView." } " Everything we price ourselves goes through a shared cache with timeouts, so a slow provider never stalls a page." }))
            }
            div class="os-container os-rule-t grid min-[768px]:grid-cols-2" {
                @for (name, cadence, text) in &modes {
                    div class="flex min-w-0 flex-col gap-4 border-[var(--line)] p-[var(--cell)] max-[767px]:[&+div]:border-t min-[768px]:gap-6 min-[768px]:[&+div]:border-l" {
                        h3 class="os-h4" { (name) }
                        div class="flex flex-col gap-3" {
                            p class="os-h3 os-accent" { (cadence) }
                            p class="os-desc max-w-[480px] [overflow-wrap:anywhere]" { (text) }
                        }
                    }
                }
            }
            div class="os-container os-rule-t os-rule-b" {
                table class="w-full border-collapse text-left" {
                    caption class="sr-only" { "What each market gets" }
                    thead {
                        tr class="os-mono align-bottom text-[var(--muted)]" {
                            th scope="col" class="w-[42%] px-[var(--cell)] py-4 font-normal min-[768px]:w-1/2" { "Market" }
                            th scope="col" class="px-2 py-4 font-normal min-[768px]:px-3" { "Charts" }
                            th scope="col" class="px-[var(--cell)] py-4 font-normal" { "Our quotes and alerts" }
                        }
                    }
                    tbody {
                        @for [market, charts, quotes] in COVERAGE {
                            tr class="os-rule-t os-row-hover" {
                                th scope="row" class="px-[var(--cell)] py-4 font-medium" { (market) }
                                td class="px-2 py-4 text-[var(--muted)] min-[768px]:px-3" { (charts) }
                                td class=(format!("px-[var(--cell)] py-4 {}", if quotes == "Yes" { "font-medium text-[var(--accent)]" } else { "text-[var(--muted)]" })) { (quotes) }
                            }
                        }
                    }
                }
            }
        }
        section id="ai" class="os-section" {
            (divider(2, "AI", 4))
            div class="os-container os-head flex flex-col gap-5" {
                (heading("Emails that don’t go down", "with a provider.", "pb-2 min-[996px]:w-3/4"))
                (read(html! { b { "Welcome emails and news summaries can be written by a language model." } " Gemini, MiniMax, Siray or any service with an OpenAI-compatible address, tried in turn. With none of them set, the emails go out with a standard text." }))
            }
            ol class="os-container os-rule-t os-rule-b grid min-[996px]:grid-cols-5" {
                @for (index, step) in FLOW.iter().enumerate() {
                    li class="relative flex items-baseline gap-4 border-[var(--line)] p-[var(--cell)] max-[995px]:[&+li]:border-t min-[996px]:flex-col min-[996px]:gap-10 min-[996px]:[&+li]:border-l" {
                        span class="os-mono text-[var(--accent)]" { (index + 1) }
                        span class="font-medium" { (step) }
                    }
                }
            }
        }
        section id="jobs" class="os-section" {
            (divider(3, "Background jobs", 4))
            div class="os-container os-head" { (heading("Three jobs keep", "things moving.", "pb-2")) }
            ul class="os-container os-rule-t" {
                @for [trigger, title, text] in JOBS {
                    li class="os-rule-b os-row-hover grid min-[768px]:grid-cols-[3fr_3fr_6fr] min-[768px]:[&>*+*]:border-l min-[768px]:[&>*+*]:border-[var(--line)] min-[768px]:[&>*]:py-6" {
                        p class="os-mono px-[var(--cell)] pt-5 !leading-8 text-[var(--accent)]" { (trigger) }
                        h3 class="os-h4 px-[var(--cell)]" { (title) }
                        div class="px-[var(--cell)] pb-5 pt-2" { p class="os-desc min-[768px]:pt-1" { (text) } }
                    }
                }
            }
        }
        section id="stack" class="os-section" {
            (divider(4, "Stack", 4))
            div class="os-container os-head" { (heading("Built on services", "you can inspect.", "pb-2")) }
            (cell_grid(false, "min-[640px]:grid-cols-2 min-[996px]:grid-cols-3", "", html! {
                @for [name, text, url] in STACK {
                    li { (cell_link(url, html! {
                        span class="os-h4 underline-offset-4 group-hover:underline group-focus-visible:underline" { (name) }
                        span class="os-desc" { (text) }
                    })) }
                }
            }))
        }
    };
    SitePage {
        title: "How it works",
        description: "RustyStock's data modes, market coverage, background jobs and the services behind them.",
        canonical: Some("/api-docs"),
        ..SitePage::default()
    }
    .show(&ctx, body)
}

// ---- for search engines ----

pub async fn robots(ctx: Ctx) -> Response {
    let private = [
        "/api/",
        "/auth/",
        "/dashboard",
        "/watchlist",
        "/profile",
        "/stocks",
        "/open",
        "/sign-in",
        "/sign-up",
        "/forgot-password",
        "/reset-password",
        "/unsubscribe",
    ];
    let mut text = "User-agent: *\nAllow: /\n".to_owned();
    for path in private {
        let _ = writeln!(text, "Disallow: {path}");
    }
    let _ = writeln!(text, "\nSitemap: {}/sitemap.xml", ctx.app.config.base_url);
    text.into_response()
}

fn sitemap_paths() -> Vec<String> {
    let pages = ["/", "/s", "/compare", "/about", "/help", "/api-docs"].map(str::to_owned);
    let guides = GUIDES.iter().map(|guide| format!("/compare/{}", guide.slug));
    pages.into_iter().chain(guides).chain(TICKERS.iter().map(|ticker| ticker.path())).collect()
}

pub async fn sitemap(ctx: Ctx) -> Response {
    let base = &ctx.app.config.base_url;
    let mut xml = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\n",
    );
    for path in sitemap_paths() {
        let _ = writeln!(xml, "<url><loc>{base}{path}</loc></url>");
    }
    xml.push_str("</urlset>\n");
    ([(header::CONTENT_TYPE, "application/xml; charset=utf-8")], xml).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sitemap_lists_every_public_page_once() {
        let mut paths = sitemap_paths();
        assert_eq!(paths.len(), 6 + GUIDES.len() + TICKERS.len());
        assert!(paths.iter().all(|path| !path.contains(['&', '<', ' '])));
        paths.sort();
        paths.dedup();
        assert_eq!(paths.len(), 6 + GUIDES.len() + TICKERS.len());
    }
}
