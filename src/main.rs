use rustystock::{AppState, config::Config, db::Db, jobs, web};
use std::{
    io::{IsTerminal, stdin},
    net::SocketAddr,
    process::ExitCode,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const HELP: &str = "\
RustyStock: charts, watchlists and price alerts on your own server

Usage: rustystock [command]

Commands:
  serve        Start the server (the default)
  check        Test the settings, market data and email, then exit
  healthcheck  Exit with 0 if a server is answering on this machine
  help         Show this text

Settings are environment variables, or lines in a .env file.
.env.example lists all of them.
";

#[tokio::main]
async fn main() -> ExitCode {
    let _ = dotenvy::dotenv();
    let command = std::env::args().nth(1).unwrap_or_else(|| "serve".into());
    if matches!(command.as_str(), "help" | "--help" | "-h") {
        print!("{HELP}");
        return ExitCode::SUCCESS;
    }
    if matches!(command.as_str(), "--version" | "-V") {
        println!("rustystock {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }
    let log = tracing_subscriber::fmt().with_env_filter(
        tracing_subscriber::EnvFilter::try_from_default_env()
            .unwrap_or_else(|_| "rustystock=info,tower_http=warn".into()),
    );
    // The window Windows opens on a double-click can print color codes as text.
    if cfg!(windows) {
        log.with_ansi(false).init()
    } else {
        log.init()
    }
    let result = match Config::from_env() {
        Err(error) => Err(format!("bad setting: {error}")),
        Ok(config) => match command.as_str() {
            "serve" => serve(config).await,
            "check" => check(config).await,
            "healthcheck" => healthcheck(config.bind.port()).await,
            other => Err(format!("unknown command \"{other}\". Try: rustystock help")),
        },
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            // After a double-click, that window closes with the program and takes the message along.
            if cfg!(windows) && std::env::args().len() == 1 && stdin().is_terminal() {
                eprintln!("Press Enter to close.");
                let _ = stdin().read_line(&mut String::new());
            }
            ExitCode::FAILURE
        }
    }
}

fn state(config: Config) -> Result<std::sync::Arc<AppState>, String> {
    let db = Db::open(&config.database)
        .map_err(|e| format!("can't open {}: {e}", config.database.display()))?;
    AppState::new(config, db).map_err(|e| format!("bad setting: {e}"))
}

async fn serve(config: Config) -> Result<(), String> {
    let bind = config.bind;
    let app = state(config)?;
    let listener = tokio::net::TcpListener::bind(bind)
        .await
        .map_err(|e| format!("can't listen on {bind}: {e}"))?;
    tracing::info!("RustyStock is running at {} (listening on {bind})", app.config.base_url);
    if app.mailer.is_none() {
        tracing::info!("no SMTP_HOST set: alerts show in the app, and reset links are logged here");
    }
    if app.config.source_url.is_none() {
        tracing::info!(
            "no SOURCE_URL set: if you changed RustyStock, the AGPL asks you to offer visitors your source"
        );
    }
    jobs::start(&app);
    axum::serve(listener, web::router(app).into_make_service_with_connect_info::<SocketAddr>())
        .with_graceful_shutdown(shutdown())
        .await
        .map_err(|e| e.to_string())
}

async fn shutdown() {
    let interrupt = async { drop(tokio::signal::ctrl_c().await) };
    #[cfg(unix)]
    let terminate = async {
        use tokio::signal::unix::{SignalKind, signal};
        match signal(SignalKind::terminate()) {
            Ok(mut stream) => drop(stream.recv().await),
            Err(_) => std::future::pending().await,
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! { () = interrupt => {}, () = terminate => {} }
    tracing::info!("shutting down");
}

async fn check(config: Config) -> Result<(), String> {
    println!("ok    settings");
    let app = state(config)?;
    println!("ok    database at {}", app.config.database.display());
    let mut failed = false;
    let mut report = |what: &str, result: Result<String, String>| match result {
        Ok(detail) => println!("ok    {what}: {detail}"),
        Err(error) => {
            failed = true;
            println!("FAIL  {what}: {error}");
        }
    };
    let source = if app.market.has_finnhub() { "Finnhub" } else { "Yahoo Finance" };
    let quote = app.market.quote("AAPL").await;
    report(
        "market data",
        quote
            .map(|quote| format!("AAPL is at ${:.2}, from {source}", quote.price))
            .ok_or_else(|| format!("{source} has no price for AAPL")),
    );
    match &app.mailer {
        None => println!("skip  email: SMTP_HOST isn't set"),
        Some(mailer) => report(
            "email",
            match mailer.test().await {
                Ok(true) => Ok("the server accepted the sign-in".into()),
                Ok(false) => Err("the server didn't answer".into()),
                Err(error) => Err(error.to_string()),
            },
        ),
    }
    match &app.ai {
        None => println!("skip  written emails: no AI key is set, so they use the standard text"),
        Some(ai) => report("written emails", ai.write("Reply with the word hello.").await),
    }
    if failed { Err("some checks failed".into()) } else { Ok(()) }
}

/// Used by the container image, which has no shell or curl.
async fn healthcheck(port: u16) -> Result<(), String> {
    let probe = async {
        let mut stream = tokio::net::TcpStream::connect(("127.0.0.1", port)).await?;
        stream
            .write_all(b"GET /healthz HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
            .await?;
        let mut head = [0u8; 12];
        stream.read_exact(&mut head).await?;
        Ok::<_, std::io::Error>(head == *b"HTTP/1.1 200")
    };
    match tokio::time::timeout(std::time::Duration::from_secs(3), probe).await {
        Ok(Ok(true)) => Ok(()),
        Ok(Ok(false)) => Err("the server answered, but not with 200".into()),
        Ok(Err(error)) => Err(error.to_string()),
        Err(_) => Err("no answer in 3 seconds".into()),
    }
}
