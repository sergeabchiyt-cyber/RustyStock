//! Signing up, in and out, password resets, Google and GitHub, and the account page.

use super::{
    App, AppError, Ctx, SignedIn, Theme, cookie, done, encode,
    layout::{self, Nav, Page},
    safe_next, set_cookie, with_message,
};
use crate::{
    auth::{self, OAuthError, PASSWORD_MAX, PASSWORD_MIN, Provider, SESSION_DAYS},
    db::{NewUser, now},
    i18n::{Lang, Msg, m},
    mail::{self, Email},
};
use axum::{
    Form,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Redirect, Response},
};
use maud::{Markup, html};
use serde::Deserialize;
use std::time::Duration;

const QUARTER_HOUR: Duration = Duration::from_secs(900);
const HOUR: Duration = Duration::from_secs(3600);

#[derive(Deserialize, Default)]
pub struct NextQuery {
    next: Option<String>,
}

// ---- shared form pieces ----

struct Field<'a> {
    id: &'static str,
    kind: &'static str,
    label: Msg,
    value: &'a str,
    autocomplete: &'static str,
    hint: Option<Msg>,
}

fn field(ctx: &Ctx, field: Field) -> Markup {
    let password = field.kind == "password";
    html! {
        label for=(field.id) { (ctx.t(field.label)) }
        input id=(field.id) name=(field.id) type=(field.kind) required value=[(!password).then_some(field.value)]
            autocomplete=(field.autocomplete)
            minlength=[(field.autocomplete == "new-password").then_some(PASSWORD_MIN)]
            maxlength=(if password { PASSWORD_MAX } else { 254 })
            aria-describedby=[field.hint.map(|_| format!("{}-hint", field.id))];
        @if let Some(hint) = field.hint {
            p class="dim" id=(format!("{}-hint", field.id)) { (ctx.t(hint).replace("{}", &PASSWORD_MIN.to_string())) }
        }
    }
}

fn email_field(value: &str) -> Field<'_> {
    Field { id: "email", kind: "email", label: m::EMAIL, value, autocomplete: "email", hint: None }
}

fn password_field(label: Msg, new: bool) -> Field<'static> {
    Field {
        id: "password",
        kind: "password",
        label,
        value: "",
        autocomplete: if new { "new-password" } else { "current-password" },
        hint: new.then_some(m::PASSWORD_HINT),
    }
}

/// A narrow page with one form on it.
fn form_page(ctx: &Ctx, title: Msg, error: Option<Msg>, body: Markup) -> Response {
    let status = if error.is_some() { StatusCode::UNPROCESSABLE_ENTITY } else { StatusCode::OK };
    let page = Page::new(ctx.t(title), Nav::None).render(
        ctx,
        html! {
            section class="narrow" {
                h1 { (ctx.t(title)) }
                @if let Some(error) = error { p class="flash bad" role="alert" { (ctx.t(error)) } }
                (body)
            }
        },
    );
    (status, page).into_response()
}

fn providers(ctx: &Ctx, next: &str) -> Markup {
    let available: Vec<Provider> = [Provider::Google, Provider::GitHub]
        .into_iter()
        .filter(|provider| provider.client(&ctx.app.config).is_some())
        .collect();
    html! {
        @if !available.is_empty() {
            div class="providers" {
                @for provider in available {
                    a class="button quiet" href=(format!("/auth/{}?next={}", provider.id(), encode(next))) {
                        (ctx.t(m::CONTINUE_WITH).replace("{}", provider.label()))
                    }
                }
            }
        }
    }
}

fn check_password(password: &str) -> Option<Msg> {
    if password.chars().count() < PASSWORD_MIN {
        Some(m::PASSWORD_SHORT)
    } else if password.len() > PASSWORD_MAX {
        Some(m::PASSWORD_LONG)
    } else {
        None
    }
}

fn clean_name(raw: &str) -> Option<String> {
    let name: String = raw.trim().chars().filter(|c| !c.is_control()).take(60).collect();
    (!name.is_empty()).then_some(name)
}

