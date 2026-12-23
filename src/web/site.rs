//! The frame of the public and account pages: rails, header, footer, page head, the visitor's own
//! list. Ported from OpenStock's `components/site/`.

use super::{
    Ctx, assets,
    shell::{head, toasts},
    ui::wordmark,
};
use axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
};
use maud::{DOCTYPE, Markup, PreEscaped, html};
use serde_json::Value;
use std::f64;

pub const OPENSTOCK: &str = "https://github.com/Open-Dev-Society/OpenStock";

const ANCHORS: [(&str, &str); 5] = [
    ("Features", "/#features"),
    ("Stocks", "/s"),
    ("Guides", "/compare"),
    ("Self-host", "/#self-host"),
    ("Help", "/help"),
];

// ---- icons ----

/// 16px line icons in the text's own colour. All decorative: the control around one has the words.
pub fn mark_icon(name: &str, class: &str) -> Markup {
    let body = match name {
        "search" => r#"<circle cx="7" cy="7" r="4.5"/><path d="m10.500 10.500 3.500 3.500"/>"#,
        "copy" => {
            r#"<rect x="5.500" y="5.500" width="8" height="8" rx="1.500"/><path d="M10.500 3.500v-1h-8v8h1"/>"#
        }
        "check" => r#"<path d="m3 8.500 3.200 3.200L13 4.800"/>"#,
        "plus" => r#"<path d="M8 3v10M3 8h10"/>"#,
        "minus" => r#"<path d="M3 8h10"/>"#,
        "close" => r#"<path d="m4 4 8 8M12 4l-8 8"/>"#,
        "menu" => r#"<path d="M2 5h12M2 11h12"/>"#,
        "mail" => {
            r#"<rect x="1.750" y="3.250" width="12.500" height="9.500" rx="1.500"/><path d="m2.500 4.500 5.500 4 5.500-4"/>"#
        }
        "bell" => r#"<path d="M4 11V7a4 4 0 0 1 8 0v4l1 1H3l1-1ZM6.800 14h2.400"/>"#,
        "code" => {
            r#"<path d="m5 4.500-3.500 3.500L5 11.500M11 4.500l3.500 3.500-3.500 3.500M9.200 3 6.800 13"/>"#
        }
        "star" => {
            r#"<path d="m8 1.800 1.900 3.900 4.300.6-3.100 3 .7 4.300L8 11.600l-3.800 2 .7-4.300-3.100-3 4.300-.6L8 1.800Z"/>"#
        }
        _ => "",
    };
    debug_assert!(!body.is_empty(), "no icon called {name}");
    let class = if class.is_empty() { "size-4" } else { class };
    html! {
        svg aria-hidden="true" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5"
            stroke-linecap="round" stroke-linejoin="round" class=(class) { (PreEscaped(body)) }
    }
}

// ---- controls ----

fn outside(href: &str) -> Option<&'static str> {
    href.starts_with("http").then_some("noopener")
}

/// A link that looks like a button. One primary per screen, secondary for the rest.
#[derive(Default)]
pub struct Button<'a> {
    pub href: &'a str,
    pub secondary: bool,
    pub small: bool,
    pub class: &'a str,
    pub label: Option<&'a str>,
}

pub fn button_class(secondary: bool, small: bool, more: &str) -> String {
    let look = if secondary { "secondary" } else { "primary" };
    format!("os-btn os-btn--{look} {} {more}", if small { "os-btn--small" } else { "" })
}

impl Button<'_> {
    pub fn show(self, body: Markup) -> Markup {
        html! {
            a href=(self.href) rel=[outside(self.href)] aria-label=[self.label]
                class=(button_class(self.secondary, self.small, self.class)) { (body) }
        }
    }
}

pub fn button(href: &str, body: Markup) -> Markup {
    Button { href, ..Button::default() }.show(body)
}

pub fn second_button(href: &str, body: Markup) -> Markup {
    Button { href, secondary: true, ..Button::default() }.show(body)
}

/// A link in the accent colour.
pub fn text_link(href: &str, text: &str) -> Markup {
    html! { a href=(href) rel=[outside(href)] class="os-link" { (text) } }
}

/// A link in ink.
fn ink_link(href: &str, text: &str) -> Markup {
    html! { a href=(href) rel=[outside(href)] class="os-link os-link--ink" { (text) } }
}

