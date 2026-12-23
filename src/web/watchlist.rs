//! The starred watchlist and named lists.

use super::{
    App, AppError, SignedIn, done,
    layout::{self, Nav, Page},
    safe_next, stock_url, with_message,
};
use crate::{
    db::{Added, List, MAX_ITEMS, MAX_LISTS},
    format,
    i18n::m,
    jobs,
    market::clean_symbol,
};
use axum::{
    Form,
    extract::{Path, Query, State},
    response::{IntoResponse, Redirect, Response},
};
use maud::html;
use serde::Deserialize;
use std::collections::HashMap;

#[derive(Deserialize)]
pub struct ListQuery {
    list: Option<i64>,
}

pub async fn show(
    State(app): State<App>,
    SignedIn(ctx, user): SignedIn,
    Query(query): Query<ListQuery>,
) -> Result<Response, AppError> {
    let lists = app.db.lists(user.id).await?;
    let current = match query.list {
        Some(id) => lists.iter().find(|list| list.id == id),
        None => lists.iter().find(|list| list.starred),
    };
    let Some(current) = current else {
        return Ok(Redirect::to("/watchlist").into_response());
    };
    let (quotes, news) = tokio::join!(
        async {
            if current.symbols.is_empty() {
                return HashMap::new();
            }
            app.market
                .quotes(&current.symbols)
                .await
                .inspect_err(|error| tracing::warn!(%error, "no quotes for a watchlist"))
                .unwrap_or_default()
        },
        jobs::headlines(&app, current.symbols.iter().take(6).map(String::as_str), 10),
    );
    let lang = ctx.lang;
    let t = |message| ctx.t(message);
    let title = |list: &List| -> String {
        if list.starred { t(m::STARRED).to_owned() } else { list.name.clone() }
    };
    let named = lists.iter().filter(|list| !list.starred).count() as i64;

    let body = html! {
        nav class="market-links" aria-label=(t(m::YOUR_LISTS)) {
            @for list in &lists {
                @let url = if list.starred { "/watchlist".to_owned() } else { format!("/watchlist?list={}", list.id) };
                a href=(url) aria-current=[(list.id == current.id).then_some("page")] {
                    bdi { (title(list)) } " " span class="dim n" { (list.symbols.len()) }
                }
            }
        }
        div class="page-head" {
            h1 { bdi { (title(current)) } }
            span class="session" { (t(m::LIST_COUNT).replace("{n}", &current.symbols.len().to_string()).replace("{max}", &MAX_ITEMS.to_string())) }
        }
        form method="post" action="/items/add" class="filter" {
            input type="hidden" name="next" value=(ctx.here);
            @if !current.starred { input type="hidden" name="list" value=(current.id); }
            input name="symbol" required maxlength="24" autocapitalize="characters" autocomplete="off" spellcheck="false" aria-label=(t(m::SYMBOL)) placeholder=(t(m::SYMBOL_EXAMPLE)) dir="ltr";
            button type="submit" class="button" { (t(m::ADD)) }
        }
        @if current.symbols.is_empty() {
            section class="empty" {
                h2 { (t(m::LIST_EMPTY)) }
                p { (t(m::LIST_EMPTY_TEXT)) }
            }
        } @else {
            div class="scroll" tabindex="0" role="region" aria-label=(title(current)) {
                table data-sortable class="watch" {
                    thead { tr {
                        th scope="col" { (t(m::NAME)) }
                        th scope="col" class="num" { (t(m::PRICE)) }
                        th scope="col" class="num" { (t(m::DAY)) }
                        th scope="col" class="num cap" { (t(m::MARKET_CAP)) }
                        th scope="col" data-fixed { (t(m::YEAR_RANGE)) }
                        td {}
                    } }
                    tbody {
                        @for symbol in &current.symbols {
                            @let quote = quotes.get(symbol);
                            tr {
                                td data-v=(quote.map_or(symbol, |q| &q.name)) {
                                    a class="who-cell" href=(stock_url(symbol)) {
                                        @if let Some(quote) = quote { span { (quote.name) } }
                                        small dir="ltr" { (symbol) }
                                    }
                                }
                                @if let Some(quote) = quote {
                                    td class="num" data-v=(quote.price) { (layout::price(lang, quote)) }
                                    td class="num" data-v=(quote.change_pct) { (layout::percent(lang, quote)) }
                                    td class="num cap" data-v=(quote.market_cap.unwrap_or(0.0)) { bdi { @if let Some(cap) = quote.market_cap { (format::compact(lang, cap)) } } }
                                    td { (layout::range_bar(lang, quote.year_low, quote.year_high, quote.price, quote.decimals)) }
                                } @else {
                                    td colspan="4" class="dim" { (t(m::NO_PRICE)) }
                                }
                                td class="row-tools" {
                                    (layout::file_into(&ctx, &lists, symbol))
                                    a class="link" href=(format!("{}#alert", stock_url(symbol))) { (t(m::ALERT)) }
                                    form method="post" action="/items/remove" {
                                        input type="hidden" name="symbol" value=(symbol);
                                        input type="hidden" name="next" value=(ctx.here);
                                        @if !current.starred { input type="hidden" name="list" value=(current.id); }
                                        button type="submit" class="icon-button" title=(t(m::REMOVE)) aria-label=(format!("{}: {symbol}", t(m::REMOVE))) { (layout::icon_close()) }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        div class="columns even" {
            section {
                h2 { (t(m::YOUR_LISTS)) }
                @if named < MAX_LISTS {
                    form method="post" action="/lists" class="stack" {
                        label for="new-list" { (t(m::NEW_LIST)) }
                        div class="inline" {
                            input id="new-list" name="name" required maxlength="40" placeholder=(t(m::NEW_LIST_EXAMPLE));
                            button type="submit" class="button" { (t(m::CREATE)) }
                        }
                    }
                } @else {
                    p class="dim" { (t(m::FLASH_LISTS_FULL)) }
                }
                @if !current.starred {
                    form method="post" action=(format!("/lists/{}/rename", current.id)) class="stack" {
                        label for="rename" { (t(m::RENAME_LIST)) }
                        div class="inline" {
                            input id="rename" name="name" required maxlength="40" value=(current.name);
                            button type="submit" class="button quiet" { (t(m::SAVE)) }
                        }
                    }
                    form method="post" action=(format!("/lists/{}/delete", current.id)) data-confirm {
                        button type="submit" class="link bad" { (t(m::DELETE_LIST)) }
                    }
                }
            }
            @if !news.is_empty() {
                section { h2 { (t(m::NEWS)) } (layout::news_list(lang, &news)) }
            }
        }
    };
    Ok(Page::new(&title(current), Nav::Watchlist).render(&ctx, body).into_response())
}

#[derive(Deserialize)]
pub struct Item {
    symbol: String,
    list: Option<i64>,
    next: Option<String>,
}

pub async fn add_item(
    State(app): State<App>,
    SignedIn(ctx, user): SignedIn,
    Form(form): Form<Item>,
) -> Result<Response, AppError> {
    let next = form.next.as_deref();
    let Some(symbol) = clean_symbol(&form.symbol) else {
        return Ok(done(&ctx, next, "unknown"));
    };
    // Only store symbols that exist, so lists don't fill up with typing mistakes.
    if app.market.quote(&symbol).await.is_err() {
        return Ok(done(&ctx, next, "unknown"));
    }
    let code = match app.db.add_item(user.id, form.list, symbol).await? {
        Added::Yes | Added::Duplicate => "added",
        Added::Full => "full",
        Added::Missing => "missing",
    };
    Ok(done(&ctx, next, code))
}

pub async fn remove_item(
    State(app): State<App>,
    SignedIn(ctx, user): SignedIn,
    Form(form): Form<Item>,
) -> Result<Response, AppError> {
    let next = form.next.as_deref();
    let Some(symbol) = clean_symbol(&form.symbol) else {
        return Ok(done(&ctx, next, "unknown"));
    };
    app.db.remove_item(user.id, form.list, symbol).await?;
    Ok(done(&ctx, next, "removed"))
}

#[derive(Deserialize)]
pub struct Name {
    name: String,
}

impl Name {
    fn clean(&self) -> Option<String> {
        let name: String = self
            .name
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .chars()
            .filter(|c| !c.is_control())
            .take(40)
            .collect();
        (!name.is_empty()).then_some(name)
    }
}

fn go(path: &str, code: &str) -> Response {
    Redirect::to(&with_message(&safe_next(Some(path)), code)).into_response()
}

pub async fn create(
    State(app): State<App>,
    SignedIn(_, user): SignedIn,
    Form(form): Form<Name>,
) -> Result<Response, AppError> {
    let Some(name) = form.clean() else {
        return Ok(go("/watchlist", "no-name"));
    };
    Ok(match app.db.create_list(user.id, name).await? {
        (Added::Yes, id) => go(&format!("/watchlist?list={id}"), "added"),
        (Added::Full, _) => go("/watchlist", "lists-full"),
        _ => go("/watchlist", "same-name"),
    })
}

pub async fn rename(
    State(app): State<App>,
    SignedIn(_, user): SignedIn,
    Path(id): Path<i64>,
    Form(form): Form<Name>,
) -> Result<Response, AppError> {
    let here = format!("/watchlist?list={id}");
    let Some(name) = form.clean() else {
        return Ok(go(&here, "no-name"));
    };
    Ok(match app.db.rename_list(user.id, id, name).await? {
        Added::Yes => go(&here, "saved"),
        Added::Duplicate => go(&here, "same-name"),
        _ => go("/watchlist", "missing"),
    })
}

pub async fn delete(
    State(app): State<App>,
    SignedIn(_, user): SignedIn,
    Path(id): Path<i64>,
) -> Result<Response, AppError> {
    let deleted = app.db.delete_list(user.id, id).await?;
    Ok(go("/watchlist", if deleted { "removed" } else { "missing" }))
}
