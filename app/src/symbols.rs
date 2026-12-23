//! From our symbols, and the market lists' TradingView ones, to Yahoo's.

use rustystock::{
    market::{Hit, Listing},
    markets::Market,
    symbols::{from_tradingview, is_international, to_tradingview, to_yahoo, yahoo_history},
};

/// Indices as Yahoo and as TradingView write them, and as people do.
const INDICES: [(&str, &str, &str); 16] = [
    ("^GSPC", "SP:SPX", "S&P 500"),
    ("^NDX", "NASDAQ:NDX", "Nasdaq 100"),
    ("^IXIC", "NASDAQ:IXIC", "Nasdaq Composite"),
    ("^DJI", "DJ:DJI", "Dow Jones"),
    ("^RUT", "TVC:RUT", "Russell 2000"),
    ("^VIX", "TVC:VIX", "VIX volatility index"),
    ("^GDAXI", "XETR:DAX", "DAX"),
    ("^FTSE", "TVC:UKX", "FTSE 100"),
    ("^FCHI", "TVC:CAC40", "CAC 40"),
    ("^STOXX50E", "TVC:SX5E", "Euro Stoxx 50"),
    ("^GSPTSE", "TSX:TSX", "S&P/TSX Composite"),
    ("^AXJO", "ASX:XJO", "S&P/ASX 200"),
    ("^NSEI", "NSE:NIFTY", "Nifty 50"),
    ("^BSESN", "BSE:SENSEX", "Sensex"),
    ("^N225", "TVC:NI225", "Nikkei 225"),
    ("^HSI", "TVC:HSI", "Hang Seng"),
];

/// Indices with a name or symbol that has a word starting like this. The search leaves them out.
pub fn indices(query: &str) -> impl Iterator<Item = Hit> {
    let plain = |text: &str| text.to_lowercase().replace(['&', '^'], "");
    let query = plain(query.trim());
    INDICES.into_iter().filter_map(move |(yahoo, tradingview, name)| {
        let (exchange, short) = tradingview.split_once(':')?;
        let all = format!(" {} {} {}", plain(name), plain(short), plain(yahoo));
        let found = query.len() > 1 && all.contains(&format!(" {query}"));
        let exchange = if matches!(exchange, "TVC" | "SP" | "DJ") { "" } else { exchange };
        found.then(|| Hit {
            symbol: yahoo.to_owned(),
            name: name.to_owned(),
            exchange: exchange.to_owned(),
            kind: String::new(),
        })
    })
}

fn index(symbol: &str) -> Option<&'static str> {
    INDICES.iter().find(|(yahoo, ..)| *yahoo == symbol).map(|(_, found, _)| *found)
}

/// The website shows funds and companies where TradingView's boxes have no index. We have them.
pub fn pulse(market: &Market) -> Vec<(String, String)> {
    let named = |found: &[(&str, &str)]| -> Vec<(String, String)> {
        found.iter().map(|(symbol, name)| ((*symbol).to_owned(), (*name).to_owned())).collect()
    };
    let mut tiles = match market.id.as_str() {
        "us" => named(&[
            ("^GSPC", "S&P 500"),
            ("^NDX", "Nasdaq 100"),
            ("^DJI", "Dow 30"),
            ("^RUT", "Russell 2000"),
        ]),
        "in" => named(&[("^NSEI", "Nifty 50")]),
        "de" => named(&[("^GDAXI", "DAX")]),
        "ca" => named(&[("^GSPTSE", "S&P/TSX")]),
        "au" => named(&[("^AXJO", "S&P/ASX 200")]),
        _ => vec![],
    };
    tiles.extend(market.pulse.iter().map(|tile| (own(&tile.symbol), tile.label.clone())));
    tiles.truncate(4);
    tiles
}

/// The symbol to keep: the one a watchlist on the website would have.
pub fn own(symbol: &str) -> String {
    let round_the_clock = symbol.starts_with("BINANCE:") || symbol.starts_with("FX:");
    if round_the_clock || symbol == "BSE:SENSEX" {
        return symbol.to_owned();
    }
    from_tradingview(symbol).unwrap_or_else(|| symbol.to_owned())
}

pub fn yahoo(symbol: &str) -> Option<String> {
    let upper = symbol.trim().to_uppercase();
    if let Some(pair) = upper.strip_prefix("FX:") {
        return Some(format!("{pair}=X"));
    }
    if upper == "BSE:SENSEX" {
        return Some("^BSESN".into());
    }
    if index(&upper).is_some() {
        return Some(upper);
    }
    if let Some(found) = to_yahoo(&upper) {
        return Some(found);
    }
    if upper.starts_with("BINANCE:") {
        return yahoo_history(&upper);
    }
    let own = own(&upper);
    if is_international(&own) {
        return Some(own);
    }
    if own.contains(':') { None } else { yahoo_history(&own) }
}

