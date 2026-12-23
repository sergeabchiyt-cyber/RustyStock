//! Yahoo Finance's public web endpoints. No key needed, but they are unofficial:
//! fields come and go, so everything here treats missing data as normal.

use super::{
    Candle, Company, Hit, Interval, MarketError, News, Period, Quote, Result, Series, Spark,
};
use crate::config::Upstreams;
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use serde_json::Value;
use std::time::Duration;

const PLAIN: &AsciiSet = &NON_ALPHANUMERIC.remove(b'-').remove(b'.').remove(b'_');

/// Yahoo turns away clients that don't look like a browser.
const USER_AGENT: &str = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko)";

pub struct Yahoo {
    http: reqwest::Client,
    base: String,
    cookie_url: String,
    crumb: tokio::sync::Mutex<Option<String>>,
}

fn encode(text: &str) -> String {
    utf8_percent_encode(text, PLAIN).to_string()
}

impl Yahoo {
    pub fn new(upstreams: &Upstreams) -> Self {
        Self {
            http: reqwest::Client::builder()
                .user_agent(USER_AGENT)
                .cookie_store(true)
                .timeout(Duration::from_secs(10))
                .build()
                .expect("HTTP client"),
            base: upstreams.yahoo.clone(),
            cookie_url: upstreams.yahoo_cookie.clone(),
            crumb: tokio::sync::Mutex::default(),
        }
    }

    async fn json(&self, path: &str) -> Result<Value> {
        let response = self.http.get(format!("{}{path}", self.base)).send().await?;
        match response.status().as_u16() {
            404 => Err(MarketError::NotFound),
            200..=299 => Ok(response.json().await?),
            status => Err(MarketError::Upstream(format!("HTTP {status}"))),
        }
    }

    /// The quote endpoints want a cookie and a matching "crumb" token.
    async fn crumb(&self, renew: bool) -> Result<String> {
        let mut crumb = self.crumb.lock().await;
        if let Some(known) = crumb.as_ref().filter(|_| !renew) {
            return Ok(known.clone());
        }
        // This page answers 404 but sets the cookie.
        self.http.get(&self.cookie_url).send().await?;
        let response = self
            .http
            .get(format!("{}/v1/test/getcrumb", self.base))
            .send()
            .await?
            .error_for_status()?;
        let fresh = response.text().await?;
        if fresh.is_empty() || fresh.len() > 64 || fresh.contains('<') {
            return Err(MarketError::Upstream("no crumb".into()));
        }
        *crumb = Some(fresh.clone());
        Ok(fresh)
    }

    async fn json_with_crumb(&self, path: &str) -> Result<Value> {
        for renew in [false, true] {
            let crumb = encode(&self.crumb(renew).await?);
            let url = format!("{}{path}&crumb={crumb}", self.base);
            let response = self.http.get(url).send().await?;
            match response.status().as_u16() {
                401 | 403 if !renew => {}
                404 => return Err(MarketError::NotFound),
                200..=299 => return Ok(response.json().await?),
                status => return Err(MarketError::Upstream(format!("HTTP {status}"))),
            }
        }
        Err(MarketError::Upstream("crumb refused".into()))
    }

    pub async fn quotes(&self, symbols: &[String]) -> Result<Vec<Quote>> {
        let mut quotes = Vec::with_capacity(symbols.len());
        for batch in symbols.chunks(80) {
            let list = encode(&batch.join(","));
            match self.json_with_crumb(&format!("/v7/finance/quote?symbols={list}")).await {
                Ok(body) => quotes.extend(parse_quotes(&body)),
                Err(error) => {
                    // The chart endpoint needs no crumb. It has prices, but no market caps.
                    tracing::warn!(%error, "falling back to chart quotes");
                    for part in batch.chunks(20) {
                        let list = encode(&part.join(","));
                        let path = format!("/v7/finance/spark?symbols={list}&range=5d&interval=1d");
                        quotes.extend(parse_spark_quotes(&self.json(&path).await?));
                    }
                }
            }
        }
        let asked = symbols.iter().map(String::as_str);
        Ok(answer_to(asked, &quotes, |q| &q.symbol, |q, symbol| Quote { symbol, ..q }))
    }

