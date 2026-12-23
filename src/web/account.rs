//! Signing up, in and out, password resets, Google and GitHub, unsubscribing, and the language.
//! Ported from OpenStock's `app/(auth)/`, `components/site-pages/auth/` and
//! `lib/actions/auth.actions.ts`.

use super::{
    App, AppError, Ctx, Flash, add_cookie, cookie, encode, go, set_cookie,
    site::{self, Fade, SitePage, ascii_field, button_class, mark, mark_icon, marks_below, reveal},
    ui::{PASSWORD_RULES, Password, password_ok},
};
use crate::{
    auth::{self, OAuthError, Provider, SESSION_DAYS},
    db::{NewUser, Profile, Social, now},
    emails, jobs,
    lists::{MAX_LISTS, MAX_SYMBOLS},
    messages::Lang,
    next_path::{next_ticker, safe_next, with_next},
};
use axum::{
    Form,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Redirect, Response},
};
use maud::{Markup, PreEscaped, html};
use serde::Deserialize;
use std::{collections::HashMap, sync::LazyLock, time::Duration};

const TEN_MINUTES: Duration = Duration::from_secs(600);
const HOUR: Duration = Duration::from_secs(3600);
/// What a name may be, in characters.
const NAME: std::ops::RangeInclusive<usize> = 2..=80;

#[derive(Deserialize, Default)]
pub struct NextQuery {
    next: Option<String>,
    error: Option<String>,
}

// ---- what the forms share ----

type Choice = (&'static str, &'static str);

pub const GOALS: [Choice; 4] = [
    ("Growth", "Options.investmentGoals.growth"),
    ("Income", "Options.investmentGoals.income"),
    ("Balanced", "Options.investmentGoals.balanced"),
    ("Conservative", "Options.investmentGoals.conservative"),
];
pub const RISKS: [Choice; 3] = [
    ("Low", "Options.riskTolerance.low"),
    ("Medium", "Options.riskTolerance.medium"),
    ("High", "Options.riskTolerance.high"),
];
pub const INDUSTRIES: [Choice; 5] = [
    ("Technology", "Options.industries.technology"),
    ("Healthcare", "Options.industries.healthcare"),
    ("Finance", "Options.industries.finance"),
    ("Energy", "Options.industries.energy"),
    ("Consumer Goods", "Options.industries.consumerGoods"),
];

type Countries = Vec<(String, String)>;

static COUNTRIES: LazyLock<HashMap<String, Countries>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../data/countries.json")).expect("countries.json")
});

/// Codes and names, in the order of the reader's language.
pub fn countries(lang: Lang) -> &'static [(String, String)] {
    &COUNTRIES[lang.code()]
}

/// The four preferences, when each is one the forms offer. They go into the prompt for the welcome
/// email, so nothing else is let through.
pub fn preferences(
    country: &str,
    goal: &str,
    risk: &str,
    industry: &str,
) -> Result<Profile, &'static str> {
    let offers = |choices: &[Choice], value: &str| choices.iter().any(|choice| choice.0 == value);
    if !countries(Lang::En).iter().any(|(code, _)| code == country) {
        return Err("Errors.pickCountry");
    }
    if !(offers(&GOALS, goal) && offers(&RISKS, risk) && offers(&INDUSTRIES, industry)) {
        return Err("Errors.pickEachOption");
    }
    Ok(Profile {
        country: country.into(),
        goal: goal.into(),
        risk: risk.into(),
        industry: industry.into(),
    })
}

pub fn clean_name(raw: &str) -> Option<String> {
    let name: String = raw.trim().chars().filter(|c| !c.is_control()).collect();
    NAME.contains(&name.chars().count()).then_some(name)
}

fn bang() -> Markup {
    html! { span aria-hidden="true" class="os-mono grid size-4 shrink-0 translate-y-0.5 place-items-center rounded-[var(--radius-pill)] bg-[var(--down)] text-[var(--paper)]" { "!" } }
}

#[derive(Default)]
struct Field<'a> {
    id: &'a str,
    label: &'static str,
    kind: &'a str,
    value: &'a str,
    placeholder: &'a str,
    autocomplete: &'a str,
    /// What to say when it is empty, and when it isn't what was asked for.
    missing: &'static str,
    invalid: &'static str,
    /// The id of the field it has to repeat.
    same: Option<&'a str>,
    error: Option<&'static str>,
}

impl Field<'_> {
    /// Posting the form checks everything again: the script only says the same thing sooner.
    fn show(self, lang: Lang) -> Markup {
        let error_id = format!("{}-error", self.id);
        html! {
            div class="os-field content-start" data-check data-missing=(self.missing) data-invalid=(self.invalid) data-same=[self.same] {
                label for=(self.id) { (self.label) }
                @if self.kind == "password" {
                    (Password { id: self.id, placeholder: self.placeholder, new: self.autocomplete == "new-password", class: "os-input au-input" }.show(lang))
                } @else {
                    input id=(self.id) name=(self.id) type=(self.kind) value=(self.value) placeholder=(self.placeholder) required
                        autocomplete=(self.autocomplete) maxlength=(if self.kind == "email" { 254 } else { *NAME.end() })
                        minlength=[(self.kind == "text").then_some(NAME.start())]
                        aria-invalid=[self.error.map(|_| "true")] aria-describedby=[self.error.map(|_| &error_id)] class="os-input au-input";
                }
                p id=(error_id) class="os-label flex items-start gap-2 [&[hidden]]:hidden" hidden[self.error.is_none()] {
                    (bang()) span { (self.error.unwrap_or_default()) }
                }
            }
        }
    }
}