/// A link inside a sentence, which keeps its underline.
pub fn inline_link(href: &str, text: &str) -> Markup {
    html! { a href=(href) rel=[outside(href)] class="os-link os-link--inline" { (text) } }
}

/// Copies a line and says so for two seconds. The script shows it, as it does nothing without one.
pub fn copy_button(text: &str, what: &str) -> Markup {
    html! {
        button type="button" hidden data-copy=(text) data-what=(what) aria-label=(format!("Copy {what}"))
            class="group grid size-10 shrink-0 cursor-pointer place-items-center rounded-[var(--radius-chip)] text-[var(--muted)] transition-[color,background-color,transform] duration-[var(--dur-short)] hover:bg-[var(--control)] hover:text-[var(--ink)] active:scale-95 motion-reduce:transition-none data-copied:text-[var(--accent)]" {
            (mark_icon("copy", "size-4 group-data-copied:hidden"))
            (mark_icon("check", "hidden size-4 group-data-copied:block"))
        }
    }
}

// ---- the drawing board ----

/// A small "+" where two lines cross. Its classes place it, centred on that corner.
pub fn mark(class: &str) -> Markup {
    html! { span aria-hidden="true" class=(format!("os-mark {class}")) {} }
}

pub fn marks_below() -> Markup {
    html! { (mark("-bottom-[7px] -left-1.5")) (mark("-bottom-[7px] -right-1.5")) }
}

pub fn marks_above() -> Markup {
    html! { (mark("-left-1.5 -top-[7px]")) (mark("-right-1.5 -top-[7px]")) }
}

/// What enters once, as it first comes into view. Delays stagger neighbours, 80 to 100 ms apart.
pub fn reveal(kind: &str, delay: u32, class: &str, body: Markup) -> Markup {
    let style = (delay > 0).then(|| format!("--delay:{delay}ms"));
    html! { div data-kind=(kind) class=(format!("os-reveal {class}")) style=[style] { (body) } }
}

/// The first thing in every numbered section.
pub fn divider(index: u32, label: &str, total: u32) -> Markup {
    html! {
        div class="os-container os-rule-t os-rule-b flex h-12 items-center pl-[var(--cell)] min-[996px]:h-16" {
            span data-kind="draw-y" class="os-reveal absolute left-0 top-1/2 -mt-2 h-4 w-0.5 bg-[var(--accent)]" {}
            (marks_above()) (marks_below())
            p class="os-mono text-[var(--muted)]" {
                "[ " span class="text-[var(--accent)]" { (format!("{index:02}")) } (format!(" / {total:02} ] · {label}"))
            }
        }
    }
}

/// A section's h2: ink, with its last words in the accent.
pub fn heading(text: &str, accent: &str, class: &str) -> Markup {
    html! { h2 data-kind="rise" class=(format!("os-reveal os-h2 {class}")) { (text) " " span class="os-accent" { (accent) } } }
}

#[derive(Clone, Copy)]
pub enum Fade {
    Right,
    Left,
    Up,
}

/// A field of characters in the accent, thinning toward one side. Decorative.
pub fn ascii_field(columns: u32, rows: u32, fade: Fade, class: &str) -> Markup {
    let line = |y: u32| -> String {
        let glyph = |x: u32| {
            let (x, y) = (f64::from(x), f64::from(y));
            let (columns, rows) = (f64::from(columns), f64::from(rows));
            let along = match fade {
                Fade::Right => 1.0 - x / columns,
                Fade::Left => x / columns,
                Fade::Up => y / rows,
            };
            let wave = ((x * 0.42 + y * 0.9).sin() + (x * 0.17 - y * 0.6).sin() + 2.0) / 4.0;
            let at = (wave * along * 7.5).floor().clamp(0.0, 5.0);
            char::from(b" .:-=+"[at as usize])
        };
        (0..columns).map(glyph).collect()
    };
    let lines: Vec<String> = (0..rows).map(line).collect();
    html! {
        pre aria-hidden="true" dir="ltr" class=(format!("pointer-events-none select-none overflow-hidden font-[family-name:var(--font-mono)] text-[length:var(--text-small)] leading-4 text-[var(--accent)] opacity-40 {class}")) {
            (lines.join("\n"))
        }
    }
}

