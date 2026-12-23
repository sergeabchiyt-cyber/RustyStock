//! One company, three spellings: Finnhub's (`SAP.DE`), TradingView's (`XETR:SAP`) and Yahoo's.
//! Ported from OpenStock's `lib/utils.ts`, `lib/yahoo.ts` and the symbol part of `lib/sma.ts`.

/// Finnhub marks an exchange with a suffix, TradingView with a prefix.
const EXCHANGES: [(&str, &str); 43] = [
    // Asia-Pacific
    (".TW", "TWSE"),
    (".TWO", "TPEX"),
    (".T", "TSE"),
    (".HK", "HKEX"),
    (".SS", "SSE"),
    (".SZ", "SZSE"),
    (".KS", "KRX"),
    (".KQ", "KRX"),
    (".SI", "SGX"),
    (".AX", "ASX"),
    (".NZ", "NZX"),
    (".BO", "BSE"),
    // NSE is blocked in free TradingView embeds. The same ticker works on BSE.
    (".NS", "BSE"),
    (".BK", "SET"),
    (".JK", "IDX"),
    (".KL", "MYX"),
    // Europe
    (".L", "LSE"),
    (".IL", "LSE"),
    (".DE", "XETR"),
    (".F", "FWB"),
    (".PA", "EURONEXT"),
    (".AS", "EURONEXT"),
    (".BR", "EURONEXT"),
    (".LS", "EURONEXT"),
    (".MI", "MIL"),
    (".MC", "BME"),
    (".ST", "OMXSTO"),
    (".HE", "OMXHEX"),
    (".CO", "OMXCOP"),
    (".OL", "OSL"),
    (".SW", "SIX"),
    (".VI", "VIE"),
    (".WA", "GPW"),
    // TradingView's PSE is the Philippines.
    (".PR", "PSECZ"),
    (".AT", "ATHEX"),
    (".IS", "BIST"),
    // Americas
    (".TO", "TSX"),
    (".V", "TSXV"),
    (".SA", "BMFBOVESPA"),
    (".MX", "BMV"),
    (".BA", "BCBA"),
    // Middle East and Africa
    (".TA", "TASE"),
    (".JO", "JSE"),
];
const SAUDI: (&str, &str) = (".SR", "TADAWUL");

fn exchanges() -> impl Iterator<Item = (&'static str, &'static str)> {
    EXCHANGES.into_iter().chain([SAUDI])
}

/// TradingView refuses these in free embeds ("This symbol doesn't exist"). Its financials,
/// technicals and profile still work for them.
const NO_CHART: [&str; 14] = [
    "TSE", "HKEX", "LSE", "KRX", "TWSE", "SGX", "NZX", "SET", "MYX", "BIST", "TSXV", "BMV", "JSE",
    "TADAWUL",
];

pub fn has_chart(tradingview: &str) -> bool {
    !NO_CHART.contains(&tradingview.split(':').next().unwrap_or_default())
}

/// Listed outside the US: the symbol ends in a known exchange suffix. `BRK.B` doesn't.
pub fn is_international(symbol: &str) -> bool {
    let upper = symbol.to_uppercase();
    exchanges().any(|(suffix, _)| upper.ends_with(suffix))
}

/// `SAP.DE` to `XETR:SAP`. US tickers and pairs that already have a prefix stay as they are.
pub fn to_tradingview(symbol: &str) -> String {
    let upper = symbol.to_uppercase();
    // The longest suffix wins, or .TWO would count as .O.
    let found = exchanges()
        .filter(|(suffix, _)| upper.ends_with(suffix))
        .max_by_key(|(suffix, _)| suffix.len());
    let Some((suffix, exchange)) = found else {
        return upper;
    };
    let ticker = &upper[..upper.len() - suffix.len()];
    let ticker = match exchange {
        // Finnhub pads Hong Kong's codes (0700.HK) and TradingView doesn't.
        "HKEX" => {
            let bare = ticker.trim_start_matches('0');
            let digits = bare.starts_with(|c: char| c.is_ascii_digit());
            if digits { bare.to_owned() } else { ticker.to_owned() }
        }
        // Share classes: BAJAJ-AUTO.NS is BSE:BAJAJ_AUTO, BT-A.L is LSE:BT.A.
        "BSE" | "OMXSTO" | "OMXCOP" => ticker.replace(['-', '&'], "_"),
        "LSE" => ticker.replace(['-', '&'], "."),
        _ => ticker.to_owned(),
    };
    format!("{exchange}:{ticker}")
}

