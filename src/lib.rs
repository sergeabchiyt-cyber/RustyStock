//! RustyStock: a self-hosted market dashboard in a single binary.

pub mod ai;
pub mod auth;
pub mod cache;
pub mod config;
pub mod db;
pub mod format;
pub mod i18n;
pub mod jobs;
pub mod limiter;
pub mod lists;
pub mod mail;
pub mod market;
pub mod markets;
pub mod messages;
pub mod metrics;
pub mod next_path;
pub mod numbers;
pub mod sma;
pub mod symbols;
pub mod tickers;
pub mod ta;
pub mod treemap;
pub mod web;

use std::{sync::Arc, time::Duration};

pub struct AppState {
    pub config: config::Config,
    pub db: db::Db,
    pub market: market::Market,
    pub mailer: Option<mail::Mailer>,
    pub ai: Option<ai::AiClient>,
    pub limiter: limiter::Limiter,
    /// For the OAuth providers.
    pub http: reqwest::Client,
}

impl AppState {
    pub fn new(config: config::Config, db: db::Db) -> Result<Arc<Self>, mail::MailError> {
        Ok(Arc::new(Self {
            market: market::Market::new(&config),
            mailer: config.smtp.as_ref().map(mail::Mailer::new).transpose()?,
            ai: config.ai.as_ref().map(ai::AiClient::new),
            limiter: limiter::Limiter::default(),
            http: reqwest::Client::builder()
                .timeout(Duration::from_secs(10))
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .expect("HTTP client"),
            db,
            config,
        }))
    }
}
