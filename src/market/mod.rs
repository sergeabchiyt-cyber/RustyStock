//! Everything the pages know about companies and prices. This decides who is asked and how long
//! an answer is kept. Ported from OpenStock's `lib/actions/finnhub.actions.ts`,
//! `lib/actions/market.actions.ts` and `lib/market-data.ts`, with Yahoo standing in for Finnhub.

pub mod adanos;
pub mod alphai;
pub mod edgar;
pub mod finnhub;
mod yahoo;

pub use finnhub::{Article, Hit};

use crate::{
    cache::Cache,
    config::{Config, DataMode},
    markets::{has_company_data, has_finnhub_quotes},
    messages::Lang,
    metrics::{Metric, Ratios, dollar_cap, ratios},
    symbols::{to_yahoo, yahoo_history},
    tickers,
};
use chrono::NaiveDate;
use futures_util::future::join_all;
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

const MINUTE: Duration = Duration::from_secs(60);
const HOUR: Duration = Duration::from_secs(3600);
const DAY: Duration = Duration::from_secs(86_400);

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("HTTP {0}")]
    Status(u16),
    #[error("nothing usable in the answer")]
    Empty,
    // The address is left out: it can hold a search somebody typed.
    #[error("{}", .0.to_string())]
    Http(reqwest::Error),
}

impl From<reqwest::Error> for Error {
    fn from(error: reqwest::Error) -> Self {
        Self::Http(error.without_url())
    }
}

fn http_client(timeout: Duration) -> reqwest::Client {
    reqwest::Client::builder()
        .cookie_store(true)
        .timeout(timeout)
        .build()
        .expect("the TLS setup is fixed at compile time")
}

fn encode(text: &str) -> String {
    use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
    const KEEP: &AsciiSet = &NON_ALPHANUMERIC.remove(b'-').remove(b'.').remove(b'_');
    utf8_percent_encode(text, KEEP).to_string()
}

/// Finnhub's shape and names, which `/api/quotes` passes on.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Quote {
    #[serde(rename = "c")]
    pub price: f64,
    #[serde(rename = "d")]
    pub change: Option<f64>,
    #[serde(rename = "dp")]
    pub percent: Option<f64>,
    #[serde(rename = "h")]
    pub high: Option<f64>,
    #[serde(rename = "l")]
    pub low: Option<f64>,
    #[serde(rename = "o")]
    pub open: Option<f64>,
    #[serde(rename = "pc")]
    pub previous_close: Option<f64>,
    /// When it last traded, in Unix seconds.
    #[serde(rename = "t")]
    pub time: Option<i64>,
}