    pub async fn sparks(&self, symbols: &str, range: &str, interval: &str) -> Result<Vec<Spark>> {
        let list = encode(symbols);
        let path = format!("/v7/finance/spark?symbols={list}&range={range}&interval={interval}");
        let sparks = parse_sparks(&self.json(&path).await?);
        Ok(answer_to(symbols.split(','), &sparks, |s| &s.symbol, |s, symbol| Spark { symbol, ..s }))
    }

    pub async fn series(&self, symbol: &str, interval: Interval, span: &str) -> Result<Series> {
        let path = format!(
            "/v8/finance/chart/{}?range={span}&interval={}&includePrePost=false",
            encode(symbol),
            interval.yahoo()
        );
        parse_series(&self.json(&path).await?, interval)
    }

    pub async fn news(&self, query: &str, count: usize) -> Result<Vec<News>> {
        let path =
            format!("/v1/finance/search?q={}&newsCount={count}&quotesCount=0", encode(query));
        Ok(parse_news(&self.json(&path).await?))
    }

    pub async fn search(&self, query: &str) -> Result<Vec<Hit>> {
        let path = format!("/v1/finance/search?q={}&newsCount=0&quotesCount=12", encode(query));
        Ok(parse_search(&self.json(&path).await?))
    }

    pub async fn company(&self, symbol: &str) -> Result<Company> {
        let modules = "assetProfile,summaryDetail,financialData,defaultKeyStatistics,\
                       earnings,recommendationTrend,calendarEvents";
        let path = format!("/v10/finance/quoteSummary/{}?modules={modules}", encode(symbol));
        let body = self.json_with_crumb(&path).await?;
        let result = &body["quoteSummary"]["result"][0];
        if result.is_null() {
            return Err(MarketError::NotFound);
        }
        Ok(parse_company(result))
    }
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
    match name.split_once("   ") {
        Some((name, _)) => name.trim().to_owned(),
        None => name.trim().to_owned(),
    }
}

fn decimals(value: &Value, price: f64) -> u8 {
    let hint = value.as_u64().unwrap_or(2).clamp(2, 8) as u8;
    // Coins worth fractions of a cent need more digits than Yahoo suggests.
    match price.abs() {
        p if p > 0.0 && p < 0.001 => hint.max(8),
        p if p > 0.0 && p < 1.0 => hint.max(4),
        _ => hint.min(4),
    }
}

/// Dollar pairs have two names, `CAD=X` and `USDCAD=X`.
fn other_name(symbol: &str) -> Option<String> {
    let pair = symbol.strip_suffix("=X")?;
    match pair.strip_prefix("USD") {
        Some(currency) if currency.len() == 3 => Some(format!("{currency}=X")),
        None if pair.len() == 3 => Some(format!("USD{symbol}")),
        _ => None,
    }
}

/// Yahoo may answer under either name of a pair. This puts each row under the name asked for.
fn answer_to<'a, T: Clone>(
    asked: impl Iterator<Item = &'a str>,
    rows: &[T],
    name: impl Fn(&T) -> &str,
    rename: impl Fn(T, String) -> T,
) -> Vec<T> {
    asked
        .filter_map(|symbol| {
            let find = |wanted: &str| rows.iter().find(|row| name(row) == wanted).cloned();
            find(symbol).or_else(|| Some(rename(find(&other_name(symbol)?)?, symbol.to_owned())))
        })
        .collect()
}

fn is_open(session: &Value, now: i64) -> bool {
    match (session["start"].as_i64(), session["end"].as_i64()) {
        (Some(start), Some(end)) => (start..end).contains(&now),
        _ => false,
    }
}

