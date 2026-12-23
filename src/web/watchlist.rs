//! The starred list, the named ones, alerts and news. Ported from OpenStock's
//! `app/(root)/watchlist/page.tsx`, `components/watchlist/` and `lib/actions/`.

use super::{
    AppError, Ctx, Flash, SignedIn, done,
    shell::{Page, short_symbol, starred},
    stock::{news_list, watch_button},
    ui::{Panel, back, change_pill, company_logo, empty_state, freshness, icon},
};
use crate::{
    db::{Added, Alert, Condition, List, now},
    lists::{MAX_ACTIVE_ALERTS, MAX_LISTS, MAX_SYMBOLS, alert_symbol, company, list_name, symbol},
    market::Row,
    markets::has_finnhub_quotes,
    messages::Lang,
    next_path::stock_path,
    numbers::{self, price},
    sma::{PERIODS, Side, side_of, sma},
};
use axum::{
    extract::{Form, Path, Query},
    response::{IntoResponse, Redirect, Response},
};
use chrono::DateTime;
use maud::{Markup, html};
use serde::Deserialize;

const SUGGESTIONS: [&str; 5] = ["AAPL", "NVDA", "MSFT", "TSLA", "AMZN"];

#[derive(Deserialize)]
pub struct Params {
    list: Option<i64>,
}

pub async fn show(
    SignedIn(ctx, user): SignedIn,
    Query(params): Query<Params>,
) -> Result<Response, AppError> {
    let (app, lang) = (&ctx.app, ctx.lang);
    let (lists, alerts) = (Page::load_lists(&ctx, &user).await?, app.db.alerts(user.id).await?);
    let items = starred(&lists);
    let symbols: Vec<String> = items.iter().map(|(symbol, _)| symbol.clone()).collect();
    // The selection lives in the address, so a list can be linked to.
    let named: Vec<&List> = lists.iter().filter(|list| !list.starred).collect();
    let active = named.iter().copied().find(|list| Some(list.id) == params.list);
    let listed = active.map_or(&[][..], |list| list.items.as_slice());
    let (rows, list_rows, news) = tokio::join!(
        app.market.rows(items),
        app.market.rows(listed),
        app.market.news(lang, &symbols),
    );
    let waiting = alerts.iter().filter(|alert| status(alert, true) == Status::Watching).count();
    let alerts_on = app.config.alerts_enabled();
    let alerts_sub = if alerts_on {
        lang.f("WatchlistPage.alertsSubActive", &[("count", (waiting as i64).into())])
    } else {
        lang.t("WatchlistPage.alertsSubOff").to_owned()
    };

    let add_stock = active.map(|list| {
        html! {
            button type="button" class="btn btn-ghost" data-search data-list=(list.id) data-list-name=(list.name)
                title=(lang.f("NamedLists.addStockTo", &[("list", list.name.as_str().into())])) {
                (icon("plus", "")) " " (lang.t("NamedLists.addStock"))
            }
        }
    });
    let body = html! {
        header class="page-head ruled" {
            div {
                h1 class="page-title" { (lang.rich("WatchlistPage.title", &[], |_, inside| html! { span class="accent" { (inside) } })) }
                p class="page-sub flex flex-wrap items-baseline gap-x-2 tabular-nums" {
                    span data-region="symbol-count" { (lang.f("WatchlistPage.symbolCount", &[("count", (symbols.len() as i64).into())])) }
                    span aria-hidden="true" { "·" }
                    (freshness(lang, app.config.data_mode, app.market.has_finnhub(), None))
                }
            }
            button type="button" data-search class="btn btn-primary" { (icon("plus", "")) " " (lang.t("WatchlistPage.addSymbol")) }
        }
        (Panel { title: lang.t("WatchlistPage.listsTitle"), action: add_stock, ..Panel::default() }.show(html! {
            div data-region="lists" {
                (list_tabs(&ctx, &named, active, symbols.len()))
                @if let Some(list) = active {
                    @if list_rows.is_empty() {
                        (empty_state("star", &lang.f("NamedLists.emptyTitle", &[("list", list.name.as_str().into())]), lang.t("NamedLists.emptyBody"), "py-12", html! {}))
                    } @else {
                        (table(lang, &list_rows, "@max-[560px]:w-12", |row| remove_button(&ctx, list, &row.symbol)))
                    }
                }
            }
        }))
        div class="grid gap-4 xl:grid-cols-[minmax(0,1fr)_minmax(300px,360px)]" {
            div class="flex min-w-0 flex-col gap-4" {
                (Panel { title: lang.t("WatchlistPage.symbolsTitle"), body_class: "overflow-hidden", ..Panel::default() }.show(html! {
                    div data-region="symbols" {
                        @if rows.is_empty() { (no_symbols(lang)) } @else {
                            (table(lang, &rows, "@max-[560px]:w-[104px]", |row| row_buttons(&ctx, row)))
                        }
                    }
                }))
            }
            div class="flex min-w-0 flex-col gap-4" {
                (Panel {
                    title: lang.t("WatchlistPage.alertsTitle"),
                    sub: Some(html! { span data-region="alerts-count" { (alerts_sub) } }),
                    ..Panel::default()
                }.show(html! { div data-region="alerts" { (alerts_panel(&ctx, &alerts)) } }))
                (Panel { title: lang.t("WatchlistPage.newsTitle"), ..Panel::default() }.show(news_list(lang, &news)))
            }
        }
        (list_menu(&ctx, &named))
        (alert_dialog(&ctx))
    };
    Ok(Page { title: lang.t("Sidebar.watchlist"), user: &user, lists: &lists }.show(&ctx, body))
}

