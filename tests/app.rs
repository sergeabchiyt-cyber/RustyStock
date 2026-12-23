//! Runs the whole app against stand-ins for Yahoo, GitHub and an SMTP server.

use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::StatusCode,
    routing::{get, post},
};
use reqwest::{Client, Response, redirect::Policy};
use rustystock::{
    AppState,
    config::{Config, OAuthClient, Smtp, SmtpTls, Upstreams},
    db::Db,
    jobs, web,
};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    net::SocketAddr,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    net::TcpListener,
};

const DAY: i64 = 86_400;

/// Prices the stand-in market reports. Symbols that aren't here don't exist.
type Prices = Arc<Mutex<HashMap<String, f64>>>;
type Inbox = Arc<Mutex<Vec<String>>>;

struct World {
    base: String,
    app: Arc<AppState>,
    prices: Prices,
    inbox: Inbox,
}

async fn listen(router: Router) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    format!("http://{address}")
}

fn daily_closes(price: f64) -> (Vec<i64>, Vec<f64>) {
    let today = rustystock::db::now() / DAY * DAY;
    let days = 250;
    (0..days)
        .map(|i| (today - (days - 1 - i) * DAY, price * (0.9 + 0.1 * i as f64 / days as f64)))
        .unzip()
}

fn market(prices: Prices) -> Router {
    async fn quotes(
        State(prices): State<Prices>,
        Query(query): Query<HashMap<String, String>>,
    ) -> Result<Json<Value>, StatusCode> {
        if query.get("crumb").map(String::as_str) != Some("crumb") {
            return Err(StatusCode::UNAUTHORIZED);
        }
        let prices = prices.lock().unwrap();
        let rows: Vec<Value> = query["symbols"]
            .split(',')
            .filter_map(|symbol| {
                let price = prices.get(symbol)?;
                Some(json!({
                    "symbol": symbol, "longName": format!("{symbol} <Test> & Co"), "currency": "USD",
                    "quoteType": "EQUITY", "regularMarketPrice": price, "regularMarketChange": 1.0,
                    "regularMarketChangePercent": 1.5, "marketCap": 5e11, "marketState": "REGULAR",
                    "regularMarketTime": rustystock::db::now(), "priceHint": 2,
                    "exchangeTimezoneName": "America/New_York", "fullExchangeName": "NasdaqGS",
                }))
            })
            .collect();
        Ok(Json(json!({"quoteResponse": {"result": rows}})))
    }

    async fn chart(
        State(prices): State<Prices>,
        Path(symbol): Path<String>,
    ) -> Result<Json<Value>, StatusCode> {
        let price = *prices.lock().unwrap().get(&symbol).ok_or(StatusCode::NOT_FOUND)?;
        let (times, closes) = daily_closes(price);
        Ok(Json(json!({"chart": {"result": [{
            "meta": {"symbol": symbol, "currency": "USD", "exchangeTimezoneName": "UTC", "priceHint": 2},
            "timestamp": times,
            "indicators": {"quote": [{"open": closes, "high": closes, "low": closes,
                "close": closes, "volume": vec![1000; times.len()]}]},
        }]}})))
    }

    async fn spark(
        State(prices): State<Prices>,
        Query(query): Query<HashMap<String, String>>,
    ) -> Json<Value> {
        let prices = prices.lock().unwrap();
        let rows: Vec<Value> = query["symbols"]
            .split(',')
            .filter_map(|symbol| {
                let price = prices.get(symbol)?;
                Some(json!({"symbol": symbol, "response": [{
                    "meta": {"symbol": symbol, "regularMarketPrice": price,
                        "chartPreviousClose": price / 1.1, "exchangeTimezoneName": "UTC"},
                    "timestamp": [0, DAY],
                    "indicators": {"quote": [{"close": [price / 1.05, price]}]},
                }]}))
            })
            .collect();
        Json(json!({"spark": {"result": rows}}))
    }

    async fn search() -> Json<Value> {
        Json(json!({
            "quotes": [{"symbol": "AAPL", "longname": "Apple <Test>", "exchDisp": "NASDAQ",
                "quoteType": "EQUITY", "isYahooFinance": true}],
            "news": [{"title": "A <script>headline</script>", "publisher": "Paper",
                "link": "https://news.example/1", "providerPublishTime": rustystock::db::now() - 600,
                "relatedTickers": ["AAPL"]}],
        }))
    }

    Router::new()
        .route("/v1/test/getcrumb", get(async || "crumb"))
        .route("/v7/finance/quote", get(quotes))
        .route("/v8/finance/chart/{symbol}", get(chart))
        .route("/v7/finance/spark", get(spark))
        .route("/v1/finance/search", get(search))
        .route(
            "/v10/finance/quoteSummary/{symbol}",
            get(async || Json(json!({"quoteSummary": {"result": [{}]}}))),
        )
        .fallback(async || StatusCode::NOT_FOUND)
        .with_state(prices)
}