/// What to print: "BTC", "EURUSD", "2222", "AAPL".
pub fn short(symbol: &str) -> &str {
    let symbol = index(symbol).unwrap_or(symbol).trim_start_matches('^');
    let symbol = symbol.rsplit_once(':').map_or(symbol, |(_, ticker)| ticker);
    let symbol = symbol.strip_suffix("USDT").unwrap_or(symbol);
    if is_international(symbol) {
        return symbol.rsplit_once('.').map_or(symbol, |(ticker, _)| ticker);
    }
    symbol
}

/// "Bitcoin", which Yahoo calls "Bitcoin USD".
pub fn tidy<'a>(symbol: &str, name: &'a str) -> &'a str {
    let coin = symbol.starts_with("BINANCE:") || is_coin(symbol);
    name.strip_suffix(" USD").filter(|_| coin).unwrap_or(name)
}

/// "NASDAQ", which Finnhub calls "NASDAQ NMS - GLOBAL MARKET".
pub fn exchange(name: &str) -> &str {
    let known = [("NASDAQ", "NASDAQ"), ("NEW YORK STOCK EXCHANGE", "NYSE"), ("NYSE", "NYSE")];
    let short = known.into_iter().find(|(long, _)| name.to_uppercase().starts_with(long));
    short.map_or(name, |(_, short)| short)
}

/// Whether it trades all day and night, so that its change is that of the last 24 hours.
pub fn is_coin(yahoo: &str) -> bool {
    yahoo.ends_with("-USD")
}

/// Whether its price is a number of its own, not an amount of money.
pub fn is_index(yahoo: &str) -> bool {
    yahoo.starts_with('^') || (yahoo.contains("WIG") && yahoo.ends_with(".WA"))
}

/// TradingView's full chart, for the drawing tools and indicators we don't have.
pub fn full_chart(symbol: &str) -> String {
    let symbol = match index(symbol) {
        Some(index) => index.to_owned(),
        None if symbol.contains(':') => symbol.to_owned(),
        None => to_tradingview(symbol),
    };
    format!("https://www.tradingview.com/chart/?symbol={}", symbol.replace(':', "%3A"))
}

/// How many decimals a price needs.
pub fn decimals(listing: Option<&Listing>, price: f64) -> usize {
    let currencies = listing.is_some_and(|listing| listing.symbol.ends_with("=X"));
    match price.abs() {
        p if currencies => {
            if p >= 20.0 {
                3
            } else {
                5
            }
        }
        p if p >= 1.0 => 2,
        p if p >= 0.01 => 4,
        _ => 6,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustystock::markets::MARKETS;

    #[test]
    fn every_listed_symbol_has_a_price_source() {
        for market in MARKETS.iter() {
            let listed =
                market.groups.iter().flat_map(|group| &group.symbols).map(|(symbol, _)| symbol);
            for (symbol, _) in pulse(market) {
                assert!(yahoo(&symbol).is_some(), "{symbol}");
            }
            for symbol in listed.chain(market.pulse.iter().map(|tile| &tile.symbol)) {
                assert!(yahoo(symbol).is_some(), "{symbol}");
                assert_eq!(yahoo(&own(symbol)), yahoo(symbol), "{symbol}");
            }
        }
    }

    #[test]
    fn indices_are_found_by_name_and_symbol() {
        let first = |query: &str| indices(query).next().map(|hit| hit.symbol);
        assert_eq!(first("S&P 500").as_deref(), Some("^GSPC"));
        assert_eq!(first("sp 5").as_deref(), Some("^GSPC"));
        assert_eq!(first("spx").as_deref(), Some("^GSPC"));
        assert_eq!(first("dax").as_deref(), Some("^GDAXI"));
        assert_eq!(first("nikkei").as_deref(), Some("^N225"));
        assert_eq!(first("^gspc").as_deref(), Some("^GSPC"));
        assert_eq!(first("apple"), None);
        assert_eq!(first("s"), None);
        assert_eq!(first(""), None);
    }

    #[test]
    fn symbols_go_both_ways() {
        let same =
            |symbol: &str, expected: &str| assert_eq!(yahoo(symbol).as_deref(), Some(expected));
        same("NYSE:BRK.B", "BRK-B");
        same("BRK.B", "BRK-B");
        same("BINANCE:BTCUSDT", "BTC-USD");
        same("FX:EURUSD", "EURUSD=X");
        same("XETR:SAP", "SAP.DE");
        same("BSE:HDFCBANK", "HDFCBANK.BO");
        same("TADAWUL:TASI", "^TASI.SR");
        same("GPW:WIG20", "WIG20.WA");
        assert_eq!(own("NASDAQ:AAPL"), "AAPL");
        assert_eq!(own("XETR:SAP"), "SAP.DE");
        assert_eq!(short("BINANCE:BTCUSDT"), "BTC");
        assert_eq!(short("2222.SR"), "2222");
        assert_eq!(short("BRK.B"), "BRK.B");
        assert_eq!(
            full_chart("BINANCE:BTCUSDT"),
            "https://www.tradingview.com/chart/?symbol=BINANCE%3ABTCUSDT"
        );
    }
}
