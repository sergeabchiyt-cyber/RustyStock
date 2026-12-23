//! The page frame, and the small pieces several pages share.

use super::{Ctx, Theme, assets, encode, stock_url};
use crate::{
    db::List,
    format,
    i18n::{Lang, m},
    market::{News, Quote, Spark},
};
use axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
};
use maud::{DOCTYPE, Markup, PreEscaped, html};
use serde_json::json;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Nav {
    None,
    Markets,
    Companies,
    Watchlist,
    Alerts,
}

pub struct Page<'a> {
    pub title: &'a str,
    pub description: Option<&'a str>,
    pub nav: Nav,
    /// Load the chart code too.
    pub chart: bool,
}

impl<'a> Page<'a> {
    pub fn new(title: &'a str, nav: Nav) -> Self {
        Self { title, description: None, nav, chart: false }
    }

    pub fn render(self, ctx: &Ctx, body: Markup) -> Markup {
        let lang = ctx.lang;
        let theme = match ctx.theme {
            Theme::Auto => None,
            other => Some(other.id()),
        };
        html! {
            (DOCTYPE)
            html lang=(lang.code()) dir=(lang.dir()) data-theme=[theme] {
                head {
                    meta charset="utf-8";
                    meta name="viewport" content="width=device-width, initial-scale=1";
                    title { (self.title) @if self.title != "RustyStock" { " | RustyStock" } }
                    @if let Some(text) = self.description { meta name="description" content=(text); }
                    meta name="color-scheme" content="light dark";
                    link rel="icon" type="image/svg+xml" href=(assets::url("logo.svg"));
                    link rel="preload" as="font" type="font/woff2" crossorigin href="/assets/fonts/archivo-latin.woff2";
                    link rel="stylesheet" href=(assets::url("app.css"));
                    script defer src=(assets::url("app.js")) {}
                    @if self.chart { script defer src=(assets::url("chart.js")) {} }
                }
                body data-signed-in=[ctx.user.is_some().then_some("1")] {
                    a class="skip" href="#main" { (lang.t(m::SKIP)) }
                    (header(ctx, self.nav))
                    nav class="tabs" data-tabs hidden aria-label=(lang.t(m::OPEN_STOCKS)) {}
                    main id="main" {
                        @if let Some(flash) = ctx.flash {
                            p class={ "flash" @if flash.bad { " bad" } } role="status" data-flash { (lang.t(flash.text)) }
                        }
                        (body)
                    }
                    footer class="foot" {
                        p { (lang.t(m::DISCLAIMER)) }
                        p { (lang.t(m::DATA_CREDIT)) " " a href="/api" { (lang.t(m::API)) } }
                        p {
                            (lang.t(m::FREE_SOFTWARE)) " " a href="/license" { bdi { "AGPL-3.0" } }
                            @if let Some(url) = &ctx.app.config.source_url {
                                (lang.comma()) a href=(url) { (lang.t(m::SOURCE_CODE)) }
                            }
                        }
                    }
                    (search_dialog(lang))
                    script type="application/json" id="strings" { (PreEscaped(strings(ctx))) }
                }
            }
        }
    }
}

/// Text the scripts need. `<` is escaped so nothing in here can close the script tag.
fn strings(ctx: &Ctx) -> String {
    let t = |message| ctx.t(message);
    json!({
        "locale": match ctx.lang { Lang::Pl => "pl-PL", _ => "en-US" },
        "poll": ctx.app.config.quote_ttl.as_secs().max(15) * 1000,
        "noResults": t(m::NO_RESULTS),
        "searchFailed": t(m::SEARCH_FAILED),
        "close": t(m::CLOSE),
        "star": t(m::STAR),
        "unstar": t(m::UNSTAR),
        "failed": t(m::REQUEST_FAILED),
        "deleteSure": t(m::DELETE_SURE),
        "loading": t(m::LOADING),
        "chartFailed": t(m::CHART_FAILED),
        "noData": t(m::CHART_EMPTY),
        "volume": t(m::VOLUME),
        "months": t(m::MONTHS),
    })
    .to_string()
    .replace('<', "\\u003c")
}

pub fn logo() -> Markup {
    html! {
        svg class="mark" viewBox="0 0 24 26" aria-hidden="true" {
            path class="mark-up" d="M4.500 3h2v4H9v12H6.500v4h-2v-4H2V7h2.500z" {}
            path class="mark-down" d="M17.500 1h2v5H22v9h-2.500v7h-2v-7H15V6h2.500z" {}
        }
    }
}