/// The first cell of every page after the landing.
pub fn page_head(title: &str, accent: &str, lead: Markup, actions: Option<Markup>) -> Markup {
    html! {
        div class="os-container os-rule-b grid min-[996px]:grid-cols-12" {
            (marks_below())
            h1 class="os-h1 os-rise px-[var(--cell)] pb-4 pt-10 min-[996px]:col-span-8 min-[996px]:self-center min-[996px]:py-16" {
                (title) " " span class="os-accent" { (accent) }
            }
            div class="os-rise flex flex-col gap-5 px-[var(--cell)] pb-8 [--delay:90ms] min-[996px]:col-span-4 min-[996px]:justify-center min-[996px]:border-l min-[996px]:border-[var(--line)] min-[996px]:py-10" {
                p class="os-read" { (lead) }
                @if let Some(actions) = actions { div class="flex flex-wrap gap-2" { (actions) } }
            }
        }
    }
}

// ---- header, footer, the visitor's list ----

fn header(ctx: &Ctx) -> Markup {
    let here = |to: &str| ctx.path == to || ctx.path.starts_with(&format!("{to}/"));
    let source = ctx.app.config.source_url.as_deref();
    let (href, label) = match ctx.user {
        Some(_) => ("/dashboard", "Dashboard"),
        None => ("/sign-in", "Get started"),
    };
    let row = "os-h4 flex min-h-14 items-center gap-3 px-[var(--cell)]";
    html! {
        header class="sticky top-0 z-50 h-[var(--nav-h)] border-b border-[var(--line)] bg-[var(--paper)]" {
            nav aria-label="Main" class="os-container flex h-[calc(var(--nav-h)-1px)] items-center gap-4 border-x border-[var(--line)] px-[var(--cell)]" {
                a href="/" aria-label="RustyStock home" class="flex h-11 shrink-0 items-center text-[18px] sm:text-[20px]" { (wordmark("")) }
                ul class="ms-8 hidden items-center gap-7 min-[996px]:flex" {
                    @for (label, to) in ANCHORS {
                        li {
                            a href=(to) aria-current=[here(to).then_some("page")]
                                class=(if here(to) { "os-link os-label" } else { "os-link os-label os-link--ink" }) { (label) }
                        }
                    }
                }
                div class="ms-auto flex items-center gap-2" {
                    @if let Some(url) = source {
                        a href=(url) rel="noopener" class="os-label hidden h-11 items-center gap-2 whitespace-nowrap rounded-[var(--radius-control)] px-2 transition-colors duration-[var(--dur-short)] hover:text-[var(--accent)] min-[640px]:flex" {
                            (mark_icon("code", "")) "Source code"
                        }
                    }
                    (Button { href, small: true, ..Button::default() }.show(html! { (label) }))
                    button type="button" data-menu hidden aria-expanded="false" aria-controls="site-menu" aria-label="Open the menu" data-close="Close the menu"
                        class="group -me-3 grid size-11 shrink-0 cursor-pointer place-items-center min-[996px]:!hidden" {
                        (mark_icon("menu", "size-4 group-aria-expanded:hidden"))
                        (mark_icon("close", "hidden size-4 group-aria-expanded:block"))
                    }
                }
            }
            div id="site-menu" hidden class="absolute inset-x-0 top-full max-h-[calc(100dvh-var(--nav-h))] overflow-y-auto border-y border-[var(--line)] bg-[var(--paper)] min-[996px]:hidden" {
                ul class="os-container border-x border-[var(--line)]" {
                    @for (at, (label, to)) in ANCHORS.iter().enumerate() {
                        li class=(if at == 0 { "" } else { "border-t border-[var(--line)]" }) {
                            a href=(to) aria-current=[here(to).then_some("page")] class=(row) { (label) }
                        }
                    }
                    @if let Some(url) = source {
                        li class="border-t border-[var(--line)]" {
                            a href=(url) rel="noopener" class=(row) { (mark_icon("code", "")) "Source code" }
                        }
                    }
                }
            }
        }
    }
}