/// Starts a session and goes on to `next`.
async fn let_in(app: &App, user_id: i64, next: &str) -> Result<Response, AppError> {
    let token = auth::token();
    let lifetime = SESSION_DAYS * 86_400;
    app.db.add_session(auth::fingerprint(&token), user_id, now() + lifetime).await?;
    let cookie = set_cookie(app, "session", &token, lifetime, true);
    Ok(([cookie], Redirect::to(next)).into_response())
}

// ---- sign in ----

fn sign_in_form(ctx: &Ctx, email: &str, next: &str, error: Option<Msg>) -> Response {
    form_page(
        ctx,
        m::SIGN_IN,
        error,
        html! {
            form method="post" action="/sign-in" class="stack" {
                input type="hidden" name="next" value=(next);
                (field(ctx, email_field(email)))
                (field(ctx, password_field(m::PASSWORD, false)))
                button type="submit" class="button" { (ctx.t(m::SIGN_IN)) }
            }
            (providers(ctx, next))
            p { a href="/forgot-password" { (ctx.t(m::FORGOT)) } }
            @if ctx.app.config.allow_signups {
                p { (ctx.t(m::NEW_HERE)) " " a href=(format!("/sign-up?next={}", encode(next))) { (ctx.t(m::SIGN_UP)) } }
            }
        },
    )
}

pub async fn sign_in_page(ctx: Ctx, Query(query): Query<NextQuery>) -> Response {
    let next = safe_next(query.next.as_deref());
    if ctx.user.is_some() {
        return Redirect::to(&next).into_response();
    }
    sign_in_form(&ctx, "", &next, None)
}

#[derive(Deserialize)]
pub struct SignIn {
    email: String,
    password: String,
    next: Option<String>,
}

pub async fn sign_in(
    State(app): State<App>,
    ctx: Ctx,
    Form(form): Form<SignIn>,
) -> Result<Response, AppError> {
    let next = safe_next(form.next.as_deref());
    let email = form.email.trim().to_lowercase();
    let retry = |error| Ok(sign_in_form(&ctx, &form.email, &next, Some(error)));
    // Per address and visitor, so nobody can lock someone else out, and per visitor overall.
    if !app.limiter.allow(format!("sign-in {} {email}", ctx.ip), 8, QUARTER_HOUR)
        || !app.limiter.allow(format!("sign-in {}", ctx.ip), 40, QUARTER_HOUR)
    {
        return retry(m::TOO_MANY);
    }
    if form.password.len() > PASSWORD_MAX {
        return retry(m::WRONG_SIGN_IN);
    }
    let account = app.db.password_hash(email).await?;
    let (id, hash) = account.map_or((None, None), |(id, hash)| (Some(id), hash));
    let correct = auth::check_password(form.password.clone(), hash).await;
    match id.filter(|_| correct) {
        Some(id) => let_in(&app, id, &next).await,
        None => retry(m::WRONG_SIGN_IN),
    }
}

pub async fn sign_out(State(app): State<App>, ctx: Ctx) -> Result<Response, AppError> {
    if let Some(session) = ctx.session {
        app.db.end_session(session).await?;
    }
    let cookie = set_cookie(&app, "session", "", 0, true);
    Ok(([cookie], Redirect::to("/")).into_response())
}

// ---- sign up ----

fn sign_up_form(ctx: &Ctx, name: &str, email: &str, next: &str, error: Option<Msg>) -> Response {
    form_page(
        ctx,
        m::SIGN_UP,
        error,
        html! {
            form method="post" action="/sign-up" class="stack" {
                input type="hidden" name="next" value=(next);
                (field(ctx, Field { id: "name", kind: "text", label: m::YOUR_NAME, value: name, autocomplete: "name", hint: None }))
                (field(ctx, email_field(email)))
                (field(ctx, password_field(m::PASSWORD, true)))
                button type="submit" class="button" { (ctx.t(m::SIGN_UP)) }
            }
            (providers(ctx, next))
            p { (ctx.t(m::HAVE_ACCOUNT)) " " a href=(format!("/sign-in?next={}", encode(next))) { (ctx.t(m::SIGN_IN)) } }
        },
    )
}

fn closed(ctx: &Ctx) -> Response {
    layout::message_page(
        ctx,
        StatusCode::FORBIDDEN,
        ctx.t(m::SIGNUPS_CLOSED),
        ctx.t(m::SIGNUPS_CLOSED_TEXT),
    )
}