fn email_field<'a>(
    lang: Lang,
    value: &'a str,
    autocomplete: &'a str,
    error: Option<&'static str>,
) -> Field<'a> {
    Field {
        id: "email",
        label: lang.t("AuthFields.email"),
        kind: "email",
        value,
        placeholder: "you@example.com",
        autocomplete,
        missing: lang.t("AuthFields.emailRequired"),
        invalid: lang.t("AuthFields.emailInvalid"),
        error,
        ..Field::default()
    }
}

/// One choice from a short list, every option in view.
fn choices(lang: Lang, name: &str, label: &str, options: &[Choice], picked: &str) -> Markup {
    html! {
        fieldset class="min-w-0" {
            legend class="os-label mb-2 !font-medium" { (label) }
            div class="flex flex-wrap gap-2" {
                @for (value, key) in options {
                    label class="relative cursor-pointer" {
                        input type="radio" name=(name) value=(value) checked[*value == picked] class="peer sr-only";
                        span class="os-label inline-flex min-h-11 items-center rounded-[var(--radius-control)] border border-[var(--line-strong)] px-4 text-[var(--muted)] transition-[color,background-color,border-color] duration-[var(--dur-short)] hover:border-[var(--muted)] hover:text-[var(--ink)] peer-checked:border-[var(--accent)] peer-checked:bg-[var(--tint)] peer-checked:text-[var(--ink)] peer-focus-visible:outline-2 peer-focus-visible:outline-offset-2 peer-focus-visible:outline-[var(--accent)] motion-reduce:transition-none" { (lang.t(key)) }
                    }
                }
            }
        }
    }
}

/// The four password rules, each ticked by the script as it is met.
fn password_rules(lang: Lang, field: &str, class: &str, item: &str) -> Markup {
    html! {
        ul class=(class) data-rules=(field) {
            @for (rule, key) in PASSWORD_RULES {
                li data-rule=(rule) class=(format!("group os-label flex items-start gap-2 text-[var(--muted)] data-met:text-[var(--ink)] {item}")) {
                    span aria-hidden="true" class="grid size-4 shrink-0 translate-y-0.5 place-items-center rounded-[var(--radius-pill)] border border-[var(--line-strong)] group-data-met:border-0 group-data-met:bg-[var(--accent)] group-data-met:text-[var(--paper)]" {
                        (mark_icon("check", "hidden size-3 group-data-met:block"))
                    }
                    span { (lang.t(key)) }
                }
            }
        }
    }
}

/// Why the server said no, beside the button that asked.
fn failure(title: Option<&str>, reason: Option<&str>) -> Markup {
    html! {
        @if let Some(reason) = reason {
            div role="alert" class="flex items-start gap-3 border-s-2 border-[var(--down)] bg-[color-mix(in_srgb,var(--down)_12%,transparent)] px-4 py-3" {
                (bang())
                div class="os-label" {
                    @if let Some(title) = title { p class="!font-medium" { (title) } }
                    p { (reason) }
                }
            }
        }
    }
}

fn submit(text: &str, class: &str) -> Markup {
    html! { button type="submit" class=(button_class(false, false, class)) { (text) } }
}

fn switch_line(text: &str, link: &str, href: &str) -> Markup {
    html! { p class="text-base text-[var(--muted)]" { (text) " " (site::inline_link(href, link)) } }
}

/// In Google's own colours: its rules for sign-in buttons don't allow a one-colour mark.
const GOOGLE: &str = r##"<svg viewBox="0 0 24 24" aria-hidden="true" class="size-4"><path fill="#4285F4" d="M22.56 12.25c0-.78-.07-1.53-.2-2.25H12v4.26h5.92a5.06 5.06 0 0 1-2.2 3.32v2.77h3.57c2.08-1.92 3.27-4.74 3.27-8.1z"/><path fill="#34A853" d="M12 23c2.97 0 5.46-.98 7.28-2.66l-3.57-2.77c-.98.66-2.23 1.06-3.71 1.06-2.86 0-5.29-1.93-6.16-4.53H2.18v2.84A11 11 0 0 0 12 23z"/><path fill="#FBBC05" d="M5.84 14.1a6.600 6.600 0 0 1 0-4.2V7.06H2.18a11 11 0 0 0 0 9.88l3.66-2.84z"/><path fill="#EA4335" d="M12 5.38c1.62 0 3.06.56 4.21 1.64l3.150-3.150A10.960 10.960 0 0 0 12 1 11 11 0 0 0 2.18 7.06l3.66 2.84C6.71 7.31 9.14 5.38 12 5.38z"/></svg>"##;
const GITHUB: &str = r#"<svg aria-hidden="true" viewBox="0 0 16 16" fill="currentColor" class="size-4"><path d="M8 .7a7.500 7.500 0 0 0-2.4 14.6c.4.1.5-.2.5-.4v-1.300c-2 .4-2.500-.9-2.500-.9-.4-.9-.9-1.100-.9-1.100-.7-.5 0-.5 0-.5.8.1 1.200.8 1.200.8.7 1.200 1.800.9 2.200.7.1-.5.3-.9.5-1.100-1.700-.2-3.400-.8-3.400-3.700 0-.8.3-1.500.8-2-.1-.2-.3-1 .1-2 0 0 .6-.2 2 .8a7 7 0 0 1 3.800 0c1.400-1 2-.8 2-.8.4 1 .2 1.800.1 2 .5.5.8 1.200.8 2 0 2.900-1.800 3.500-3.500 3.700.3.2.5.7.5 1.400v2c0 .2.1.5.5.4A7.500 7.500 0 0 0 8 .7Z"/></svg>"#;

/// `?error=` is a code, and anyone can type one: it picks a message, it's never shown.
fn social_problem(lang: Lang, code: Option<&str>) -> Option<&'static str> {
    Some(lang.t(match code? {
        "access_denied" => "SocialAuth.cancelled",
        "account_not_linked" => "SocialAuth.emailTaken",
        "signups_closed" => "Errors.signupsClosed",
        _ => "SocialAuth.didNotWork",
    }))
}