/// Puts its exchange before a bare US ticker. The technical-analysis widget needs it, and answers
/// "Invalid symbol" to a wrong one, so an unknown exchange leaves the ticker bare.
pub fn qualify(tradingview: &str, exchange: Option<&str>) -> String {
    match exchange {
        Some(exchange) if !tradingview.is_empty() && !tradingview.contains(':') => {
            format!("{exchange}:{tradingview}")
        }
        _ => tradingview.to_owned(),
    }
}

/// The way back, for links out of TradingView's boxes: `NASDAQ:AAPL` to `AAPL`.
pub fn from_tradingview(tradingview: &str) -> Option<String> {
    let (exchange, ticker) = tradingview.trim().split_once(':')?;
    let fits = |text: &str, max: usize, extra: &str| {
        (1..=max).contains(&text.len())
            && text.chars().all(|c| c.is_ascii_alphanumeric() || extra.contains(c))
    };
    if !fits(exchange, 15, "_") || !fits(ticker, 24, "._&-") {
        return None;
    }
    let (exchange, ticker) = (exchange.to_uppercase(), ticker.to_uppercase());
    if ["NASDAQ", "NYSE", "AMEX", "CBOE", "OTC"].contains(&exchange.as_str()) {
        return Some(ticker);
    }
    Some(match exchanges().find(|(_, name)| *name == exchange) {
        Some((suffix, _)) => format!("{}{suffix}", ticker.replace('_', "-")),
        None => format!("{exchange}:{ticker}"),
    })
}

pub fn tradingview_url(tradingview: &str) -> String {
    format!("https://www.tradingview.com/symbols/{}/", tradingview.replacen(':', "-", 1))
}

/// Finnhub tags a US listing with its venue's code; TradingView names the same venues its own way.
pub fn exchange_for_mic(mic: &str) -> Option<&'static str> {
    Some(match mic.to_uppercase().as_str() {
        "XNAS" => "NASDAQ",
        "XNYS" => "NYSE",
        "XASE" | "ARCX" => "AMEX",
        "BATS" => "CBOE",
        "OOTC" => "OTC",
        _ => return None,
    })
}

// ---- Yahoo ----

struct YahooExchange {
    prefix: &'static str,
    suffix: &'static str,
    currency: &'static str,
    digits_only: bool,
    indices: &'static [(&'static str, &'static str)],
}

/// Exchanges the other free sources price badly. Tadawul is blocked in TradingView's embeds and on
/// Finnhub; Warsaw works in embeds, but only at the end of the day.
const YAHOO: [YahooExchange; 2] = [
    YahooExchange {
        prefix: "TADAWUL:",
        suffix: ".SR",
        currency: "SAR",
        digits_only: true,
        indices: &[("TASI", "^TASI.SR")],
    },
    YahooExchange {
        prefix: "GPW:",
        suffix: ".WA",
        currency: "PLN",
        digits_only: false,
        indices: &[
            ("WIG20", "WIG20.WA"),
            ("WIG", "WIG.WA"),
            ("MWIG40", "MWIG40.WA"),
            ("SWIG80", "SWIG80.WA"),
        ],
    },
];

fn is_index(yahoo: &str) -> bool {
    YAHOO.iter().any(|e| e.indices.iter().any(|(_, symbol)| *symbol == yahoo))
}