/// One bar at the bottom with the companies a visitor starred, kept in their own browser: names
/// only, never prices. The script fills it.
fn your_list(ctx: &Ctx) -> Markup {
    let (href, label) = match ctx.user {
        Some(_) => ("/watchlist", "Your watchlist"),
        None => ("/sign-in", "Get started free"),
    };
    html! {
        aside id="your-list" aria-label="Your list" inert class="group invisible fixed inset-x-0 bottom-0 z-40 translate-y-full border-t border-[var(--line-strong)] bg-[var(--paper)] transition-[translate,visibility] duration-[var(--dur-base)] ease-[var(--ease-out)] data-shown:visible data-shown:translate-y-0 motion-reduce:transition-none" {
            div class="os-container flex h-[var(--bar-h)] items-center gap-3 ps-[var(--cell)]" {
                span class="os-label shrink-0 font-medium" { "Your list" }
                ul class="flex min-w-0 flex-1 items-center gap-1 overflow-x-auto [scrollbar-width:none]" {}
                (Button { href, small: true, class: "shrink-0", ..Button::default() }.show(html! { (label) }))
            }
            template {
                li class="shrink-0" {
                    button type="button" class="os-chip cursor-pointer transition-colors duration-[var(--dur-short)] hover:bg-[var(--tint-strong)]" {
                        span {} (mark_icon("close", "size-3 text-[var(--muted)]"))
                    }
                }
            }
        }
    }
}

/// The star on a company's row.
pub fn star_button(symbol: &str, name: &str) -> Markup {
    html! {
        button type="button" hidden data-star=(symbol) data-name=(name) aria-pressed="false"
            aria-label=(format!("Add {name} to your list")) class="os-star [&[hidden]]:hidden" {
            (mark_icon("star", "size-4 [[aria-pressed=true]_&]:fill-current"))
        }
    }
}

fn footer(ctx: &Ctx) -> Markup {
    let source = ctx.app.config.source_url.as_deref();
    let mut project = vec![("API docs", "/api-docs"), ("License", "/license")];
    if let Some(url) = source {
        project.insert(0, ("Source code", url));
    }
    let columns = [
        (
            "Product",
            vec![
                ("Get started", "/sign-in"),
                ("Sign up", "/sign-up"),
                ("Stocks", "/s"),
                ("Guides", "/compare"),
            ],
        ),
        ("Project", project),
        ("Company", vec![("About", "/about"), ("Help", "/help")]),
    ];
    html! {
        footer {
            div class="os-container os-rule-t" {
                (marks_above())
                div class="grid min-[996px]:grid-cols-12" {
                    div class="px-[var(--cell)] py-10 min-[996px]:col-span-7 min-[996px]:py-14" {
                        a href="/" aria-label="RustyStock home" class="inline-block text-[32px] min-[996px]:text-[44px]" { (wordmark("[&_svg]:size-[1.2em]")) }
                        p class="os-read mt-5 max-w-[400px]" { bdi { "A free, open-source alternative to expensive market platforms." } }
                    }
                    nav aria-label="Footer" class="grid grid-cols-2 border-[var(--line)] max-[995px]:border-t sm:grid-cols-3 min-[996px]:col-span-5 min-[996px]:border-l" {
                        @for (index, (name, links)) in columns.iter().enumerate() {
                            @let side = match index {
                                1 => "max-sm:border-l max-sm:border-[var(--line)]",
                                2 => "max-sm:col-span-2 max-sm:border-t max-sm:border-[var(--line)]",
                                _ => "",
                            };
                            div class=(format!("py-8 ps-[var(--cell)] pe-2 min-[996px]:py-14 {side}")) {
                                p id=(format!("footer-{name}")) class="os-label text-[var(--muted)]" { (name) }
                                ul aria-labelledby=(format!("footer-{name}")) class=(if index == 2 { "mt-3 grid gap-y-2 max-sm:grid-cols-2" } else { "mt-3 grid gap-y-2" }) {
                                    @for (label, href) in links { li { (ink_link(href, label)) } }
                                }
                            }
                        }
                    }
                }
                div class="os-rule-t os-label flex flex-wrap items-center justify-between gap-x-8 gap-y-3 px-[var(--cell)] py-6 text-[var(--muted)]" {
                    p { bdi { "RustyStock shows market information. It is not financial advice." } }
                    // Isolated, as it stays in English on the Arabic pages.
                    p {
                        bdi {
                            "A Rust port of " (ink_link(OPENSTOCK, "OpenStock")) " by "
                            (ink_link("https://opendevsociety.org", "Open Dev Society")) " · AGPL-3.0"
                        }
                    }
                }
            }
            // The rails end here, on the top edge of the printed listings.
            div class="relative" {
                div class="os-container z-[1]" { (marks_above()) }
                (reveal("wipe-right", 0, "h-32 overflow-clip bg-[var(--paper)] min-[996px]:h-52", html! {
                    img src=(assets::url("footer-listings.webp")) alt="" width="1600" height="383" loading="lazy" decoding="async" class="os-slide h-full w-[200%] max-w-none object-cover object-bottom min-[996px]:w-[115%]";
                }))
            }
        }
    }
}