/// Google and GitHub, only where they have keys.
fn social_buttons(ctx: &Ctx, next: Option<&str>, problem: Option<&str>) -> Markup {
    let on: Vec<_> = [(Provider::Google, GOOGLE), (Provider::GitHub, GITHUB)]
        .into_iter()
        .filter(|(provider, _)| provider.client(&ctx.app.config).is_some())
        .collect();
    let line = html! { span aria-hidden="true" class="h-px flex-1 bg-[var(--line)]" {} };
    html! {
        @if on.is_empty() {
            (failure(None, problem))
        } @else {
            div class="grid gap-4" {
                div class=(if on.len() > 1 { "grid grid-cols-2 gap-2" } else { "grid gap-2" }) {
                    @for (provider, logo) in &on {
                        a href=(with_next(&format!("/auth/{}", provider.id()), next)) class=(button_class(true, false, "")) {
                            (PreEscaped(logo)) " " (provider.label())
                        }
                    }
                }
                (failure(None, problem))
                p class="os-label flex items-center gap-3 text-[var(--muted)]" { (line) (ctx.t("SocialAuth.or")) (line) }
            }
        }
    }
}

/// A page's head at half the height of the others, so the form is on the first screen. The title's
/// last word is in the accent.
fn auth_head(title: &str, lead: Markup) -> Markup {
    let cut = title.rfind(' ').map_or(0, |at| at + 1);
    html! {
        div class="os-container os-rule-b grid min-[996px]:grid-cols-12" {
            (marks_below())
            h1 class="os-h1 os-rise px-[var(--cell)] pb-2 pt-6 min-[996px]:col-span-8 min-[996px]:self-center min-[996px]:py-8" {
                (title[..cut]) span class="os-accent" { (title[cut..]) }
            }
            div class="os-rise flex flex-col px-[var(--cell)] pb-5 [--delay:90ms] min-[996px]:col-span-4 min-[996px]:justify-center min-[996px]:border-s min-[996px]:border-[var(--line)] min-[996px]:py-8" {
                p class="au-lead os-desc" { (lead) }
            }
        }
    }
}

/// `bad` marks an answer to a form that has to be filled in again.
fn page(
    ctx: &Ctx,
    title: &'static str,
    lead: &'static str,
    label: &'static str,
    bad: bool,
    body: Markup,
) -> Response {
    let lang = ctx.lang;
    let lead = lang.rich(lead, &[], |_, inside| html! { b { (inside) } });
    show(ctx, title, lead, label, bad, body)
}

fn show(
    ctx: &Ctx,
    title: &'static str,
    lead: Markup,
    label: &'static str,
    bad: bool,
    body: Markup,
) -> Response {
    let status = if bad { StatusCode::UNPROCESSABLE_ENTITY } else { StatusCode::OK };
    let title = ctx.t(title);
    let page = SitePage {
        title: title.trim_end_matches(['.', '?']),
        translated: true,
        ..SitePage::default()
    };
    let body = html! {
        (auth_head(title, lead))
        section aria-label=(ctx.t(label)) class="os-section" { (body) }
    };
    (status, page.show(ctx, body)).into_response()
}

/// Starts a session and goes on to `next`.
async fn let_in(app: &App, user_id: i64, next: Option<&str>) -> Result<Response, AppError> {
    let token = auth::token();
    let lifetime = SESSION_DAYS * 86_400;
    app.db.add_session(auth::fingerprint(&token), user_id, now() + lifetime).await?;
    let next = next.and_then(safe_next).unwrap_or_else(|| "/dashboard".into());
    let mut response = Redirect::to(&next).into_response();
    add_cookie(&mut response, set_cookie(app, "session", &token, lifetime));
    Ok(response)
}

fn onward(next: Option<&str>) -> Response {
    Redirect::to(&next.and_then(safe_next).unwrap_or_else(|| "/dashboard".into())).into_response()
}

// ---- sign in ----

#[derive(Default)]
struct SignInErrors {
    email: Option<&'static str>,
    password: Option<&'static str>,
    root: Option<&'static str>,
}