// ---- tables ----

fn no_symbols(lang: Lang) -> Markup {
    let t = |key| lang.t(key);
    empty_state(
        "star",
        t("WatchlistTableRow.emptyTitle"),
        t("WatchlistTableRow.emptyBody"),
        "",
        html! {
            button type="button" data-search class="btn btn-primary mt-3" { (icon("search", "")) " " (t("WatchlistTableRow.searchStocks")) }
            div class="mt-4 flex flex-wrap justify-center gap-1.5" {
                @for symbol in SUGGESTIONS {
                    a href=(stock_path(symbol)) class="pill mono h-7 px-3 hover:bg-hover hover:text-foreground" { (symbol) }
                }
            }
        },
    )
}

/// Columns drop by the card's width, not the window's, so the table fits wherever it sits. In a
/// phone-width card the name truncates and the percentage sits under the price.
fn table(lang: Lang, rows: &[Row], last: &str, actions: impl Fn(&Row) -> Markup) -> Markup {
    let head = |key| lang.t(key);
    html! {
        div class="@container overflow-x-auto rounded-[inherit]" {
            table class="data-table @max-[560px]:table-fixed @max-[560px]:[&_td]:px-2 @max-[560px]:[&_th]:px-2" {
                thead {
                    tr {
                        th class="@max-[560px]:truncate" { (head("WatchlistTable.headers.company")) }
                        th class="is-num @max-[560px]:w-[104px]" { (head("WatchlistTable.headers.price")) }
                        th class="is-num @max-[560px]:hidden" { (head("WatchlistTableRow.today")) }
                        th class="is-num @max-[740px]:hidden" { (head("WatchlistTable.headers.change")) }
                        th class="is-num @max-[660px]:hidden" { (head("WatchlistTable.headers.marketCap")) }
                        th class=(format!("w-[88px] {last}")) { span class="sr-only" { (head("WatchlistTable.headers.action")) } }
                    }
                }
                tbody {
                    @for row in rows {
                        @let name = row.name.as_deref().unwrap_or(&row.symbol);
                        @let percent = row.percent.filter(|_| row.price.is_some());
                        tr data-quote=[has_finnhub_quotes(&row.symbol).then_some(&row.symbol)] {
                            td class="max-w-[320px]" {
                                a href=(stock_path(&row.symbol)) class="group flex items-center gap-3 @max-[560px]:gap-2" {
                                    (company_logo(&row.symbol, name, 30, ""))
                                    span class="min-w-0" {
                                        span dir="auto" title=(name) class="block max-w-48 truncate font-semibold rtl:text-right @min-[900px]:max-w-72 @max-[560px]:line-clamp-2 @max-[560px]:whitespace-normal @max-[560px]:leading-snug text-foreground group-hover:text-brand-ink transition-colors" { (name) }
                                        span class="mono block truncate text-[12px] text-faint" { (short_symbol(&row.symbol)) }
                                    }
                                }
                            }
                            td class="is-num font-semibold text-foreground" {
                                span class="-me-1 px-1" data-part="price" { (row.price.map_or("—".into(), |value| price(value, &row.currency))) }
                                div class="mt-1 @min-[560px]:hidden" { (change_pill(percent)) }
                            }
                            td class="is-num @max-[560px]:hidden" { (change_pill(percent)) }
                            td class="is-num text-muted-foreground @max-[740px]:hidden" data-part="change" { (row.change.map_or("—".into(), numbers::signed)) }
                            td class="is-num text-muted-foreground @max-[660px]:hidden" { (row.market_cap.and_then(numbers::market_cap).unwrap_or_else(|| "—".into())) }
                            td { div class="flex items-center justify-end gap-1 @max-[560px]:gap-0.5" { (actions(row)) } }
                        }
                    }
                }
            }
        }
    }
}

