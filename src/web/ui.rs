//! Pieces that pages share: icons, panels, figures, logos, TradingView boxes. Ported from
//! OpenStock's `components/` (`Panel`, `ChangePill`, `CompanyLogo`, `TradingViewWidget`, …).

use super::{assets, icons};
use crate::{config::DataMode, market::Quote, messages::Lang, numbers};
use maud::{Markup, PreEscaped, html};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::HashMap, sync::LazyLock};

pub fn icon(name: &str, class: &str) -> Markup {
    html! {
        svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none"
            stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"
            aria-hidden="true" class=(class) {
            (PreEscaped(icons::body(name)))
        }
    }
}

/// The mark and the name beside it.
pub fn wordmark(class: &str) -> Markup {
    html! {
        span class=(format!("inline-flex items-center gap-2.5 font-semibold tracking-[-0.02em] {class}")) dir="ltr" {
            svg viewBox="0 0 24 24" width="24" height="24" fill="none" aria-hidden="true" class="shrink-0" {
                rect width="24" height="24" rx="5" fill="#47d9bb" {}
                path stroke="#080705" stroke-width="1.5" d="M8 4v16M16 4v16" {}
                path fill="#080705" d="M5.500 8h5v8h-5zM13.500 6.500h5v6h-5z" {}
            }
            "RustyStock"
        }
    }
}

// ---- panels ----

/// A hatched shell holding one raised card.
#[derive(Default)]
pub struct Panel<'a> {
    pub title: &'a str,
    pub sub: Option<Markup>,
    pub action: Option<Markup>,
    pub class: &'a str,
    pub body_class: &'a str,
}

impl Panel<'_> {
    pub fn show(self, body: Markup) -> Markup {
        html! {
            section class=(format!("hatch {}", self.class)) {
                @if !self.title.is_empty() {
                    div class="section-head" {
                        div class="min-w-0" {
                            h2 class="section-title" { (self.title) }
                            @if let Some(sub) = self.sub { p class="section-sub" { (sub) } }
                        }
                        @if let Some(action) = self.action { (action) }
                    }
                }
                div class=(format!("card {}", self.body_class)) { (body) }
            }
        }
    }
}

pub fn panel(title: &str, body: Markup) -> Markup {
    Panel { title, ..Panel::default() }.show(body)
}

pub fn empty_state(name: &str, title: &str, text: &str, class: &str, more: Markup) -> Markup {
    html! {
        div class=(format!("empty-state {class}")) {
            span class="empty-icon" { (icon(name, "size-5")) }
            h3 { (title) }
            p class="max-w-sm text-[13px]" { (text) }
            (more)
        }
    }
}

// ---- figures ----

/// Direction shows as colour and sign, so it never relies on colour alone.
pub fn change_pill(value: Option<f64>) -> Markup {
    let (class, text) = pill_parts(value);
    html! { span class=(class) data-part="percent" { (text) } }
}

fn pill_parts(value: Option<f64>) -> (&'static str, String) {
    match value.filter(|value| value.is_finite()) {
        None => ("pill num", "—".into()),
        Some(0.0) => ("pill num", "0.00%".into()),
        Some(value) if value > 0.0 => ("pill num is-up", format!("+{}%", numbers::fixed(value, 2))),
        Some(value) => ("pill num is-down", format!("{}%", numbers::fixed(value, 2))),
    }
}

/// How old a figure is: "Live" in realtime mode, otherwise the time of the last trade, which the
/// browser writes in the reader's own time zone.
pub fn freshness(lang: Lang, mode: DataMode, finnhub: bool, quote: Option<&Quote>) -> Markup {
    match mode {
        DataMode::Realtime if !finnhub => {
            html! { span class="text-[12px] text-faint" { (lang.t("Dashboard.pulseSubYahooLive")) } }
        }
        DataMode::Realtime => html! {
            span class="inline-flex items-center gap-1.5 text-[12px] text-faint" {
                span class="live-dot" {} " " (lang.t("DataFreshness.live"))
            }
        },
        DataMode::Cached => {
            let time = quote.and_then(|quote| quote.time);
            html! {
                span class="text-[12px] text-faint" data-as-of=[time]
                    data-text=[time.map(|_| lang.t("DataFreshness.asOf"))] {
                    (lang.t("DataFreshness.delayed"))
                }
            }
        }
    }
}

