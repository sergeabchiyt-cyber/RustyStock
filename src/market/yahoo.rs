//! Yahoo Finance. It prices the exchanges other free sources can't (Tadawul, Warsaw), has the
//! daily closes behind moving-average alerts, and stands in for Finnhub when no key is set.
//!
//! The daily quotes are ported from OpenStock's `lib/yahoo.ts`; the stand-in is our own.

use super::{Article, Bar, Bars, Company, Daily, Error, Hit, Listing, Quote, encode, http_client};
use crate::{
    config::Upstreams,
    metrics::Ratios,
    symbols::{exact_first, yahoo_currency, yahoo_history},
    tickers,
};
use serde_json::Value;
use std::{collections::HashMap, time::Duration};

/// Yahoo turns away clients that don't look like a browser.
const USER_AGENT: &str = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko)";

pub struct Yahoo {
    http: reqwest::Client,
    base: String,
    cookie_url: String,
    crumb: tokio::sync::Mutex<Option<String>>,
}

fn text(value: &Value) -> Option<String> {
    value.as_str().map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned)
}

/// A number, either plain or wrapped as `{"raw": 1.0, "fmt": "1.00"}`.
fn number(value: &Value) -> Option<f64> {
    value.as_f64().or_else(|| value["raw"].as_f64()).filter(|n| n.is_finite())
}

/// Some names arrive padded to a fixed width: "SAP SE                        I".
fn tidy_name(name: &str) -> String {
    name.split("   ").next().unwrap_or_default().trim().to_owned()
}

fn name_in(row: &Value) -> Option<String> {
    text(&row["longName"]).or_else(|| text(&row["shortName"])).map(|name| tidy_name(&name))
}

/// Yahoo's `BRK-B` and `BTC-USD` as the app writes them: `BRK.B` and `BINANCE:BTCUSDT`.
fn app_symbol(yahoo: &str, kind: &str) -> Option<String> {
    let yahoo = yahoo.to_uppercase();
    match kind {
        "CRYPTOCURRENCY" => {
            let coin = yahoo.strip_suffix("-USD")?;
            coin.chars().all(|c| c.is_ascii_alphabetic()).then(|| format!("BINANCE:{coin}USDT"))
        }
        "EQUITY" | "ETF" if yahoo.contains('.') => Some(yahoo),
        "EQUITY" | "ETF" => Some(yahoo.replacen('-', ".", 1)),
        _ => None,
    }
}

impl Yahoo {
    pub fn new(upstreams: &Upstreams) -> Self {
        Self {
            http: http_client(Duration::from_secs(8)),
            base: upstreams.yahoo.clone(),
            cookie_url: upstreams.yahoo_cookie.clone(),
            crumb: tokio::sync::Mutex::default(),
        }
    }

    async fn get(&self, url: &str) -> Result<reqwest::Response, Error> {
        Ok(self.http.get(url).header("User-Agent", USER_AGENT).send().await?)
    }

    async fn json(&self, path: &str) -> Result<Value, Error> {
        let response = self.get(&format!("{}{path}", self.base)).await?;
        match response.status().as_u16() {
            200..=299 => Ok(response.json().await?),
            status => Err(Error::Status(status)),
        }
    }

    /// The quote endpoints want a cookie and a matching "crumb" token.
    async fn crumb(&self, renew: bool) -> Result<String, Error> {
        let mut crumb = self.crumb.lock().await;
        if let Some(known) = crumb.as_ref().filter(|_| !renew) {
            return Ok(known.clone());
        }
        // This page answers 404 but sets the cookie.
        self.get(&self.cookie_url).await?;
        let response = self.get(&format!("{}/v1/test/getcrumb", self.base)).await?;
        let status = response.status().as_u16();
        let fresh = response.text().await?;
        if status != 200 || fresh.is_empty() || fresh.len() > 64 || fresh.contains('<') {
            return Err(Error::Status(status));
        }
        *crumb = Some(fresh.clone());
        Ok(fresh)
    }

    async fn json_with_crumb(&self, path: &str) -> Result<Value, Error> {
        for renew in [false, true] {
            let crumb = encode(&self.crumb(renew).await?);
            match self.json(&format!("{path}&crumb={crumb}")).await {
                Err(Error::Status(401 | 403)) if !renew => {}
                answer => return answer,
            }
        }
        Err(Error::Status(401))
    }