fn row_buttons(ctx: &Ctx, row: &Row) -> Markup {
    let name = row.name.as_deref().unwrap_or(&row.symbol);
    let with = |key| ctx.f(key, &[("symbol", row.symbol.as_str().into())]);
    let set_alert = with("WatchlistTableRow.setAlertLabel");
    html! {
        button type="button" class="icon-btn" popovertarget="list-menu" data-symbol=(row.symbol) data-company=(name)
            title=(with("NamedLists.menuTitle")) aria-label=(with("NamedLists.menuLabel")) { (icon("list-plus", "")) }
        @if has_finnhub_quotes(&row.symbol) {
            button type="button" class="icon-btn" data-alert=(row.symbol) data-price=[row.price] title=(set_alert) aria-label=(set_alert) { (icon("bell", "")) }
        } @else {
            span class="icon-btn opacity-40" title=(ctx.t("WatchlistTableRow.alertsUnavailable")) { (icon("bell", "")) }
        }
        (watch_button(ctx, &row.symbol, name, true, true))
    }
}

fn remove_button(ctx: &Ctx, list: &List, symbol: &str) -> Markup {
    let label = ctx.f(
        "NamedLists.removeFrom",
        &[("symbol", symbol.into()), ("list", list.name.as_str().into())],
    );
    html! {
        form method="post" action="/watchlist/remove" data-quiet class="contents" {
            (back(&ctx.here))
            input type="hidden" name="list" value=(list.id);
            input type="hidden" name="symbol" value=(symbol);
            button type="submit" class="icon-btn is-danger" title=(label) aria-label=(label) { (icon("x", "")) }
        }
    }
}

// ---- lists ----

fn list_tabs(ctx: &Ctx, named: &[&List], active: Option<&List>, starred: usize) -> Markup {
    let t = |key| ctx.t(key);
    let class = |on: bool| if on { "chip max-w-full is-active" } else { "chip max-w-full" };
    let named_list = |key, list: &List| ctx.f(key, &[("list", list.name.as_str().into())]);
    html! {
        div class="flex flex-wrap items-center gap-1.5 p-2" {
            a href="/watchlist" class=(class(active.is_none())) aria-current=[active.is_none().then_some("page")] {
                (icon("star", "")) " " (t("NamedLists.starred")) " " span class="num text-[12px] opacity-90" { (starred) }
            }
            @for list in named {
                @let on = active.is_some_and(|active| active.id == list.id);
                a href=(format!("/watchlist?list={}", list.id)) class=(class(on)) aria-current=[on.then_some("page")] {
                    span dir="auto" class="truncate" { (list.name) } " " span class="num text-[12px] opacity-90" { (list.items.len()) }
                }
            }
            @if let Some(list) = active {
                form method="post" action=(format!("/lists/{}/delete", list.id)) class="contents" data-confirm=(named_list("NamedLists.deleteConfirm", list)) {
                    button type="submit" class="chip is-danger" title=(named_list("NamedLists.deleteTitle", list)) { (icon("trash-2", "")) " " (t("NamedLists.delete")) }
                }
            }
            form method="post" action="/lists" class="flex items-center gap-1.5" {
                input name="name" required maxlength=(crate::lists::MAX_LIST_NAME) placeholder=(t("NamedLists.newListName")) aria-label=(t("NamedLists.newListName")) class="chip-input" autocomplete="off";
                button type="submit" class="chip" title=(t("NamedLists.createTitle")) { (icon("plus", "")) " " (t("NamedLists.create")) }
            }
        }
    }
}

