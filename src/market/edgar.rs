//! Company facts and report dates from SEC EDGAR. Ported from OpenStock's `lib/seo/edgar.ts`.

use super::{Error, http_client};
use serde_json::Value;
use std::time::{Duration, Instant};

const ANNUAL: [&str; 6] = ["10-K", "20-F", "40-F", "10-K/A", "20-F/A", "40-F/A"];
const QUARTERLY: [&str; 2] = ["10-Q", "10-Q/A"];
/// The SEC allows 10 requests a second.
const GAP: Duration = Duration::from_millis(125);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Filing {
    pub form: String,
    /// YYYY-MM-DD.
    pub filed: String,
    pub description: String,
    pub url: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Company {
    pub sic: String,
    pub sic_description: String,
    /// Month from 0, and day.
    pub fiscal_year_end: Option<(usize, u32)>,
    pub state: String,
    pub annual: Option<Filing>,
    pub quarterly: Option<Filing>,
}

pub struct Edgar {
    http: reqwest::Client,
    base: String,
    user_agent: String,
    next_slot: tokio::sync::Mutex<Option<Instant>>,
}

pub fn browse_url(cik: &str) -> String {
    let cik = cik.trim_start_matches('0');
    format!("https://www.sec.gov/edgar/browse/?CIK={cik}&owner=exclude")
}

fn pick(recent: &Value, forms: &[&str], cik: &str) -> Option<Filing> {
    let column = |name: &str, at: usize| recent[name][at].as_str().filter(|text| !text.is_empty());
    let filed = recent["form"].as_array()?;
    forms.iter().find_map(|form| {
        let at = filed.iter().position(|each| each == form)?;
        let document = column("primaryDocument", at)?;
        let number = column("accessionNumber", at)?.replace('-', "");
        let cik = cik.trim_start_matches('0');
        Some(Filing {
            form: (*form).to_owned(),
            filed: column("filingDate", at)?.to_owned(),
            description: column("primaryDocDescription", at).unwrap_or(form).to_owned(),
            url: format!("https://www.sec.gov/Archives/edgar/data/{cik}/{number}/{document}"),
        })
    })
}

/// "0926" is 26 September.
fn fiscal_year_end(mmdd: &str) -> Option<(usize, u32)> {
    let digits = mmdd.len() == 4 && mmdd.bytes().all(|b| b.is_ascii_digit());
    let (month, day): (usize, u32) = digits
        .then(|| (mmdd[..2].parse().ok(), mmdd[2..].parse().ok()))
        .and_then(|(m, d)| m.zip(d))?;
    ((1..=12).contains(&month) && (1..=31).contains(&day)).then(|| (month - 1, day))
}

fn parse(cik: &str, body: &Value) -> Company {
    let text = |name: &str| body[name].as_str().unwrap_or_default().to_owned();
    let recent = &body["filings"]["recent"];
    let state = text("stateOfIncorporation");
    Company {
        sic: text("sic"),
        sic_description: text("sicDescription"),
        fiscal_year_end: fiscal_year_end(&text("fiscalYearEnd")),
        state: state_name(&state).map_or(state, str::to_owned),
        annual: pick(recent, &ANNUAL, cik),
        quarterly: pick(recent, &QUARTERLY, cik),
    }
}

impl Edgar {
    /// `contact` is an email address: the SEC asks every program to name one.
    pub fn new(base: &str, contact: &str) -> Self {
        Self {
            http: http_client(Duration::from_secs(8)),
            base: base.to_owned(),
            user_agent: format!("RustyStock ({contact})"),
            next_slot: tokio::sync::Mutex::default(),
        }
    }

    pub async fn company(&self, cik: &str) -> Result<Company, Error> {
        {
            let mut next = self.next_slot.lock().await;
            if let Some(at) = *next {
                tokio::time::sleep_until(at.into()).await;
            }
            *next = Some(Instant::now() + GAP);
        }
        let response = self
            .http
            .get(format!("{}/submissions/CIK{cik:0>10}.json", self.base))
            .header("User-Agent", &self.user_agent)
            .header("Accept", "application/json")
            .send()
            .await?;
        if !response.status().is_success() {
            return Err(Error::Status(response.status().as_u16()));
        }
        Ok(parse(cik, &response.json().await?))
    }
}

fn state_name(code: &str) -> Option<&'static str> {
    const STATES: [(&str, &str); 51] = [
        ("AL", "Alabama"),
        ("AK", "Alaska"),
        ("AZ", "Arizona"),
        ("AR", "Arkansas"),
        ("CA", "California"),
        ("CO", "Colorado"),
        ("CT", "Connecticut"),
        ("DE", "Delaware"),
        ("DC", "District of Columbia"),
        ("FL", "Florida"),
        ("GA", "Georgia"),
        ("HI", "Hawaii"),
        ("ID", "Idaho"),
        ("IL", "Illinois"),
        ("IN", "Indiana"),
        ("IA", "Iowa"),
        ("KS", "Kansas"),
        ("KY", "Kentucky"),
        ("LA", "Louisiana"),
        ("ME", "Maine"),
        ("MD", "Maryland"),
        ("MA", "Massachusetts"),
        ("MI", "Michigan"),
        ("MN", "Minnesota"),
        ("MS", "Mississippi"),
        ("MO", "Missouri"),
        ("MT", "Montana"),
        ("NE", "Nebraska"),
        ("NV", "Nevada"),
        ("NH", "New Hampshire"),
        ("NJ", "New Jersey"),
        ("NM", "New Mexico"),
        ("NY", "New York"),
        ("NC", "North Carolina"),
        ("ND", "North Dakota"),
        ("OH", "Ohio"),
        ("OK", "Oklahoma"),
        ("OR", "Oregon"),
        ("PA", "Pennsylvania"),
        ("RI", "Rhode Island"),
        ("SC", "South Carolina"),
        ("SD", "South Dakota"),
        ("TN", "Tennessee"),
        ("TX", "Texas"),
        ("UT", "Utah"),
        ("VT", "Vermont"),
        ("VA", "Virginia"),
        ("WA", "Washington"),
        ("WV", "West Virginia"),
        ("WI", "Wisconsin"),
        ("WY", "Wyoming"),
    ];
    STATES.iter().find(|(short, _)| *short == code).map(|(_, name)| *name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reads_the_latest_reports() {
        let body = json!({
            "sic": "3571", "sicDescription": "Electronic Computers", "fiscalYearEnd": "0926",
            "stateOfIncorporation": "CA",
            "filings": {"recent": {
                "form": ["4", "10-Q", "10-K", "10-Q"],
                "filingDate": ["2026-12-01", "2026-08-01", "2026-10-30", "2026-05-01"],
                "accessionNumber": ["0-0-1", "0000320193-26-000090", "0000320193-26-000100", "x"],
                "primaryDocument": ["a.xml", "q3.htm", "10k.htm", "q2.htm"],
                "primaryDocDescription": ["", "10-Q", "", ""],
            }},
        });
        let company = parse("0000320193", &body);
        assert_eq!(company.state, "California");
        assert_eq!(company.fiscal_year_end, Some((8, 26)));
        let annual = company.annual.unwrap();
        assert_eq!((annual.filed.as_str(), annual.description.as_str()), ("2026-10-30", "10-K"));
        assert_eq!(
            annual.url,
            "https://www.sec.gov/Archives/edgar/data/320193/000032019326000100/10k.htm"
        );
        assert_eq!(company.quarterly.unwrap().filed, "2026-08-01");
    }

    #[test]
    fn a_company_without_reports_has_none() {
        assert_eq!(parse("1", &json!({"fiscalYearEnd": "1399"})), Company::default());
    }
}