    /// Today's quote of a Tadawul or Warsaw listing.
    pub async fn daily(&self, symbol: &str) -> Result<Daily, Error> {
        let path = format!("/v8/finance/chart/{}?interval=1d&range=5d", encode(symbol));
        parse_daily(&self.json(&path).await?, yahoo_currency(symbol)).ok_or(Error::Empty)
    }

    /// A year of daily closes, oldest first, and the latest price. None when Yahoo has no history
    /// for it, which asking again won't change.
    pub async fn closes(&self, symbol: &str) -> Result<Option<(Vec<f64>, f64)>, Error> {
        let path = format!("/v8/finance/chart/{}?interval=1d&range=1y", encode(symbol));
        match self.json(&path).await {
            Ok(body) => Ok(parse_closes(&body)),
            Err(Error::Status(404)) => Ok(None),
            Err(error) => Err(error),
        }
    }

    /// Quotes for US listings and Binance pairs, under the symbols they were asked by.
    pub async fn quotes(&self, symbols: &[String]) -> Result<HashMap<String, Quote>, Error> {
        let names: Vec<(String, &String)> =
            symbols.iter().filter_map(|s| Some((yahoo_history(s)?, s))).collect();
        let mut quotes = HashMap::new();
        for batch in names.chunks(80) {
            let list: Vec<&str> = batch.iter().map(|(yahoo, _)| yahoo.as_str()).collect();
            let path = format!("/v7/finance/quote?symbols={}", encode(&list.join(",")));
            let body = self.json_with_crumb(&path).await?;
            for row in body["quoteResponse"]["result"].as_array().into_iter().flatten() {
                let asked = batch.iter().find(|(yahoo, _)| row["symbol"] == yahoo.as_str());
                if let Some(((_, symbol), quote)) = asked.zip(parse_quote(row)) {
                    quotes.insert((*symbol).clone(), quote);
                }
            }
        }
        Ok(quotes)
    }

    /// Prices with market values, by Yahoo's own symbols and for any market. For the desktop app.
    pub async fn board(&self, symbols: &[String]) -> Result<Vec<Listing>, Error> {
        const FIELDS: &str = "shortName,longName,currency,marketCap,regularMarketPrice,\
            regularMarketChange,regularMarketChangePercent,regularMarketOpen,regularMarketDayHigh,\
            regularMarketDayLow,regularMarketPreviousClose,regularMarketVolume,fiftyTwoWeekHigh,\
            fiftyTwoWeekLow";
        let mut all = vec![];
        for batch in symbols.chunks(150) {
            let list = encode(&batch.join(","));
            let path = format!("/v7/finance/quote?symbols={list}&fields={}", encode(FIELDS));
            let body = self.json_with_crumb(&path).await?;
            let rows = body["quoteResponse"]["result"].as_array().into_iter().flatten();
            all.extend(rows.filter_map(parse_listing));
        }
        Ok(all)
    }

    /// Prices over time, by Yahoo's own symbol. For the desktop app's charts.
    pub async fn bars(&self, symbol: &str, range: &str, interval: &str) -> Result<Bars, Error> {
        let path =
            format!("/v8/finance/chart/{}?range={range}&interval={interval}", encode(symbol));
        parse_bars(&self.json(&path).await?).ok_or(Error::Empty)
    }

    /// Today's course of several listings, by Yahoo's own symbols.
    pub async fn courses(&self, symbols: &[String]) -> Result<HashMap<String, Vec<f64>>, Error> {
        let path = format!(
            "/v7/finance/spark?symbols={}&range=1d&interval=15m",
            encode(&symbols.join(","))
        );
        let body = self.json(&path).await?;
        let results = body["spark"]["result"].as_array().into_iter().flatten();
        Ok(results
            .filter_map(|row| {
                let closes = row["response"][0]["indicators"]["quote"][0]["close"].as_array()?;
                Some((text(&row["symbol"])?, closes.iter().filter_map(number).collect()))
            })
            .collect())
    }