/// One menu and one dialog for every row. The script says which symbol they are about.
fn list_menu(ctx: &Ctx, named: &[&List]) -> Markup {
    let t = |key| ctx.t(key);
    html! {
        div popover id="list-menu" data-slot="dropdown-menu-content" class="menu w-56 rounded-md border p-1 shadow-md" data-region="list-menu" {
            p class="px-2 py-1.5 text-[12px] text-faint" { (t("NamedLists.menuHeading")) }
            form method="post" action="/watchlist/add" data-quiet {
                (back(&ctx.here))
                input type="hidden" name="symbol";
                input type="hidden" name="company";
                @for list in named {
                    button type="submit" name="list" value=(list.id) class="menu-item" { (icon("star", "size-3.5")) span dir="auto" class="truncate" { (list.name) } }
                }
            }
            @if named.is_empty() { p class="px-2 py-1.5 text-[12px] text-faint" { (t("NamedLists.menuEmpty")) } }
            div class="my-1 h-px bg-line" {}
            button type="button" class="menu-item" data-dialog="new-list" { (icon("plus", "size-3.5")) (t("NamedLists.newListItem")) }
        }
        dialog id="new-list" data-slot="dialog-content" class="dialog w-full max-w-sm rounded-lg border p-6" aria-labelledby="new-list-title" {
            h2 id="new-list-title" class="text-lg font-semibold leading-none" { (t("NamedLists.newListTitle")) }
            form method="post" action="/lists" data-quiet class="mt-4 flex flex-col gap-3" {
                (back(&ctx.here))
                input type="hidden" name="symbol";
                input type="hidden" name="company";
                input name="name" required maxlength=(crate::lists::MAX_LIST_NAME) autocomplete="off" autofocus placeholder=(t("NamedLists.listName")) aria-label=(t("NamedLists.listName"))
                    class="h-9 rounded-[6px] bg-page px-3 text-[13px] shadow-[inset_0_0_0_1px_var(--line)] outline-none placeholder:text-faint focus-visible:ring-2 focus-visible:ring-ring";
                div class="flex justify-end gap-2" {
                    button type="button" data-close-dialog class="btn btn-ghost" { (t("Common.cancel")) }
                    button type="submit" class="btn btn-primary" { (icon("plus", "size-3.5")) " " (t("NamedLists.createAndAdd")) }
                }
            }
        }
    }
}

#[derive(Deserialize)]
pub struct Item {
    #[serde(default)]
    symbol: String,
    #[serde(default)]
    company: String,
    list: Option<i64>,
    #[serde(default)]
    back: String,
}

/// The symbol, cleaned, and the name saved with it.
fn item(raw_symbol: &str, raw_company: &str) -> Option<(String, String)> {
    let symbol = symbol(raw_symbol)?;
    let name = company(raw_company);
    let name = if name.is_empty() { symbol.clone() } else { name };
    Some((symbol, name))
}

fn back_or(back: &str) -> &str {
    if back.is_empty() { "/watchlist" } else { back }
}

pub async fn add(
    SignedIn(ctx, user): SignedIn,
    Form(form): Form<Item>,
) -> Result<Response, AppError> {
    let to = back_or(&form.back);
    let Some((symbol, company)) = item(&form.symbol, &form.company) else {
        return Ok(done(&ctx, to, Flash::bad("Errors.symbolInvalid", [])));
    };
    let added = ctx.app.db.add_item(user.id, form.list, symbol.clone(), company).await?;
    let max = MAX_SYMBOLS.into();
    let flash = match (added, form.list) {
        (Added::Missing, _) => Flash::bad("Errors.listNotFound", []),
        (Added::Full, None) => Flash::bad("Errors.watchlistFull", [("max", max)]),
        (Added::Full, Some(_)) => Flash::bad("Errors.listFull", [("max", max)]),
        (_, None) => Flash::good("WatchlistButton.added", [("symbol", symbol.into())]),
        (_, Some(id)) => {
            let name = name_of(&ctx, user.id, id).await?;
            Flash::good("NamedLists.addedTo", [("symbol", symbol.into()), ("list", name.into())])
        }
    };
    Ok(done(&ctx, to, flash))
}

