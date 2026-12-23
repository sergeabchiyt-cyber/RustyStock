//! News rated for relevance, with its effect on the stock, from AlphAI. Ported from OpenStock's
//! `lib/actions/alphai.actions.ts` and `alphai.helpers.ts`.

use super::{Error, encode, http_client};
use serde_json::Value;
use std::{collections::HashSet, time::Duration};

const MAX_ITEMS: usize = 5;
/// From 5 up it is company news. Recaps of known events score lower.
const MIN_RELEVANCE: i64 = 5;
const MAX_IMPACT: usize = 240;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Story {
    pub title: String,
    pub url: String,
    pub source: String,
    /// Unix seconds.
    pub published: Option<i64>,
    pub relevance: i64,
    /// `positive`, `neutral` or `negative` for this stock.
    pub sentiment: Option<&'static str>,
    pub impact: Option<String>,
    /// Outlets that covered the same story.
    pub outlets: i64,
}

pub struct Alphai {
    http: reqwest::Client,
    base: String,
    key: String,
}

/// Bare US tickers, Yahoo-suffixed listings and `BTC-USD` pairs. Anything else can't match, so it
/// never spends one of the free plan's 100 requests a day.
pub fn covers(symbol: &str) -> bool {
    (1..=20).contains(&symbol.len())
        && symbol.starts_with(|c: char| c.is_ascii_alphanumeric())
        && symbol.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || ".-".contains(c))
}

fn text(value: &Value) -> Option<&str> {
    value.as_str().map(str::trim).filter(|text| !text.is_empty())
}

fn shorten(text: &str) -> String {
    if text.chars().count() <= MAX_IMPACT {
        return text.to_owned();
    }
    let kept: String = text.chars().take(MAX_IMPACT - 1).collect();
    format!("{}…", kept.trim_end())
}

fn story(symbol: &str, row: &Value) -> Option<Story> {
    let (original, enrichment) = (&row["original"], &row["enrichment"]);
    let url = text(&original["url"])
        .filter(|url| url.starts_with("https://") || url.starts_with("http://"))?;
    let host = url.split('/').nth(2)?;
    let relevance = enrichment["relevance_score"].as_i64()?;
    if !(MIN_RELEVANCE..=10).contains(&relevance) {
        return None;
    }
    // An article about two companies has one analysis for each. Only this page's counts.
    let analyses = enrichment["ai_trading_insights"]["ticker_analysis"].as_array();
    let analysis = analyses
        .into_iter()
        .flatten()
        .find(|row| text(&row["ticker"]).is_some_and(|t| t.eq_ignore_ascii_case(symbol)))
        .map(|row| &row["impact_analysis"]);
    Some(Story {
        title: text(&original["title"])?.to_owned(),
        url: url.to_owned(),
        source: text(&original["source"])
            .or_else(|| text(&original["source_domain"]))
            .unwrap_or(host)
            .to_owned(),
        published: text(&original["time_published"])
            .and_then(|time| chrono::DateTime::parse_from_rfc3339(time).ok())
            .map(|time| time.timestamp()),
        relevance,
        sentiment: analysis.and_then(|a| {
            ["positive", "neutral", "negative"].into_iter().find(|s| a["sentiment"] == *s)
        }),
        impact: analysis.and_then(|a| text(&a["summary"])).map(shorten),
        outlets: row["sources_count"].as_i64().filter(|n| *n > 1).unwrap_or(1),
    })
}

fn stories(symbol: &str, body: &Value) -> Option<Vec<Story>> {
    let mut seen = HashSet::new();
    let stories: Vec<Story> = body["results"]
        .as_array()?
        .iter()
        .filter_map(|row| {
            let story = story(symbol, row)?;
            let id = text(&row["original"]["uid"]).unwrap_or(&story.url).to_owned();
            (seen.insert(id) && seen.insert(format!("url {}", story.url))).then_some(story)
        })
        .take(MAX_ITEMS)
        .collect();
    (!stories.is_empty()).then_some(stories)
}

impl Alphai {
    pub fn new(base: &str, key: &str) -> Self {
        Self {
            http: http_client(Duration::from_secs(5)),
            base: base.to_owned(),
            key: key.to_owned(),
        }
    }

    pub async fn news(&self, symbol: &str) -> Result<Option<Vec<Story>>, Error> {
        // One row for each story, so five reprints of the same event don't fill the card.
        let url = format!(
            "{}/api/news/?symbol={}&page_size={MAX_ITEMS}&min_relevance={MIN_RELEVANCE}\
             &collapse=story",
            self.base,
            encode(symbol)
        );
        let response = self
            .http
            .get(url)
            .bearer_auth(&self.key)
            .header("Accept", "application/json")
            .send()
            .await?;
        if !response.status().is_success() {
            return Err(Error::Status(response.status().as_u16()));
        }
        Ok(stories(symbol, &response.json().await?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn row(uid: &str, url: &str, relevance: i64) -> Value {
        json!({
            "sources_count": 3,
            "original": {
                "uid": uid, "url": url, "title": " Chips up ", "source_domain": "a.example",
                "time_published": "2026-12-20T10:00:00Z",
            },
            "enrichment": {
                "relevance_score": relevance,
                "ai_trading_insights": {"ticker_analysis": [
                    {"ticker": "MSFT", "impact_analysis": {"sentiment": "negative"}},
                    {"ticker": "nvda", "impact_analysis":
                        {"sentiment": "positive", "summary": "x".repeat(300)}},
                ]},
            },
        })
    }

    #[test]
    fn reads_the_analysis_of_its_own_symbol() {
        let story = story("NVDA", &row("1", "https://a.example/1", 7)).unwrap();
        assert_eq!((story.title.as_str(), story.source.as_str()), ("Chips up", "a.example"));
        assert_eq!((story.sentiment, story.outlets), (Some("positive"), 3));
        assert_eq!(story.impact.unwrap().chars().count(), 240);
        assert_eq!(story.published, Some(1_797_760_800));
    }

    #[test]
    fn leaves_out_repeats_low_scores_and_odd_links() {
        let body = json!({"results": [
            row("1", "https://a.example/1", 7), row("1", "https://a.example/2", 7),
            row("2", "https://a.example/1", 7), row("3", "https://a.example/3", 4),
            row("4", "javascript:alert(1)", 9), {},
        ]});
        assert_eq!(stories("NVDA", &body).unwrap().len(), 1);
        assert_eq!(stories("NVDA", &json!({"results": []})), None);
        assert_eq!(stories("NVDA", &json!({"detail": "limit"})), None);
    }

    #[test]
    fn knows_what_it_can_ask_about() {
        assert!(covers("BRK.B") && covers("BTC-USD"));
        assert!(!covers("BINANCE:BTCUSDT") && !covers(".SR") && !covers(""));
    }
}