    pub async fn company(&self, symbol: &str) -> Result<Company, Error> {
        let yahoo = yahoo_history(symbol).ok_or(Error::Empty)?;
        let path = format!(
            "/v10/finance/quoteSummary/{}?modules=price,assetProfile,summaryDetail,\
             defaultKeyStatistics,calendarEvents",
            encode(&yahoo)
        );
        let body = self.json_with_crumb(&path).await?;
        let result = &body["quoteSummary"]["result"][0];
        if result.is_null() { Err(Error::Empty) } else { Ok(parse_company(result)) }
    }

    /// The TradingView exchange of a US listing.
    pub async fn exchange(&self, symbol: &str) -> Result<Option<&'static str>, Error> {
        let yahoo = yahoo_history(symbol).ok_or(Error::Empty)?;
        let path = format!("/v7/finance/spark?symbols={}&range=1d&interval=1d", encode(&yahoo));
        let body = self.json(&path).await?;
        let meta = &body["spark"]["result"][0]["response"][0]["meta"];
        Ok(match meta["exchangeName"].as_str().unwrap_or_default() {
            "NMS" | "NGM" | "NCM" => Some("NASDAQ"),
            "NYQ" => Some("NYSE"),
            "PCX" | "ASE" => Some("AMEX"),
            "BTS" => Some("CBOE"),
            "PNK" | "OQB" | "OQX" | "OEM" | "OID" => Some("OTC"),
            _ => None,
        })
    }

    pub async fn news(&self, query: &str, count: usize) -> Result<Vec<Article>, Error> {
        let path =
            format!("/v1/finance/search?q={}&newsCount={count}&quotesCount=0", encode(query));
        Ok(parse_news(&self.json(&path).await?))
    }

    pub async fn search(&self, query: &str) -> Result<Vec<Hit>, Error> {
        // It knows BRK.B as BRK-B. Only for tickers in our own list: "VOD.L" is a stock in London.
        let ticker = tickers::find(query).and_then(|ticker| yahoo_history(&ticker.symbol));
        let asked = ticker.as_deref().unwrap_or(query);
        let path = format!("/v1/finance/search?q={}&newsCount=0&quotesCount=15", encode(asked));
        let mut hits = parse_search(&self.json(&path).await?);
        exact_first(&mut hits, query, |hit| &hit.symbol);
        Ok(hits)
    }
}

fn parse_listing(row: &Value) -> Option<Listing> {
    Some(Listing {
        symbol: text(&row["symbol"])?,
        name: text(&row["shortName"]).or_else(|| text(&row["longName"])).unwrap_or_default(),
        price: number(&row["regularMarketPrice"])?,
        change: number(&row["regularMarketChange"]).unwrap_or_default(),
        percent: number(&row["regularMarketChangePercent"]).unwrap_or_default(),
        currency: text(&row["currency"]).unwrap_or_default(),
        market_cap: number(&row["marketCap"]),
        open: number(&row["regularMarketOpen"]),
        high: number(&row["regularMarketDayHigh"]),
        low: number(&row["regularMarketDayLow"]),
        previous: number(&row["regularMarketPreviousClose"]),
        volume: number(&row["regularMarketVolume"]),
        year_high: number(&row["fiftyTwoWeekHigh"]),
        year_low: number(&row["fiftyTwoWeekLow"]),
    })
}

fn parse_bars(body: &Value) -> Option<Bars> {
    let result = &body["chart"]["result"][0];
    let quote = &result["indicators"]["quote"][0];
    let at = |name: &str, i: usize| number(&quote[name][i]);
    // Yahoo leaves a gap, all null, where nothing was traded.
    let bars = result["timestamp"].as_array()?.iter().enumerate().filter_map(|(i, time)| {
        let close = at("close", i)?;
        Some(Bar {
            time: time.as_i64()?,
            open: at("open", i).unwrap_or(close),
            high: at("high", i).unwrap_or(close),
            low: at("low", i).unwrap_or(close),
            close,
            volume: at("volume", i).unwrap_or_default(),
        })
    });
    let mut bars: Vec<Bar> = bars.collect();
    // The last one can be the price right now under a time of its own, already used or earlier.
    bars.dedup_by(|next, bar| next.time <= bar.time);
    Some(Bars { bars, offset: result["meta"]["gmtoffset"].as_i64().unwrap_or_default() })
}