async fn name_of(ctx: &Ctx, user: i64, list: i64) -> Result<String, AppError> {
    let lists = ctx.app.db.lists(user).await?;
    Ok(lists.into_iter().find(|each| each.id == list).map(|list| list.name).unwrap_or_default())
}

pub async fn remove(
    SignedIn(ctx, user): SignedIn,
    Form(form): Form<Item>,
) -> Result<Response, AppError> {
    let to = back_or(&form.back);
    let Some((symbol, _)) = item(&form.symbol, "") else {
        return Ok(done(&ctx, to, Flash::bad("Errors.symbolInvalid", [])));
    };
    let removed = ctx.app.db.remove_item(user.id, form.list, symbol.clone()).await?;
    let flash = match form.list {
        _ if !removed => Flash::bad("Errors.listNotFound", []),
        None => Flash::good("WatchlistButton.removed", [("symbol", symbol.into())]),
        Some(id) => {
            let name = name_of(&ctx, user.id, id).await?;
            Flash::good(
                "NamedLists.removedFrom",
                [("symbol", symbol.into()), ("list", name.into())],
            )
        }
    };
    Ok(done(&ctx, to, flash))
}

#[derive(Deserialize)]
pub struct NewList {
    #[serde(default)]
    name: String,
    /// A stock to file in it at once.
    #[serde(default)]
    symbol: String,
    #[serde(default)]
    company: String,
    #[serde(default)]
    back: String,
}

pub async fn create_list(
    SignedIn(ctx, user): SignedIn,
    Form(form): Form<NewList>,
) -> Result<Response, AppError> {
    let to = back_or(&form.back);
    let Some(name) = list_name(&form.name) else {
        return Ok(done(&ctx, to, Flash::bad("Errors.listNameInvalid", [])));
    };
    let (added, id) = ctx.app.db.create_list(user.id, name.clone()).await?;
    let flash = match added {
        Added::Full => Flash::bad("Errors.listLimit", [("max", MAX_LISTS.into())]),
        Added::Duplicate => Flash::bad("Errors.listExists", [("name", name.into())]),
        _ => {
            let Some((symbol, company)) = item(&form.symbol, &form.company) else {
                let to = format!("/watchlist?list={id}");
                return Ok(Redirect::to(&to).into_response());
            };
            let filed = ctx.app.db.add_item(user.id, Some(id), symbol.clone(), company).await?;
            let names = [("symbol", symbol.into()), ("list", name.into())];
            match filed {
                Added::Yes => Flash::good("NamedLists.createdAndAdded", names),
                _ => Flash::bad("NamedLists.addToFailed", names),
            }
        }
    };
    Ok(done(&ctx, to, flash))
}

pub async fn delete_list(
    SignedIn(ctx, user): SignedIn,
    Path(id): Path<i64>,
) -> Result<Response, AppError> {
    let name = name_of(&ctx, user.id, id).await?;
    let flash = if ctx.app.db.delete_list(user.id, id).await? {
        Flash::good("NamedLists.deleted", [("list", name.into())])
    } else {
        Flash::bad("Errors.listNotFound", [])
    };
    Ok(done(&ctx, "/watchlist", flash))
}

// ---- alerts ----

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Status {
    Triggered,
    Paused,
    Expired,
    Watching,
}

fn status(alert: &Alert, alerts_on: bool) -> Status {
    match alert {
        _ if alert.triggered.is_some() => Status::Triggered,
        _ if !alerts_on => Status::Paused,
        _ if alert.expires_at < now() => Status::Expired,
        _ => Status::Watching,
    }
}

