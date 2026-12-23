//! Checks against the real services: `cargo test --test live -- --ignored`

use rustystock::{
    config::Config,
    market::Market,
    markets,
    messages::Lang,
    symbols::{to_yahoo, yahoo_history},
};
use std::collections::BTreeSet;

fn market() -> Market {
    Market::new(&Config { sec_contact: Some("admin@example.com".into()), ..Config::default() })
}

#[tokio::test]
#[ignore = "needs the network"]
async fn yahoo_prices_what_finnhub_would() {
    let market = market();
    let symbols: Vec<String> = ["AAPL", "BRK.B", "SPY", "BINANCE:BTCUSDT"].map(Into::into).to_vec();
    let quotes = market.quotes(&symbols).await;
    println!("{quotes:#?}");
    assert_eq!(quotes.len(), symbols.len());
    let company = market.company("AAPL", None).await;
    println!("{company:#?}");
    assert!(company.is_company && company.market_cap.is_some());
    assert!(!market.company("SPY", None).await.is_company);
    assert_eq!(market.exchange("AAPL").await.as_deref(), Some("NASDAQ"));
    assert_eq!(market.exchange("SPY").await.as_deref(), Some("AMEX"));
}

#[tokio::test]
#[ignore = "needs the network"]
async fn yahoo_prices_riyadh_and_warsaw() {
    let market = market();
    for each in markets::MARKETS.iter().filter(|each| each.yahoo) {
        let symbols: BTreeSet<String> = each
            .groups
            .iter()
            .flat_map(|group| group.symbols.iter())
            .map(|(symbol, _)| symbol.clone())
            .chain(each.pulse.iter().map(|tile| tile.symbol.clone()))
            .collect();
        let symbols: Vec<String> = symbols.into_iter().collect();
        let quotes = market.daily(&symbols).await;
        let missing: Vec<_> = symbols.iter().filter(|s| !quotes.contains_key(*s)).collect();
        println!("{}: {} quotes, missing {missing:?}", each.id, quotes.len());
        assert!(quotes.len() * 10 >= symbols.len() * 9);
        assert!(symbols.iter().all(|symbol| to_yahoo(symbol).is_some()));
    }
}

#[tokio::test]
#[ignore = "needs the network"]
async fn history_news_search_and_filings() {
    let market = market();
    assert_eq!(yahoo_history("AAPL").as_deref(), Some("AAPL"));
    let history = market.closes("AAPL").await.unwrap().unwrap();
    assert!(history.0.len() > 200);
    let news = market.news(Lang::En, &["AAPL".into(), "MSFT".into()]).await;
    assert_eq!(news.len(), 6);
    let found = market.search("brk.b").await;
    println!("{found:#?}");
    assert_eq!(found[0].symbol, "BRK.B");
    let facts = market.facts("0000320193").await.unwrap();
    println!("{facts:#?}");
    assert!(facts.annual.is_some());
}
