//! The ratios on a stock page, worked out from Finnhub's yearly figures and the price on screen.
//! Ported from OpenStock's `lib/stock-metrics.ts`.
//!
//! Finnhub's own dividend yield lags by months. For companies from outside the US its per-share
//! figures can be per home-market share, in pence or yuan, even when the company reports in
//! dollars. A wrong figure is worse than none, so those are left out.

use serde::Deserialize;

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Metric {
    #[serde(rename = "dividendIndicatedAnnual")]
    pub dividend: Option<f64>,
    #[serde(rename = "epsTTM")]
    pub eps: Option<f64>,
    #[serde(rename = "peTTM")]
    pub pe: Option<f64>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Ratios {
    pub dividend_yield: Option<f64>,
    pub eps: Option<f64>,
    pub pe: Option<f64>,
}

const MAX_YIELD: f64 = 25.0;

fn positive(n: Option<f64>) -> Option<f64> {
    n.filter(|n| n.is_finite() && *n > 0.0)
}

/// `currency` is the one the company reports in.
pub fn ratios(
    metric: &Metric,
    price: Option<f64>,
    country: Option<&str>,
    currency: Option<&str>,
) -> Ratios {
    let Some(price) = positive(price).filter(|_| currency == Some("USD")) else {
        return Ratios::default();
    };
    // Is the EPS for the share this price is for? Then price / EPS is near Finnhub's own P/E.
    // Berkshire B comes with class A's EPS. US companies get more room: their P/E may be from
    // before a big move.
    let american = country == Some("US");
    let gap = positive(metric.eps)
        .zip(positive(metric.pe))
        .map(|(eps, pe)| (price / eps / pe - 1.0).abs());
    let same_share = gap.map_or(american, |gap| gap < if american { 0.5 } else { 0.15 });
    let eps = metric.eps.filter(|eps| same_share && eps.is_finite());
    Ratios {
        dividend_yield: positive(metric.dividend)
            .filter(|_| american && same_share)
            .map(|dividend| dividend / price * 100.0)
            .filter(|share| *share < MAX_YIELD),
        eps,
        pe: match positive(eps) {
            Some(eps) => Some(price / eps),
            None => positive(metric.pe).filter(|_| american),
        },
    }
}

/// The market cap in millions of dollars, or none when it isn't in dollars. For foreign companies
/// Finnhub counts in the home market's currency and doesn't say so. It is in dollars when each
/// share comes out at the US price.
pub fn dollar_cap(
    country: Option<&str>,
    cap: Option<f64>,
    shares: Option<f64>,
    price: Option<f64>,
) -> Option<f64> {
    let cap = positive(cap)?;
    if country == Some("US") {
        return Some(cap);
    }
    let (shares, price) = positive(shares).zip(positive(price))?;
    ((cap / shares / price - 1.0).abs() < 0.06).then_some(cap)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    #[test]
    fn matches_openstock_case_by_case() {
        type Row = (Metric, Option<f64>, Value, Value, Value, Option<f64>);
        let rows: Vec<Row> =
            serde_json::from_str(include_str!("../tests/fixtures/ratios.json")).unwrap();
        assert_eq!(rows.len(), 400);
        for (metric, price, company, expected, cap, dollars) in rows {
            let country = company["country"].as_str();
            let got = ratios(&metric, price, country, company["currency"].as_str());
            for (got, key) in
                [(got.dividend_yield, "dividendYield"), (got.eps, "eps"), (got.pe, "pe")]
            {
                let same = match (got, expected[key].as_f64()) {
                    (Some(a), Some(b)) => (a - b).abs() < 1e-9,
                    (a, b) => a == b,
                };
                assert!(same, "{key}: {got:?}, not {}: {metric:?} {price:?}", expected[key]);
            }
            let (size, shares) = (&cap["marketCapitalization"], &cap["shareOutstanding"]);
            assert_eq!(dollar_cap(country, size.as_f64(), shares.as_f64(), price), dollars);
        }
    }
}
