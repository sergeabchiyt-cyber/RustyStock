//! The directory of S&P 500 and Nasdaq-100 companies on `/s`: names, sectors and SEC numbers.
//! Ported from OpenStock's `lib/seo/tickers.ts` and `components/site-pages/stocks/find.ts`.

use serde::Deserialize;
use std::{collections::HashMap, sync::LazyLock};

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Ticker {
    pub symbol: String,
    pub name: String,
    pub exchange: String,
    pub sector: String,
    pub sub_industry: String,
    pub cik: String,
    pub indexes: Vec<String>,
}

#[derive(Deserialize)]
struct File {
    tickers: Vec<Ticker>,
}

/// Sorted by symbol.
pub static TICKERS: LazyLock<Vec<Ticker>> = LazyLock::new(|| {
    let file: File = serde_json::from_str(include_str!("../data/us-tickers.json"))
        .expect("data/us-tickers.json");
    file.tickers
});

static BY_SYMBOL: LazyLock<HashMap<&'static str, usize>> = LazyLock::new(|| {
    TICKERS.iter().enumerate().map(|(at, ticker)| (ticker.symbol.as_str(), at)).collect()
});

/// Finds `BRK.B`, and `BRK-B` as other sites write it.
pub fn find(symbol: &str) -> Option<&'static Ticker> {
    let symbol = symbol.trim().to_uppercase();
    let at =
        BY_SYMBOL.get(symbol.as_str()).or_else(|| BY_SYMBOL.get(symbol.replace('-', ".").as_str()));
    at.map(|at| &TICKERS[*at])
}

pub fn index_label(id: &str) -> &str {
    match id {
        "SP500" => "S&P 500",
        "NDX100" => "Nasdaq-100",
        other => other,
    }
}

pub fn sector_anchor(sector: &str) -> String {
    let words: Vec<_> = sector
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
        .collect();
    words.join("-")
}

/// Every sector with its companies, both in alphabetical order.
pub fn by_sector() -> Vec<(&'static str, Vec<&'static Ticker>)> {
    let mut sectors: Vec<(&str, Vec<&Ticker>)> = Vec::new();
    for ticker in TICKERS.iter() {
        match sectors.iter_mut().find(|(sector, _)| *sector == ticker.sector) {
            Some((_, tickers)) => tickers.push(ticker),
            None => sectors.push((&ticker.sector, vec![ticker])),
        }
    }
    sectors.sort_by_key(|(sector, _)| *sector);
    sectors
}

impl Ticker {
    pub fn path(&self) -> String {
        format!("/s/{}", self.symbol)
    }

    /// The opening paragraph of a company's page. `reports` is false when EDGAR didn't answer.
    pub fn intro(&self, reports: bool) -> String {
        let exchange = match self.exchange.as_str() {
            "" => "listed in the United States".to_owned(),
            name if name == "NYSE" || name.starts_with("NYSE ") => format!("listed on the {name}"),
            name => format!("listed on {name}"),
        };
        let sector = match self.sector.as_str() {
            "" => String::new(),
            sector => format!(", in the {sector} sector"),
        };
        let sub = match self.sub_industry.as_str() {
            "" => String::new(),
            sub => format!(" ({sub})"),
        };
        let names: Vec<_> =
            self.indexes.iter().map(|id| format!("the {}", index_label(id))).collect();
        let member = match names.as_slice() {
            [] => String::new(),
            [only] => format!(" It is in {only}."),
            [first @ .., last] => format!(" It is in {} and {last}.", first.join(", ")),
        };
        let page = if reports {
            "This page lists when the company last filed an annual and a quarterly report with the \
             SEC. It"
        } else {
            "This page"
        };
        let (name, symbol) = (&self.name, &self.symbol);
        format!(
            "{name} ({symbol}) is {exchange}{sector}{sub}.{member} {page} does not include a price \
             quote; the {symbol} chart, news, financials and filings open with a free account."
        )
    }