// ---- logos ----

#[derive(Deserialize)]
struct Logo {
    file: String,
    plate: String,
}

static LOGOS: LazyLock<HashMap<String, Logo>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../data/company-logos.json")).expect("company-logos.json")
});

/// The file of a company's logo, and whether it needs a light plate behind it.
pub fn logo_file(symbol: &str) -> Option<(&'static str, bool)> {
    let logo = LOGOS.get(symbol).or_else(|| LOGOS.get(&symbol.replace('-', ".")))?;
    Some((&logo.file, logo.plate == "light"))
}

/// A company's logo, or its initial. The name is written beside it, so it is decorative.
/// `size` is a Tailwind size in pixels that appears whole in this crate's source.
pub fn company_logo(symbol: &str, name: &str, size: u32, class: &str) -> Markup {
    let symbol = symbol.trim().to_uppercase();
    let class = format!("logo inline-block shrink-0 overflow-hidden rounded-[6px] {class}");
    match logo_file(&symbol) {
        Some((file, light)) => html! {
            img src=(assets::url(&format!("logos/{file}"))) alt="" width=(size) height=(size)
                loading="lazy" decoding="async"
                class=(format!("{class} {}", if light { "bg-[#f4f2ec]" } else { "" }));
        },
        None => {
            let name = if name.trim().is_empty() { &symbol } else { name.trim() };
            let initial =
                name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default();
            html! {
                svg viewBox="0 0 40 40" width=(size) height=(size) aria-hidden="true"
                    class=(format!("{class} bg-white/10 text-white/70")) {
                    text x="20" y="26.5" text-anchor="middle" fill="currentColor" font-size="18" font-weight="500" { (initial) }
                }
            }
        }
    }
}

// ---- TradingView ----

/// A box from TradingView. The browser script mounts it, sizes it to its frame, and sends clicks on
/// a symbol to our own page for it.
#[derive(Default)]
pub struct Widget<'a> {
    pub name: &'a str,
    pub config: Value,
    /// A Tailwind height class.
    pub height: &'a str,
    /// Offers a full screen button, which resizes the same frame: a new one would lose its state.
    pub expand: Option<Lang>,
}

impl Widget<'_> {
    pub fn show(self) -> Markup {
        html! {
            div class=(format!("tv-frame group {}", self.height)) {
                @if let Some(lang) = self.expand {
                    button type="button" data-expand hidden
                        data-open=(lang.t("TradingViewWidget.fullScreen"))
                        data-close=(lang.t("TradingViewWidget.exitFullScreen"))
                        aria-label=(lang.t("TradingViewWidget.fullScreen"))
                        title=(lang.t("TradingViewWidget.fullScreen"))
                        class="icon-btn absolute top-2 right-2 z-10 bg-card/80 opacity-0 group-hover:opacity-100 focus-visible:opacity-100 group-data-expanded:opacity-100" {
                        (icon("maximize-2", "group-data-expanded:hidden"))
                        (icon("minimize-2", "hidden group-data-expanded:block"))
                    }
                }
                div class="tradingview-widget-container h-full w-full" data-widget=(self.name)
                    data-config=(self.config) {}
            }
        }
    }
}

pub fn widget(name: &str, height: &str, config: Value) -> Markup {
    Widget { name, height, config, expand: None }.show()
}

/// TradingView's name for one of our languages.
pub fn tradingview_locale(lang: Lang) -> &'static str {
    if lang == Lang::Ar { "ar_AE" } else { lang.code() }
}

/// The settings every box starts from.
pub fn widget_config(lang: Lang, more: Value) -> Value {
    let mut config = json!({
        "colorTheme": "dark",
        "isTransparent": true,
        "locale": tradingview_locale(lang),
    });
    if let (Some(config), Value::Object(more)) = (config.as_object_mut(), more) {
        config.extend(more);
    }
    config
}

// ---- forms ----

/// The hidden fields that say which page to come back to.
pub fn back(here: &str) -> Markup {
    html! { input type="hidden" name="back" value=(here); }
}