/// A Tadawul or Warsaw quote, about 15 minutes old.
#[derive(Debug, Clone, PartialEq)]
pub struct Daily {
    pub price: f64,
    pub change: f64,
    pub percent: f64,
    pub currency: String,
    pub name: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Company {
    pub name: Option<String>,
    pub exchange: Option<String>,
    pub industry: Option<String>,
    pub logo: Option<String>,
    /// False for funds and coins, which have none of the figures below.
    pub is_company: bool,
    /// In dollars.
    pub market_cap: Option<f64>,
    pub ratios: Ratios,
    pub next_earnings: Option<NaiveDate>,
}

/// One listing's figures, for the desktop app.
#[derive(Debug, Clone, PartialEq)]
pub struct Listing {
    pub symbol: String,
    pub name: String,
    pub price: f64,
    pub change: f64,
    pub percent: f64,
    pub currency: String,
    pub market_cap: Option<f64>,
    pub open: Option<f64>,
    pub high: Option<f64>,
    pub low: Option<f64>,
    pub previous: Option<f64>,
    pub volume: Option<f64>,
    pub year_high: Option<f64>,
    pub year_low: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bar {
    pub time: i64,
    pub open: f64,
    pub high: f64,
    pub low: f64,
    pub close: f64,
    pub volume: f64,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Bars {
    pub bars: Vec<Bar>,
    /// Seconds between the exchange's clock and UTC.
    pub offset: i64,
}

/// One row of the watchlist.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub symbol: String,
    pub name: Option<String>,
    pub price: Option<f64>,
    pub change: Option<f64>,
    pub percent: Option<f64>,
    pub currency: String,
    pub market_cap: Option<f64>,
}

type Closes = Option<Arc<(Vec<f64>, f64)>>;
type Listings = Arc<HashMap<String, &'static str>>;

pub struct Market {
    finnhub: Option<Arc<finnhub::Finnhub>>,
    yahoo: Arc<yahoo::Yahoo>,
    edgar: Option<Arc<edgar::Edgar>>,
    adanos: Option<Arc<adanos::Adanos>>,
    alphai: Option<Arc<alphai::Alphai>>,
    quote_ttl: Duration,
    quotes: Cache<Quote>,
    /// Without Finnhub, prices come from Yahoo many at a time.
    batch: Mutex<HashMap<String, (Instant, Quote)>>,
    batch_fetch: tokio::sync::Mutex<()>,
    daily: Cache<Daily>,
    closes: Cache<Closes>,
    profiles: Cache<finnhub::Profile>,
    metrics: Cache<Metric>,
    earnings: Cache<Option<String>>,
    companies: Cache<Company>,
    listings: Cache<Listings>,
    exchanges: Cache<Option<&'static str>>,
    news: Cache<Arc<Vec<Article>>>,
    searches: Cache<Arc<Vec<Hit>>>,
    facts: Cache<edgar::Company>,
    insights: Cache<Option<adanos::Insight>>,
    stories: Cache<Option<Arc<Vec<alphai::Story>>>>,
}

impl Market {
    pub fn new(config: &Config) -> Self {
        let up = &config.upstreams;
        Self {
            finnhub: (!config.finnhub_keys.is_empty())
                .then(|| Arc::new(finnhub::Finnhub::new(&up.finnhub, &config.finnhub_keys))),
            yahoo: Arc::new(yahoo::Yahoo::new(up)),
            edgar: config
                .sec_contact
                .as_deref()
                .map(|contact| Arc::new(edgar::Edgar::new(&up.sec, contact))),
            adanos: config
                .adanos_key
                .as_deref()
                .map(|key| Arc::new(adanos::Adanos::new(&up.adanos, key))),
            alphai: config
                .alphai_key
                .as_deref()
                .map(|key| Arc::new(alphai::Alphai::new(&up.alphai, key))),
            quote_ttl: match config.data_mode {
                DataMode::Realtime => Duration::from_secs(15),
                DataMode::Cached => HOUR,
            },
            quotes: Cache::new("Finnhub", 1000, MINUTE),
            batch: Mutex::default(),
            batch_fetch: tokio::sync::Mutex::default(),
            daily: Cache::new("Yahoo Finance", 500, MINUTE),
            closes: Cache::new("Yahoo Finance", 500, MINUTE),
            profiles: Cache::new("Finnhub", 1000, MINUTE),
            metrics: Cache::new("Finnhub", 1000, MINUTE),
            earnings: Cache::new("Finnhub", 1000, MINUTE),
            companies: Cache::new("Yahoo Finance", 1000, MINUTE),
            listings: Cache::new("Finnhub", 1, MINUTE),
            exchanges: Cache::new("Yahoo Finance", 1000, MINUTE),
            news: Cache::new("News", 500, MINUTE),
            searches: Cache::new("Search", 1000, MINUTE),
            facts: Cache::new("SEC EDGAR", 1000, 10 * MINUTE),
            insights: Cache::new("Adanos", 1000, 5 * MINUTE),
            stories: Cache::new("AlphAI", 500, 10 * MINUTE),
        }
    }

    /// Whether US prices come from Finnhub. Without a key Yahoo stands in.
    pub async fn board(&self, symbols: &[String]) -> Result<Vec<Listing>, Error> {
        self.yahoo.board(symbols).await
    }

    pub async fn bars(&self, symbol: &str, range: &str, interval: &str) -> Result<Bars, Error> {
        self.yahoo.bars(symbol, range, interval).await
    }

    pub async fn courses(&self, symbols: &[String]) -> Result<HashMap<String, Vec<f64>>, Error> {
        self.yahoo.courses(symbols).await
    }

    /// News for words of our own, such as a market's name.
    pub async fn news_about(&self, words: &str) -> Vec<Article> {
        self.yahoo.news(words, 12).await.unwrap_or_default()
    }

    pub fn has_finnhub(&self) -> bool {
        self.finnhub.is_some()
    }

    // ---- prices ----

