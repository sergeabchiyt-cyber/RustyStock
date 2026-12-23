//! Recent filings from the SEC's EDGAR. The SEC asks every client for a contact address.

use super::{Filing, MarketError, Result};
use serde_json::Value;
use std::time::Duration;

pub struct Sec {
    http: reqwest::Client,
    base: String,
}

impl Sec {
    pub fn new(base: &str, contact: &str) -> Self {
        Self {
            http: reqwest::Client::builder()
                .user_agent(format!("RustyStock/{} {contact}", env!("CARGO_PKG_VERSION")))
                .timeout(Duration::from_secs(10))
                .build()
                .expect("SEC_CONTACT_EMAIL must be plain ASCII"),
            base: base.to_owned(),
        }
    }

    pub async fn filings(&self, cik: u32) -> Result<Vec<Filing>> {
        let url = format!("{}/submissions/CIK{cik:010}.json", self.base);
        let response = self.http.get(url).send().await?;
        if !response.status().is_success() {
            return Err(MarketError::Upstream(format!("SEC HTTP {}", response.status())));
        }
        Ok(parse(&response.json().await?, cik))
    }
}

/// The forms people actually read. Insider trades and prospectus noise are left out.
fn describe(form: &str) -> Option<&'static str> {
    Some(match form.trim_end_matches("/A") {
        "10-K" => "Annual report",
        "10-Q" => "Quarterly report",
        "8-K" => "Current report",
        "20-F" | "40-F" => "Annual report (foreign issuer)",
        "6-K" => "Current report (foreign issuer)",
        "DEF 14A" => "Proxy statement",
        "S-1" => "Registration statement",
        _ => return None,
    })
}

fn parse(body: &Value, cik: u32) -> Vec<Filing> {
    let recent = &body["filings"]["recent"];
    let forms = recent["form"].as_array();
    forms
        .into_iter()
        .flatten()
        .enumerate()
        .filter_map(|(i, form)| {
            let form = form.as_str()?;
            let folder = recent["accessionNumber"][i].as_str()?.replace('-', "");
            let document = recent["primaryDocument"][i].as_str()?;
            Some(Filing {
                description: describe(form)?.to_owned(),
                form: form.to_owned(),
                date: recent["filingDate"][i].as_str()?.to_owned(),
                url: format!("https://www.sec.gov/Archives/edgar/data/{cik}/{folder}/{document}"),
            })
        })
        .take(8)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn keeps_reports_and_drops_insider_forms() {
        let filings = parse(
            &json!({"filings": {"recent": {
                "form": ["4", "10-Q", "8-K/A"],
                "accessionNumber": ["1-2-3", "0000320193-26-000010", "0000320193-26-000011"],
                "primaryDocument": ["x.xml", "q.htm", "k.htm"],
                "filingDate": ["2026-12-01", "2026-11-01", "2026-10-01"]
            }}}),
            320_193,
        );
        assert_eq!(filings.len(), 2);
        assert_eq!(
            filings[0].url,
            "https://www.sec.gov/Archives/edgar/data/320193/000032019326000010/q.htm"
        );
        assert_eq!(filings[1].description, "Current report");
    }
}