pub fn input_class() -> &'static str {
    "form-input h-9 w-full min-w-0 rounded-md border px-3 py-1 outline-none"
}

/// A labelled field of the signed-in app.
pub fn field(id: &str, label: &str, error: Option<&str>, input: Markup) -> Markup {
    html! {
        div class="flex flex-col gap-2" {
            label for=(id) class="form-label" { (label) }
            (input)
            @if let Some(error) = error {
                p id=(format!("{id}-error")) role="alert" class="text-[13px] text-down" { (error) }
            }
        }
    }
}

/// A password field with an eye that shows what was typed.
pub struct Password<'a> {
    pub id: &'a str,
    pub placeholder: &'a str,
    pub new: bool,
    pub class: &'a str,
}

impl Password<'_> {
    pub fn show(self, lang: Lang) -> Markup {
        let autocomplete = if self.new { "new-password" } else { "current-password" };
        html! {
            div class="relative" data-password {
                // Left to right in Arabic too, or a shown password reads with its signs moved around.
                input id=(self.id) name=(self.id) type="password" required placeholder=(self.placeholder)
                    autocomplete=(autocomplete) spellcheck="false" autocapitalize="none" autocorrect="off"
                    maxlength=(crate::auth::PASSWORD_MAX)
                    class=(format!("{} !pr-[48px] rtl:!pl-[48px] rtl:!pr-[12px] rtl:text-right rtl:[direction:ltr] [&::-ms-reveal]:hidden", self.class));
                button type="button" hidden data-show=(lang.t("Password.show")) data-hide=(lang.t("Password.hide"))
                    aria-label=(lang.t("Password.show"))
                    class="group absolute inset-y-0 end-0 grid w-[44px] cursor-pointer place-items-center rounded-[var(--os-radius-control)] text-[var(--os-muted)] transition-colors duration-[var(--os-dur-short)] hover:text-[var(--os-ink)] focus-visible:text-[var(--os-ink)] focus-visible:outline-2 focus-visible:!-outline-offset-4 focus-visible:outline-[var(--os-accent)] motion-reduce:transition-none" {
                    (icon("eye", "size-[18px] group-data-shown:hidden"))
                    (icon("eye-off", "hidden size-[18px] group-data-shown:block"))
                }
            }
        }
    }
}

pub const PASSWORD_RULES: [(&str, &str); 4] = [
    ("min8", "Password.rules.min8"),
    ("upper", "Password.rules.upper"),
    ("lower", "Password.rules.lower"),
    ("number", "Password.rules.number"),
];

pub fn password_ok(password: &str) -> bool {
    password.chars().count() >= 8
        && password.len() <= crate::auth::PASSWORD_MAX
        && password.contains(|c: char| c.is_ascii_uppercase())
        && password.contains(|c: char| c.is_ascii_lowercase())
        && password.contains(|c: char| c.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pills_carry_a_sign() {
        assert_eq!(pill_parts(Some(1.234)), ("pill num is-up", "+1.23%".into()));
        assert_eq!(pill_parts(Some(-0.5)), ("pill num is-down", "-0.50%".into()));
        assert_eq!(pill_parts(Some(0.0)), ("pill num", "0.00%".into()));
        assert_eq!(pill_parts(Some(f64::NAN)), ("pill num", "—".into()));
    }

    #[test]
    fn every_logo_is_in_the_binary() {
        for logo in LOGOS.values() {
            let path =
                concat!(env!("CARGO_MANIFEST_DIR"), "/assets/logos/").to_owned() + &logo.file;
            assert!(std::path::Path::new(&path).exists(), "{path}");
        }
        let text = company_logo("2222-sr", "Aramco", 20, "").into_string();
        assert!(text.contains("/assets/logos/2222.SR"), "{text}");
        assert!(company_logo("NOPE", "zebra", 20, "").into_string().contains(">Z<"));
    }

    #[test]
    fn passwords_need_all_four() {
        assert!(password_ok("Abcdefg1"));
        for bad in ["Abcdef1", "abcdefg1", "ABCDEFG1", "Abcdefgh", ""] {
            assert!(!password_ok(bad), "{bad}");
        }
    }
}