fn parse_quotes(body: &Value) -> Vec<Quote> {
    let rows = body["quoteResponse"]["result"].as_array();
    rows.into_iter()
        .flatten()
        .filter_map(|q| {
            let symbol = text(&q["symbol"])?;
            let price = number(&q["regularMarketPrice"])?;
            let name = text(&q["longName"])
                .or_else(|| text(&q["shortName"]))
                .map_or_else(|| symbol.clone(), |n| tidy_name(&n));
            Some(Quote {
                name,
                price,
                change: number(&q["regularMarketChange"]).unwrap_or(0.0),
                change_pct: number(&q["regularMarketChangePercent"]).unwrap_or(0.0),
                currency: text(&q["currency"]).unwrap_or_default(),
                exchange: text(&q["fullExchangeName"]).unwrap_or_default(),
                timezone: text(&q["exchangeTimezoneName"]).unwrap_or_else(|| "UTC".into()),
                kind: text(&q["quoteType"]).unwrap_or_default(),
                market_cap: number(&q["marketCap"]),
                volume: number(&q["regularMarketVolume"]).filter(|v| *v > 0.0),
                day_low: number(&q["regularMarketDayLow"]),
                day_high: number(&q["regularMarketDayHigh"]),
                year_low: number(&q["fiftyTwoWeekLow"]),
                year_high: number(&q["fiftyTwoWeekHigh"]),
                time: q["regularMarketTime"].as_i64().unwrap_or(0),
                open: q["marketState"] == "REGULAR",
                delay_minutes: q["exchangeDataDelayedBy"].as_u64().unwrap_or(0) as u32,
                decimals: decimals(&q["priceHint"], price),
                source: "Yahoo Finance",
                symbol,
            })
        })
        .collect()
}

fn spark_rows(body: &Value) -> impl Iterator<Item = (&Value, &Value)> {
    body["spark"]["result"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|row| (&row["response"][0], &row["response"][0]["meta"]))
        .filter(|(_, meta)| meta.is_object())
}

/// The last daily close before the session the current price belongs to. The metadata has one
/// too, but between the close and the next opening it's a day behind.
fn close_before(row: &Value, meta: &Value) -> Option<f64> {
    let zone = super::zone(meta["exchangeTimezoneName"].as_str().unwrap_or("UTC"));
    let today = super::local(zone, meta["regularMarketTime"].as_i64()?).date_naive();
    let times = row["timestamp"].as_array()?;
    let closes = row["indicators"]["quote"][0]["close"].as_array()?;
    times
        .iter()
        .zip(closes)
        .rev()
        .filter(|(t, _)| t.as_i64().is_some_and(|t| super::local(zone, t).date_naive() < today))
        .find_map(|(_, close)| number(close))
}

fn parse_spark_quotes(body: &Value) -> Vec<Quote> {
    let now = chrono::Utc::now().timestamp();
    spark_rows(body)
        .filter_map(|(row, meta)| {
            let symbol = text(&meta["symbol"])?;
            let price = number(&meta["regularMarketPrice"])?;
            let before = close_before(row, meta).filter(|p| *p != 0.0).unwrap_or(price);
            Some(Quote {
                name: text(&meta["longName"])
                    .or_else(|| text(&meta["shortName"]))
                    .map_or_else(|| symbol.clone(), |n| tidy_name(&n)),
                price,
                change: price - before,
                change_pct: (price / before - 1.0) * 100.0,
                currency: text(&meta["currency"]).unwrap_or_default(),
                exchange: text(&meta["fullExchangeName"]).unwrap_or_default(),
                timezone: text(&meta["exchangeTimezoneName"]).unwrap_or_else(|| "UTC".into()),
                kind: text(&meta["instrumentType"]).unwrap_or_default(),
                market_cap: None,
                volume: number(&meta["regularMarketVolume"]).filter(|v| *v > 0.0),
                day_low: number(&meta["regularMarketDayLow"]),
                day_high: number(&meta["regularMarketDayHigh"]),
                year_low: number(&meta["fiftyTwoWeekLow"]),
                year_high: number(&meta["fiftyTwoWeekHigh"]),
                time: meta["regularMarketTime"].as_i64().unwrap_or(0),
                open: is_open(&meta["currentTradingPeriod"]["regular"], now),
                delay_minutes: 15,
                decimals: decimals(&meta["priceHint"], price),
                source: "Yahoo Finance",
                symbol,
            })
        })
        .collect()
}