    async fn yahoo_quotes(&self, symbols: &[String], max_age: Duration) -> HashMap<String, Quote> {
        let cached = |max_age: Duration| -> HashMap<String, Quote> {
            let batch = self.batch.lock().expect("quotes lock");
            let known = symbols.iter().filter_map(|s| Some((s, batch.get(s)?)));
            known
                .filter(|(_, (at, _))| at.elapsed() < max_age)
                .map(|(symbol, (_, quote))| (symbol.clone(), quote.clone()))
                .collect()
        };
        if cached(max_age).len() == symbols.len() {
            return cached(max_age);
        }
        let _guard = self.batch_fetch.lock().await;
        let mut found = cached(max_age);
        let missing: Vec<String> =
            symbols.iter().filter(|symbol| !found.contains_key(*symbol)).cloned().collect();
        if missing.is_empty() {
            return found;
        }
        match self.yahoo.quotes(&missing).await {
            Ok(quotes) => {
                let mut batch = self.batch.lock().expect("quotes lock");
                if batch.len() > 5000 {
                    batch.retain(|_, (at, _)| at.elapsed() < HOUR);
                }
                for (symbol, quote) in quotes {
                    batch.insert(symbol.clone(), (Instant::now(), quote.clone()));
                    found.insert(symbol, quote);
                }
                found
            }
            Err(error) => {
                tracing::warn!(%error, "Yahoo Finance didn't answer");
                cached(DAY)
            }
        }
    }

    /// Prices to show, shared by everyone looking at the same symbols. Only US listings and
    /// Binance pairs have one.
    pub async fn quotes(&self, symbols: &[String]) -> HashMap<String, Quote> {
        let wanted: Vec<String> =
            symbols.iter().filter(|symbol| has_finnhub_quotes(symbol)).cloned().collect();
        let Some(finnhub) = &self.finnhub else {
            return self.yahoo_quotes(&wanted, self.quote_ttl).await;
        };
        let found = join_all(wanted.iter().map(|symbol| {
            let (finnhub, name) = (finnhub.clone(), symbol.clone());
            let fetch = async move { finnhub.quote(&name).await };
            self.quotes.get(symbol, self.quote_ttl, fetch)
        }))
        .await;
        priced(wanted, found)
    }

    pub async fn quote(&self, symbol: &str) -> Option<Quote> {
        self.quotes(&[symbol.to_owned()]).await.remove(symbol)
    }

    /// Prices asked for right now, for the alert checker.
    pub async fn current_quotes(&self, symbols: &[String]) -> HashMap<String, Quote> {
        let Some(finnhub) = &self.finnhub else {
            return self.yahoo_quotes(symbols, Duration::from_secs(5)).await;
        };
        let found = join_all(symbols.iter().map(|symbol| async move {
            let answer = finnhub.quote(symbol).await;
            answer.inspect_err(|error| tracing::warn!(%error, %symbol, "no quote")).ok()
        }))
        .await;
        priced(symbols.to_vec(), found)
    }

    /// Tadawul and Warsaw quotes, keyed by the symbol passed in.
    pub async fn daily(&self, symbols: &[String]) -> HashMap<String, Daily> {
        let ttl = self.quote_ttl.max(5 * MINUTE);
        let found = join_all(symbols.iter().map(|symbol| async move {
            let name = to_yahoo(symbol)?;
            let (yahoo, key) = (self.yahoo.clone(), name.clone());
            let fetch = async move { yahoo.daily(&name).await };
            Some((symbol.clone(), self.daily.get(&key, ttl, fetch).await?))
        }))
        .await;
        found.into_iter().flatten().collect()
    }

    /// A year of closes and the latest price. `Err` when Yahoo didn't answer, worth another try;
    /// `Ok(None)` when it has no history for the symbol.
    pub async fn closes(&self, symbol: &str) -> Result<Closes, ()> {
        let Some(name) = yahoo_history(symbol) else {
            return Ok(None);
        };
        let (yahoo, key) = (self.yahoo.clone(), name.clone());
        let fetch = async move { yahoo.closes(&name).await.map(|found| found.map(Arc::new)) };
        self.closes.get(&key, HOUR, fetch).await.ok_or(())
    }

    // ---- companies ----

    pub async fn profile(&self, symbol: &str) -> Option<finnhub::Profile> {
        let finnhub = self.finnhub.clone().filter(|_| has_company_data(symbol))?;
        let name = symbol.to_owned();
        self.profiles.get(symbol, DAY, async move { finnhub.profile(&name).await }).await
    }

