//! The frame of the signed-in app: sidebar, tabs, footer, search. Ported from OpenStock's
//! `components/shell/` and `components/SearchCommand.tsx`.

use super::{
    AppError, Ctx, assets,
    ui::{company_logo, icon, wordmark},
};
use crate::{
    config::DataMode,
    db::{List, User},
    market::{finnhub::Hit, popular},
    messages::{Lang, for_scripts},
    next_path::stock_path,
};
use axum::response::{IntoResponse, Response};
use maud::{DOCTYPE, Markup, html};

/// The messages the browser script shows.
const SCRIPT_MESSAGES: [&str; 14] = [
    "SearchCommand.placeholder",
    "SearchCommand.listPlaceholder",
    "SearchCommand.searching",
    "SearchCommand.noMatch",
    "SearchCommand.results",
    "SearchCommand.popular",
    "SearchCommand.addingTo",
    "SearchCommand.add",
    "SearchCommand.adding",
    "SearchCommand.addTitle",
    "SearchCommand.addFailed",
    "NamedLists.menuTitle",
    "Errors.tryAgain",
    "TabBar.closeTab",
];

pub struct Page<'a> {
    pub title: &'a str,
    pub user: &'a User,
    pub lists: &'a [List],
}

pub fn starred(lists: &[List]) -> &[(String, String)] {
    lists.iter().find(|list| list.starred).map_or(&[], |list| list.items.as_slice())
}

/// The ticker without the prefix that says it is a coin.
pub fn short_symbol(symbol: &str) -> &str {
    symbol.strip_prefix("BINANCE:").unwrap_or(symbol)
}

/// `more` is what only some pages have.
pub fn head(title: &str, more: Markup) -> Markup {
    html! {
        head {
            meta charset="utf-8";
            meta name="viewport" content="width=device-width, initial-scale=1";
            meta name="color-scheme" content="dark";
            meta name="theme-color" content="#080705";
            title { (title) }
            link rel="icon" type="image/svg+xml" href=(assets::url("logo.svg"));
            link rel="stylesheet" href=(assets::url("app.css"));
            (more)
        }
    }
}

/// Messages about what a form just did. The script turns them into toasts.
pub fn toasts(ctx: &Ctx) -> Markup {
    html! {
        div id="toasts" role="status" aria-live="polite" class="toasts" {
            @if let Some(flash) = &ctx.flash {
                @if let Some(text) = flash.text(ctx.lang) {
                    p class="toast" data-bad[flash.bad] { (text) }
                }
            }
        }
    }
}

fn initial(name: &str) -> String {
    name.chars().next().map_or_else(|| "?".into(), |c| c.to_uppercase().to_string())
}

/// The square with someone's initial.
pub fn avatar(name: &str, class: &str) -> Markup {
    html! { span class=(format!("grid flex-none place-items-center bg-brand-soft font-bold text-brand-ink {class}")) { (initial(name)) } }
}

const RESOURCES: [(&str, &str, &str); 3] = [
    ("/help", "Sidebar.resources.help", "life-buoy"),
    ("/api-docs", "Sidebar.resources.apiDocs", "code-xml"),
    ("/about", "Sidebar.resources.about", "info"),
];

/// Language names stay in their own language so anyone can find theirs.
fn language_menu(ctx: &Ctx, id: &str, trigger: Markup) -> Markup {
    html! {
        (trigger)
        div popover id=(id) data-slot="dropdown-menu-content" data-side="top"
            class="menu min-w-36 rounded-md border p-1 shadow-md" {
            form method="post" action="/language" {
                (super::ui::back(&ctx.here))
                @for lang in Lang::ALL {
                    button type="submit" name="lang" value=(lang.code()) lang=(lang.code())
                        class="menu-item" aria-current=[(lang == ctx.lang).then_some("true")] {
                        (lang.name())
                        @if lang == ctx.lang { (icon("check", "ms-auto size-4")) }
                    }
                }
            }
        }
    }
}

