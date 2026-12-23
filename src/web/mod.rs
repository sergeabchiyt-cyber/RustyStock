//! HTTP: routes, request context, and the checks every request goes through.

mod account;
mod alerts;
mod api;
mod assets;
mod landing;
mod layout;
mod markets;
mod stock;
mod watchlist;

use crate::{
    AppState, auth,
    db::{Condition, DbError, User},
    format,
    i18n::{Lang, Msg, m},
    market::MarketError,
};
use axum::{
    Json, Router,
    extract::{ConnectInfo, FromRequestParts, Request, State},
    http::{
        HeaderMap, HeaderValue, Method, StatusCode,
        header::{self, HeaderName},
        request::Parts,
    },
    middleware::{self, Next},
    response::{IntoResponse, Redirect, Response},
    routing::{get, post},
};
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, percent_decode_str, utf8_percent_encode};
use std::{convert::Infallible, net::SocketAddr, sync::Arc, time::Duration};
use tower_http::{
    compression::CompressionLayer, limit::RequestBodyLimitLayer, timeout::TimeoutLayer,
    trace::TraceLayer,
};

pub type App = Arc<AppState>;

pub fn router(app: App) -> Router {
    Router::new()
        .route("/", get(landing::home))
        .route("/markets", get(markets::current))
        .route("/markets/{id}", get(markets::show))
        .route("/companies", get(markets::companies))
        .route("/stocks/{symbol}", get(stock::show))
        .route("/watchlist", get(watchlist::show))
        .route("/lists", post(watchlist::create))
        .route("/lists/{id}/rename", post(watchlist::rename))
        .route("/lists/{id}/delete", post(watchlist::delete))
        .route("/items/add", post(watchlist::add_item))
        .route("/items/remove", post(watchlist::remove_item))
        .route("/alerts", get(alerts::show).post(alerts::create))
        .route("/alerts/{id}/delete", post(alerts::delete))
        .route("/sign-in", get(account::sign_in_page).post(account::sign_in))
        .route("/sign-up", get(account::sign_up_page).post(account::sign_up))
        .route("/sign-out", post(account::sign_out))
        .route("/forgot-password", get(account::forgot_page).post(account::forgot))
        .route("/reset-password", get(account::reset_page).post(account::reset))
        .route("/auth/{provider}", get(account::oauth_start))
        .route("/auth/{provider}/callback", get(account::oauth_callback))
        .route("/account", get(account::profile_page).post(account::save_profile))
        .route("/account/password", post(account::change_password))
        .route("/account/sessions", post(account::end_other_sessions))
        .route("/account/delete", post(account::delete_account))
        .route("/unsubscribe", get(account::unsubscribe_page).post(account::unsubscribe))
        .route("/preferences", post(account::preferences))
        .route("/api", get(api::docs))
        .route("/api/quotes", get(api::quotes))
        .route("/api/candles/{symbol}", get(api::candles))
        .route("/api/search", get(api::search))
        .fallback(layout::not_found)
        .layer(middleware::from_fn_with_state(app.clone(), guard))
        // Everything above this line is counted and may need a session. These never do.
        .route("/license", get(async || include_str!("../../LICENSE")))
        .route("/assets/{*path}", get(assets::serve))
        .route("/healthz", get(async || "ok"))
        .layer(middleware::from_fn_with_state(app.clone(), security_headers))
        .layer(CompressionLayer::new())
        .layer(RequestBodyLimitLayer::new(32 * 1024))
        .layer(TimeoutLayer::with_status_code(StatusCode::GATEWAY_TIMEOUT, Duration::from_secs(30)))
        .layer(TraceLayer::new_for_http())
        .with_state(app)
}

// ---- checks ----

fn header_text<'a>(headers: &'a HeaderMap, name: &HeaderName) -> Option<&'a str> {
    headers.get(name)?.to_str().ok()
}

/// Whether a form post came from our own pages. Browsers set these headers themselves,
/// so another site can't forge them on a visitor's behalf.
fn same_origin(headers: &HeaderMap) -> bool {
    if let Some(site) = headers.get("sec-fetch-site") {
        return site == "same-origin" || site == "none";
    }
    let host = header_text(headers, &header::HOST);
    header_text(headers, &header::ORIGIN)
        .and_then(|origin| origin.split_once("://"))
        .is_some_and(|(_, origin)| Some(origin) == host)
}