fn parse_sparks(body: &Value) -> Vec<Spark> {
    spark_rows(body)
        .filter_map(|(row, meta)| {
            let session = &meta["currentTradingPeriod"]["regular"];
            Some(Spark {
                symbol: text(&meta["symbol"])?,
                price: number(&meta["regularMarketPrice"])?,
                // The close before the first bar, whatever the range.
                previous_close: number(&meta["chartPreviousClose"])
                    .or_else(|| number(&meta["previousClose"])),
                timezone: text(&meta["exchangeTimezoneName"]).unwrap_or_else(|| "UTC".into()),
                session: session["start"].as_i64().zip(session["end"].as_i64()),
                closes: row["indicators"]["quote"][0]["close"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(number)
                    .collect(),
            })
        })
        .collect()
}

fn parse_series(body: &Value, interval: Interval) -> Result<Series> {
    let result = &body["chart"]["result"][0];
    let meta = &result["meta"];
    let symbol = text(&meta["symbol"]).ok_or(MarketError::NotFound)?;
    let timezone = text(&meta["exchangeTimezoneName"]).unwrap_or_else(|| "UTC".into());
    let rows = &result["indicators"]["quote"][0];
    let times = result["timestamp"].as_array().ok_or(MarketError::NotFound)?;
    let candles: Vec<Candle> = times
        .iter()
        .enumerate()
        .filter_map(|(i, t)| {
            // Until the next session, Yahoo leaves the latest close empty.
            let c = number(&rows["close"][i]).or_else(|| {
                let live = i + 1 == times.len() && meta["regularMarketTime"].as_i64() >= t.as_i64();
                number(&meta["regularMarketPrice"]).filter(|_| live)
            })?;
            let or_close = |field: &str| number(&rows[field][i]).unwrap_or(c);
            let (o, h, l) = (or_close("open"), or_close("high"), or_close("low"));
            Some(Candle {
                t: t.as_i64()?,
                o,
                h: h.max(o).max(c),
                l: l.min(o).min(c),
                c,
                v: number(&rows["volume"][i]).unwrap_or(0.0),
            })
        })
        .collect();
    let price = candles.last().ok_or(MarketError::NotFound)?.c;
    Ok(Series {
        candles: super::merge_bars(candles, interval, super::zone(&timezone)),
        symbol,
        timezone,
        currency: text(&meta["currency"]).unwrap_or_default(),
        decimals: decimals(&meta["priceHint"], price),
    })
}

fn parse_news(body: &Value) -> Vec<News> {
    body["news"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|n| {
            Some(News {
                title: text(&n["title"])?,
                publisher: text(&n["publisher"]).unwrap_or_default(),
                // Links go straight into the page, so only accept the web.
                url: text(&n["link"]).filter(|u| u.starts_with("https://"))?,
                time: n["providerPublishTime"].as_i64()?,
                symbols: n["relatedTickers"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|s| super::clean_symbol(s.as_str()?))
                    .take(3)
                    .collect(),
            })
        })
        .collect()
}

fn parse_search(body: &Value) -> Vec<Hit> {
    const KINDS: [&str; 6] = ["EQUITY", "ETF", "INDEX", "CRYPTOCURRENCY", "CURRENCY", "MUTUALFUND"];
    body["quotes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|q| {
            let kind = text(&q["quoteType"]).filter(|k| KINDS.contains(&k.as_str()))?;
            let symbol = super::clean_symbol(q["symbol"].as_str()?)?;
            Some(Hit {
                name: text(&q["longname"])
                    .or_else(|| text(&q["shortname"]))
                    .map_or_else(|| symbol.clone(), |n| tidy_name(&n)),
                exchange: text(&q["exchDisp"]).unwrap_or_default(),
                kind,
                symbol,
            })
        })
        .take(10)
        .collect()
}

fn parse_periods(rows: &Value) -> Vec<Period> {
    rows.as_array()
        .into_iter()
        .flatten()
        .filter_map(|row| {
            let label = match &row["date"] {
                Value::Number(year) => year.to_string(),
                // "4Q2025" reads better as "Q4 2025".
                Value::String(s) => match s.split_once('Q') {
                    Some((quarter, year)) => format!("Q{quarter} {year}"),
                    None => s.clone(),
                },
                _ => return None,
            };
            Some(Period {
                label,
                revenue: number(&row["revenue"])?,
                earnings: number(&row["earnings"])?,
            })
        })
        .collect()
}