fn github() -> Router {
    async fn token(body: String) -> Json<Value> {
        // GitHub only gives out a token when the PKCE secret comes along.
        let complete = body.contains("code=good") && body.contains("code_verifier=");
        Json(if complete { json!({"access_token": "t"}) } else { json!({"error": "bad"}) })
    }
    Router::new()
        .route("/login/oauth/access_token", post(token))
        .route("/user", get(async || Json(json!({"id": 7, "login": "octo", "name": "Octo"}))))
        .route(
            "/user/emails",
            get(async || {
                Json(json!([
                    {"email": "wrong@example.com", "primary": false, "verified": true},
                    {"email": "octo@example.com", "primary": true, "verified": true},
                ]))
            }),
        )
}

/// Accepts every message and keeps it, decoded enough to search.
async fn smtp(inbox: Inbox) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            let inbox = inbox.clone();
            tokio::spawn(async move {
                let (read, mut write) = stream.into_split();
                let mut lines = BufReader::new(read).lines();
                write.write_all(b"220 test\r\n").await.unwrap();
                while let Ok(Some(line)) = lines.next_line().await {
                    let answer: &[u8] = match line.get(..4).unwrap_or("") {
                        "EHLO" => b"250 test\r\n",
                        "DATA" => {
                            write.write_all(b"354 go\r\n").await.unwrap();
                            let mut message = String::new();
                            while let Ok(Some(line)) = lines.next_line().await {
                                if line == "." {
                                    break;
                                }
                                // Undo the line folding of quoted-printable.
                                match line.strip_suffix('=') {
                                    Some(part) => message.push_str(part),
                                    None => {
                                        message.push_str(&line);
                                        message.push('\n');
                                    }
                                }
                            }
                            inbox.lock().unwrap().push(message.replace("=3D", "="));
                            b"250 ok\r\n"
                        }
                        "QUIT" => return,
                        _ => b"250 ok\r\n",
                    };
                    write.write_all(answer).await.unwrap();
                }
            });
        }
    });
    port
}

async fn world(change: impl FnOnce(&mut Config)) -> World {
    let prices = Prices::default();
    prices.lock().unwrap().extend([
        ("AAPL".into(), 100.0),
        ("SAP.DE".into(), 200.0),
        ("^GSPC".into(), 7000.0),
    ]);
    let yahoo = listen(market(prices.clone())).await;
    let github = listen(github()).await;
    let inbox = Inbox::default();

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let mut config = Config {
        base_url: base.clone(),
        quote_ttl: Duration::ZERO,
        github: Some(OAuthClient { id: "id".into(), secret: "secret".into() }),
        smtp: Some(Smtp {
            host: "127.0.0.1".into(),
            port: smtp(inbox.clone()).await,
            user: None,
            password: None,
            from: "app@example.com".into(),
            tls: SmtpTls::None,
        }),
        upstreams: Upstreams {
            yahoo: yahoo.clone(),
            yahoo_cookie: yahoo,
            github: github.clone(),
            github_api: github,
            sec: "http://127.0.0.1:1".into(),
            ..Upstreams::default()
        },
        ..Config::default()
    };
    change(&mut config);
    let app = AppState::new(config, Db::in_memory().unwrap()).unwrap();
    let router = web::router(app.clone()).into_make_service_with_connect_info::<SocketAddr>();
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    World { base, app, prices, inbox }
}

impl World {
    fn browser(&self) -> Browser {
        let client = Client::builder().cookie_store(true).redirect(Policy::none()).build().unwrap();
        Browser { client, base: self.base.clone() }
    }

    async fn member(&self, email: &str) -> Browser {
        let browser = self.browser();
        let form = [("name", "Rana"), ("email", email), ("password", "correct horse")];
        let response = browser.post("/sign-up", &form).await;
        assert_eq!(response.status(), 303);
        browser
    }

    /// Emails go out in the background, so give them a moment.
    async fn mail_with(&self, words: &str) -> String {
        for _ in 0..100 {
            let found = self.inbox.lock().unwrap().iter().find(|m| m.contains(words)).cloned();
            if let Some(message) = found {
                return message;
            }
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
        panic!("no email with {words:?} in {:?}", self.inbox.lock().unwrap());
    }
}

struct Browser {
    client: Client,
    base: String,
}

impl Browser {
    async fn get(&self, path: &str) -> Response {
        self.client.get(format!("{}{path}", self.base)).send().await.unwrap()
    }