/// The day's change is Yahoo's own when it sends one, else the last two closes. TASI and the WIG
/// indices only ever have one daily bar, so they need the former.
fn parse_daily(body: &Value, currency: &str) -> Option<Daily> {
    let result = &body["chart"]["result"][0];
    let meta = &result["meta"];
    let closes: Vec<f64> =
        result["indicators"]["quote"][0]["close"].as_array()?.iter().filter_map(number).collect();
    let last = *closes.last()?;
    let before = closes.len().checked_sub(2).map(|at| closes[at]);
    let price = number(&meta["regularMarketPrice"]).unwrap_or(last);
    let change = number(&meta["fulldayChange"])
        .unwrap_or_else(|| before.map_or(0.0, |before| price - before));
    let percent = number(&meta["regularMarketChangePercent"]).unwrap_or_else(|| {
        before.filter(|before| *before != 0.0).map_or(0.0, |before| change / before * 100.0)
    });
    Some(Daily {
        price,
        change,
        percent,
        currency: text(&meta["currency"]).unwrap_or_else(|| currency.to_owned()),
        // GPW's short names look like "PKN C.XWAR PLN".
        name: name_in(meta).unwrap_or_default(),
    })
}

fn parse_closes(body: &Value) -> Option<(Vec<f64>, f64)> {
    let result = &body["chart"]["result"][0];
    let closes: Vec<f64> = result["indicators"]["quote"][0]["close"]
        .as_array()?
        .iter()
        .filter_map(number)
        .filter(|close| *close > 0.0)
        .collect();
    let last = *closes.last()?;
    let price = number(&result["meta"]["regularMarketPrice"]).filter(|price| *price > 0.0);
    Some((closes, price.unwrap_or(last)))
}

fn parse_quote(row: &Value) -> Option<Quote> {
    Some(Quote {
        price: number(&row["regularMarketPrice"]).filter(|price| *price > 0.0)?,
        change: number(&row["regularMarketChange"]),
        percent: number(&row["regularMarketChangePercent"]),
        high: number(&row["regularMarketDayHigh"]),
        low: number(&row["regularMarketDayLow"]),
        open: number(&row["regularMarketOpen"]),
        previous_close: number(&row["regularMarketPreviousClose"]),
        time: row["regularMarketTime"].as_i64(),
    })
}

fn parse_company(r: &Value) -> Company {
    let (price, detail, stats) = (&r["price"], &r["summaryDetail"], &r["defaultKeyStatistics"]);
    let positive = |v: &Value| number(v).filter(|n| *n > 0.0);
    let is_company = price["quoteType"] == "EQUITY";
    let earnings = number(&r["calendarEvents"]["earnings"]["earningsDate"][0]);
    Company {
        name: name_in(price),
        // "NasdaqGS", "NasdaqGM" and "NasdaqCM" are its three tiers.
        exchange: text(&price["exchangeName"])
            .map(|name| if name.starts_with("Nasdaq") { "NASDAQ".into() } else { name }),
        industry: text(&r["assetProfile"]["industry"]),
        logo: None,
        is_company,
        market_cap: positive(&price["marketCap"]).filter(|_| is_company),
        ratios: Ratios {
            dividend_yield: positive(&detail["dividendYield"]).map(|share| share * 100.0),
            eps: number(&stats["trailingEps"]),
            pe: positive(&detail["trailingPE"]),
        },
        next_earnings: earnings
            .and_then(|time| chrono::DateTime::from_timestamp(time as i64, 0))
            .filter(|time| *time > chrono::Utc::now())
            .map(|time| time.date_naive()),
    }
}

fn parse_news(body: &Value) -> Vec<Article> {
    body["news"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|row| {
            Some(Article {
                id: 0,
                headline: text(&row["title"])?,
                summary: String::new(),
                source: text(&row["publisher"]).unwrap_or_default(),
                url: text(&row["link"]).filter(|url| url.starts_with("https://"))?,
                datetime: row["providerPublishTime"].as_i64()?,
                related: String::new(),
            })
        })
        .collect()
}