fn client_ip(app: &App, headers: &HeaderMap, extensions: &axum::http::Extensions) -> String {
    if app.config.trust_proxy {
        // The last entry is the one our own proxy added; earlier ones can be made up.
        let forwarded = headers
            .get_all("x-forwarded-for")
            .iter()
            .next_back()
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.rsplit(',').next())
            .map(str::trim)
            .filter(|ip| !ip.is_empty());
        if let Some(ip) = forwarded {
            return ip.to_owned();
        }
    }
    extensions
        .get::<ConnectInfo<SocketAddr>>()
        .map_or_else(|| "local".into(), |info| info.0.ip().to_string())
}

const OPEN_WITHOUT_LOGIN: [&str; 6] =
    ["/sign-in", "/sign-up", "/forgot-password", "/reset-password", "/unsubscribe", "/preferences"];

async fn guard(State(app): State<App>, request: Request, next: Next) -> Response {
    let (mut parts, body) = request.into_parts();
    let path = parts.uri.path().to_owned();
    // Mail apps post one-click unsubscribes themselves; the token in the link is the proof.
    if parts.method != Method::GET
        && parts.method != Method::HEAD
        && path != "/unsubscribe"
        && !same_origin(&parts.headers)
    {
        return (StatusCode::FORBIDDEN, "This request came from another site.").into_response();
    }
    let ip = client_ip(&app, &parts.headers, &parts.extensions);
    if !app.limiter.allow(format!("all {ip}"), 240, Duration::from_secs(60)) {
        return (
            StatusCode::TOO_MANY_REQUESTS,
            [(header::RETRY_AFTER, "60")],
            "Too many requests. Try again in a minute.",
        )
            .into_response();
    }
    let ctx = Ctx::read(&mut parts, &app, ip).await;
    if app.config.require_login
        && ctx.user.is_none()
        && !OPEN_WITHOUT_LOGIN.contains(&path.as_str())
        && !path.starts_with("/auth/")
    {
        return if path.starts_with("/api/") {
            api::problem(StatusCode::UNAUTHORIZED, "sign in first")
        } else {
            ctx.ask_to_sign_in()
        };
    }
    parts.extensions.insert(ctx);
    next.run(Request::from_parts(parts, body)).await
}

async fn security_headers(State(app): State<App>, request: Request, next: Next) -> Response {
    let mut response = next.run(request).await;
    let frames = if app.config.allow_embed { "*" } else { "'none'" };
    let policy = format!(
        "default-src 'none'; script-src 'self'; style-src 'self'; font-src 'self'; \
         img-src 'self' data:; connect-src 'self'; form-action 'self'; base-uri 'none'; \
         frame-ancestors {frames}"
    );
    let headers = response.headers_mut();
    let mut set = |name: &'static str, value: &str| {
        if let Ok(value) = HeaderValue::from_str(value) {
            headers.insert(HeaderName::from_static(name), value);
        }
    };
    set("content-security-policy", &policy);
    set("x-content-type-options", "nosniff");
    set("referrer-policy", "strict-origin-when-cross-origin");
    set("permissions-policy", "camera=(), microphone=(), geolocation=()");
    if app.config.base_url.starts_with("https://") {
        set("strict-transport-security", "max-age=31536000");
    }
    if !headers.contains_key(header::CACHE_CONTROL) {
        headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    }
    response
}

// ---- request context ----

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Theme {
    #[default]
    Auto,
    Light,
    Dark,
}

impl Theme {
    pub fn parse(id: &str) -> Option<Self> {
        match id {
            "auto" => Some(Self::Auto),
            "light" => Some(Self::Light),
            "dark" => Some(Self::Dark),
            _ => None,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }
}

/// Who is asking, and how they want to see it.
#[derive(Clone)]
pub struct Ctx {
    pub app: App,
    pub user: Option<User>,
    pub session: Option<String>,
    pub unseen_alerts: u32,
    pub lang: Lang,
    pub theme: Theme,
    pub ip: String,
    /// The path and query being viewed, to come back to.
    pub here: String,
    pub flash: Option<Flash>,
    pub wants_json: bool,
}

#[derive(Clone, Copy)]
pub struct Flash {
    pub text: Msg,
    pub bad: bool,
}

pub fn cookie<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(key, _)| *key == name)
        .map(|(_, value)| value)
}

