//! What people say about a stock on Reddit, X, in the news and on Polymarket, from Adanos.
//! Ported from OpenStock's `lib/actions/adanos.actions.ts` and `adanos.helpers.ts`.

use super::{Error, encode, http_client};
use serde_json::Value;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Reddit,
    X,
    News,
    Polymarket,
}

impl Source {
    pub const ALL: [Self; 4] = [Self::Reddit, Self::X, Self::News, Self::Polymarket];

    fn id(self) -> &'static str {
        match self {
            Self::Reddit => "reddit",
            Self::X => "x",
            Self::News => "news",
            Self::Polymarket => "polymarket",
        }
    }

    /// News has a translated label.
    pub fn label(self) -> &'static str {
        match self {
            Self::Reddit => "Reddit",
            Self::X => "X.com",
            Self::News => "News",
            Self::Polymarket => "Polymarket",
        }
    }

    fn metric(self) -> &'static str {
        if self == Self::Polymarket { "trade_count" } else { "mentions" }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Insight {
    pub source: Source,
    pub buzz: f64,
    pub bullish: Option<f64>,
    /// `rising`, `falling` or `stable`.
    pub trend: Option<&'static str>,
    /// Mentions, or trades on Polymarket.
    pub count: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Sentiment {
    pub buzz: f64,
    pub bullish: Option<f64>,
    /// The key of its words in `messages/*.json`.
    pub alignment: &'static str,
    pub sources: Vec<Insight>,
}

pub struct Adanos {
    http: reqwest::Client,
    base: String,
    key: String,
}

fn number(value: &Value) -> Option<f64> {
    match value {
        Value::String(text) => text.trim().parse().ok(),
        other => other.as_f64(),
    }
    .filter(|n: &f64| n.is_finite())
}

fn tenth(value: f64) -> f64 {
    (value * 10.0 + 0.5).floor() / 10.0
}

fn average(values: &[f64]) -> Option<f64> {
    (!values.is_empty()).then(|| values.iter().sum::<f64>() / values.len() as f64)
}

fn insight(source: Source, row: &Value) -> Option<Insight> {
    Some(Insight {
        source,
        buzz: tenth(number(&row["buzz_score"])?),
        bullish: number(&row["bullish_pct"]),
        trend: ["rising", "falling", "stable"].into_iter().find(|trend| row["trend"] == *trend),
        count: (number(&row[source.metric()])? + 0.5).floor() as i64,
    })
}

fn alignment(bullish: &[f64]) -> &'static str {
    let Some(average) = average(bullish) else {
        return "noSentimentMix";
    };
    if bullish.len() == 1 {
        return "singleSourceView";
    }
    let low = bullish.iter().copied().fold(f64::INFINITY, f64::min);
    let high = bullish.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    match high - low {
        spread if spread <= 12.0 && average >= 60.0 => "bullishAlignment",
        spread if spread <= 12.0 && average <= 40.0 => "bearishAlignment",
        spread if spread <= 12.0 => "tightAlignment",
        spread if spread >= 25.0 => "wideDivergence",
        _ => "mixed",
    }
}

pub fn combine(sources: Vec<Insight>) -> Option<Sentiment> {
    let buzz: Vec<f64> = sources.iter().map(|s| s.buzz).collect();
    let bullish: Vec<f64> = sources.iter().filter_map(|s| s.bullish).collect();
    Some(Sentiment {
        buzz: tenth(average(&buzz)?),
        bullish: average(&bullish).map(tenth),
        alignment: alignment(&bullish),
        sources,
    })
}

impl Adanos {
    pub fn new(base: &str, key: &str) -> Self {
        Self {
            http: http_client(Duration::from_secs(5)),
            base: base.to_owned(),
            key: key.to_owned(),
        }
    }

    /// The last seven days on one source. None when it says nothing about the stock.
    pub async fn source(&self, source: Source, symbol: &str) -> Result<Option<Insight>, Error> {
        let url = format!(
            "{}/{}/stocks/v1/compare?tickers={}&days=7",
            self.base,
            source.id(),
            encode(symbol)
        );
        let response = self.http.get(url).header("X-API-Key", &self.key).send().await?;
        match response.status().as_u16() {
            404 => Ok(None),
            200..=299 => {
                let body: Value = response.json().await?;
                let rows = body["stocks"].as_array();
                let row = rows.into_iter().flatten().find(|row| {
                    row["ticker"].as_str().is_some_and(|t| t.eq_ignore_ascii_case(symbol))
                });
                Ok(row.and_then(|row| insight(source, row)))
            }
            status => Err(Error::Status(status)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reads_a_row_and_skips_incomplete_ones() {
        let row = json!({"buzz_score": "71.26", "mentions": 1200.4, "bullish_pct": 63, "trend": "rising"});
        let read = insight(Source::Reddit, &row).unwrap();
        assert_eq!((read.buzz, read.count, read.trend), (71.3, 1200, Some("rising")));
        assert_eq!(insight(Source::Polymarket, &row), None, "it counts trades");
        assert_eq!(insight(Source::X, &json!({"buzz_score": 5, "trend": "up"})), None);
    }

    #[test]
    fn says_how_far_the_sources_agree() {
        assert_eq!(alignment(&[]), "noSentimentMix");
        assert_eq!(alignment(&[80.0]), "singleSourceView");
        assert_eq!(alignment(&[60.0, 72.0]), "bullishAlignment");
        assert_eq!(alignment(&[30.0, 40.0]), "bearishAlignment");
        assert_eq!(alignment(&[45.0, 55.0]), "tightAlignment");
        assert_eq!(alignment(&[30.0, 55.0]), "wideDivergence");
        assert_eq!(alignment(&[30.0, 50.0]), "mixed");
    }

    #[test]
    fn averages_what_answered() {
        let one = |source, buzz, bullish| Insight { source, buzz, bullish, trend: None, count: 1 };
        let all = combine(vec![
            one(Source::Reddit, 50.0, Some(61.0)),
            one(Source::News, 60.5, None),
        ])
        .unwrap();
        assert_eq!((all.buzz, all.bullish, all.alignment), (55.3, Some(61.0), "singleSourceView"));
        assert_eq!(combine(Vec::new()), None);
    }
}