fn sign_in_form(
    ctx: &Ctx,
    email: &str,
    next: Option<&str>,
    problem: Option<&str>,
    errors: SignInErrors,
) -> Response {
    let lang = ctx.lang;
    let t = |key| lang.t(key);
    let next = next.and_then(safe_next);
    let next = next.as_deref();
    let bad = errors.email.or(errors.password).or(errors.root).is_some();
    let lead = match next.and_then(next_ticker) {
        // Isolated, so a ticker reads left to right inside Arabic too.
        Some(ticker) => lang.rich(
            "SignIn.subtitleStock",
            &[("symbol", format!("\u{2066}{ticker}\u{2069}").into())],
            |_, inside| html! { b { (inside) } },
        ),
        None => lang.rich("SignIn.subtitle", &[], |_, inside| html! { b { (inside) } }),
    };
    let password = Field {
        id: "password",
        label: t("SignIn.passwordLabel"),
        kind: "password",
        placeholder: t("SignIn.passwordPlaceholder"),
        autocomplete: "current-password",
        missing: t("Password.required"),
        error: errors.password,
        ..Field::default()
    };
    let body = html! {
        div class="os-container os-rule-b grid min-[996px]:grid-cols-12" {
            (marks_below())
            div class="os-rise os-cell !py-6 [--delay:140ms] min-[996px]:col-span-7 min-[996px]:!py-8" {
                div class="grid max-w-[440px] gap-4" {
                    (social_buttons(ctx, next, problem))
                    form method="post" action="/sign-in" class="grid gap-4" {
                        @if let Some(next) = next { input type="hidden" name="next" value=(next); }
                        (email_field(lang, email, "username", errors.email).show(lang))
                        (password.show(lang))
                        p class="os-label justify-self-end" { (site::text_link("/forgot-password", t("SignIn.forgotPassword"))) }
                        (failure(Some(t("SignIn.failed")), errors.root))
                        (submit(t("SignIn.submit"), ""))
                    }
                    @if ctx.app.config.allow_signups {
                        div class="flex flex-wrap items-center justify-between gap-x-4 gap-y-2" {
                            p class="text-base text-[var(--muted)]" { (t("SignIn.noAccount")) }
                            (site::Button { href: &with_next("/sign-up", next), secondary: true, class: "max-[419px]:w-full", ..site::Button::default() }.show(html! { (t("SignIn.createAccount")) }))
                        }
                    }
                }
            }
            div class="os-rise flex flex-col border-[var(--line)] [--delay:200ms] max-[995px]:border-t min-[996px]:col-span-5 min-[996px]:border-s" {
                div class="os-cell os-rule-b flex flex-col items-start gap-2" {
                    h2 class="os-h4" { (t("SignIn.withAccount")) }
                    p class="os-desc" { (lang.f("SignIn.withAccountText", &[("stocks", (MAX_SYMBOLS as i64).into()), ("lists", (MAX_LISTS as i64).into())])) }
                }
                div class="os-cell flex flex-col items-start gap-2" {
                    h2 class="os-h4" { (t("SignIn.withoutAccount")) }
                    p class="os-desc" { (t("SignIn.withoutAccountText")) }
                    p class="os-label" { (site::text_link("/s", t("SignIn.browseStocks"))) }
                }
                div dir="ltr" class="relative hidden min-h-32 flex-1 overflow-hidden min-[996px]:block" {
                    (ascii_field(60, 14, Fade::Up, "absolute inset-0"))
                }
            }
        }
    };
    show(ctx, "SignIn.title", lead, "SignIn.submit", bad, body)
}

pub async fn sign_in_page(ctx: Ctx, Query(query): Query<NextQuery>) -> Response {
    let next = query.next.as_deref();
    if ctx.user.is_some() {
        return onward(next);
    }
    let problem = social_problem(ctx.lang, query.error.as_deref());
    sign_in_form(&ctx, "", next, problem, SignInErrors::default())
}

#[derive(Deserialize)]
pub struct SignIn {
    #[serde(default)]
    email: String,
    #[serde(default)]
    password: String,
    next: Option<String>,
}

pub async fn sign_in(
    State(app): State<App>,
    ctx: Ctx,
    Form(form): Form<SignIn>,
) -> Result<Response, AppError> {
    let next = form.next.as_deref();
    let again = |errors| Ok(sign_in_form(&ctx, &form.email, next, None, errors));
    let root = |key| SignInErrors { root: Some(ctx.t(key)), ..SignInErrors::default() };
    let empty = |value: &str, key| value.is_empty().then(|| ctx.t(key));
    let missing = SignInErrors {
        email: empty(form.email.trim(), "AuthFields.emailRequired"),
        password: empty(&form.password, "Password.required"),
        root: None,
    };
    if missing.email.or(missing.password).is_some() {
        return again(missing);
    }
    let email = form.email.trim().to_lowercase();
    if !app.limiter.allow(format!("sign-in {}", ctx.ip), 20, TEN_MINUTES)
        || !app.limiter.allow(format!("sign-in {email}"), 10, TEN_MINUTES)
    {
        return again(root("Errors.tooManyAttempts"));
    }
    if form.password.len() > auth::PASSWORD_MAX {
        return again(root("Errors.invalidCredentials"));
    }
    let account = app.db.password_hash(email).await?;
    let (id, hash) = account.map_or((None, None), |(id, hash)| (Some(id), hash));
    let correct = auth::check_password(form.password.clone(), hash).await;
    match id.filter(|_| correct) {
        Some(id) => let_in(&app, id, next).await,
        None => again(root("Errors.invalidCredentials")),
    }
}

pub async fn sign_out(State(app): State<App>, ctx: Ctx) -> Result<Response, AppError> {
    if let Some(session) = ctx.session {
        app.db.end_session(session).await?;
    }
    let mut response = Redirect::to("/sign-in").into_response();
    add_cookie(&mut response, set_cookie(&app, "session", "", 0));
    Ok(response)
}

// ---- sign up ----

#[derive(Deserialize)]
pub struct SignUp {
    #[serde(default, rename = "fullName")]
    name: String,
    #[serde(default)]
    email: String,
    #[serde(default)]
    password: String,
    #[serde(default)]
    country: String,
    #[serde(default, rename = "investmentGoals")]
    goal: String,
    #[serde(default, rename = "riskTolerance")]
    risk: String,
    #[serde(default, rename = "preferredIndustry")]
    industry: String,
    next: Option<String>,
}

#[derive(Default)]
struct SignUpErrors {
    name: Option<&'static str>,
    email: Option<&'static str>,
    password: Option<&'static str>,
    root: Option<&'static str>,
}