fn alerts_panel(ctx: &Ctx, alerts: &[Alert]) -> Markup {
    let (lang, on) = (ctx.lang, ctx.app.config.alerts_enabled());
    let t = |key| lang.t(key);
    if alerts.is_empty() {
        let (title, text) = if on {
            ("AlertsPanel.emptyTitle", "AlertsPanel.emptyBody")
        } else {
            ("AlertsPanel.offTitle", "AlertsPanel.offBody")
        };
        let text = if on && ctx.app.mailer.is_none() { "AlertsPanel.noEmail" } else { text };
        return empty_state("bell-ring", t(title), t(text), "py-10", html! {});
    }
    let condition = |alert: &Alert| {
        let (key, period, level) = match alert.condition {
            Condition::Price(Side::Above, level) => ("AlertsPanel.above", 0, level),
            Condition::Price(Side::Below, level) => ("AlertsPanel.below", 0, level),
            Condition::Average(Side::Above, period, level) => {
                ("AlertsPanel.aboveSma", period, level)
            }
            Condition::Average(Side::Below, period, level) => {
                ("AlertsPanel.belowSma", period, level)
            }
        };
        lang.f(key, &[("price", price(level, "USD").into()), ("period", i64::from(period).into())])
    };
    let until = |alert: &Alert| {
        let day = DateTime::from_timestamp(alert.expires_at, 0)?.date_naive();
        Some(lang.f("AlertsPanel.until", &[("date", numbers::short_day(lang, day).into())]))
    };
    let notice = if !on {
        Some(t("AlertsPanel.pausedNotice"))
    } else {
        ctx.app.mailer.is_none().then(|| t("AlertsPanel.noEmail"))
    };
    html! {
        @if let Some(notice) = notice { p class="px-3.5 pt-3 pb-1 text-[12.5px] text-faint" { (notice) } }
        ul class="row-list" {
            @for alert in alerts {
                @let status = status(alert, on);
                @let label = lang.f("AlertsPanel.removeLabel", &[("symbol", alert.symbol.as_str().into())]);
                li class="flex items-center gap-3 px-3.5 py-3" {
                    div class="min-w-0 flex-1" {
                        p class="mono font-semibold text-foreground" { (alert.symbol) }
                        p class="mt-0.5 text-pretty text-[12.5px] tabular-nums text-faint" {
                            (condition(alert))
                            @if alert.triggered.is_none() { @if let Some(until) = until(alert) { " · " (until) } }
                        }
                    }
                    span class=(if matches!(status, Status::Triggered | Status::Watching) { "pill is-brand" } else { "pill" }) {
                        (t(match status {
                            Status::Triggered => "AlertsPanel.status.triggered",
                            Status::Paused => "AlertsPanel.status.paused",
                            Status::Expired => "AlertsPanel.status.expired",
                            Status::Watching => "AlertsPanel.status.watching",
                        }))
                    }
                    form method="post" action=(format!("/alerts/{}/delete", alert.id)) data-quiet class="contents" {
                        button type="submit" class="icon-btn is-danger" title=(t("AlertsPanel.removeTitle")) aria-label=(label) { (icon("trash-2", "")) }
                    }
                }
            }
        }
    }
}

/// A row of choices of which one is picked: radio buttons drawn as one control.
fn choices(name: &str, label: &str, options: &[(String, String)]) -> Markup {
    html! {
        div role="radiogroup" aria-label=(label) class="grid auto-cols-fr grid-flow-col gap-1 rounded-[6px] bg-page p-1" {
            @for (at, (value, text)) in options.iter().enumerate() {
                // One line at any width: a phone gets a slightly smaller size instead of a wrap.
                label class="grid min-h-9 cursor-pointer place-items-center whitespace-nowrap rounded-[4px] px-1 text-[12px] font-semibold text-faint transition-colors hover:text-foreground has-checked:bg-brand-soft has-checked:text-brand-ink has-checked:shadow-[inset_0_0_0_1px_var(--brand-line)] has-focus-visible:outline-2 has-focus-visible:outline-[var(--brand-line)] min-[400px]:text-[14px]" {
                    input type="radio" name=(name) value=(value) checked[at == 0] class="sr-only";
                    span { (text) }
                }
            }
        }
    }
}