fn footer(ctx: &Ctx, id: &str, class: &str) -> Markup {
    let lang = ctx.lang;
    let trigger = html! {
        button type="button" class="inline-flex items-center gap-1.5 [&_svg]:size-3.5" popovertarget=(id) aria-label=(format!("{}: {}", lang.t("Language.label"), lang.name())) {
            (icon("languages", "")) span lang=(lang.code()) { (lang.name()) }
        }
    };
    html! {
        footer class=(format!("app-footer {class}")) {
            @for (href, label, _) in RESOURCES { a href=(href) { (lang.t(label)) } }
            @if let Some(url) = &ctx.app.config.source_url {
                a href=(url) { (lang.t("Sidebar.resources.source")) }
            }
            div { (language_menu(ctx, id, trigger)) }
        }
    }
}

fn sidebar(ctx: &Ctx, page: &Page) -> Markup {
    let lang = ctx.lang;
    let t = |key| lang.t(key);
    let watching = starred(page.lists);
    let current = |path: &str| (ctx.path == path).then_some("page");
    let item = |path: &str| if ctx.path == path { "side-item is-active" } else { "side-item" };
    let menu = html! {
        button type="button" popovertarget="language-drawer" class="side-item h-7 w-full text-start" {
            (icon("languages", "")) span class="flex-1" { (t("Language.label")) }
            span class="text-xs text-faint" lang=(lang.code()) { (lang.name()) }
        }
    };
    html! {
        aside class="sidebar" {
            a href="/dashboard" class="px-2 pb-1 text-[17px] text-foreground" aria-label=(t("Sidebar.homeAria")) { (wordmark("")) }
            button type="button" data-search class="side-cta" {
                (icon("search", "size-4"))
                span class="flex-1 text-start" { (t("Sidebar.searchStocks")) }
                kbd dir="ltr" class="kbd" { "⌘K" }
            }
            nav class="flex flex-col gap-0.5" {
                a href="/dashboard" class=(item("/dashboard")) aria-current=[current("/dashboard")] {
                    (icon("layout-dashboard", "")) " " (t("Sidebar.overview"))
                }
                a href="/watchlist" class=(item("/watchlist")) aria-current=[current("/watchlist")] data-region="sidebar-count" {
                    (icon("star", "")) " " span class="flex-1" { (t("Sidebar.watchlist")) }
                    span class="num text-[11.5px] text-faint" { (watching.len()) }
                }
            }
            div class="side-rule" {}
            div class="side-watching flex flex-col gap-1" data-region="sidebar-list" {
                p class="side-label shrink-0" { (t("Sidebar.watching")) }
                @if watching.is_empty() {
                    p class="px-2.5 text-[12.5px] text-faint" { (t("Sidebar.watchingEmpty")) }
                } @else {
                    ul class="scrollbar-hide-default flex min-h-0 flex-col gap-0.5 overflow-y-auto" {
                        @for (symbol, company) in watching {
                            @let path = stock_path(symbol);
                            li {
                                a href=(path) title=(company) aria-current=[current(&path)]
                                    class=(format!("{} h-7 gap-2", item(&path))) {
                                    (company_logo(symbol, company, 18, "!rounded-[4px]"))
                                    span dir="ltr" class="mono w-[82px] shrink-0 truncate text-[12.5px] text-foreground rtl:text-right" { (short_symbol(symbol)) }
                                    @if company != symbol {
                                        span dir="auto" class="truncate text-[12px] text-faint" { (company) }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            div class="side-rule mt-auto" {}
            // Desktop has these in the footer line; the phone's drawer keeps them.
            div class="flex flex-none flex-col gap-0.5 lg:hidden" {
                @for (href, label, name) in RESOURCES {
                    a href=(href) class="side-item h-7" { (icon(name, "")) " " (t(label)) }
                }
                (language_menu(ctx, "language-drawer", menu))
            }
            div class="side-rule lg:hidden" {}
            div class="flex items-center gap-2 px-1" {
                a href="/profile" aria-current=[current("/profile")]
                    class=(format!("-m-1 flex min-w-0 flex-1 items-center gap-2.5 rounded-[6px] p-1 transition-colors hover:bg-white/5 {}", if ctx.path == "/profile" { "bg-white/5" } else { "" })) {
                    (avatar(&page.user.name, "size-8 rounded-[6px] text-[13px] shadow-[inset_0_0_0_1px_var(--brand-line)]"))
                    span class="min-w-0 flex-1" {
                        span dir="auto" class="block truncate text-[13px] font-semibold text-foreground rtl:text-right" { (page.user.name) }
                        span dir="auto" class="block truncate text-[12px] text-faint rtl:text-right" { (page.user.email) }
                    }
                }
                form method="post" action="/sign-out" class="contents" {
                    button type="submit" class="icon-btn" title=(t("Sidebar.signOut")) aria-label=(t("Sidebar.signOut")) { (icon("log-out", "")) }
                }
            }
        }
    }
}

fn tab(ctx: &Ctx, path: &str, label: &str, mark: Option<&str>) -> Markup {
    let active = ctx.path == path;
    let pinned = mark.is_some();
    let class = format!(
        "tab {} {}",
        if active { "is-active" } else { "" },
        if pinned { "is-pinned pe-4" } else { "" }
    );
    let stock = path.starts_with("/stocks/");
    html! {
        div class=(class) data-tab=(path) {
            // The whole tab is the link; the close button stays a button of its own.
            a href=(path) aria-current=[active.then_some("page")]
                class="flex min-w-0 flex-1 items-center gap-2 before:absolute before:inset-0 before:content-['']" {
                @if let Some(name) = mark { (icon(name, "")) }
                span class=(if stock { "tab-label mono text-[12.5px]" } else { "tab-label" }) { (label) }
            }
            @if !pinned {
                button type="button" class="tab-close relative z-10" data-close-tab
                    aria-label=(ctx.f("TabBar.closeTab", &[("label", label.into())])) { (icon("x", "")) }
            }
        }
    }
}

/// Pages become browser-style tabs. The script adds the ones left open on the last visit.
fn tab_bar(ctx: &Ctx) -> Markup {
    let t = |key| ctx.t(key);
    let curve = |class| {
        html! {
            svg class=(format!("tab-glider-curve {class}")) viewBox="0 0 12 12" { path d="M12 0v12H0c6.627 0 12-5.373 12-12z" {} }
        }
    };
    let stock = ctx.path.strip_prefix("/stocks/").map(|symbol| {
        percent_encoding::percent_decode_str(symbol).decode_utf8_lossy().to_uppercase()
    });
    html! {
        div class="tabbar" {
            button type="button" data-drawer class="chrome-btn lg:hidden" aria-label=(t("TabBar.openMenu")) { (icon("menu", "")) }
            div class="tabs ps-3 pe-3" id="tabs" {
                div class="tab-glider" aria-hidden="true" {
                    (curve("is-left"))
                    div class="tab-glider-body" {}
                    (curve("is-right"))
                }
                (tab(ctx, "/dashboard", t("TabBar.pages.overview"), Some("layout-dashboard")))
                (tab(ctx, "/watchlist", t("TabBar.pages.watchlist"), Some("star")))
                @if ctx.path == "/profile" { (tab(ctx, "/profile", t("TabBar.pages.profile"), None)) }
                @if let Some(symbol) = stock { (tab(ctx, &ctx.path, short_symbol(&symbol), None)) }
            }
            template id="tab" data-profile=(t("TabBar.pages.profile")) { (tab(ctx, "/stocks/", "", None)) }
            button type="button" data-search class="chrome-btn -ms-2" aria-label=(t("TabBar.openStock")) title=(t("TabBar.openStockHint")) { (icon("plus", "")) }
        }
    }
}

/// One result of the search palette.
pub fn search_hit(hit: &Hit, at: usize) -> Markup {
    let about: Vec<&str> = [hit.exchange.as_str(), hit.kind.as_str()]
        .into_iter()
        .filter(|text| !text.is_empty())
        .collect();
    html! {
        li role="option" id=(format!("hit-{at}")) data-symbol=(hit.symbol) data-name=(hit.name)
            class="search-item-link group flex items-center gap-2 px-2 aria-selected:bg-hover" {
            a href=(stock_path(&hit.symbol)) tabindex="-1" class="flex h-full min-w-0 flex-1 items-center gap-3 py-3" {
                (company_logo(&hit.symbol, &hit.name, 24, ""))
                span class="mono w-20 shrink-0 truncate text-[13px] text-brand-ink" { (short_symbol(&hit.symbol)) }
                span class="search-item-name flex-1" { (hit.name) }
                span class="hidden max-w-40 truncate text-xs text-faint sm:block" { (about.join(" · ")) }
            }
        }
    }
}

/// The search palette, opened from the sidebar, the tab bar or with ⌘K. When a named list asks for
/// it, each result files that stock there instead of opening it.
fn search(ctx: &Ctx) -> Markup {
    let t = |key| ctx.t(key);
    html! {
        dialog id="search" data-slot="dialog-content" aria-label=(t("Sidebar.searchStocks"))
            class="search-dialog dialog fixed top-[50%] left-[50%] w-full max-w-[calc(100%-2rem)] sm:max-w-lg translate-x-[-50%] translate-y-[-50%] overflow-hidden rounded-2xl border p-0" {
            div class="search-field" {
                div data-slot="command-input-wrapper" class="flex h-14 flex-1 items-center gap-2 px-3" {
                    (icon("search", "size-5 shrink-0 opacity-50"))
                    input type="text" role="combobox" autocomplete="off" autocorrect="off" spellcheck="false"
                        aria-expanded="true" aria-controls="search-results" aria-autocomplete="list"
                        placeholder=(t("SearchCommand.placeholder")) aria-label=(t("SearchCommand.placeholder"))
                        class="search-input flex w-full rounded-md bg-transparent py-3 outline-hidden";
                }
                (icon("loader-circle", "search-loader hidden"))
                button type="button" data-close-dialog data-slot="dialog-close" aria-label=(t("Common.close"))
                    class="absolute end-4 grid size-8 place-items-center text-faint transition-colors hover:bg-hover hover:text-foreground" { (icon("x", "size-4")) }
            }
            div class="search-list max-h-[300px] scroll-py-1 overflow-x-hidden overflow-y-auto" {
                p class="search-count" { span data-count-label { (t("SearchCommand.popular")) } span class="num" data-count { " · " (popular().len()) } }
                p class="search-list-indicator hidden" data-note {}
                ul role="listbox" id="search-results" aria-label=(t("SearchCommand.results")) {
                    @for (at, hit) in popular().iter().enumerate() { (search_hit(hit, at)) }
                }
            }
        }
    }
}

impl Page<'_> {
    pub async fn load_lists(ctx: &Ctx, user: &User) -> Result<Vec<List>, AppError> {
        Ok(ctx.app.db.lists(user.id).await?)
    }

    pub fn show(self, ctx: &Ctx, body: Markup) -> Response {
        let lang = ctx.lang;
        let live = ctx.app.config.data_mode == DataMode::Realtime;
        let first = if ctx.path == "/dashboard" { "workspace is-first-tab" } else { "workspace" };
        html! {
            (DOCTYPE)
            html lang=(lang.code()) dir=(lang.dir()) class="dark" {
                (head(&format!("{} | RustyStock", self.title), html! {}))
                body class="font-sans antialiased" data-live[live] {
                    div class="shell" {
                        // The drawer slides in from the reading side: the right in Arabic.
                        div id="drawer" class="drawer min-h-0 max-lg:fixed max-lg:inset-y-0 max-lg:left-0 max-lg:rtl:left-auto max-lg:rtl:right-0 max-lg:z-50 max-lg:w-[272px]" {
                            (sidebar(ctx, &self))
                        }
                        div id="drawer-cover" class="fixed inset-0 z-40 bg-page/60 lg:hidden" hidden {}
                        div class="shell-container" {
                            div class="app" {
                                (tab_bar(ctx))
                                main class=(first) {
                                    div class="workspace-inner" {
                                        (body)
                                        (footer(ctx, "language-page", "lg:hidden"))
                                    }
                                }
                                (footer(ctx, "language-footer", "max-lg:hidden"))
                            }
                        }
                    }
                    (search(ctx))
                    (toasts(ctx))
                    script type="application/json" id="messages" { (for_scripts(lang, &SCRIPT_MESSAGES)) }
                    script src=(assets::url("app.js")) defer {}
                }
            }
        }
        .into_response()
    }
}