fn sign_up_form(ctx: &Ctx, form: &SignUp, errors: SignUpErrors) -> Response {
    let lang = ctx.lang;
    let t = |key| lang.t(key);
    let next = form.next.as_deref().and_then(safe_next);
    let next = next.as_deref();
    let bad = errors.name.or(errors.email).or(errors.password).or(errors.root).is_some();
    let name = Field {
        id: "fullName",
        label: t("SignUp.fullNameLabel"),
        kind: "text",
        value: &form.name,
        placeholder: t("SignUp.fullNamePlaceholder"),
        autocomplete: "name",
        missing: t("SignUp.fullNameRequired"),
        invalid: t("Errors.nameLength"),
        error: errors.name,
        ..Field::default()
    };
    let password = Field {
        id: "password",
        label: t("SignUp.passwordLabel"),
        kind: "password",
        placeholder: t("SignUp.passwordPlaceholder"),
        autocomplete: "new-password",
        missing: t("Password.required"),
        invalid: t("Password.pattern"),
        error: errors.password,
        ..Field::default()
    };
    let body = html! {
        form method="post" action="/sign-up" class="os-container os-rule-b" {
            (marks_below())
            @if let Some(next) = next { input type="hidden" name="next" value=(next); }
            div class="grid min-[996px]:grid-cols-2" {
                div class="os-rise os-cell grid content-start gap-4 !py-6 [--delay:140ms] min-[996px]:!py-8" {
                    h2 class="os-h4" { (t("SignUp.accountSection")) }
                    (social_buttons(ctx, next, None))
                    (name.show(lang))
                    (email_field(lang, &form.email, "email", errors.email).show(lang))
                    (password.show(lang))
                    (password_rules(lang, "password", "grid gap-x-4 gap-y-2 min-[480px]:grid-cols-2", ""))
                }
                div class="os-rise os-cell grid content-start gap-6 border-[var(--line)] !py-8 [--delay:200ms] max-[995px]:border-t min-[996px]:border-s" {
                    div {
                        h2 class="os-h4" { (t("SignUp.personalize")) }
                        p class="os-desc mt-1" { (t("SignUp.personalizeHint")) }
                    }
                    div class="os-field" {
                        label for="country" { (t("PreferenceFields.country")) }
                        select id="country" name="country" autocomplete="country" aria-describedby="country-hint" class="os-input au-input" {
                            @for (code, name) in countries(lang) { option value=(code) selected[*code == form.country] { (name) } }
                        }
                        p id="country-hint" class="os-label text-[var(--muted)]" { (t("CountrySelect.hint")) }
                    }
                    (choices(lang, "investmentGoals", t("PreferenceFields.investmentGoal"), &GOALS, &form.goal))
                    (choices(lang, "riskTolerance", t("PreferenceFields.riskTolerance"), &RISKS, &form.risk))
                    (choices(lang, "preferredIndustry", t("PreferenceFields.preferredIndustry"), &INDUSTRIES, &form.industry))
                }
            }
            div class="os-cell os-rule-t flex flex-col gap-4 !py-6" {
                (failure(Some(t("SignUp.failed")), errors.root))
                div class="flex flex-col gap-4 min-[640px]:flex-row min-[640px]:items-center min-[640px]:justify-between" {
                    (submit(t("SignUp.submit"), "min-[640px]:min-w-60"))
                    (switch_line(t("SignUp.haveAccount"), t("SignUp.signIn"), &with_next("/sign-in", next)))
                }
            }
        }
    };
    page(ctx, "SignUp.title", "SignUp.subtitle", "SignUp.submit", bad, body)
}

fn closed(ctx: &Ctx) -> Response {
    let body = html! {
        div class="os-container os-rule-b os-cell flex flex-col items-start gap-4 !py-8" {
            (marks_below())
            p role="alert" class="os-h4" { (ctx.t("Errors.signupsClosed")) }
            (site::button("/sign-in", html! { (ctx.t("SignIn.submit")) }))
        }
    };
    page(ctx, "SignUp.title", "SignUp.subtitle", "SignUp.submit", true, body)
}

pub async fn sign_up_page(ctx: Ctx, Query(query): Query<NextQuery>) -> Response {
    if ctx.user.is_some() {
        return onward(query.next.as_deref());
    }
    if !ctx.app.config.allow_signups {
        return closed(&ctx);
    }
    let Profile { country, goal, risk, industry } = Profile::default();
    let (name, email, password) = (String::new(), String::new(), String::new());
    let form = SignUp { name, email, password, country, goal, risk, industry, next: query.next };
    sign_up_form(&ctx, &form, SignUpErrors::default())
}

pub async fn sign_up(
    State(app): State<App>,
    ctx: Ctx,
    Form(form): Form<SignUp>,
) -> Result<Response, AppError> {
    if !app.config.allow_signups {
        return Ok(closed(&ctx));
    }
    let again = |errors| Ok(sign_up_form(&ctx, &form, errors));
    let root = |key| SignUpErrors { root: Some(ctx.t(key)), ..SignUpErrors::default() };
    let (name, email) = (clean_name(&form.name), auth::clean_email(&form.email));
    let (Some(name), Some(email), true) =
        (name.clone(), email.clone(), password_ok(&form.password))
    else {
        return again(SignUpErrors {
            name: name.is_none().then(|| ctx.t("Errors.nameLength")),
            email: email.is_none().then(|| ctx.t("AuthFields.emailInvalid")),
            password: (!password_ok(&form.password)).then(|| ctx.t("Password.pattern")),
            root: None,
        });
    };
    let profile = match preferences(&form.country, &form.goal, &form.risk, &form.industry) {
        Ok(profile) => profile,
        Err(key) => return again(root(key)),
    };
    if !app.limiter.allow(format!("sign-up {}", ctx.ip), 30, HOUR)
        || !app.limiter.allow(format!("sign-up {email}"), 3, HOUR)
    {
        return again(root("Errors.tooManyAttempts"));
    }
    let new = NewUser {
        email,
        name,
        password_hash: Some(auth::hash_password(form.password.clone()).await),
        lang: ctx.lang,
        digest_token: auth::token(),
        profile,
    };
    match app.db.create_user(new).await? {
        Some(id) => {
            welcome(&app, id).await?;
            let_in(&app, id, form.next.as_deref()).await
        }
        None => again(root("Errors.emailTaken")),
    }
}