fn header(ctx: &Ctx, nav: Nav) -> Markup {
    let lang = ctx.lang;
    let link = |to: Nav, url: &str, label: Markup| {
        html! { a href=(url) aria-current=[(to == nav).then_some("page")] { (label) } }
    };
    html! {
        header class="top" {
            a class="brand" href="/" { (logo()) "RustyStock" }
            nav class="links" aria-label=(lang.t(m::MAIN_MENU)) {
                (link(Nav::Markets, "/markets", html! { (lang.t(m::MARKETS)) }))
                (link(Nav::Companies, "/companies", html! { (lang.t(m::COMPANIES)) }))
                (link(Nav::Watchlist, "/watchlist", html! { (lang.t(m::WATCHLIST)) }))
                (link(Nav::Alerts, "/alerts", html! {
                    (lang.t(m::ALERTS))
                    @if ctx.unseen_alerts > 0 { span class="badge" { (ctx.unseen_alerts) } }
                }))
            }
            a class="find" href="/companies" data-open-search {
                (icon_search())
                span { (lang.t(m::SEARCH_PROMPT)) }
                kbd { "/" }
            }
            details class="menu" {
                summary {
                    @match &ctx.user {
                        Some(user) => { span class="who" { (user.name.chars().next().unwrap_or('?').to_uppercase()) } span class="sr" { (lang.t(m::ACCOUNT)) } }
                        None => { (icon_menu()) span class="sr" { (lang.t(m::MENU)) } }
                    }
                }
                div class="sheet" {
                    @match &ctx.user {
                        Some(user) => {
                            p class="dim" { (user.email) }
                            a href="/account" { (lang.t(m::ACCOUNT)) }
                            form method="post" action="/sign-out" { button type="submit" { (lang.t(m::SIGN_OUT)) } }
                        }
                        None => {
                            a href="/sign-in" { (lang.t(m::SIGN_IN)) }
                            @if ctx.app.config.allow_signups { a href="/sign-up" { (lang.t(m::SIGN_UP)) } }
                        }
                    }
                    form method="post" action="/preferences" {
                        input type="hidden" name="next" value=(ctx.here);
                        fieldset {
                            legend { (lang.t(m::LANGUAGE)) }
                            @for option in Lang::ALL {
                                button type="submit" name="lang" value=(option.code()) lang=(option.code()) aria-pressed=(option == lang) { (option.name()) }
                            }
                        }
                        fieldset {
                            legend { (lang.t(m::THEME)) }
                            @for (theme, label) in [(Theme::Auto, m::THEME_AUTO), (Theme::Light, m::THEME_LIGHT), (Theme::Dark, m::THEME_DARK)] {
                                button type="submit" name="theme" value=(theme.id()) aria-pressed=(theme == ctx.theme) { (lang.t(label)) }
                            }
                        }
                    }
                }
            }
        }
    }
}

fn search_dialog(lang: Lang) -> Markup {
    html! {
        dialog class="search" data-search aria-label=(lang.t(m::SEARCH)) {
            form method="dialog" {
                (icon_search())
                input type="search" name="q" autocomplete="off" spellcheck="false" maxlength="60"
                    placeholder=(lang.t(m::SEARCH_PROMPT)) aria-label=(lang.t(m::SEARCH_PROMPT)) aria-controls="results";
                button type="submit" value="close" { (lang.t(m::CLOSE)) }
            }
            ul id="results" {}
            p class="dim" data-search-note role="status" { (lang.t(m::SEARCH_HINT)) }
        }
    }
}

// ---- icons ----

fn icon(path: &'static str, class: &'static str) -> Markup {
    html! { svg class={ "icon " (class) } viewBox="0 0 20 20" aria-hidden="true" { path d=(path) {} } }
}

fn icon_search() -> Markup {
    icon("M13.500 13.500 18 18M15 8.500a6.500 6.500 0 1 1-13 0 6.500 6.500 0 0 1 13 0Z", "")
}

fn icon_menu() -> Markup {
    icon("M3 5.500h14M3 10h14M3 14.500h14", "")
}

pub fn icon_star() -> Markup {
    icon(
        "m10 2.300 2.400 4.900 5.400.8-3.900 3.800.9 5.400-4.800-2.600-4.800 2.600.9-5.400L2.200 8l5.400-.8z",
        "star",
    )
}

pub fn icon_close() -> Markup {
    icon("m5 5 10 10M15 5 5 15", "")
}

// ---- shared pieces ----

pub fn price(lang: Lang, quote: &Quote) -> Markup {
    html! {
        span class="n" data-q=(quote.symbol) data-f="price" data-dp=(quote.decimals) {
            (format::number(lang, quote.price, quote.decimals))
        }
    }
}

pub fn percent(lang: Lang, quote: &Quote) -> Markup {
    html! {
        span class={ "n " (format::tone(quote.change_pct)) } data-q=(quote.symbol) data-f="pct" {
            (format::percent(lang, quote.change_pct))
        }
    }
}

/// Where the price sits between the lowest and highest of the year.
pub fn range_bar(
    lang: Lang,
    low: Option<f64>,
    high: Option<f64>,
    price: f64,
    decimals: u8,
) -> Markup {
    let Some((low, high)) = low.zip(high).filter(|(low, high)| high > low) else {
        return html! { span class="dim" { "–" } };
    };
    let at = ((price - low) / (high - low) * 100.0).clamp(0.0, 100.0);
    let (low, high) = (format::number(lang, low, decimals), format::number(lang, high, decimals));
    html! {
        span class="range n" {
            span { (low) }
            svg aria-hidden="true" {
                line x1="0" x2="100%" y1="50%" y2="50%" {}
                rect x=(format!("{:.1}%", at * 0.96)) y="0" width="4%" height="100%" {}
            }
            span { (high) }
        }
    }
}