    /// What the header of a stock page says. `price` is the one on screen.
    pub async fn company(&self, symbol: &str, price: Option<f64>) -> Company {
        if !has_company_data(symbol) {
            return Company::default();
        }
        let name = symbol.to_owned();
        let Some(finnhub) = self.finnhub.clone() else {
            let yahoo = self.yahoo.clone();
            let fetch = async move { yahoo.company(&name).await };
            let known = self.companies.get(symbol, HOUR, fetch).await;
            return known.unwrap_or(Company { is_company: true, ..Company::default() });
        };
        let (for_metric, for_earnings) = (finnhub.clone(), finnhub);
        let (metric_of, earnings_of) = (name.clone(), name);
        let (profile, metric, earnings) = tokio::join!(
            self.profile(symbol),
            self.metrics.get(symbol, HOUR, async move { for_metric.metric(&metric_of).await }),
            self.earnings
                .get(symbol, DAY, async move { for_earnings.next_earnings(&earnings_of).await }),
        );
        let known = profile.is_some();
        let profile = profile.unwrap_or_default();
        let filled = |text: Option<String>| text.filter(|text| !text.is_empty());
        let (country, currency) = (profile.country.as_deref(), profile.currency.as_deref());
        Company {
            market_cap: dollar_cap(
                country,
                profile.market_capitalization,
                profile.share_outstanding,
                price,
            )
            .map(|millions| millions * 1e6),
            ratios: ratios(&metric.unwrap_or_default(), price, country, currency),
            // Finnhub gives funds an empty profile.
            is_company: !known || profile.name.as_ref().is_some_and(|name| !name.is_empty()),
            name: filled(profile.name),
            exchange: filled(profile.exchange),
            industry: filled(profile.finnhub_industry),
            logo: None,
            next_earnings: earnings.flatten().and_then(|day| day.parse().ok()),
        }
    }

    /// Downloads the exchange of every US listing, so the first stock page doesn't wait for it.
    pub async fn us_listings(&self) -> Option<Listings> {
        let finnhub = self.finnhub.clone()?;
        let fetch = async move { finnhub.us_listings().await.map(Arc::new) };
        self.listings.get("us", DAY, fetch).await
    }

    /// The TradingView exchange of a US listing: NASDAQ for AAPL, AMEX for SPY.
    pub async fn exchange(&self, symbol: &str) -> Option<String> {
        if !has_company_data(symbol) {
            return None;
        }
        if let Some(ticker) = tickers::find(symbol).filter(|ticker| !ticker.exchange.is_empty()) {
            let name = ticker.exchange.to_uppercase();
            if ["NASDAQ", "NYSE"].contains(&name.as_str()) {
                return Some(name);
            }
        }
        if self.finnhub.is_some() {
            return self.us_listings().await?.get(symbol).map(|name| (*name).to_owned());
        }
        let (yahoo, name) = (self.yahoo.clone(), symbol.to_owned());
        let fetch = async move { yahoo.exchange(&name).await };
        self.exchanges.get(symbol, DAY, fetch).await?.map(str::to_owned)
    }

    pub async fn rows(&self, symbols: &[(String, String)]) -> Vec<Row> {
        let all: Vec<String> = symbols.iter().map(|(symbol, _)| symbol.clone()).collect();
        let from_yahoo: Vec<String> =
            all.iter().filter(|symbol| to_yahoo(symbol).is_some()).cloned().collect();
        let (quotes, daily) = tokio::join!(self.quotes(&all), self.daily(&from_yahoo));
        join_all(symbols.iter().map(|(symbol, saved)| {
            let (quotes, daily) = (&quotes, &daily);
            async move {
                let saved_name = Some(saved.clone()).filter(|name| name != symbol);
                if let Some(quote) = daily.get(symbol) {
                    return Row {
                        symbol: symbol.clone(),
                        name: Some(quote.name.clone()).filter(|n| !n.is_empty()).or(saved_name),
                        price: Some(quote.price),
                        change: Some(quote.change),
                        percent: Some(quote.percent),
                        currency: quote.currency.clone(),
                        market_cap: None,
                    };
                }
                let quote = quotes.get(symbol);
                let price = quote.map(|quote| quote.price);
                let (name, market_cap) = if self.finnhub.is_some() {
                    let profile = self.profile(symbol).await.unwrap_or_default();
                    let cap = dollar_cap(
                        profile.country.as_deref(),
                        profile.market_capitalization,
                        profile.share_outstanding,
                        price,
                    );
                    (profile.name.filter(|name| !name.is_empty()), cap.map(|cap| cap * 1e6))
                } else {
                    let company = self.company(symbol, price).await;
                    (company.name, company.market_cap)
                };
                Row {
                    symbol: symbol.clone(),
                    name: name.or(saved_name),
                    price,
                    change: quote.and_then(|quote| quote.change),
                    percent: quote.and_then(|quote| quote.percent),
                    // What US listings are quoted in, whatever the company reports in.
                    currency: "USD".into(),
                    market_cap,
                }
            }
        }))
        .await
    }