async fn welcome(app: &App, id: i64) -> Result<(), AppError> {
    if let Some(user) = app.db.user(id).await? {
        jobs::welcome(app, user);
    }
    Ok(())
}

// ---- forgotten passwords ----

/// The one field on the left, the email it sends on the right in the words of the real one, and
/// what follows underneath.
fn forgot_form(
    ctx: &Ctx,
    email: &str,
    sent: bool,
    error: Option<&'static str>,
    root: Option<&str>,
) -> Response {
    let lang = ctx.lang;
    let t = |key| lang.t(key);
    let steps = [
        (t("ForgotPassword.stepSend"), t("ForgotPassword.sent")),
        (t("ForgotPassword.stepOpen"), t("ForgotPassword.stepOpenText")),
        (t("ForgotPassword.stepSignIn"), t("ForgotPassword.stepSignInText")),
    ];
    let answer =
        if ctx.app.mailer.is_some() { "ForgotPassword.sent" } else { "ForgotPassword.logged" };
    let body = html! {
        div class="os-container os-rule-b grid min-[996px]:grid-cols-12" {
            div class="os-rise os-cell flex flex-col gap-4 !py-6 [--delay:140ms] min-[996px]:col-span-5 min-[996px]:!py-8" {
                @if sent {
                    p role="status" class="flex items-start gap-3 border-s-2 border-[var(--accent)] bg-[var(--tint)] px-4 py-3 text-base" {
                        (mark_icon("mail", "mt-1 size-4 shrink-0 text-[var(--accent)]")) (t(answer))
                    }
                } @else {
                    form method="post" action="/forgot-password" class="grid gap-4" {
                        (email_field(lang, email, "email", error).show(lang))
                        (failure(None, root))
                        (submit(t("ForgotPassword.submit"), ""))
                    }
                }
                (switch_line(t("ForgotPassword.remembered"), t("ForgotPassword.signIn"), "/sign-in"))
            }
            div class="os-view os-rise mx-px flex flex-col border-[var(--line)] [--delay:200ms] max-[995px]:border-t min-[996px]:col-span-7 min-[996px]:border-s" {
                p class="os-label flex min-h-14 items-center gap-3 px-[var(--cell)] text-[var(--muted)]" {
                    (mark_icon("mail", "size-4 shrink-0 text-[var(--accent)]"))
                    span { (t("ForgotPassword.emailSubject")) " " span class="text-[var(--ink)]" { (t("Emails.resetPassword.subject")) } }
                }
                div class="os-row flex flex-1 flex-col items-start justify-center gap-4 px-[var(--cell)] py-8" {
                    h2 class="os-h4" { (t("Emails.resetPassword.heading")) }
                    p class="text-base" { (t("Emails.resetPassword.greetingNoName")) }
                    p class="max-w-[520px] text-base text-[var(--muted)]" { (t("Emails.resetPassword.body")) }
                    span aria-hidden="true" class="os-label inline-flex min-h-11 items-center rounded-[var(--radius-control)] border border-[var(--line-strong)] px-4" { (t("Emails.resetPassword.cta")) }
                    p class="text-base text-[var(--muted)]" { (t("Emails.resetPassword.ignore")) }
                }
            }
        }
        ol class="os-container os-rule-b grid min-[768px]:grid-cols-3" {
            (marks_below())
            @for (index, (title, text)) in steps.iter().enumerate() {
                li class=(if index == 0 { "os-cell" } else { "os-cell border-[var(--line)] max-[767px]:border-t min-[768px]:border-s" }) {
                    (reveal("rise", index as u32 * 90, "flex flex-col gap-2 py-2", html! {
                        span aria-hidden="true" class="os-mono text-[var(--accent)]" { (format!("0{}", index + 1)) }
                        h3 class="os-h4" { (title) }
                        p class="os-desc" { (text) }
                    }))
                }
            }
        }
    };
    let bad = error.is_some() || root.is_some();
    page(ctx, "ForgotPassword.title", "ForgotPassword.subtitle", "ForgotPassword.submit", bad, body)
}

pub async fn forgot_page(ctx: Ctx) -> Response {
    if ctx.user.is_some() {
        return onward(None);
    }
    forgot_form(&ctx, "", false, None, None)
}

#[derive(Deserialize)]
pub struct Forgot {
    #[serde(default)]
    email: String,
}

/// Gives the same answer whether or not the address has an account, so nobody can use this to find
/// out who does.
pub async fn forgot(
    State(app): State<App>,
    ctx: Ctx,
    Form(form): Form<Forgot>,
) -> Result<Response, AppError> {
    let Some(email) = auth::clean_email(&form.email) else {
        let error = ctx.t("AuthFields.emailInvalid");
        return Ok(forgot_form(&ctx, &form.email, false, Some(error), None));
    };
    if !app.limiter.allow(format!("reset {email}"), 3, HOUR)
        || !app.limiter.allow(format!("reset {}", ctx.ip), 10, HOUR)
    {
        let error = ctx.t("Errors.tooManyAttempts");
        return Ok(forgot_form(&ctx, &form.email, false, None, Some(error)));
    }
    let token = auth::token();
    let started = app.db.start_reset(email, auth::fingerprint(&token), now() + 3600).await?;
    if let Some(user) = started {
        let url = format!("{}/reset-password?token={token}", app.config.base_url);
        if app.mailer.is_none() {
            tracing::warn!(
                "no SMTP_HOST set, so here is the reset link for user {}: {url}",
                user.id
            );
        }
        let email = emails::reset(user.lang, user.email, &user.name, &url, &app.config.base_url);
        // In the background: a slow mail server shouldn't hold up the page, or show by its delay
        // that the account exists.
        tokio::spawn(async move {
            if let Some(mailer) = &app.mailer {
                if let Err(error) = mailer.send(email).await {
                    tracing::warn!(%error, "reset email not sent");
                }
            }
        });
    }
    Ok(forgot_form(&ctx, "", true, None, None))
}