/// A line of today's prices against the close before.
pub fn sparkline(spark: &Spark, quote: &Quote) -> Markup {
    const W: f64 = 160.0;
    const H: f64 = 40.0;
    if spark.closes.len() < 2 {
        return html! { svg class="spark" viewBox="0 0 160 40" aria-hidden="true" {} };
    }
    let base = quote.price - quote.change;
    let low = spark.closes.iter().copied().fold(base, f64::min);
    let high = spark.closes.iter().copied().fold(base, f64::max);
    let span = if high > low { high - low } else { 1.0 };
    let y = |value: f64| H - 2.0 - (value - low) / span * (H - 4.0);
    // Leave the rest of an unfinished session empty, so the line shows how far the day has got.
    let slots = spark
        .session
        .map_or(0, |(start, end)| ((end - start) / 900).clamp(0, 120) as usize)
        .max(spark.closes.len() - 1);
    let step = W / slots as f64;
    let points: Vec<String> = spark
        .closes
        .iter()
        .enumerate()
        .map(|(i, value)| format!("{:.1},{:.1}", i as f64 * step, y(*value)))
        .collect();
    html! {
        svg class={ "spark " (format::tone(quote.change_pct)) } viewBox="0 0 160 40" preserveAspectRatio="none" aria-hidden="true" {
            line x1="0" x2="160" y1=(format!("{:.1}", y(base))) y2=(format!("{:.1}", y(base))) {}
            polyline points=(points.join(" ")) {}
        }
    }
}

pub fn news_list(lang: Lang, news: &[News]) -> Markup {
    let now = crate::db::now();
    html! {
        ul class="news" {
            @for item in news {
                li {
                    a href=(item.url) target="_blank" rel="noopener noreferrer" { (item.title) }
                    p class="dim" {
                        (item.publisher) (lang.comma()) (format::ago(lang, item.time, now))
                        @for symbol in &item.symbols {
                            " " a class="tag" href=(stock_url(symbol)) dir="ltr" { (symbol) }
                        }
                    }
                }
            }
        }
    }
}

/// A star that works as a plain form and gets upgraded by the script.
pub fn star(ctx: &Ctx, symbol: &str, starred: bool) -> Markup {
    let label = ctx.t(if starred { m::UNSTAR } else { m::STAR });
    let action = if starred { "/items/remove" } else { "/items/add" };
    html! {
        form method="post" action=(action) class="star-form" data-star=(symbol) {
            input type="hidden" name="symbol" value=(symbol);
            input type="hidden" name="next" value=(ctx.here);
            button type="submit" class="icon-button" aria-pressed=(starred) title=(label) aria-label=(format!("{label}: {symbol}")) { (icon_star()) }
        }
    }
}

/// A menu that files a symbol into one of the user's named lists.
pub fn file_into(ctx: &Ctx, lists: &[List], symbol: &str) -> Markup {
    let named: Vec<&List> = lists.iter().filter(|list| !list.starred).collect();
    html! {
        @if !named.is_empty() {
            form method="post" action="/items/add" class="file-form" data-autosubmit {
                input type="hidden" name="symbol" value=(symbol);
                input type="hidden" name="next" value=(ctx.here);
                select name="list" required aria-label=(format!("{}: {symbol}", ctx.t(m::ADD_TO_LIST))) {
                    option value="" selected { (ctx.t(m::ADD_TO_LIST)) }
                    @for list in named {
                        option value=(list.id) disabled[list.symbols.iter().any(|s| s == symbol)] { (list.name) }
                    }
                }
                button type="submit" class="no-script" { (ctx.t(m::ADD)) }
            }
        }
    }
}

// ---- whole pages for when there is nothing else to show ----

pub fn message_page(ctx: &Ctx, status: StatusCode, title: &str, text: &str) -> Response {
    let body = html! {
        section class="message" {
            h1 { (title) }
            p { (text) }
            p { a class="button" href="/markets" { (ctx.t(m::GO_MARKETS)) } }
        }
    };
    (status, Page::new(title, Nav::None).render(ctx, body)).into_response()
}

pub async fn not_found(ctx: Ctx) -> Response {
    message_page(&ctx, StatusCode::NOT_FOUND, ctx.t(m::NOT_FOUND), ctx.t(m::NOT_FOUND_TEXT))
}

pub fn feed_down(ctx: &Ctx) -> Response {
    message_page(ctx, StatusCode::BAD_GATEWAY, ctx.t(m::FEED_DOWN), ctx.t(m::FEED_DOWN_TEXT))
}

pub fn sign_in_url(ctx: &Ctx) -> String {
    format!("/sign-in?next={}", encode(&ctx.here))
}