/// One dialog for the whole page. The buttons that open it carry the symbol and its price.
pub fn alert_dialog(ctx: &Ctx) -> Markup {
    let t = |key| ctx.t(key);
    let pair = |value: &str, key| (value.to_owned(), t(key).to_owned());
    let close = html! {
        button type="button" data-close-dialog data-slot="dialog-close" aria-label=(t("Common.close"))
            class="absolute end-4 top-4 grid size-8 place-items-center rounded-[6px] text-faint transition-colors hover:bg-hover hover:text-foreground" { (icon("x", "size-4")) }
    };
    if !ctx.app.config.alerts_enabled() {
        return html! {
            dialog id="alert" data-slot="dialog-content" aria-labelledby="alert-title" class="dialog w-full max-w-[420px] rounded-lg border p-6" {
                (close)
                h2 id="alert-title" class="text-xl font-bold tracking-tight" { (t("AlertsPanel.offTitle")) }
                p class="mt-2 text-[13.5px] leading-relaxed text-muted-foreground" { (t("AlertsPanel.offBody")) }
            }
        };
    }
    let periods: Vec<_> = PERIODS
        .iter()
        .map(|period| {
            (
                period.to_string(),
                ctx.f("CreateAlertModal.smaOption", &[("period", i64::from(*period).into())]),
            )
        })
        .collect();
    let email = ctx.app.mailer.is_some();
    // The script fills these in while a price is typed.
    let hint = |key, args: &[(&str, crate::messages::Arg)]| ctx.f(key, args);
    let (price, distance) = ("{price}", "{distance}");
    html! {
        dialog id="alert" data-slot="dialog-content" aria-labelledby="alert-title" class="group dialog w-full max-w-[420px] rounded-lg border p-6" {
            (close)
            p class="kicker text-brand-ink" { (t("CreateAlertModal.kicker")) }
            h2 id="alert-title" class="mono mt-1 text-xl" data-alert-symbol {}
            p class="mt-1 text-[13px] text-faint" { (t(if email { "CreateAlertModal.description" } else { "AlertsPanel.noEmail" })) }
            form method="post" action="/alerts" data-quiet class="mt-5 flex flex-col gap-4" {
                (back(&ctx.here))
                input type="hidden" name="symbol";
                (choices("kind", t("CreateAlertModal.alertOn"), &[pair("price", "CreateAlertModal.typePrice"), pair("sma", "CreateAlertModal.typeSma")]))
                div class="group-has-[[value=sma]:checked]:hidden" {
                    (choices("side", t("CreateAlertModal.conditionLabel"), &[pair("ABOVE", "CreateAlertModal.risesAbove"), pair("BELOW", "CreateAlertModal.fallsBelow")]))
                }
                div class="hidden group-has-[[value=sma]:checked]:block" {
                    (choices("cross", t("CreateAlertModal.conditionLabel"), &[pair("ABOVE", "CreateAlertModal.crossesAbove"), pair("BELOW", "CreateAlertModal.crossesBelow")]))
                }
                div class="hidden flex-col gap-2 group-has-[[value=sma]:checked]:flex" {
                    span class="form-label" { (t("CreateAlertModal.smaPeriodLabel")) }
                    (choices("period", t("CreateAlertModal.smaPeriodLabel"), &periods))
                    span class="text-[12.5px] text-faint" { (t("CreateAlertModal.smaHint")) }
                }
                label class="flex flex-col gap-2 group-has-[[value=sma]:checked]:hidden" {
                    span class="form-label" { (t("CreateAlertModal.targetPrice")) }
                    span class="flex h-12 items-center gap-2 rounded-[6px] border border-line-strong bg-page px-3 focus-within:border-brand" {
                        span class="mono text-faint" { "USD" }
                        input name="price" type="number" inputmode="decimal" step="any" min="0" autocomplete="off"
                            class="num w-full bg-transparent text-lg [appearance:textfield] [&::-webkit-inner-spin-button]:appearance-none font-semibold text-foreground outline-none";
                    }
                    span class="num text-[12.5px] text-faint data-met:text-warn" data-hint
                        data-none=(t("CreateAlertModal.priceUnavailable"))
                        data-now=(hint("CreateAlertModal.now", &[("price", price.into())]))
                        data-away=(hint("CreateAlertModal.nowWithDistance", &[("price", price.into()), ("distance", distance.into())]))
                        data-met-above=(hint("CreateAlertModal.alreadyMet", &[("condition", "ABOVE".into())]))
                        data-met-below=(hint("CreateAlertModal.alreadyMet", &[("condition", "BELOW".into())])) {}
                }
                button type="submit" class="btn btn-primary h-11" { (t("CreateAlertModal.setAlert")) }
            }
        }
    }
}