pub async fn sign_up_page(ctx: Ctx, Query(query): Query<NextQuery>) -> Response {
    let next = safe_next(query.next.as_deref());
    if ctx.user.is_some() {
        return Redirect::to(&next).into_response();
    }
    if !ctx.app.config.allow_signups {
        return closed(&ctx);
    }
    sign_up_form(&ctx, "", "", &next, None)
}

#[derive(Deserialize)]
pub struct SignUp {
    name: String,
    email: String,
    password: String,
    next: Option<String>,
}

pub async fn sign_up(
    State(app): State<App>,
    ctx: Ctx,
    Form(form): Form<SignUp>,
) -> Result<Response, AppError> {
    if !app.config.allow_signups {
        return Ok(closed(&ctx));
    }
    let next = safe_next(form.next.as_deref());
    let retry = |error| Ok(sign_up_form(&ctx, &form.name, &form.email, &next, Some(error)));
    let Some(name) = clean_name(&form.name) else {
        return retry(m::NAME_NEEDED);
    };
    let Some(email) = auth::clean_email(&form.email) else {
        return retry(m::EMAIL_INVALID);
    };
    if let Some(problem) = check_password(&form.password) {
        return retry(problem);
    }
    if !app.limiter.allow(format!("sign-up {}", ctx.ip), 10, HOUR) {
        return retry(m::TOO_MANY);
    }
    let new = NewUser {
        email: email.clone(),
        name: name.clone(),
        password_hash: Some(auth::hash_password(form.password.clone()).await),
        lang: ctx.lang,
        digest_token: auth::token(),
    };
    match app.db.create_user(new).await? {
        Some(id) => {
            welcome(&app, ctx.lang, email, name);
            let_in(&app, id, &next).await
        }
        None => retry(m::EMAIL_TAKEN),
    }
}

/// Sends in the background: a slow mail server shouldn't hold up the page.
fn send_later(app: &App, email: Email) {
    let app = app.clone();
    tokio::spawn(async move {
        if let Some(mailer) = &app.mailer {
            if let Err(error) = mailer.send(email).await {
                tracing::warn!(%error, "email not sent");
            }
        }
    });
}

fn welcome(app: &App, lang: Lang, to: String, name: String) {
    let subject = lang.t(m::WELCOME_SUBJECT).replace("{}", &name);
    let url = format!("{}/watchlist", app.config.base_url);
    let body = html! {
        p { (lang.t(m::WELCOME_TEXT)) }
        (mail::button(lang.t(m::WELCOME_BUTTON), &url))
    };
    send_later(
        app,
        Email {
            to,
            html: mail::frame(lang, &subject, body, html! {}),
            text: format!("{subject}\n\n{}\n\n{url}\n", lang.t(m::WELCOME_TEXT)),
            subject,
            unsubscribe: None,
        },
    );
}

// ---- forgotten passwords ----

pub async fn forgot_page(ctx: Ctx) -> Response {
    form_page(
        &ctx,
        m::RESET_TITLE,
        None,
        html! {
            p { (ctx.t(m::RESET_INTRO)) }
            form method="post" action="/forgot-password" class="stack" {
                (field(&ctx, email_field("")))
                button type="submit" class="button" { (ctx.t(m::RESET_SEND)) }
            }
        },
    )
}

#[derive(Deserialize)]
pub struct Forgot {
    email: String,
}

/// Always gives the same answer, so this can't be used to find out who has an account.
pub async fn forgot(
    State(app): State<App>,
    ctx: Ctx,
    Form(form): Form<Forgot>,
) -> Result<Response, AppError> {
    let email = form.email.trim().to_lowercase();
    let allowed = app.limiter.allow(format!("reset {}", ctx.ip), 10, HOUR)
        && app.limiter.allow(format!("reset {email}"), 3, HOUR);
    if allowed {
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
            let lang = user.lang;
            let subject = lang.t(m::RESET_SUBJECT).to_owned();
            let body = html! {
                p { (lang.t(m::RESET_EMAIL)) }
                (mail::button(lang.t(m::RESET_BUTTON), &url))
                p { (lang.t(m::RESET_IGNORE)) }
            };
            send_later(
                &app,
                Email {
                    to: user.email,
                    html: mail::frame(lang, &subject, body, html! {}),
                    text: format!(
                        "{}\n\n{url}\n\n{}\n",
                        lang.t(m::RESET_EMAIL),
                        lang.t(m::RESET_IGNORE)
                    ),
                    subject,
                    unsubscribe: None,
                },
            );
        }
    }
    let text = if app.mailer.is_some() { m::RESET_SENT } else { m::RESET_LOGGED };
    Ok(form_page(&ctx, m::RESET_TITLE, None, html! { p { (ctx.t(text)) } }))
}