    /// Others in its sector, starting with the ones that follow it in the alphabet.
    pub fn related(&self, limit: usize) -> Vec<&'static Ticker> {
        let peers = || TICKERS.iter().filter(|other| other.sector == self.sector);
        let after = peers().filter(|other| other.symbol > self.symbol);
        let before = peers().filter(|other| other.symbol < self.symbol);
        after.chain(before).take(limit).collect()
    }

    /// The companies before and after it in the directory.
    pub fn neighbours(&self) -> (Option<&'static Ticker>, Option<&'static Ticker>) {
        let at = BY_SYMBOL.get(self.symbol.as_str()).copied().unwrap_or_default();
        (at.checked_sub(1).map(|at| &TICKERS[at]), TICKERS.get(at + 1))
    }

    /// What the search on `/s` compares: " aapl | apple inc / technology hardware ".
    pub fn search_text(&self) -> String {
        // Names people type that the companies no longer use.
        let also = match self.symbol.as_str() {
            "GOOG" | "GOOGL" => "google",
            "META" => "facebook",
            "XYZ" => "square",
            _ => "",
        };
        format!(
            " {} | {} / {} ",
            plain(&self.symbol),
            plain(&format!("{} {also}", self.name)),
            plain(&self.sub_industry)
        )
    }
}

/// Lower case without accents or apostrophes, and single spaces for everything else.
fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.to_lowercase().chars() {
        let c = match c {
            '\'' | '’' => continue,
            'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'ö' | 'õ' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            'ñ' => 'n',
            c if c.is_ascii_alphanumeric() || c == '&' => c,
            _ => ' ',
        };
        if c != ' ' || !out.ends_with(' ') {
            out.push(c);
        }
    }
    out.trim().to_owned()
}

/// How well a row answers the query, 0 best. One or two letters only match where a word starts.
pub fn rank(text: &str, query: &str) -> Option<f64> {
    let wanted = plain(query);
    if wanted.is_empty() || text.starts_with(&format!(" {wanted} |")) {
        return Some(0.0);
    }
    if text.starts_with(&format!(" {wanted}")) {
        return Some(1.0);
    }
    // Of two names that start the same, the shorter: "coca cola" is KO before its bottler.
    if text.contains(&format!("| {wanted}")) {
        let (bar, slash) = (text.find('|')?, text.find(" /")?);
        return Some(2.0 + (slash as f64 - bar as f64) / 1000.0);
    }
    let anywhere = if wanted.len() < 3 { format!(" {wanted}") } else { wanted };
    text.contains(&anywhere).then_some(3.0)
}

/// The companies that answer a query, best first.
pub fn search(query: &str) -> Vec<&'static Ticker> {
    let mut found: Vec<_> = TICKERS
        .iter()
        .filter_map(|ticker| Some((rank(&ticker.search_text(), query)?, ticker)))
        .collect();
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    found.into_iter().map(|(_, ticker)| ticker).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Deserialize)]
    struct Expected {
        intro: Vec<(String, String, String, Vec<String>, String)>,
        rank: Vec<(String, Vec<String>)>,
    }

    #[test]
    fn matches_openstocks_directory() {
        let expected: Expected =
            serde_json::from_str(include_str!("../tests/fixtures/tickers.json")).unwrap();
        for (symbol, full, short, related, anchor) in expected.intro {
            let ticker = find(&symbol).unwrap();
            assert_eq!(ticker.intro(true), full);
            assert_eq!(ticker.intro(false), short);
            let got: Vec<_> = ticker.related(8).iter().map(|t| t.symbol.clone()).collect();
            assert_eq!(got, related, "{symbol}");
            assert_eq!(sector_anchor(&ticker.sector), anchor);
        }
        for (query, symbols) in expected.rank {
            let got: Vec<_> = search(&query).iter().take(12).map(|t| t.symbol.clone()).collect();
            assert_eq!(got, symbols, "{query}");
        }
    }

    #[test]
    fn finds_both_spellings_of_a_share_class() {
        assert_eq!(find("brk-b").unwrap().symbol, "BRK.B");
        assert!(find("NOPE").is_none());
        assert!(find("A").unwrap().neighbours().0.is_none());
    }
}