    async fn page(&self, path: &str) -> String {
        let response = self.get(path).await;
        assert_eq!(response.status(), 200, "{path}");
        response.text().await.unwrap()
    }

    async fn post(&self, path: &str, form: &[(&str, &str)]) -> Response {
        self.client
            .post(format!("{}{path}", self.base))
            .header("sec-fetch-site", "same-origin")
            .form(form)
            .send()
            .await
            .unwrap()
    }

    /// Posts a form and returns where it leads.
    async fn go(&self, path: &str, form: &[(&str, &str)]) -> String {
        let response = self.post(path, form).await;
        assert_eq!(response.status(), 303, "{path}");
        location(&response)
    }
}

fn location(response: &Response) -> String {
    response.headers()["location"].to_str().unwrap().to_owned()
}

#[tokio::test]
async fn public_pages_work_without_an_account() {
    let world = world(|_| {}).await;
    let browser = world.browser();
    for path in [
        "/",
        "/markets/us",
        "/companies",
        "/stocks/AAPL",
        "/sign-in",
        "/sign-up",
        "/api",
        "/forgot-password",
    ] {
        let page = browser.page(path).await;
        assert!(page.starts_with("<!DOCTYPE html>"), "{path}");
        assert!(
            !page.contains("<Test>") && !page.contains("<script>headline"),
            "unescaped text on {path}"
        );
    }
    assert_eq!(browser.get("/stocks/NOPE").await.status(), 404);
    assert_eq!(browser.get("/nowhere").await.status(), 404);
    assert_eq!(location(&browser.get("/watchlist").await), "/sign-in?next=/watchlist");
}

#[tokio::test]
async fn pages_forbid_inline_and_outside_code() {
    let world = world(|_| {}).await;
    let response = world.browser().get("/stocks/AAPL").await;
    let policy = response.headers()["content-security-policy"].to_str().unwrap().to_owned();
    assert!(policy.contains("default-src 'none'") && !policy.contains("unsafe"), "{policy}");
    let page = response.text().await.unwrap();
    // The policy would silently drop these.
    assert!(!page.contains(" style=") && !page.contains(" onclick="));
}

#[tokio::test]
async fn pages_follow_the_browser_language() {
    let world = world(|_| {}).await;
    for (header, expected) in
        [("ar-LB", "lang=\"ar\" dir=\"rtl\""), ("pl", "lang=\"pl\" dir=\"ltr\"")]
    {
        let request = world.browser().client.get(&world.base).header("accept-language", header);
        let page = request.send().await.unwrap().text().await.unwrap();
        assert!(page.contains(expected), "{header}");
    }
}

#[tokio::test]
async fn signing_up_in_and_out() {
    let world = world(|_| {}).await;
    let browser = world.member("Rana@Example.com").await;
    assert!(browser.page("/account").await.contains("rana@example.com"));
    world.mail_with("Welcome to RustyStock").await;

    // The same address again, in another case.
    let again = [("name", "X"), ("email", "RANA@example.com"), ("password", "something else")];
    assert_eq!(world.browser().post("/sign-up", &again).await.status(), 422);

    browser.go("/sign-out", &[]).await;
    assert_eq!(browser.get("/account").await.status(), 303);

    let wrong = [("email", "rana@example.com"), ("password", "wrong horse")];
    assert_eq!(browser.post("/sign-in", &wrong).await.status(), 422);
    let right =
        [("email", "rana@example.com"), ("password", "correct horse"), ("next", "//evil.example")];
    assert_eq!(browser.go("/sign-in", &right).await, "/markets");
    assert_eq!(browser.get("/account").await.status(), 200);
}

#[tokio::test]
async fn guessing_passwords_is_cut_short() {
    let world = world(|_| {}).await;
    world.member("rana@example.com").await;
    let browser = world.browser();
    let wrong = [("email", "rana@example.com"), ("password", "wrong horse")];
    let mut last = String::new();
    for _ in 0..12 {
        last = browser.post("/sign-in", &wrong).await.text().await.unwrap();
    }
    assert!(last.contains("Too many tries"));
}

#[tokio::test]
async fn other_sites_cannot_post_forms() {
    let world = world(|_| {}).await;
    let browser = world.member("rana@example.com").await;
    let response = browser
        .client
        .post(format!("{}/account/delete", world.base))
        .header("sec-fetch-site", "cross-site")
        .form(&[("confirm", "rana@example.com")])
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 403);
    assert_eq!(browser.get("/account").await.status(), 200);
}