/// Messages shown once after a redirect, named in the `m` query parameter.
fn flash(code: &str) -> Option<Flash> {
    let (text, bad) = match code {
        "saved" => (m::FLASH_SAVED, false),
        "added" => (m::FLASH_ADDED, false),
        "removed" => (m::FLASH_REMOVED, false),
        "alert" => (m::FLASH_ALERT, false),
        "password" => (m::FLASH_PASSWORD, false),
        "sessions" => (m::FLASH_SESSIONS, false),
        "deleted" => (m::FLASH_DELETED, false),
        "full" => (m::FLASH_FULL, true),
        "lists-full" => (m::FLASH_LISTS_FULL, true),
        "alerts-full" => (m::FLASH_ALERTS_FULL, true),
        "same-name" => (m::FLASH_SAME_NAME, true),
        "no-name" => (m::FLASH_NO_NAME, true),
        "unknown" => (m::FLASH_UNKNOWN, true),
        "missing" => (m::FLASH_MISSING, true),
        "oauth" => (m::FLASH_OAUTH, true),
        "no-email" => (m::FLASH_NO_EMAIL, true),
        "closed" => (m::SIGNUPS_CLOSED, true),
        _ => return None,
    };
    Some(Flash { text, bad })
}

impl Ctx {
    async fn read(parts: &mut Parts, app: &App, ip: String) -> Self {
        let headers = &parts.headers;
        let session = cookie(headers, "session").map(auth::fingerprint);
        let found = match session.clone() {
            None => None,
            Some(hash) => app.db.session_user(hash).await.unwrap_or_else(|error| {
                tracing::error!(%error, "can't read the session");
                None
            }),
        };
        let (user, unseen_alerts) = found.map_or((None, 0), |(user, unseen)| (Some(user), unseen));
        let accept = |name| header_text(headers, name).unwrap_or("");
        let lang = user
            .as_ref()
            .map(|user| user.lang)
            .or_else(|| cookie(headers, "lang").and_then(Lang::parse))
            .unwrap_or_else(|| Lang::from_accept_language(accept(&header::ACCEPT_LANGUAGE)));
        let query = parts.uri.query().unwrap_or("");
        let message = query.split('&').find_map(|pair| pair.strip_prefix("m="));
        let rest: Vec<&str> =
            query.split('&').filter(|pair| !pair.is_empty() && !pair.starts_with("m=")).collect();
        let mut here = parts.uri.path().to_owned();
        if !rest.is_empty() {
            here = format!("{here}?{}", rest.join("&"));
        }
        Self {
            session: user.is_some().then_some(session).flatten(),
            user,
            unseen_alerts,
            lang,
            theme: cookie(headers, "theme").and_then(Theme::parse).unwrap_or_default(),
            ip,
            here,
            flash: message.and_then(flash),
            wants_json: accept(&header::ACCEPT).starts_with("application/json"),
            app: app.clone(),
        }
    }

    pub fn t(&self, message: Msg) -> &'static str {
        self.lang.t(message)
    }

    fn ask_to_sign_in(&self) -> Response {
        if self.wants_json {
            return (StatusCode::UNAUTHORIZED, Json(serde_json::json!({"error": "sign in first"})))
                .into_response();
        }
        Redirect::to(&format!("/sign-in?next={}", encode(&self.here))).into_response()
    }
}

impl<S: Sync> FromRequestParts<S> for Ctx {
    type Rejection = Infallible;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Infallible> {
        let ctx = parts.extensions.get::<Self>();
        Ok(ctx.expect("guard runs before every handler").clone())
    }
}

/// A context that is known to have a signed-in user. Everyone else is sent to sign in.
pub struct SignedIn(pub Ctx, pub User);

impl<S: Sync> FromRequestParts<S> for SignedIn {
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Response> {
        let Ok(mut ctx) = Ctx::from_request_parts(parts, state).await;
        match ctx.user.clone() {
            Some(user) => Ok(Self(ctx, user)),
            None => {
                if parts.method != Method::GET {
                    // There is no page to come back to after a form post.
                    ctx.here = "/watchlist".into();
                }
                Err(ctx.ask_to_sign_in())
            }
        }
    }
}

// ---- errors ----

pub enum AppError {
    Market(MarketError),
    Db(DbError),
}

impl From<MarketError> for AppError {
    fn from(error: MarketError) -> Self {
        Self::Market(error)
    }
}

impl From<DbError> for AppError {
    fn from(error: DbError) -> Self {
        Self::Db(error)
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        match self {
            Self::Market(MarketError::NotFound) => {
                (StatusCode::NOT_FOUND, "No such symbol.").into_response()
            }
            Self::Market(error) => {
                tracing::warn!(%error);
                (
                    StatusCode::BAD_GATEWAY,
                    "The market data provider isn't answering. Try again in a minute.",
                )
                    .into_response()
            }
            Self::Db(error) => {
                tracing::error!(%error);
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Something went wrong on the server. The details are in its log.",
                )
                    .into_response()
            }
        }
    }
}