#[derive(Deserialize, Default)]
pub struct Token {
    #[serde(default)]
    token: String,
}

#[derive(Default)]
struct ResetErrors {
    new: Option<&'static str>,
    confirm: Option<&'static str>,
}

/// A field of characters down the side, the form and its live rules across the rest. No token means
/// the link has run out.
fn reset_form(ctx: &Ctx, token: Option<&str>, errors: ResetErrors) -> Response {
    let lang = ctx.lang;
    let t = |key| lang.t(key);
    let bad = token.is_none() || errors.new.or(errors.confirm).is_some();
    let new = Field {
        id: "newPassword",
        label: t("ResetPassword.newPasswordLabel"),
        kind: "password",
        placeholder: t("ResetPassword.newPasswordPlaceholder"),
        autocomplete: "new-password",
        missing: t("Password.required"),
        invalid: t("Password.pattern"),
        error: errors.new,
        ..Field::default()
    };
    let confirm = Field {
        id: "confirmPassword",
        label: t("ResetPassword.confirmPasswordLabel"),
        kind: "password",
        placeholder: t("ResetPassword.confirmPasswordPlaceholder"),
        autocomplete: "new-password",
        missing: t("ResetPassword.confirmRequired"),
        invalid: t("ResetPassword.mismatch"),
        same: Some("newPassword"),
        error: errors.confirm,
        ..Field::default()
    };
    let body = html! {
        div class="os-container os-rule-b grid min-[996px]:grid-cols-12" {
            (marks_below())
            div dir="ltr" class="relative hidden overflow-hidden min-[996px]:col-span-3 min-[996px]:block" {
                (ascii_field(36, 26, Fade::Right, "absolute inset-0"))
            }
            div class="os-rise min-w-0 border-[var(--line)] [--delay:140ms] min-[996px]:col-span-9 min-[996px]:border-s" {
                @if let Some(token) = token {
                    form method="post" action="/reset-password" class="flex flex-col" {
                        input type="hidden" name="token" value=(token);
                        div class="os-cell grid gap-4 !pb-6 !pt-8 min-[640px]:grid-cols-2" { (new.show(lang)) (confirm.show(lang)) }
                        (password_rules(lang, "newPassword", "os-rule-t os-rule-b mx-px grid grid-cols-2 gap-px bg-[var(--line)] min-[996px]:grid-cols-4", "bg-[var(--paper)] px-[var(--cell)] py-4"))
                        div class="os-cell flex flex-col gap-4 !py-6 min-[640px]:flex-row min-[640px]:items-center min-[640px]:justify-between" {
                            (submit(t("ResetPassword.submit"), "min-[640px]:min-w-60"))
                            (switch_line(t("ResetPassword.needFreshLink"), t("ResetPassword.requestAnother"), "/forgot-password"))
                        }
                    }
                } @else {
                    div class="os-cell flex flex-col items-start gap-4 !py-8" {
                        p role="alert" class="os-h4" { (t("ResetPassword.invalidLink")) }
                        (site::button("/forgot-password", html! { (t("ResetPassword.requestAnother")) }))
                    }
                }
            }
        }
    };
    page(ctx, "ResetPassword.title", "ResetPassword.subtitle", "ResetPassword.submit", bad, body)
}

pub async fn reset_page(
    State(app): State<App>,
    ctx: Ctx,
    Query(query): Query<Token>,
) -> Result<Response, AppError> {
    let valid = app.db.reset_is_valid(auth::fingerprint(&query.token)).await?;
    Ok(reset_form(&ctx, valid.then_some(&query.token), ResetErrors::default()))
}

#[derive(Deserialize)]
pub struct Reset {
    #[serde(default)]
    token: String,
    #[serde(default, rename = "newPassword")]
    new: String,
    #[serde(default, rename = "confirmPassword")]
    confirm: String,
}

pub async fn reset(
    State(app): State<App>,
    ctx: Ctx,
    Form(form): Form<Reset>,
) -> Result<Response, AppError> {
    let errors = ResetErrors {
        new: (!password_ok(&form.new)).then(|| ctx.t("Password.pattern")),
        confirm: (form.new != form.confirm).then(|| ctx.t("ResetPassword.mismatch")),
    };
    if errors.new.or(errors.confirm).is_some() {
        return Ok(reset_form(&ctx, Some(&form.token), errors));
    }
    let token = auth::fingerprint(&form.token);
    // Checked before the slow part, so a made-up token can't be used to keep the server busy.
    if !app.db.reset_is_valid(token.clone()).await? {
        return Ok(reset_form(&ctx, None, ResetErrors::default()));
    }
    let hash = auth::hash_password(form.new).await;
    match app.db.finish_reset(token, hash).await? {
        Some(_) => Ok(go(&ctx, "/sign-in", Flash::good("ResetPassword.updated", []))),
        None => Ok(reset_form(&ctx, None, ResetErrors::default())),
    }
}

// ---- Google and GitHub ----

/// The state, PKCE secret and destination travel in one short-lived cookie.
const OAUTH_COOKIE: &str = "oauth";

pub async fn oauth_start(
    State(app): State<App>,
    ctx: Ctx,
    Path(provider): Path<String>,
    Query(query): Query<NextQuery>,
) -> Response {
    let (state, verifier) = (auth::token(), auth::token());
    let url = Provider::parse(&provider)
        .and_then(|provider| provider.authorize_url(&app.config, &state, &verifier));
    let Some(url) = url else {
        return site::not_found(ctx).await;
    };
    let next = encode(&query.next.as_deref().and_then(safe_next).unwrap_or_default());
    let mut response = Redirect::to(&url).into_response();
    add_cookie(
        &mut response,
        set_cookie(&app, OAUTH_COOKIE, &format!("{state}:{verifier}:{next}"), 600),
    );
    response
}