#[tokio::test]
async fn resetting_a_password_signs_out_other_devices() {
    let world = world(|_| {}).await;
    let old = world.member("rana@example.com").await;
    let browser = world.browser();
    let unknown = browser.post("/forgot-password", &[("email", "nobody@example.com")]).await;
    let known = browser.post("/forgot-password", &[("email", "rana@example.com")]).await;
    assert_eq!(unknown.text().await.unwrap(), known.text().await.unwrap());

    let message = world.mail_with("/reset-password?token=").await;
    let (_, rest) = message.split_once("/reset-password?token=").unwrap();
    let token: String =
        rest.chars().take_while(|c| c.is_ascii_alphanumeric() || "-_".contains(*c)).collect();
    let form = [("token", token.as_str()), ("password", "brand new horse")];
    assert_eq!(browser.go("/reset-password", &form).await, "/markets?m=password");
    assert_eq!(browser.get("/account").await.status(), 200);
    assert_eq!(old.get("/account").await.status(), 303);
    // The link is spent.
    assert!(
        world
            .browser()
            .post("/reset-password", &form)
            .await
            .text()
            .await
            .unwrap()
            .contains("expired")
    );
}

#[tokio::test]
async fn github_sign_in_needs_our_own_state() {
    let world = world(|_| {}).await;
    let browser = world.browser();
    let start = location(&browser.get("/auth/github?next=/alerts").await);
    let state = reqwest::Url::parse(&start).unwrap();
    let state = state.query_pairs().find(|(k, _)| k == "state").unwrap().1.into_owned();

    let forged =
        world.browser().get(&format!("/auth/github/callback?code=good&state={state}")).await;
    assert_eq!(location(&forged), "/sign-in?m=oauth");

    let done = browser.get(&format!("/auth/github/callback?code=good&state={state}")).await;
    assert_eq!(location(&done), "/alerts");
    assert!(browser.page("/account").await.contains("octo@example.com"));
}

#[tokio::test]
async fn lists_hold_what_you_put_on_them() {
    let world = world(|_| {}).await;
    let browser = world.member("rana@example.com").await;
    assert_eq!(
        browser.go("/items/add", &[("symbol", " aapl "), ("next", "/watchlist")]).await,
        "/watchlist?m=added"
    );
    assert!(browser.page("/watchlist").await.contains("/stocks/AAPL"));
    assert_eq!(
        browser.go("/items/add", &[("symbol", "NOPE"), ("next", "/watchlist")]).await,
        "/watchlist?m=unknown"
    );

    let list = browser.go("/lists", &[("name", "Mine")]).await;
    let id = list.split("list=").nth(1).unwrap().split('&').next().unwrap().to_owned();
    browser.go("/items/add", &[("symbol", "SAP.DE"), ("list", &id)]).await;
    assert!(browser.page(&format!("/watchlist?list={id}")).await.contains("/stocks/SAP.DE"));

    // Another member can't touch it.
    let other = world.member("other@example.com").await;
    other.post(&format!("/lists/{id}/delete"), &[]).await;
    other.post("/items/add", &[("symbol", "AAPL"), ("list", &id)]).await;
    other.post(&format!("/lists/{id}/rename"), &[("name", "Theirs")]).await;
    let page = browser.page(&format!("/watchlist?list={id}")).await;
    assert!(page.contains("Mine") && page.contains("/stocks/SAP.DE") && !page.contains("Theirs"));
}

#[tokio::test]
async fn a_price_alert_goes_off_once_and_sends_an_email() {
    let world = world(|_| {}).await;
    let browser = world.member("rana@example.com").await;
    let too_low = [("symbol", "AAPL"), ("kind", "above"), ("target", "90")];
    assert_eq!(browser.post("/alerts", &too_low).await.status(), 422);
    let form = [("symbol", "AAPL"), ("kind", "above"), ("target", "110"), ("next", "/alerts")];
    assert_eq!(browser.go("/alerts", &form).await, "/alerts?m=alert");

    assert_eq!(jobs::check_alerts(&world.app).await.unwrap(), 0);
    world.prices.lock().unwrap().insert("AAPL".into(), 111.5);
    assert_eq!(jobs::check_alerts(&world.app).await.unwrap(), 1);
    assert_eq!(jobs::check_alerts(&world.app).await.unwrap(), 0);

    let message = world.mail_with("Subject: AAPL: Rises to 110.00").await;
    assert!(message.contains("111.50 USD") && !message.contains("<Test>\n"));
    assert!(browser.page("/alerts").await.contains("111.50"));
}