#[derive(Deserialize)]
pub struct NewAlert {
    #[serde(default)]
    symbol: String,
    #[serde(default)]
    kind: String,
    #[serde(default)]
    side: String,
    #[serde(default)]
    cross: String,
    #[serde(default)]
    price: String,
    #[serde(default)]
    period: String,
    #[serde(default)]
    back: String,
}

pub async fn create_alert(
    SignedIn(ctx, user): SignedIn,
    Form(form): Form<NewAlert>,
) -> Result<Response, AppError> {
    let to = back_or(&form.back);
    let bad = |key| Ok(done(&ctx, to, Flash::bad(key, [])));
    let (app, market) = (&ctx.app, &ctx.app.market);
    if !app.config.alerts_enabled() {
        return bad("AlertsPanel.offTitle");
    }
    let Some(symbol) = alert_symbol(&form.symbol).filter(|symbol| has_finnhub_quotes(symbol))
    else {
        return bad("Errors.alertSymbol");
    };
    let average = form.kind == "sma";
    let Some(side) = Side::parse(if average { &form.cross } else { &form.side }) else {
        return bad("CreateAlertModal.createFailed");
    };

    let (condition, last) = if average {
        let Some(period) = form.period.parse().ok().filter(|period| PERIODS.contains(period))
        else {
            return bad("CreateAlertModal.createFailed");
        };
        // It starts from the side the price is on now, so it waits for the next cross instead of
        // triggering at once when the price is already past the line.
        let (closes, quote) = tokio::join!(market.closes(&symbol), market.quote(&symbol));
        let Ok(closes) = closes else {
            return bad("CreateAlertModal.smaHistoryUnavailable");
        };
        let Some((level, latest)) =
            closes.and_then(|found| Some((sma(&found.0, period)?, found.1)))
        else {
            let flash = Flash::bad("CreateAlertModal.smaNoHistory", [("period", period.into())]);
            return Ok(done(&ctx, to, flash));
        };
        let price = quote.map_or(latest, |quote| quote.price);
        (Condition::Average(side, period, level), side_of(price, level))
    } else {
        let level = form.price.trim().parse::<f64>().ok();
        let Some(level) = level.filter(|level| level.is_finite() && *level > 0.0) else {
            return bad("Errors.alertPrice");
        };
        (Condition::Price(side, level), None)
    };

    let added = app.db.add_alert(user.id, symbol.clone(), condition, last).await?;
    let flash = if added == Added::Full {
        Flash::bad("Errors.alertLimit", [("max", MAX_ACTIVE_ALERTS.into())])
    } else {
        let (key, period, level) = match condition {
            Condition::Price(_, level) => ("CreateAlertModal.created", 0, level),
            Condition::Average(_, period, level) => ("CreateAlertModal.createdSma", period, level),
        };
        Flash::good(
            key,
            [
                ("symbol", symbol.into()),
                ("condition", side.id().into()),
                ("price", price(level, "USD").into()),
                ("period", period.into()),
            ],
        )
    };
    Ok(done(&ctx, to, flash))
}

pub async fn delete_alert(
    SignedIn(ctx, user): SignedIn,
    Path(id): Path<i64>,
) -> Result<Response, AppError> {
    let alerts = ctx.app.db.alerts(user.id).await?;
    let symbol = alerts.into_iter().find(|alert| alert.id == id).map(|alert| alert.symbol);
    let removed = ctx.app.db.delete_alert(user.id, id).await?;
    let flash = match symbol.filter(|_| removed) {
        Some(symbol) => Flash::good("AlertsPanel.removed", [("symbol", symbol.into())]),
        None => Flash::bad("AlertsPanel.removeFailed", []),
    };
    Ok(done(&ctx, "/watchlist", flash))
}