#[derive(Deserialize, Default)]
pub struct Token {
    #[serde(default)]
    token: String,
}

fn reset_form(ctx: &Ctx, token: &str, error: Option<Msg>) -> Response {
    form_page(
        ctx,
        m::RESET_NEW,
        error,
        html! {
            form method="post" action="/reset-password" class="stack" {
                input type="hidden" name="token" value=(token);
                (field(ctx, password_field(m::NEW_PASSWORD, true)))
                button type="submit" class="button" { (ctx.t(m::SAVE)) }
            }
        },
    )
}

fn reset_expired(ctx: &Ctx) -> Response {
    form_page(
        ctx,
        m::RESET_NEW,
        Some(m::RESET_EXPIRED),
        html! {
            p { a class="button" href="/forgot-password" { (ctx.t(m::RESET_AGAIN)) } }
        },
    )
}

pub async fn reset_page(
    State(app): State<App>,
    ctx: Ctx,
    Query(query): Query<Token>,
) -> Result<Response, AppError> {
    let valid = app.db.reset_is_valid(auth::fingerprint(&query.token)).await?;
    Ok(if valid { reset_form(&ctx, &query.token, None) } else { reset_expired(&ctx) })
}

#[derive(Deserialize)]
pub struct Reset {
    token: String,
    password: String,
}

pub async fn reset(
    State(app): State<App>,
    ctx: Ctx,
    Form(form): Form<Reset>,
) -> Result<Response, AppError> {
    if let Some(problem) = check_password(&form.password) {
        return Ok(reset_form(&ctx, &form.token, Some(problem)));
    }
    let token = auth::fingerprint(&form.token);
    if !app.db.reset_is_valid(token.clone()).await? {
        return Ok(reset_expired(&ctx));
    }
    let hash = auth::hash_password(form.password).await;
    match app.db.finish_reset(token, hash).await? {
        Some(id) => let_in(&app, id, "/markets?m=password").await,
        None => Ok(reset_expired(&ctx)),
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
        return layout::not_found(ctx).await;
    };
    let next = encode(&safe_next(query.next.as_deref()));
    let cookie = set_cookie(&app, OAUTH_COOKIE, &format!("{state}:{verifier}:{next}"), 600, true);
    ([cookie], Redirect::to(&url)).into_response()
}

#[derive(Deserialize)]
pub struct Callback {
    code: Option<String>,
    state: Option<String>,
}

pub async fn oauth_callback(
    State(app): State<App>,
    ctx: Ctx,
    headers: HeaderMap,
    Path(provider): Path<String>,
    Query(query): Query<Callback>,
) -> Result<Response, AppError> {
    let clear = set_cookie(&app, OAUTH_COOKIE, "", 0, true);
    let back = |code: &str| {
        ([clear.clone()], Redirect::to(&with_message("/sign-in", code))).into_response()
    };
    let saved: Vec<&str> = cookie(&headers, OAUTH_COOKIE).unwrap_or("").splitn(3, ':').collect();
    let (Some(provider), Some(code), Some(state), [expected, verifier, next]) =
        (Provider::parse(&provider), query.code, query.state, &saved[..])
    else {
        return Ok(back("oauth"));
    };
    if state != *expected {
        return Ok(back("oauth"));
    }
    let identity = match provider.identify(&app.config, &app.http, &code, verifier).await {
        Ok(identity) => identity,
        Err(OAuthError::NoVerifiedEmail) => return Ok(back("no-email")),
        Err(error) => {
            tracing::warn!(%error, provider = provider.id(), "sign-in failed");
            return Ok(back("oauth"));
        }
    };
    if !app.config.allow_signups && app.db.password_hash(identity.email.clone()).await?.is_none() {
        return Ok(back("closed"));
    }
    let name = clean_name(&identity.name).unwrap_or_else(|| identity.email.clone());
    let new = NewUser {
        email: identity.email.clone(),
        name: name.clone(),
        password_hash: None,
        lang: ctx.lang,
        digest_token: auth::token(),
    };
    let (id, created) = app.db.oauth_user(provider.id(), identity.subject, new).await?;
    if created {
        welcome(&app, ctx.lang, identity.email, name);
    }
    let next = percent_encoding::percent_decode_str(next).decode_utf8_lossy();
    let_in(&app, id, &safe_next(Some(&next))).await
}