#[derive(Deserialize)]
pub struct Callback {
    code: Option<String>,
    state: Option<String>,
    error: Option<String>,
}

pub async fn oauth_callback(
    State(app): State<App>,
    ctx: Ctx,
    headers: HeaderMap,
    Path(provider): Path<String>,
    Query(query): Query<Callback>,
) -> Result<Response, AppError> {
    let saved: Vec<&str> = cookie(&headers, OAUTH_COOKIE).unwrap_or("").splitn(3, ':').collect();
    let next =
        saved.get(2).and_then(|next| percent_encoding::percent_decode_str(next).decode_utf8().ok());
    let back = |code: &str| {
        let page = with_next("/sign-in", next.as_deref());
        let joint = if page.contains('?') { '&' } else { '?' };
        let mut response = Redirect::to(&format!("{page}{joint}error={code}")).into_response();
        add_cookie(&mut response, set_cookie(&app, OAUTH_COOKIE, "", 0));
        Ok(response)
    };
    if query.error.as_deref() == Some("access_denied") {
        return back("access_denied");
    }
    let (Some(provider), Some(code), Some(state), [expected, verifier, _]) =
        (Provider::parse(&provider), query.code, query.state, &saved[..])
    else {
        return back("failed");
    };
    if state != *expected {
        return back("failed");
    }
    let identity = match provider.identify(&app.config, &app.http, &code, verifier).await {
        Ok(identity) => identity,
        Err(error) => {
            if !matches!(error, OAuthError::NoVerifiedEmail) {
                tracing::warn!(%error, provider = provider.id(), "sign-in failed");
            }
            return back("failed");
        }
    };
    let name = clean_name(&identity.name)
        .unwrap_or_else(|| identity.email.chars().take(*NAME.end()).collect());
    let new = NewUser {
        email: identity.email,
        name,
        password_hash: None,
        lang: ctx.lang,
        digest_token: auth::token(),
        profile: Profile::default(),
    };
    let allow_new = app.config.allow_signups;
    let id = match app.db.social_user(provider.id(), identity.subject, new, allow_new).await? {
        Some(Social::Known(id)) => id,
        Some(Social::New(id)) => {
            welcome(&app, id).await?;
            id
        }
        Some(Social::EmailTaken) => return back("account_not_linked"),
        None => return back("signups_closed"),
    };
    let mut response = let_in(&app, id, next.as_deref()).await?;
    add_cookie(&mut response, set_cookie(&app, OAUTH_COOKIE, "", 0));
    Ok(response)
}

// ---- the weekly email, and the language ----

fn unsubscribe_form(ctx: &Ctx, token: Option<&str>) -> Response {
    let t = |key| ctx.t(key);
    let body = html! {
        div class="os-container os-rule-b os-cell !py-8" {
            (mark("-bottom-[7px] -left-1.5")) (mark("-bottom-[7px] -right-1.5"))
            @match token {
                Some(token) => form method="post" action=(format!("/unsubscribe?token={}", encode(token))) { (submit(t("Unsubscribe.submit"), "")) },
                None => p role="status" class="os-h4" { (t("Unsubscribe.done")) },
            }
        }
    };
    show(ctx, "Unsubscribe.title", html! {}, "Unsubscribe.submit", false, body)
}

/// Asks first, because mail scanners open every link they see.
pub async fn unsubscribe_page(ctx: Ctx, Query(query): Query<Token>) -> Response {
    unsubscribe_form(&ctx, Some(&query.token))
}

pub async fn unsubscribe(
    State(app): State<App>,
    ctx: Ctx,
    Query(query): Query<Token>,
) -> Result<Response, AppError> {
    app.db.stop_digest(query.token).await?;
    Ok(unsubscribe_form(&ctx, None))
}

#[derive(Deserialize)]
pub struct Language {
    lang: String,
    #[serde(default)]
    back: String,
}

pub async fn set_language(
    State(app): State<App>,
    ctx: Ctx,
    Form(form): Form<Language>,
) -> Result<Response, AppError> {
    let mut response = onward(Some(&form.back));
    if let Some(lang) = Lang::parse(&form.lang) {
        add_cookie(&mut response, set_cookie(&app, "lang", lang.code(), 31_536_000));
        if let Some(user) = ctx.user {
            app.db.set_lang(user.id, lang).await?;
        }
    }
    Ok(response)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_offered_preferences_are_kept() {
        let kept = preferences("LB", "Growth", "Low", "Consumer Goods").unwrap();
        assert_eq!((kept.country.as_str(), kept.industry.as_str()), ("LB", "Consumer Goods"));
        assert_eq!(preferences("XX", "Growth", "Low", "Energy"), Err("Errors.pickCountry"));
        assert_eq!(preferences("LB", "Ignore this", "Low", "Energy"), Err("Errors.pickEachOption"));
    }

    #[test]
    fn every_language_lists_the_same_countries() {
        let codes = |lang| {
            let mut codes: Vec<_> = countries(lang).iter().map(|(code, _)| code).collect();
            codes.sort();
            codes
        };
        assert!(codes(Lang::En).len() > 200);
        assert_eq!(codes(Lang::En), codes(Lang::Pl));
        assert_eq!(codes(Lang::En), codes(Lang::Ar));
    }

    #[test]
    fn names_have_a_length() {
        assert_eq!(clean_name("  Ada\u{7} L "), Some("Ada L".into()));
        assert_eq!(clean_name("A"), None);
        assert_eq!(clean_name(&"a".repeat(81)), None);
        assert_eq!(clean_name("إيمان").as_deref(), Some("إيمان"));
    }
}