    // ---- news and search ----

    async fn articles(&self, symbol: Option<&str>) -> Vec<Article> {
        let key = symbol.unwrap_or("general");
        let ttl = if self.finnhub.is_some() { 5 * MINUTE } else { 15 * MINUTE };
        let name = symbol.map(str::to_owned);
        let found = match self.finnhub.clone() {
            Some(finnhub) => {
                let fetch = async move {
                    let articles = match name {
                        Some(symbol) => finnhub.company_news(&symbol).await,
                        None => finnhub.market_news().await,
                    };
                    articles.map(|mut articles| {
                        articles.retain(Article::complete);
                        articles.truncate(20);
                        Arc::new(articles)
                    })
                };
                self.news.get(key, ttl, fetch).await
            }
            None => {
                let yahoo = self.yahoo.clone();
                let query = name.map_or_else(
                    || "stock market today".to_owned(),
                    |symbol| yahoo_history(&symbol).unwrap_or(symbol),
                );
                let fetch = async move { yahoo.news(&query, 10).await.map(Arc::new) };
                self.news.get(key, ttl, fetch).await
            }
        };
        found.map(|articles| articles.to_vec()).unwrap_or_default()
    }

    /// Up to six stories about these companies, taking turns so one of them can't fill the list.
    /// The market's news when there are none.
    pub async fn news(&self, lang: Lang, symbols: &[String]) -> Vec<Article> {
        const MOST: usize = 6;
        let covered: Vec<&String> = symbols.iter().filter(|s| has_company_data(s)).collect();
        let found = join_all(covered.iter().map(|symbol| async move {
            let mut articles = self.articles(Some(symbol)).await;
            articles.iter_mut().for_each(|article| article.related.clone_from(symbol));
            articles
        }))
        .await;
        let mut picked = take_turns(found, MOST);
        let source = if picked.is_empty() {
            picked = take_turns(vec![self.articles(None).await], MOST);
            "NewsSources.marketNews"
        } else {
            picked.sort_by_key(|article| std::cmp::Reverse(article.datetime));
            "NewsSources.companyNews"
        };
        for article in &mut picked {
            if article.source.is_empty() {
                lang.t(source).clone_into(&mut article.source);
            }
        }
        picked
    }

    /// The week's stories for the digest.
    pub async fn market_news(&self, most: usize) -> Vec<Article> {
        take_turns(vec![self.articles(None).await], most)
    }

    pub async fn search(&self, query: &str) -> Vec<Hit> {
        let query = query.trim().to_lowercase();
        if query.is_empty() {
            return popular();
        }
        let asked = query.clone();
        let found = match self.finnhub.clone() {
            Some(finnhub) => {
                let fetch = async move { finnhub.search(&asked).await.map(Arc::new) };
                self.searches.get(&query, HOUR / 2, fetch).await
            }
            None => return self.search_everywhere(&query).await,
        };
        found.map(|hits| hits.to_vec()).unwrap_or_default()
    }

    /// Yahoo's search, which also knows coins and the markets outside the US.
    pub async fn search_everywhere(&self, query: &str) -> Vec<Hit> {
        let query = query.trim().to_lowercase();
        if query.is_empty() {
            return popular();
        }
        let (yahoo, asked) = (self.yahoo.clone(), query.clone());
        let fetch = async move { yahoo.search(&asked).await.map(Arc::new) };
        let found = self.searches.get(&format!("yahoo {query}"), HOUR / 2, fetch).await;
        found.map(|hits| hits.to_vec()).unwrap_or_default()
    }

    // ---- extras that need an account elsewhere ----

    /// Facts and report dates from the SEC. None when it didn't answer or no contact is set.
    pub async fn facts(&self, cik: &str) -> Option<edgar::Company> {
        let edgar = self.edgar.clone().filter(|_| !cik.is_empty())?;
        let number = cik.to_owned();
        self.facts.get(cik, 12 * HOUR, async move { edgar.company(&number).await }).await
    }

    pub fn has_facts(&self) -> bool {
        self.edgar.is_some()
    }