// ---- the account page ----

pub async fn profile_page(SignedIn(ctx, user): SignedIn) -> Response {
    let t = |message| ctx.t(message);
    let body = html! {
        div class="narrow" {
            h1 { (t(m::ACCOUNT)) }
            section {
                form method="post" action="/account" class="stack" {
                    (field(&ctx, Field { id: "name", kind: "text", label: m::YOUR_NAME, value: &user.name, autocomplete: "name", hint: None }))
                    label for="lang" { (t(m::LANGUAGE)) }
                    select id="lang" name="lang" {
                        @for lang in Lang::ALL { option value=(lang.code()) selected[lang == user.lang] { (lang.name()) } }
                    }
                    label class="check" {
                        input type="checkbox" name="digest" value="1" checked[user.digest] disabled[ctx.app.mailer.is_none()];
                        span { (t(m::DIGEST_OPT_IN)) }
                    }
                    p class="dim" {
                        (t(m::DIGEST_ABOUT))
                        @if ctx.app.mailer.is_none() { " " (t(m::NEEDS_SMTP)) }
                        @if ctx.app.ai.is_some() { " " (t(m::DIGEST_AI)) }
                    }
                    button type="submit" class="button" { (t(m::SAVE)) }
                }
            }
            section {
                h2 { (t(m::PASSWORD)) }
                form method="post" action="/account/password" class="stack" {
                    @if user.has_password {
                        (field(&ctx, Field { id: "current", kind: "password", label: m::CURRENT_PASSWORD, value: "", autocomplete: "current-password", hint: None }))
                    }
                    (field(&ctx, password_field(m::NEW_PASSWORD, true)))
                    button type="submit" class="button quiet" { (t(m::CHANGE_PASSWORD)) }
                }
            }
            section {
                h2 { (t(m::DEVICES)) }
                p { (t(m::DEVICES_TEXT)) }
                form method="post" action="/account/sessions" { button type="submit" class="button quiet" { (t(m::SIGN_OUT_OTHERS)) } }
            }
            section {
                h2 { (t(m::DELETE_ACCOUNT)) }
                p { (t(m::DELETE_ACCOUNT_TEXT)) }
                form method="post" action="/account/delete" class="stack" {
                    label for="confirm" { (t(m::DELETE_CONFIRM).replace("{}", &user.email)) }
                    input id="confirm" name="confirm" required autocomplete="off" dir="ltr";
                    button type="submit" class="button bad" { (t(m::DELETE_ACCOUNT)) }
                }
            }
        }
    };
    Page::new(t(m::ACCOUNT), Nav::None).render(&ctx, body).into_response()
}

#[derive(Deserialize)]
pub struct Profile {
    name: String,
    lang: String,
    digest: Option<String>,
}

pub async fn save_profile(
    State(app): State<App>,
    SignedIn(ctx, user): SignedIn,
    Form(form): Form<Profile>,
) -> Result<Response, AppError> {
    let name = clean_name(&form.name).unwrap_or(user.name);
    let lang = Lang::parse(&form.lang).unwrap_or(user.lang);
    // The box is disabled without SMTP, so keep whatever was chosen before.
    let digest = if app.mailer.is_some() { form.digest.is_some() } else { user.digest };
    app.db.update_profile(user.id, name, lang, digest).await?;
    Ok(done(&ctx, Some("/account"), "saved"))
}

#[derive(Deserialize)]
pub struct ChangePassword {
    #[serde(default)]
    current: String,
    password: String,
}

fn password_problem(ctx: &Ctx, problem: Msg) -> Response {
    form_page(
        ctx,
        m::CHANGE_PASSWORD,
        Some(problem),
        html! {
            p { a class="button" href="/account" { (ctx.t(m::GO_BACK)) } }
        },
    )
}

