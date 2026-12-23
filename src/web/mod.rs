//! HTTP: routes, request context, and the checks every request goes through.

mod account;
mod api;
mod assets;
mod companies;
mod compare;
mod dashboard;
mod icons;
mod info;
mod landing;
mod profile;
mod shell;
mod site;
mod stock;
mod ui;
mod watchlist;

use crate::{
    AppState, auth,
    db::{DbError, User},
    messages::{Arg, Lang},
    next_path::{safe_next, with_next},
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
use serde_json::{Map, Value, json};
use std::{convert::Infallible, net::SocketAddr, sync::Arc, time::Duration};
use tower_http::{
    compression::CompressionLayer, limit::RequestBodyLimitLayer, timeout::TimeoutLayer,
    trace::TraceLayer,
};

// The desktop app shows the same logos.
pub use {assets::file as asset, ui::logo_file};

pub type App = Arc<AppState>;

pub fn router(app: App) -> Router {
    Router::new()
        // The signed-in app
        .route("/dashboard", get(dashboard::show))
        .route("/stocks/{symbol}", get(stock::show))
        .route("/watchlist", get(watchlist::show))
        .route("/watchlist/add", post(watchlist::add))
        .route("/watchlist/remove", post(watchlist::remove))
        .route("/lists", post(watchlist::create_list))
        .route("/lists/{id}/delete", post(watchlist::delete_list))
        .route("/alerts", post(watchlist::create_alert))
        .route("/alerts/{id}/delete", post(watchlist::delete_alert))
        .route("/profile", get(profile::show).post(profile::save))
        .route("/profile/password", post(profile::change_password))
        .route("/profile/digest", post(profile::save_digest))
        .route("/profile/delete", post(profile::delete))
        .route("/open", get(stock::open))
        .route("/api/quotes", get(api::quotes))
        .route("/api/search", get(api::search))
        .route("/api/markets", get(api::markets))
        // Accounts
        .route("/sign-in", get(account::sign_in_page).post(account::sign_in))
        .route("/sign-up", get(account::sign_up_page).post(account::sign_up))
        .route("/sign-out", post(account::sign_out))
        .route("/forgot-password", get(account::forgot_page).post(account::forgot))
        .route("/reset-password", get(account::reset_page).post(account::reset))
        .route("/auth/{provider}", get(account::oauth_start))
        .route("/auth/{provider}/callback", get(account::oauth_callback))
        .route("/unsubscribe", get(account::unsubscribe_page).post(account::unsubscribe))
        .route("/language", post(account::set_language))
        // The public pages
        .route("/", get(landing::home))
        .route("/s", get(companies::directory))
        .route("/s/{symbol}", get(companies::company))
        .route("/compare", get(compare::index))
        .route("/compare/{slug}", get(compare::guide))
        .route("/about", get(info::about))
        .route("/help", get(info::help))
        .route("/api-docs", get(info::api_docs))
        .route("/robots.txt", get(info::robots))
        .route("/sitemap.xml", get(info::sitemap))
        .fallback(site::not_found)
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

async fn guard(State(app): State<App>, request: Request, next: Next) -> Response {
    let (mut parts, body) = request.into_parts();
    // Mail apps post one-click unsubscribes themselves; the token in the link is the proof.
    if parts.method != Method::GET
        && parts.method != Method::HEAD
        && parts.uri.path() != "/unsubscribe"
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
    let had_flash = ctx.flash.is_some();
    parts.extensions.insert(ctx);
    let mut response = next.run(Request::from_parts(parts, body)).await;
    // A message is shown on the next page, and only there.
    let kind = header_text(response.headers(), &header::CONTENT_TYPE).unwrap_or("");
    if had_flash && kind.starts_with("text/html") {
        add_cookie(&mut response, set_cookie(&app, FLASH, "", 0));
    }
    response
}

async fn security_headers(State(app): State<App>, request: Request, next: Next) -> Response {
    let mut response = next.run(request).await;
    let frames = if app.config.allow_embed { "*" } else { "'none'" };
    // TradingView's embeds are a script that adds a frame, and a style for its own caption.
    let policy = format!(
        "default-src 'none'; script-src 'self' https://s3.tradingview.com; \
         style-src 'self' 'unsafe-inline'; font-src 'self'; img-src 'self' data:; \
         connect-src 'self'; frame-src https://www.tradingview-widget.com \
         https://s.tradingview.com; form-action 'self'; base-uri 'none'; frame-ancestors {frames}"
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

/// Who is asking, and how they want to see it.
#[derive(Clone)]
pub struct Ctx {
    pub app: App,
    pub user: Option<User>,
    pub session: Option<String>,
    pub lang: Lang,
    pub ip: String,
    pub path: String,
    /// The path and query being viewed, to come back to.
    pub here: String,
    pub flash: Option<Flash>,
    pub wants_json: bool,
}

/// A message shown once, on the page that follows a form. It travels in a cookie as the key of its
/// text and the names that go into it.
#[derive(Clone, Debug, PartialEq)]
pub struct Flash {
    key: String,
    args: Map<String, Value>,
    pub bad: bool,
}

const FLASH: &str = "flash";

impl Flash {
    pub fn good<const N: usize>(key: &str, args: [(&str, Value); N]) -> Self {
        let args = args.into_iter().map(|(name, value)| (name.to_owned(), value)).collect();
        Self { key: key.to_owned(), args, bad: false }
    }

    pub fn bad<const N: usize>(key: &str, args: [(&str, Value); N]) -> Self {
        Self { bad: true, ..Self::good(key, args) }
    }

    pub fn text(&self, lang: Lang) -> Option<String> {
        let args: Vec<(&str, Arg)> = self
            .args
            .iter()
            .filter_map(|(name, value)| {
                let value = value.as_i64().map(Arg::from).or_else(|| value.as_str().map(Arg::from));
                Some((name.as_str(), value?))
            })
            .collect();
        lang.say(&self.key, &args)
    }

    fn pack(&self) -> String {
        encode(&json!([self.key, self.args, self.bad]).to_string())
    }

    fn unpack(cookie: &str) -> Option<Self> {
        let text = percent_decode_str(cookie).decode_utf8().ok()?;
        let (key, args, bad) = serde_json::from_str(&text).ok()?;
        Some(Self { key, args, bad })
    }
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

impl Ctx {
    async fn read(parts: &mut Parts, app: &App, ip: String) -> Self {
        let headers = &parts.headers;
        let session = cookie(headers, "session").map(auth::fingerprint);
        let user = match session.clone() {
            None => None,
            Some(hash) => app.db.session_user(hash).await.unwrap_or_else(|error| {
                tracing::error!(%error, "can't read the session");
                None
            }),
        };
        let accept = |name| header_text(headers, name).unwrap_or("");
        let lang = user
            .as_ref()
            .map(|user| user.lang)
            .or_else(|| cookie(headers, "lang").and_then(Lang::parse))
            .or_else(|| Lang::from_accept(accept(&header::ACCEPT_LANGUAGE)))
            .unwrap_or(Lang::En);
        let path = parts.uri.path().to_owned();
        Self {
            session: user.is_some().then_some(session).flatten(),
            user,
            lang,
            ip,
            here: parts.uri.path_and_query().map_or_else(|| path.clone(), ToString::to_string),
            path,
            flash: cookie(headers, FLASH).and_then(Flash::unpack),
            wants_json: accept(&header::ACCEPT).starts_with("application/json"),
            app: app.clone(),
        }
    }

    pub fn t(&self, key: &'static str) -> &'static str {
        self.lang.t(key)
    }

    pub fn f(&self, key: &'static str, args: &[(&str, Arg)]) -> String {
        self.lang.f(key, args)
    }

    fn ask_to_sign_in(&self) -> Response {
        if self.wants_json {
            return problem(StatusCode::UNAUTHORIZED, "sign in first");
        }
        Redirect::to(&with_next("/sign-in", Some(&self.here))).into_response()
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

// ---- answers ----

pub struct AppError(DbError);

impl From<DbError> for AppError {
    fn from(error: DbError) -> Self {
        Self(error)
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        tracing::error!(error = %self.0);
        let text = "Something went wrong on the server. The details are in its log.";
        (StatusCode::INTERNAL_SERVER_ERROR, text).into_response()
    }
}

pub fn problem(status: StatusCode, message: &str) -> Response {
    (status, Json(json!({ "error": message }))).into_response()
}

const QUERY_SAFE: &AsciiSet = &NON_ALPHANUMERIC.remove(b'-').remove(b'.').remove(b'_').remove(b'/');

pub fn encode(text: &str) -> String {
    utf8_percent_encode(text, QUERY_SAFE).to_string()
}

/// A cookie that scripts can't read. With `ALLOW_EMBED` on it also has to work inside a frame,
/// which browsers only allow for partitioned `SameSite=None` cookies.
pub fn set_cookie(app: &App, name: &str, value: &str, max_age: i64) -> String {
    let same_site = if app.config.allow_embed { "None; Partitioned" } else { "Lax" };
    let secure = if app.config.secure_cookies() { "; Secure" } else { "" };
    format!("{name}={value}; Path=/; Max-Age={max_age}; SameSite={same_site}{secure}; HttpOnly")
}

pub fn add_cookie(response: &mut Response, cookie: String) {
    if let Ok(cookie) = cookie.parse() {
        response.headers_mut().append(header::SET_COOKIE, cookie);
    }
}

/// Goes to one of the app's pages, or home when `to` isn't one, with a message to show there.
pub fn done(ctx: &Ctx, to: &str, flash: Flash) -> Response {
    go(ctx, &safe_next(to).unwrap_or_else(|| "/dashboard".into()), flash)
}

/// The same for an address that didn't come from the visitor.
pub fn go(ctx: &Ctx, to: &str, flash: Flash) -> Response {
    let mut response = Redirect::to(to).into_response();
    add_cookie(&mut response, set_cookie(&ctx.app, FLASH, &flash.pack(), 60));
    response
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn a_message_survives_its_cookie() {
        let flash = Flash::good(
            "NamedLists.addedTo",
            [("symbol", "AAPL".into()), ("list", "Żółty; “x”".into())],
        );
        let cookie = flash.pack();
        assert!(cookie.is_ascii() && !cookie.contains([';', ',', ' ', '"']), "{cookie}");
        assert_eq!(Flash::unpack(&cookie), Some(flash.clone()));
        assert_eq!(flash.text(Lang::En).unwrap(), "AAPL added to “Żółty; “x””");
        assert_eq!(Flash::good("No.such", []).text(Lang::En), None);
        assert_eq!(Flash::unpack("junk"), None);
    }
}