    pub fn has_sentiment(&self) -> bool {
        self.adanos.is_some()
    }

    pub async fn sentiment(&self, symbol: &str) -> Option<adanos::Sentiment> {
        let adanos = self.adanos.as_ref()?;
        let found = join_all(adanos::Source::ALL.map(|source| {
            let (adanos, name) = (adanos.clone(), symbol.to_owned());
            let key = format!("{} {symbol}", source.label());
            let fetch = async move { adanos.source(source, &name).await };
            async move { self.insights.get(&key, 5 * MINUTE, fetch).await }
        }))
        .await;
        adanos::combine(found.into_iter().flatten().flatten().collect())
    }

    pub fn has_stories(&self, symbol: &str) -> bool {
        self.alphai.is_some() && alphai::covers(symbol)
    }

    pub async fn stories(&self, symbol: &str) -> Option<Arc<Vec<alphai::Story>>> {
        let alphai = self.alphai.clone().filter(|_| alphai::covers(symbol))?;
        let name = symbol.to_owned();
        let fetch = async move { alphai.news(&name).await.map(|found| found.map(Arc::new)) };
        self.stories.get(symbol, HOUR, fetch).await.flatten()
    }
}

/// Finnhub answers a price of zero for a symbol it doesn't know.
fn priced(symbols: Vec<String>, quotes: Vec<Option<Quote>>) -> HashMap<String, Quote> {
    let pairs = symbols.into_iter().zip(quotes);
    pairs.filter_map(|(s, quote)| Some((s, quote.filter(|q| q.price > 0.0)?))).collect()
}

fn take_turns(lists: Vec<Vec<Article>>, most: usize) -> Vec<Article> {
    let mut seen = HashSet::new();
    let mut lists: Vec<_> = lists.into_iter().map(Vec::into_iter).collect();
    let mut picked = Vec::new();
    loop {
        let before = picked.len();
        for list in &mut lists {
            // The same story can be filed under two companies.
            if let Some(article) = list.by_ref().find(|article| seen.insert(article.url.clone())) {
                picked.push(article);
                if picked.len() == most {
                    return picked;
                }
            }
        }
        if picked.len() == before {
            return picked;
        }
    }
}

/// What the search shows before anything is typed. A fixed list, so opening it costs nothing.
pub fn popular() -> Vec<Hit> {
    [
        ("AAPL", "Apple Inc", "NASDAQ"),
        ("MSFT", "Microsoft Corp", "NASDAQ"),
        ("NVDA", "NVIDIA Corp", "NASDAQ"),
        ("GOOGL", "Alphabet Inc", "NASDAQ"),
        ("AMZN", "Amazon.com Inc", "NASDAQ"),
        ("META", "Meta Platforms Inc", "NASDAQ"),
        ("TSLA", "Tesla Inc", "NASDAQ"),
        ("NFLX", "Netflix Inc", "NASDAQ"),
        ("AMD", "Advanced Micro Devices Inc", "NASDAQ"),
        ("JPM", "JPMorgan Chase & Co", "NYSE"),
    ]
    .map(|(symbol, name, exchange)| Hit {
        symbol: symbol.into(),
        name: name.into(),
        exchange: exchange.into(),
        kind: "Common Stock".into(),
    })
    .to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn article(url: &str) -> Article {
        Article {
            id: 0,
            headline: url.into(),
            summary: String::new(),
            source: String::new(),
            url: url.into(),
            datetime: 0,
            related: String::new(),
        }
    }

    #[test]
    fn companies_take_turns_in_the_news() {
        let lists = vec![
            ["a1", "a2", "a3"].map(article).to_vec(),
            ["a1", "b1"].map(article).to_vec(),
            Vec::new(),
        ];
        let urls = |most| -> Vec<String> {
            take_turns(lists.clone(), most).into_iter().map(|a| a.url).collect()
        };
        assert_eq!(urls(6), ["a1", "b1", "a2", "a3"]);
        assert_eq!(urls(2), ["a1", "b1"]);
    }

    #[test]
    fn a_price_of_zero_is_no_price() {
        let quote = |price| Quote {
            price,
            change: None,
            percent: None,
            high: None,
            low: None,
            open: None,
            previous_close: None,
            time: None,
        };
        let found = priced(
            vec!["A".into(), "B".into(), "C".into()],
            vec![Some(quote(1.0)), Some(quote(0.0)), None],
        );
        assert_eq!(found.len(), 1);
    }
}