pub async fn change_password(
    State(app): State<App>,
    SignedIn(ctx, user): SignedIn,
    Form(form): Form<ChangePassword>,
) -> Result<Response, AppError> {
    if let Some(problem) = check_password(&form.password) {
        return Ok(password_problem(&ctx, problem));
    }
    if user.has_password {
        if !app.limiter.allow(format!("password {}", user.id), 8, QUARTER_HOUR) {
            return Ok(password_problem(&ctx, m::TOO_MANY));
        }
        let stored = app.db.password_hash(user.email).await?.and_then(|(_, hash)| hash);
        if form.current.len() > PASSWORD_MAX || !auth::check_password(form.current, stored).await {
            return Ok(password_problem(&ctx, m::WRONG_PASSWORD));
        }
    }
    let hash = auth::hash_password(form.password).await;
    app.db.set_password(user.id, hash, ctx.session.clone()).await?;
    Ok(done(&ctx, Some("/account"), "password"))
}

pub async fn end_other_sessions(
    State(app): State<App>,
    SignedIn(ctx, user): SignedIn,
) -> Result<Response, AppError> {
    if let Some(session) = ctx.session.clone() {
        app.db.end_other_sessions(user.id, session).await?;
    }
    Ok(done(&ctx, Some("/account"), "sessions"))
}

#[derive(Deserialize)]
pub struct DeleteAccount {
    confirm: String,
}

pub async fn delete_account(
    State(app): State<App>,
    SignedIn(ctx, user): SignedIn,
    Form(form): Form<DeleteAccount>,
) -> Result<Response, AppError> {
    if form.confirm.trim().to_lowercase() != user.email.to_lowercase() {
        return Ok(form_page(
            &ctx,
            m::DELETE_ACCOUNT,
            Some(m::DELETE_MISMATCH),
            html! {
                p { a class="button" href="/account" { (ctx.t(m::GO_BACK)) } }
            },
        ));
    }
    app.db.delete_user(user.id).await?;
    let cookie = set_cookie(&app, "session", "", 0, true);
    Ok(([cookie], Redirect::to("/?m=deleted")).into_response())
}

// ---- digest and display preferences ----

pub async fn unsubscribe_page(ctx: Ctx, Query(query): Query<Token>) -> Response {
    // Asks first, because mail scanners open every link they see.
    form_page(
        &ctx,
        m::UNSUBSCRIBE,
        None,
        html! {
            p { (ctx.t(m::UNSUBSCRIBE_TEXT)) }
            form method="post" action=(format!("/unsubscribe?token={}", encode(&query.token))) {
                button type="submit" class="button" { (ctx.t(m::UNSUBSCRIBE)) }
            }
        },
    )
}

pub async fn unsubscribe(
    State(app): State<App>,
    ctx: Ctx,
    Query(query): Query<Token>,
) -> Result<Response, AppError> {
    app.db.stop_digest(query.token).await?;
    Ok(form_page(&ctx, m::UNSUBSCRIBE, None, html! { p { (ctx.t(m::UNSUBSCRIBED)) } }))
}

#[derive(Deserialize)]
pub struct Preferences {
    lang: Option<String>,
    theme: Option<String>,
    next: Option<String>,
}

pub async fn preferences(
    State(app): State<App>,
    ctx: Ctx,
    Form(form): Form<Preferences>,
) -> Result<Response, AppError> {
    const YEAR: i64 = 31_536_000;
    let mut response = Redirect::to(&safe_next(form.next.as_deref())).into_response();
    let mut remember = |name, value| {
        let (header, cookie) = set_cookie(&app, name, value, YEAR, true);
        if let Ok(cookie) = cookie.parse() {
            response.headers_mut().append(header, cookie);
        }
    };
    if let Some(theme) = form.theme.as_deref().and_then(Theme::parse) {
        remember("theme", theme.id());
    }
    if let Some(lang) = form.lang.as_deref().and_then(Lang::parse) {
        remember("lang", lang.code());
        if let Some(user) = ctx.user {
            app.db.update_profile(user.id, user.name, lang, user.digest).await?;
        }
    }
    Ok(response)
}