fn parse_company(r: &Value) -> Company {
    let (profile, detail) = (&r["assetProfile"], &r["summaryDetail"]);
    let (money, stats) = (&r["financialData"], &r["defaultKeyStatistics"]);
    let calendar = &r["calendarEvents"];
    let positive = |v: &Value| number(v).filter(|n| *n > 0.0);
    let day = |v: &Value| number(v).map(|n| n as i64);
    let trend = &r["recommendationTrend"]["trend"][0];
    let ratings = ["strongBuy", "buy", "hold", "sell", "strongSell"]
        .map(|k| trend[k].as_u64().unwrap_or(0) as u32);
    Company {
        sector: text(&profile["sector"]),
        industry: text(&profile["industry"]),
        summary: text(&profile["longBusinessSummary"]),
        website: text(&profile["website"])
            .filter(|u| u.starts_with("https://") || u.starts_with("http://")),
        country: text(&profile["country"]),
        city: text(&profile["city"]),
        employees: number(&profile["fullTimeEmployees"]),
        trailing_pe: number(&detail["trailingPE"]),
        forward_pe: number(&detail["forwardPE"]).or_else(|| number(&stats["forwardPE"])),
        eps: number(&stats["trailingEps"]),
        beta: number(&detail["beta"]).or_else(|| number(&stats["beta"])),
        price_to_book: number(&stats["priceToBook"]),
        average_volume: positive(&detail["averageVolume"]),
        shares: positive(&stats["sharesOutstanding"]),
        dividend_rate: positive(&detail["dividendRate"]),
        dividend_yield: positive(&detail["dividendYield"]),
        ex_dividend: day(&detail["exDividendDate"]),
        payout_ratio: positive(&detail["payoutRatio"]),
        next_earnings: day(&calendar["earnings"]["earningsDate"][0]),
        gross_margin: number(&money["grossMargins"]).filter(|m| *m != 0.0),
        operating_margin: number(&money["operatingMargins"]),
        net_margin: number(&money["profitMargins"]),
        return_on_equity: number(&money["returnOnEquity"]),
        // Yahoo sends this one as a percentage already.
        debt_to_equity: number(&money["debtToEquity"]).map(|v| v / 100.0),
        free_cash_flow: number(&money["freeCashflow"]),
        cash: number(&money["totalCash"]),
        debt: number(&money["totalDebt"]),
        target_low: positive(&money["targetLowPrice"]),
        target_mean: positive(&money["targetMeanPrice"]),
        target_high: positive(&money["targetHighPrice"]),
        analysts: positive(&money["numberOfAnalystOpinions"]),
        ratings: (ratings.iter().sum::<u32>() > 0).then_some(ratings),
        financial_currency: text(&money["financialCurrency"])
            .or_else(|| text(&r["earnings"]["financialCurrency"])),
        yearly: parse_periods(&r["earnings"]["financialsChart"]["yearly"]),
        quarterly: parse_periods(&r["earnings"]["financialsChart"]["quarterly"]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn quotes_without_a_price_are_dropped() {
        let quotes = parse_quotes(&json!({"quoteResponse": {"result": [
            {"symbol": "SAP.DE", "longName": "SAP SE                        I", "regularMarketPrice": 189.38,
             "regularMarketChangePercent": -1.5, "marketState": "REGULAR", "priceHint": 2},
            {"symbol": "GONE"}
        ]}}));
        assert_eq!(quotes.len(), 1);
        assert_eq!(quotes[0].name, "SAP SE");
        assert!(quotes[0].open && quotes[0].market_cap.is_none());
    }

    #[test]
    fn small_prices_keep_their_digits() {
        assert_eq!(decimals(&json!(2), 341.5), 2);
        assert_eq!(decimals(&json!(4), 1.0697), 4);
        assert_eq!(decimals(&json!(2), 0.000_008), 8);
        assert_eq!(decimals(&Value::Null, 0.5), 4);
    }

    #[test]
    fn series_skips_empty_rows_and_repairs_highs() {
        let body = json!({"chart": {"result": [{
            "meta": {"symbol": "X", "exchangeTimezoneName": "UTC", "currency": "USD"},
            "timestamp": [86400, 172_800, 259_200],
            "indicators": {"quote": [{"open": [1.0, null, 3.0], "high": [1.5, null, 2.0],
                "low": [0.5, null, 2.5], "close": [1.2, null, 3.5], "volume": [10, null, null]}]}
        }]}});
        let series = parse_series(&body, Interval::Day).unwrap();
        assert_eq!(series.candles.len(), 2);
        assert_eq!((series.candles[1].h, series.candles[1].l), (3.5, 2.5));
    }

    #[test]
    fn a_finished_day_without_a_close_uses_the_last_price() {
        let body = json!({"chart": {"result": [{
            "meta": {"symbol": "X", "exchangeTimezoneName": "UTC", "currency": "USD",
                "regularMarketPrice": 2.4, "regularMarketTime": 200_000},
            "timestamp": [86400, 172_800],
            "indicators": {"quote": [{"open": [1.0, 2.0], "high": [1.5, 2.5],
                "low": [0.5, 1.9], "close": [1.2, null], "volume": [10, 20]}]}
        }]}});
        let series = parse_series(&body, Interval::Day).unwrap();
        assert_eq!(series.candles.iter().map(|c| c.c).collect::<Vec<_>>(), [1.2, 2.4]);
    }

    #[test]
    fn fallback_quotes_compare_with_the_previous_session() {
        let body = json!({"spark": {"result": [{"response": [{
            "meta": {"symbol": "X", "exchangeTimezoneName": "UTC", "chartPreviousClose": 50.0,
                "previousClose": 60.0, "regularMarketPrice": 110.0, "regularMarketTime": 200_000},
            "timestamp": [0, 86400, 172_800],
            "indicators": {"quote": [{"close": [90.0, 100.0, null]}]}
        }]}]}});
        let quotes = parse_spark_quotes(&body);
        assert!((quotes[0].change_pct - 10.0).abs() < 1e-9);
    }

    #[test]
    fn currency_pairs_answer_to_both_names() {
        let rows = ["USDCAD=X".to_owned(), "PLN=X".into(), "EURUSD=X".into(), "AAPL".into()];
        let asked = ["CAD=X", "USDCAD=X", "USDPLN=X", "EURUSD=X", "USD=X", "AAPL", "MSFT"];
        let found = answer_to(asked.into_iter(), &rows, |r| r, |_, symbol| symbol);
        assert_eq!(found, ["CAD=X", "USDCAD=X", "USDPLN=X", "EURUSD=X", "AAPL"]);
    }

    #[test]
    fn unknown_symbols_are_not_found() {
        let body = json!({"chart": {"result": null, "error": {"code": "Not Found"}}});
        assert!(matches!(parse_series(&body, Interval::Day), Err(MarketError::NotFound)));
    }

    #[test]
    fn news_links_must_be_https() {
        let news = parse_news(&json!({"news": [
            {"title": "a", "link": "javascript:alert(1)", "providerPublishTime": 1},
            {"title": "b", "link": "https://example.com", "providerPublishTime": 1,
             "relatedTickers": ["AAPL", "bad ticker"]}
        ]}));
        assert_eq!(news.len(), 1);
        assert_eq!(news[0].symbols, ["AAPL"]);
    }

    #[test]
    fn company_reads_wrapped_numbers() {
        let company = parse_company(&json!({
            "summaryDetail": {"trailingPE": {"raw": 38.0, "fmt": "38.00"}, "dividendYield": {}},
            "assetProfile": {"website": "javascript:alert(1)"},
            "financialData": {"debtToEquity": {"raw": 84.286}},
            "earnings": {"financialsChart": {
                "yearly": [{"date": 2025, "revenue": {"raw": 10.0}, "earnings": {"raw": 2.0}}],
                "quarterly": [{"date": "4Q2025", "revenue": {"raw": 3.0}, "earnings": {"raw": 1.0}}]
            }}
        }));
        assert_eq!(company.trailing_pe, Some(38.0));
        assert!(company.dividend_yield.is_none() && company.website.is_none());
        assert_eq!(company.debt_to_equity, Some(0.84286));
        assert_eq!(company.yearly[0].label, "2025");
        assert_eq!(company.quarterly[0].label, "Q4 2025");
    }
}
