//! Checks against the real Yahoo Finance. Run with: cargo test --test live -- --ignored

use rustystock::{
    config::Config,
    market::{Market, Range, universe::MARKETS},
};

#[tokio::test]
#[ignore = "needs the network"]
async fn every_listed_symbol_still_trades() {
    let market = Market::new(&Config::default());
    let mut missing = vec![];
    for listed in MARKETS.iter() {
        let symbols: Vec<String> = listed
            .indexes
            .iter()
            .map(|(symbol, _)| *symbol)
            .chain(listed.groups.iter().flat_map(|group| group.symbols.iter().copied()))
            .map(str::to_owned)
            .collect();
        let quotes = market.quotes(&symbols).await.unwrap();
        let week_ago = rustystock::db::now() - 8 * 86_400;
        missing.extend(
            symbols.into_iter().filter(|s| quotes.get(s).is_none_or(|q| q.time < week_ago)),
        );
    }
    assert!(missing.is_empty(), "no recent price for {missing:?}");
}

#[tokio::test]
#[ignore = "needs the network"]
async fn every_range_has_candles() {
    let market = Market::new(&Config::default());
    for (range, _) in Range::ALL {
        let series = market.series("AAPL", range).await.unwrap();
        assert!(series.candles.len() > 5, "{range:?}");
    }
}