// ---- pages ----

#[derive(Default)]
pub struct SitePage<'a> {
    /// Goes before "| RustyStock"; the whole title when it already names the site.
    pub title: &'a str,
    pub description: &'a str,
    /// The address search engines should know the page by. Without one they are told to skip it.
    pub canonical: Option<&'a str>,
    pub structured: Option<Value>,
    /// Account pages follow the reader's language. The public ones are in English.
    pub translated: bool,
}

impl SitePage<'_> {
    pub fn show(self, ctx: &Ctx, body: Markup) -> Response {
        let lang = if self.translated { ctx.lang } else { crate::messages::Lang::En };
        let title = if self.title.contains("RustyStock") {
            self.title.to_owned()
        } else {
            format!("{} | RustyStock", self.title)
        };
        let base = &ctx.app.config.base_url;
        let meta = html! {
            @if !self.description.is_empty() {
                meta name="description" content=(self.description);
                meta property="og:title" content=(title);
                meta property="og:description" content=(self.description);
                meta property="og:type" content="website";
            }
            @match self.canonical {
                Some(path) => link rel="canonical" href=(format!("{base}{path}"));,
                None => meta name="robots" content="noindex";,
            }
            @if let Some(data) = &self.structured {
                // `<` inside the JSON would end the script early.
                script type="application/ld+json" { (PreEscaped(data.to_string().replace('<', "\\u003c"))) }
            }
        };
        html! {
            (DOCTYPE)
            html lang=(lang.code()) dir=(lang.dir()) class="dark" {
                (head(&title, meta))
                body class="font-sans antialiased" {
                    div class="os-site os-page" {
                        (header(ctx))
                        (your_list(ctx))
                        main { (body) }
                        (footer(ctx))
                    }
                    (toasts(ctx))
                    script src=(assets::url("app.js")) defer {}
                    script src=(assets::url("site.js")) defer {}
                }
            }
        }
        .into_response()
    }
}

/// What happened, the stock list, and the way home.
pub async fn not_found(ctx: Ctx) -> Response {
    if ctx.wants_json {
        return super::problem(StatusCode::NOT_FOUND, "not found");
    }
    let lead = html! { b { "The address may be mistyped, or we don’t list that company." } " Look it up among every S&P 500 and Nasdaq-100 company." };
    let actions = html! {
        (button("/s", html! { (mark_icon("search", "")) "Search stocks" }))
        (second_button("/", html! { "Go to the home page" }))
    };
    let body = html! {
        (page_head("This page", "isn’t here.", lead, Some(actions)))
        div aria-hidden="true" class="os-container os-rule-b relative grid min-h-[280px] place-items-center overflow-hidden" {
            (ascii_field(170, 18, Fade::Up, "absolute inset-0"))
            p class="os-h1 relative border border-[var(--line-strong)] bg-[var(--paper)] px-10 py-8 tabular-nums" { "404" }
        }
    };
    let page = SitePage { title: "Not found", ..SitePage::default() };
    (StatusCode::NOT_FOUND, page.show(&ctx, body)).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_character_field_thins_out() {
        let text = ascii_field(40, 4, Fade::Right, "").into_string();
        let start = text.find('>').unwrap() + 1;
        let lines: Vec<&str> = text[start..text.rfind('<').unwrap()].lines().collect();
        assert_eq!(lines.len(), 4);
        assert!(lines.iter().all(|line| line.chars().count() == 40), "{lines:?}");
        assert!(lines.iter().all(|line| line.ends_with(' ')), "{lines:?}");
    }
}