#[tokio::test]
async fn the_digest_can_be_stopped_from_the_email() {
    let world = world(|_| {}).await;
    let browser = world.member("rana@example.com").await;
    browser.go("/items/add", &[("symbol", "AAPL")]).await;
    let profile = [("name", "Rana"), ("lang", "en"), ("digest", "1")];
    browser.go("/account", &profile).await;
    let readers = world.app.db.digest_readers().await.unwrap();
    assert_eq!(readers.len(), 1);

    jobs::send_digest(&world.app, &readers[0]).await.unwrap();
    let message = world.mail_with("Your week in the markets").await;
    assert!(message.contains("AAPL  +10.00%"), "{message}");
    assert!(message.contains("List-Unsubscribe-Post: List-Unsubscribe=One-Click"));

    // Mail apps post without cookies, from their own servers.
    let url = format!("{}/unsubscribe?token={}", world.base, readers[0].digest_token);
    let response =
        Client::new().post(url).form(&[("List-Unsubscribe", "One-Click")]).send().await.unwrap();
    assert_eq!(response.status(), 200);
    assert!(world.app.db.digest_readers().await.unwrap().is_empty());
}

#[tokio::test]
async fn deleting_an_account_removes_everything() {
    let world = world(|_| {}).await;
    let browser = world.member("rana@example.com").await;
    assert_eq!(
        browser.post("/account/delete", &[("confirm", "wrong@example.com")]).await.status(),
        422
    );
    browser.go("/account/delete", &[("confirm", "rana@example.com")]).await;
    assert_eq!(browser.get("/account").await.status(), 303);
    assert!(world.app.db.password_hash("rana@example.com".into()).await.unwrap().is_none());
}

#[tokio::test]
async fn the_api_answers_in_json() {
    let world = world(|_| {}).await;
    let browser = world.browser();
    let json = async |path: &str| -> Value { browser.get(path).await.json().await.unwrap() };
    let quotes = json("/api/quotes?symbols=AAPL,NOPE").await;
    assert_eq!(quotes["quotes"].as_array().unwrap().len(), 1);
    assert_eq!(quotes["quotes"][0]["price"], 100.0);
    assert_eq!(json("/api/search?q=apple").await["results"][0]["symbol"], "AAPL");

    let candles = json("/api/candles/AAPL?range=1y&indicators=sma20,macd").await;
    let bars = candles["t"].as_array().unwrap().len();
    assert_eq!(candles["indicators"]["sma20"].as_array().unwrap().len(), bars);
    assert_eq!(candles["indicators"]["macd"]["signal"].as_array().unwrap().len(), bars);
    assert_eq!(browser.get("/api/candles/NOPE").await.status(), 404);
    assert_eq!(browser.get("/api/candles/AAPL?range=9y").await.status(), 400);
}

#[tokio::test]
async fn a_private_server_shows_nothing_to_strangers() {
    let world = world(|config| {
        config.require_login = true;
        config.allow_signups = false;
    })
    .await;
    let browser = world.browser();
    for path in ["/markets/us", "/stocks/AAPL", "/companies"] {
        assert!(location(&browser.get(path).await).starts_with("/sign-in"), "{path}");
    }
    assert_eq!(browser.get("/api/quotes?symbols=AAPL").await.status(), 401);
    let form = [("name", "Rana"), ("email", "rana@example.com"), ("password", "correct horse")];
    assert_ne!(browser.post("/sign-up", &form).await.status(), 303);
    assert_eq!(browser.get("/healthz").await.status(), 200);
}

#[tokio::test]
async fn visitors_are_offered_the_license_and_the_source() {
    let world = world(|config| {
        config.require_login = true;
        config.source_url = Some("https://code.example/fork".into());
    })
    .await;
    let browser = world.browser();
    let page = browser.page("/sign-in").await;
    assert!(page.contains("href=\"/license\"") && page.contains("https://code.example/fork"));
    assert!(browser.page("/license").await.contains("GNU AFFERO GENERAL PUBLIC LICENSE"));
}

#[tokio::test]
async fn a_market_outage_shows_a_message() {
    let world = world(|config| config.upstreams.yahoo = "http://127.0.0.1:1".into()).await;
    let browser = world.browser();
    assert_eq!(browser.get("/stocks/AAPL").await.status(), 502);
    assert_eq!(browser.get("/").await.status(), 200);
    assert!(browser.get("/api/quotes?symbols=AAPL").await.status().is_server_error());
}