/// `TADAWUL:2222` and `2222.SR` to `2222.SR`. None for exchanges we don't price from Yahoo.
pub fn to_yahoo(symbol: &str) -> Option<String> {
    let upper = symbol.trim().to_uppercase();
    if is_index(&upper) {
        return Some(upper);
    }
    YAHOO.iter().find_map(|exchange| {
        let ticker =
            upper.strip_prefix(exchange.prefix).or_else(|| upper.strip_suffix(exchange.suffix))?;
        if let Some((_, index)) = exchange.indices.iter().find(|(name, _)| *name == ticker) {
            return Some((*index).to_owned());
        }
        let fits =
            |c: char| c.is_ascii_digit() || (!exchange.digits_only && c.is_ascii_uppercase());
        (!ticker.is_empty() && ticker.chars().all(fits))
            .then(|| format!("{ticker}{}", exchange.suffix))
    })
}

/// The symbol our own stock pages use for one of these exchanges. An index has no page.
pub fn yahoo_page(symbol: &str) -> Option<String> {
    to_yahoo(symbol).filter(|yahoo| !is_index(yahoo))
}

pub fn yahoo_currency(yahoo: &str) -> &'static str {
    let upper = yahoo.to_uppercase();
    YAHOO.iter().find(|e| upper.ends_with(e.suffix)).map_or("USD", |e| e.currency)
}

/// The Yahoo name of anything Finnhub's free plan prices: `BRK.B` is `BRK-B`, and
/// `BINANCE:BTCUSDT` is `BTC-USD`, as USDT tracks the dollar.
pub fn yahoo_history(symbol: &str) -> Option<String> {
    let upper = symbol.trim().to_uppercase();
    if let Some(pair) = upper.strip_prefix("BINANCE:") {
        let coin = pair.strip_suffix("USDT")?;
        let fits =
            (2..=15).contains(&coin.len()) && coin.chars().all(|c| c.is_ascii_alphanumeric());
        return fits.then(|| format!("{coin}-USD"));
    }
    let (ticker, class) = upper.split_once('.').map_or((&*upper, None), |(t, c)| (t, Some(c)));
    let fits = (1..=10).contains(&ticker.len())
        && ticker.starts_with(|c: char| c.is_ascii_uppercase())
        && ticker.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
        && class.is_none_or(|c| c.len() == 1 && c.chars().all(|c| c.is_ascii_uppercase()));
    fits.then(|| upper.replacen('.', "-", 1))
}

/// Search results with the company whose ticker was typed in front.
pub fn exact_first<T>(found: &mut [T], query: &str, symbol: impl Fn(&T) -> &str) {
    let typed = query.trim().to_uppercase();
    let exact = found.iter().position(|item| {
        let symbol = symbol(item).to_uppercase();
        symbol == typed || symbol.strip_prefix("BINANCE:") == Some(&*typed)
    });
    if let Some(at) = exact {
        found[..=at].rotate_right(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spells_symbols_like_openstock() {
        type Row = (
            String,
            String,
            bool,
            bool,
            Option<String>,
            Option<String>,
            Option<String>,
            String,
            Option<String>,
            bool,
            String,
        );
        let rows: Vec<Row> =
            serde_json::from_str(include_str!("../tests/fixtures/symbols.json")).unwrap();
        for (s, tv, chart, abroad, back, yahoo, page, currency, history, finnhub, full) in rows {
            assert_eq!(to_tradingview(&s), tv, "{s}");
            assert_eq!(has_chart(&tv), chart, "{s}");
            assert_eq!(is_international(&s), abroad, "{s}");
            assert_eq!(from_tradingview(&s), back, "{s}");
            assert_eq!(to_yahoo(&s), yahoo, "{s}");
            assert_eq!(yahoo_page(&s), page, "{s}");
            assert_eq!(yahoo_currency(&s), currency, "{s}");
            assert_eq!(yahoo_history(&s), history, "{s}");
            assert_eq!(crate::markets::has_finnhub_quotes(&s), finnhub, "{s}");
            assert_eq!(qualify(&tv, Some("NASDAQ")), full, "{s}");
        }
    }

    #[test]
    fn the_typed_ticker_comes_first() {
        let mut found = ["BTC", "MSTR", "BINANCE:BTCUSDT"];
        exact_first(&mut found, "btcusdt ", |s| s);
        assert_eq!(found, ["BINANCE:BTCUSDT", "BTC", "MSTR"]);
    }
}