// ---- helpers ----

const QUERY_SAFE: &AsciiSet = &NON_ALPHANUMERIC.remove(b'-').remove(b'.').remove(b'_').remove(b'/');

pub fn encode(text: &str) -> String {
    utf8_percent_encode(text, QUERY_SAFE).to_string()
}

pub fn stock_url(symbol: &str) -> String {
    format!("/stocks/{}", encode(symbol))
}

/// Only ever redirect within this site. `//host` and `/\host` would leave it.
fn safe_next(raw: Option<&str>) -> String {
    raw.filter(|path| {
        path.starts_with('/')
            && !path[1..].starts_with(['/', '\\'])
            && !path.chars().any(char::is_control)
            && percent_decode_str(path).decode_utf8().is_ok()
    })
    .unwrap_or("/markets")
    .to_owned()
}

fn with_message(path: &str, code: &str) -> String {
    let joint = if path.contains('?') { '&' } else { '?' };
    format!("{path}{joint}m={code}")
}

/// A cookie for this site. With `ALLOW_EMBED` on it also has to work inside a frame,
/// which browsers only allow for partitioned `SameSite=None` cookies.
fn set_cookie(
    app: &App,
    name: &str,
    value: &str,
    max_age: i64,
    script_free: bool,
) -> (HeaderName, String) {
    let same_site = if app.config.allow_embed { "None; Partitioned" } else { "Lax" };
    let secure = if app.config.secure_cookies() { "; Secure" } else { "" };
    let http_only = if script_free { "; HttpOnly" } else { "" };
    let cookie = format!(
        "{name}={value}; Path=/; Max-Age={max_age}; SameSite={same_site}{secure}{http_only}"
    );
    (header::SET_COOKIE, cookie)
}

/// Goes back to where the form was, with a message to show there. Scripts get JSON.
fn done(ctx: &Ctx, next: Option<&str>, code: &str) -> Response {
    if ctx.wants_json {
        let flash = flash(code);
        let bad = flash.is_some_and(|f| f.bad);
        let status = if bad { StatusCode::CONFLICT } else { StatusCode::OK };
        let text = flash.map_or("", |f| ctx.t(f.text));
        return (status, Json(serde_json::json!({"ok": !bad, "message": text}))).into_response();
    }
    Redirect::to(&with_message(&safe_next(next), code)).into_response()
}

pub fn describe_condition(lang: Lang, condition: Condition, decimals: u8) -> String {
    match condition {
        Condition::Above(target) => {
            lang.t(m::COND_ABOVE).replace("{}", &format::number(lang, target, decimals))
        }
        Condition::Below(target) => {
            lang.t(m::COND_BELOW).replace("{}", &format::number(lang, target, decimals))
        }
        Condition::Average(period) => lang.t(m::COND_AVERAGE).replace("{}", &period.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redirects_stay_on_this_site() {
        assert_eq!(safe_next(Some("/stocks/AAPL?x=1")), "/stocks/AAPL?x=1");
        for bad in ["//evil.example", "/\\evil.example", "https://evil.example", "", "/a\nb"] {
            assert_eq!(safe_next(Some(bad)), "/markets", "{bad:?}");
        }
        assert_eq!(safe_next(None), "/markets");
    }

    #[test]
    fn other_sites_cannot_post() {
        let headers = |pairs: &[(&'static str, &str)]| {
            pairs
                .iter()
                .map(|(k, v)| (HeaderName::from_static(k), HeaderValue::from_str(v).unwrap()))
                .collect::<HeaderMap>()
        };
        assert!(same_origin(&headers(&[("sec-fetch-site", "same-origin")])));
        assert!(!same_origin(&headers(&[("sec-fetch-site", "cross-site")])));
        assert!(!same_origin(&headers(&[("sec-fetch-site", "same-site")])));
        assert!(same_origin(&headers(&[("host", "a.b:3000"), ("origin", "http://a.b:3000")])));
        assert!(!same_origin(&headers(&[("host", "a.b"), ("origin", "https://evil.example")])));
        assert!(!same_origin(&headers(&[("host", "a.b"), ("origin", "null")])));
        assert!(!same_origin(&headers(&[("host", "a.b")])));
    }

    #[test]
    fn messages_join_existing_queries() {
        assert_eq!(with_message("/a", "saved"), "/a?m=saved");
        assert_eq!(with_message("/a?list=1", "saved"), "/a?list=1&m=saved");
    }
}
