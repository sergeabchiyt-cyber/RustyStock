//! One symbol: price, chart, figures, technicals, financials, filings and news.

use super::{
    Ctx, alerts,
    layout::{self, Nav, Page},
};
use crate::{
    format,
    i18n::{Msg, m},
    market::{Company, Filing, MarketError, Period, Quote, Range, clean_symbol, universe},
    ta::{self, Lean, Reading, Technicals, Trend},
};
use axum::{
    extract::Path,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use maud::{Markup, html};

pub async fn show(ctx: Ctx, Path(raw): Path<String>) -> Response {
    let unknown = |ctx: &Ctx| {
        layout::message_page(
            ctx,
            StatusCode::NOT_FOUND,
            ctx.t(m::NO_SYMBOL),
            ctx.t(m::NO_SYMBOL_TEXT),
        )
    };
    let Some(symbol) = clean_symbol(&raw) else {
        return unknown(&ctx);
    };
    let service = &ctx.app.market;
    let (quote, company, series, news, filings) = tokio::join!(
        service.quote(&symbol),
        service.company(&symbol),
        service.series(&symbol, Range::Year),
        service.news(&symbol, 8),
        service.filings(&symbol),
    );
    let quote = match quote {
        Ok(quote) => quote,
        Err(MarketError::NotFound) => return unknown(&ctx),
        Err(error) => {
            tracing::warn!(%error, symbol, "no quote");
            return layout::feed_down(&ctx);
        }
    };
    // Indexes, currencies and coins have no company behind them.
    let company = company.unwrap_or_default();
    let technicals = series.ok().and_then(|series| ta::technicals(&series.candles));
    let news = news.unwrap_or_default();
    let filings = filings.unwrap_or_default();
    let lists = match &ctx.user {
        Some(user) => ctx.app.db.lists(user.id).await.unwrap_or_default(),
        None => vec![],
    };
    let starred = lists.iter().any(|list| list.starred && list.symbols.contains(&symbol));
    let lang = ctx.lang;
    let t = |message| ctx.t(message);

    let body = html! {
        header class="stock-head" {
            div {
                h1 { (quote.name) }
                p class="dim" {
                    bdi { (quote.symbol) } (lang.comma()) bdi { (quote.exchange) }
                    @if let Some(industry) = &company.industry { (lang.comma()) bdi { (industry) } }
                }
            }
            div class="stock-tools" {
                (layout::star(&ctx, &symbol, starred))
                (layout::file_into(&ctx, &lists, &symbol))
                a class="button quiet" href="#alert" { (t(m::SET_ALERT)) }
            }
            p class="big-price" data-big=(symbol) {
                (layout::price(lang, &quote))
                small { (quote.currency) }
            }
            p class="big-move" {
                span class={ "n " (format::tone(quote.change_pct)) } data-q=(symbol) data-f="change" data-dp=(quote.decimals) { (format::signed(lang, quote.change, quote.decimals)) }
                " "
                (layout::percent(lang, &quote))
                span class="dim" { (freshness(&ctx, &quote)) }
            }
        }

        (chart(&ctx, &quote))

        div class="columns" {
            div {
                (figures(&ctx, &quote, &company))
                (financials(&ctx, &company))
                @if let Some(summary) = &company.summary {
                    section {
                        h2 { (t(m::ABOUT)) }
                        p class="prose" dir="auto" { (summary) }
                        dl class="facts" {
                            @if let Some(sector) = &company.sector { div { dt { (t(m::SECTOR)) } dd { bdi { (sector) } } } }
                            @if let Some(place) = place(&company) { div { dt { (t(m::HEADQUARTERS)) } dd { bdi { (place) } } } }
                            @if let Some(count) = company.employees { div { dt { (t(m::EMPLOYEES)) } dd { span class="n" { (format::number(lang, count, 0)) } } } }
                            @if let Some(site) = &company.website {
                                div { dt { (t(m::WEBSITE)) } dd { a href=(site) target="_blank" rel="noopener noreferrer" { bdi { (site.split("//").nth(1).unwrap_or(site).trim_end_matches('/')) } } } }
                            }
                        }
                    }
                }
            }
            aside {
                section id="alert" {
                    h2 { (t(m::SET_ALERT)) }
                    (alerts::form(&ctx, Some(&quote)))
                }
                @if let Some(technicals) = &technicals { (technical_panel(&ctx, technicals, quote.decimals)) }
                (analysts(&ctx, &company, &quote))
                @if !filings.is_empty() { (filing_list(&ctx, &filings)) }
                @if !news.is_empty() {
                    section { h2 { (t(m::NEWS)) } (layout::news_list(lang, &news)) }
                }
            }
        }
    };
    let title = format!("{} ({})", quote.name, quote.symbol);
    let page = Page { chart: true, ..Page::new(&title, Nav::None) };
    page.render(&ctx, body).into_response()
}

fn place(company: &Company) -> Option<String> {
    match (&company.city, &company.country) {
        (Some(city), Some(country)) => Some(format!("{city}, {country}")),
        (one, other) => one.clone().or_else(|| other.clone()),
    }
}

fn freshness(ctx: &Ctx, quote: &Quote) -> String {
    let at = ctx
        .t(m::AS_OF)
        .replace("{time}", &format::moment(ctx.lang, &quote.timezone, quote.time))
        .replace("{city}", &format::city(&quote.timezone));
    if quote.delay_minutes > 0 {
        let delay = ctx.t(m::DELAYED).replace("{}", &quote.delay_minutes.to_string());
        format!("{at}. {delay}")
    } else {
        at
    }
}

/// Every indicator the chart can draw. The first part matches `api::INDICATORS`.
const INDICATORS: [(&str, &str); 12] = [
    ("sma20", "SMA 20"),
    ("sma50", "SMA 50"),
    ("sma100", "SMA 100"),
    ("sma200", "SMA 200"),
    ("ema20", "EMA 20"),
    ("ema50", "EMA 50"),
    ("bb", "Bollinger 20, 2"),
    ("vwap", "VWAP"),
    ("rsi", "RSI 14"),
    ("macd", "MACD 12, 26, 9"),
    ("stoch", "Stochastic 14, 3, 3"),
    ("atr", "ATR 14"),
];

fn chart(ctx: &Ctx, quote: &Quote) -> Markup {
    let t = |message| ctx.t(message);
    let ranges = [
        ("1d", m::RANGE_1D),
        ("5d", m::RANGE_5D),
        ("1m", m::RANGE_1M),
        ("6m", m::RANGE_6M),
        ("ytd", m::RANGE_YTD),
        ("1y", m::RANGE_1Y),
        ("5y", m::RANGE_5Y),
        ("max", m::RANGE_MAX),
    ];
    let tools = [
        ("trend", m::DRAW_TREND),
        ("level", m::DRAW_LEVEL),
        ("fib", m::DRAW_FIB),
        ("box", m::DRAW_BOX),
    ];
    html! {
        section class="chart" data-chart=(quote.symbol) data-dp=(quote.decimals) aria-label=(t(m::CHART)) {
            div class="chart-bar" {
                div class="segments" role="group" aria-label=(t(m::RANGE)) {
                    @for (id, label) in ranges {
                        button type="button" data-range=(id) aria-pressed="false" { (t(label)) }
                    }
                }
                div class="segments" role="group" aria-label=(t(m::CHART_STYLE)) {
                    button type="button" data-style="candles" aria-pressed="true" { (t(m::CANDLES)) }
                    button type="button" data-style="line" aria-pressed="false" { (t(m::LINE)) }
                }
                details class="menu" data-indicators {
                    summary { (t(m::INDICATORS)) }
                    div class="sheet checks" {
                        @for (id, label) in INDICATORS {
                            label { input type="checkbox" value=(id); span dir="ltr" { (label) } }
                        }
                    }
                }
                details class="menu" data-drawing {
                    summary { (t(m::DRAW)) }
                    div class="sheet" {
                        @for (id, label) in tools {
                            button type="button" data-tool=(id) aria-pressed="false" { (t(label)) }
                        }
                        button type="button" data-clear { (t(m::DRAW_CLEAR)) }
                        p class="dim" { (t(m::DRAW_HINT)) }
                    }
                }
                button type="button" class="chart-full" data-full { (t(m::FULLSCREEN)) }
            }
            div class="plot" dir="ltr" {
                canvas tabindex="0" role="img" aria-label=(t(m::CHART_HELP).replace("{}", &quote.name)) {}
                div class="legend" data-legend {}
                button type="button" class="button drawing-remove" data-remove hidden { (t(m::DRAW_REMOVE)) }
                p class="chart-note" data-chart-note role="status" { (t(m::LOADING)) }
            }
            noscript { p class="dim" { (t(m::CHART_NEEDS_JS)) } }
        }
    }
}

fn figures(ctx: &Ctx, quote: &Quote, company: &Company) -> Markup {
    let lang = ctx.lang;
    let dp = quote.decimals;
    let plain = |value: Option<f64>, decimals| value.map(|v| format::number(lang, v, decimals));
    let short = |value: Option<f64>| value.map(|v| format::compact(lang, v));
    let share = |value: Option<f64>| value.map(|v| format::share(lang, v));
    let day = |value: Option<i64>| value.map(|t| format::date(lang, "UTC", t));
    let dividend = company.dividend_rate.zip(company.dividend_yield).map(|(rate, share)| {
        format!("{} ({}%)", format::number(lang, rate, 2), format::number(lang, share * 100.0, 2))
    });
    let rows: [(Msg, Option<String>); 14] = [
        (m::MARKET_CAP, short(quote.market_cap)),
        (m::PE, plain(company.trailing_pe, 1)),
        (m::FORWARD_PE, plain(company.forward_pe, 1)),
        (m::EPS, plain(company.eps, 2)),
        (m::DIVIDEND, dividend),
        (m::EX_DIVIDEND, day(company.ex_dividend.filter(|_| company.dividend_rate.is_some()))),
        (m::NEXT_EARNINGS, day(company.next_earnings)),
        (m::VOLUME, short(quote.volume)),
        (m::AVERAGE_VOLUME, short(company.average_volume)),
        (m::BETA, plain(company.beta, 2)),
        (m::PRICE_TO_BOOK, plain(company.price_to_book, 1)),
        (m::GROSS_MARGIN, share(company.gross_margin)),
        (m::OPERATING_MARGIN, share(company.operating_margin)),
        (m::RETURN_ON_EQUITY, share(company.return_on_equity)),
    ];
    html! {
        section {
            h2 { (ctx.t(m::KEY_FIGURES)) }
            dl class="facts" {
                div class="full" { dt { (ctx.t(m::DAY_RANGE)) } dd { (layout::range_bar(lang, quote.day_low, quote.day_high, quote.price, dp)) } }
                div class="full" { dt { (ctx.t(m::YEAR_RANGE)) } dd { (layout::range_bar(lang, quote.year_low, quote.year_high, quote.price, dp)) } }
                @for (label, value) in rows {
                    @if let Some(value) = value { div { dt { (ctx.t(label)) } dd { bdi { (value) } } } }
                }
            }
        }
    }
}

fn financials(ctx: &Ctx, company: &Company) -> Markup {
    if company.yearly.is_empty() && company.quarterly.is_empty() {
        return html! {};
    }
    let currency = company.financial_currency.as_deref().unwrap_or("");
    html! {
        section {
            h2 { (ctx.t(m::FINANCIALS)) @if !currency.is_empty() { " " small class="dim" { (currency) } } }
            @if !company.yearly.is_empty() { (periods(ctx, ctx.t(m::BY_YEAR), &company.yearly)) }
            @if !company.quarterly.is_empty() { (periods(ctx, ctx.t(m::BY_QUARTER), &company.quarterly)) }
            dl class="facts" {
                @for (label, value) in [(m::FREE_CASH_FLOW, company.free_cash_flow), (m::CASH, company.cash), (m::DEBT, company.debt)] {
                    @if let Some(value) = value { div { dt { (ctx.t(label)) } dd { bdi { (format::compact(ctx.lang, value)) } } } }
                }
                @if let Some(value) = company.debt_to_equity { div { dt { (ctx.t(m::DEBT_TO_EQUITY)) } dd { span class="n" { (format::number(ctx.lang, value, 2)) } } } }
            }
        }
    }
}

fn periods(ctx: &Ctx, title: &str, periods: &[Period]) -> Markup {
    let most = periods.iter().flat_map(|p| [p.revenue.abs(), p.earnings.abs()]).fold(0.0, f64::max);
    let bar = |value: f64, class: &str| {
        let width = if most > 0.0 { value.abs() / most * 100.0 } else { 0.0 };
        let class = if value < 0.0 { "loss" } else { class };
        html! { svg class="bar" aria-hidden="true" { rect class=(class) width=(format!("{width:.1}%")) height="100%" {} } }
    };
    html! {
        table class="periods" {
            thead { tr {
                th scope="col" { (title) }
                th scope="col" { (ctx.t(m::REVENUE)) }
                th scope="col" { (ctx.t(m::NET_INCOME)) }
                th scope="col" class="num" { (ctx.t(m::NET_MARGIN)) }
            } }
            tbody {
                @for period in periods {
                    tr {
                        th scope="row" { bdi { (period.label) } }
                        td { (bar(period.revenue, "revenue")) bdi { (format::compact(ctx.lang, period.revenue)) } }
                        td { (bar(period.earnings, "earnings")) bdi { (format::compact(ctx.lang, period.earnings)) } }
                        td class="num" { span class="n" { @if period.revenue > 0.0 { (format::share(ctx.lang, period.earnings / period.revenue)) } @else { "–" } } }
                    }
                }
            }
        }
    }
}

fn technical_panel(ctx: &Ctx, technicals: &Technicals, decimals: u8) -> Markup {
    let (verdict, tone) = match technicals.trend {
        Trend::StrongUp => (m::TREND_STRONG_UP, "up"),
        Trend::Up => (m::TREND_UP, "up"),
        Trend::Mixed => (m::TREND_MIXED, "flat"),
        Trend::Down => (m::TREND_DOWN, "down"),
        Trend::StrongDown => (m::TREND_STRONG_DOWN, "down"),
    };
    let row = |reading: &Reading, decimals: u8| {
        let (word, tone) = match reading.lean {
            Lean::Up => (m::LEAN_UP, "up"),
            Lean::Flat => (m::LEAN_FLAT, "flat"),
            Lean::Down => (m::LEAN_DOWN, "down"),
        };
        html! {
            tr {
                th scope="row" { bdi { (reading.name) } }
                td class="num" { span class="n" { (format::number(ctx.lang, reading.value, decimals)) } }
                td class={ "num " (tone) } { (ctx.t(word)) }
            }
        }
    };
    html! {
        section {
            h2 { (ctx.t(m::TECHNICALS)) }
            p class={ "verdict " (tone) } { (ctx.t(verdict)) }
            (split_bar(&[(technicals.up, "seg-up"), (technicals.flat, "seg-flat"), (technicals.down, "seg-down")]))
            p class="dim" {
                (ctx.t(m::TECHNICALS_COUNT)
                    .replace("{up}", &technicals.up.to_string())
                    .replace("{flat}", &technicals.flat.to_string())
                    .replace("{down}", &technicals.down.to_string()))
            }
            details {
                summary { (ctx.t(m::SHOW_READINGS)) }
                table class="readings" {
                    tbody {
                        @for reading in &technicals.averages { (row(reading, decimals)) }
                        @for reading in &technicals.oscillators { (row(reading, 2)) }
                    }
                }
            }
        }
    }
}

/// One bar divided in proportion.
fn split_bar(parts: &[(usize, &str)]) -> Markup {
    let total = parts.iter().map(|p| p.0).sum::<usize>().max(1) as f64;
    let mut from = 0.0;
    let placed: Vec<(f64, f64, &str)> = parts
        .iter()
        .map(|(count, class)| {
            let width = *count as f64 / total * 100.0;
            from += width;
            (from - width, width, *class)
        })
        .collect();
    html! {
        svg class="split" aria-hidden="true" {
            @for (x, width, class) in placed {
                @if width > 0.0 { rect class=(class) x=(format!("{x:.2}%")) width=(format!("{width:.2}%")) height="100%" {} }
            }
        }
    }
}

fn analysts(ctx: &Ctx, company: &Company, quote: &Quote) -> Markup {
    let targets = company.target_low.zip(company.target_mean).zip(company.target_high);
    if company.ratings.is_none() && targets.is_none() {
        return html! {};
    }
    let number = |v| format::number(ctx.lang, v, quote.decimals);
    html! {
        section {
            h2 { (ctx.t(m::ANALYSTS)) }
            @if let Some([strong_buy, buy, hold, sell, strong_sell]) = company.ratings {
                @let (buys, sells) = (strong_buy + buy, sell + strong_sell);
                (split_bar(&[(buys as usize, "seg-up"), (hold as usize, "seg-flat"), (sells as usize, "seg-down")]))
                p class="dim" {
                    (ctx.t(m::ANALYST_COUNT)
                        .replace("{buy}", &buys.to_string())
                        .replace("{hold}", &hold.to_string())
                        .replace("{sell}", &sells.to_string()))
                }
            }
            @if let Some(((low, mean), high)) = targets {
                dl class="facts" {
                    @for (label, value) in [(m::TARGET_LOW, low), (m::TARGET_MEAN, mean), (m::TARGET_HIGH, high)] {
                        div { dt { (ctx.t(label)) } dd { span class="n" { (number(value)) } } }
                    }
                }
            }
        }
    }
}

fn filing_list(ctx: &Ctx, filings: &[Filing]) -> Markup {
    html! {
        section {
            h2 { (ctx.t(m::FILINGS)) }
            ul class="filings" {
                @for filing in filings {
                    li {
                        a href=(filing.url) target="_blank" rel="noopener noreferrer" { bdi { (filing.form) ", " (filing.description) } }
                        span class="dim n" { (filing.date) }
                    }
                }
            }
        }
    }
}

/// Whether the symbol has a page in the company directory. Used for names in alerts.
pub fn known_name(symbol: &str) -> Option<&'static str> {
    universe::us_company(symbol).map(|company| company.name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_menu_offers_what_the_api_computes() {
        let offered: Vec<&str> = INDICATORS.iter().map(|(id, _)| *id).collect();
        assert_eq!(offered, super::super::api::INDICATORS);
    }

    #[test]
    fn split_bars_add_up() {
        let bar = split_bar(&[(1, "a"), (0, "b"), (3, "c")]).into_string();
        assert!(
            bar.contains(r#"x="0.00%" width="25.00%""#)
                && bar.contains(r#"x="25.00%" width="75.00%""#)
        );
        assert!(!bar.contains(r#"class="b""#));
    }
}