fn parse_search(body: &Value) -> Vec<Hit> {
    body["quotes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|row| {
            let kind = row["quoteType"].as_str()?;
            let symbol = app_symbol(row["symbol"].as_str()?, kind)?;
            Some(Hit {
                name: text(&row["longname"])
                    .or_else(|| text(&row["shortname"]))
                    .map_or_else(|| symbol.clone(), |name| tidy_name(&name)),
                exchange: text(&row["exchDisp"]).unwrap_or_else(|| "US".into()),
                kind: match kind {
                    "CRYPTOCURRENCY" => "Crypto".into(),
                    "ETF" => "ETF".into(),
                    _ => "Common Stock".into(),
                },
                symbol,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn chart(meta: Value, closes: Value) -> Value {
        json!({"chart": {"result": [{"meta": meta, "indicators": {"quote": [{"close": closes}]}}]}})
    }

    #[test]
    fn bars_skip_gaps_and_repeats() {
        let body = json!({"chart": {"result": [{
            "meta": {"gmtoffset": -18000},
            "timestamp": [100, 200, 300, 300],
            "indicators": {"quote": [{
                "open": [1.0, null, 3.0, 4.0], "high": [2.0, null, 4.0, 4.0],
                "low": [0.5, null, 2.5, 4.0], "close": [1.5, null, 3.5, 4.0],
                "volume": [10, null, null, 0]
            }]}
        }]}});
        let found = parse_bars(&body).unwrap();
        assert_eq!(found.offset, -18000);
        let times: Vec<_> =
            found.bars.iter().map(|bar| (bar.time, bar.close, bar.volume)).collect();
        assert_eq!(times, [(100, 1.5, 10.0), (300, 3.5, 0.0)]);
        assert_eq!(parse_bars(&json!({"chart": {"result": null}})), None);
    }

    #[test]
    fn a_daily_quote_uses_yahoos_change_or_the_last_two_closes() {
        let own = chart(
            json!({"regularMarketPrice": 11.0, "fulldayChange": 0.5, "currency": "SAR",
                   "regularMarketChangePercent": 4.8, "shortName": "TASI"}),
            json!([null, 11.0]),
        );
        let quote = parse_daily(&own, "SAR").unwrap();
        assert_eq!((quote.change, quote.percent, quote.name.as_str()), (0.5, 4.8, "TASI"));
        let worked_out = chart(json!({}), json!([10.0, null, 11.0]));
        let quote = parse_daily(&worked_out, "PLN").unwrap();
        assert_eq!((quote.price, quote.change, quote.percent), (11.0, 1.0, 10.0));
        assert_eq!(quote.currency, "PLN");
        assert_eq!(parse_daily(&chart(json!({}), json!([null])), "PLN"), None);
    }

    #[test]
    fn closes_skip_the_gaps() {
        let body = chart(json!({"regularMarketPrice": 13.0}), json!([10.0, null, 0.0, 12.0]));
        assert_eq!(parse_closes(&body), Some((vec![10.0, 12.0], 13.0)));
        assert_eq!(parse_closes(&json!({"chart": {"result": null}})), None);
    }

    #[test]
    fn search_results_open_our_pages() {
        let body = json!({"quotes": [
            {"symbol": "BRK-B", "quoteType": "EQUITY", "longname": "Berkshire", "exchDisp": "NYSE"},
            {"symbol": "BTC-USD", "quoteType": "CRYPTOCURRENCY", "shortname": "Bitcoin USD"},
            {"symbol": "SAP.DE", "quoteType": "EQUITY", "shortname": "SAP SE        I"},
            {"symbol": "ES=F", "quoteType": "FUTURE", "shortname": "E-Mini"},
        ]});
        let found: Vec<_> = parse_search(&body).into_iter().map(|h| (h.symbol, h.name)).collect();
        assert_eq!(found[0].0, "BRK.B");
        assert_eq!(found[1].0, "BINANCE:BTCUSDT");
        assert_eq!(found[2], ("SAP.DE".into(), "SAP SE".into()));
        assert_eq!(found.len(), 3);
    }

    #[test]
    fn news_links_must_be_https() {
        let row = |link: &str| json!({"title": "T", "link": link, "providerPublishTime": 5});
        let body = json!({"news": [row("https://a.example"), row("javascript:alert(1)")]});
        assert_eq!(parse_news(&body).len(), 1);
    }

    #[test]
    fn a_fund_has_no_company_figures() {
        let body = json!({"price": {"quoteType": "ETF", "longName": "SPDR", "marketCap": 1e9}});
        let company = parse_company(&body);
        assert!(!company.is_company && company.market_cap.is_none());
    }
}
