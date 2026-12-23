//! Where to go after signing in: `/sign-in?next=/stocks/AAPL`. Anyone can write that link, so this
//! is a list of the app's own pages rather than a filter for bad ones. A scheme, `//`, a
//! backslash, a control character or an encoded form of any of them matches nothing here.
//! Ported from OpenStock's `lib/next-path.ts`.

fn query_value<'a>(path: &'a str, prefix: &str) -> Option<&'a str> {
    path.strip_prefix(prefix)
}

fn is_page(path: &str) -> bool {
    let short = |value: &str, max: usize, fits: fn(&char) -> bool| {
        (1..=max).contains(&value.len()) && value.chars().all(|c| fits(&c))
    };
    matches!(path, "/dashboard" | "/watchlist" | "/profile")
        || query_value(path, "/dashboard?market=")
            .is_some_and(|id| short(id, 12, char::is_ascii_lowercase))
        || query_value(path, "/watchlist?list=")
            .is_some_and(|id| short(id, 32, char::is_ascii_alphanumeric))
}

/// The symbol in `/stocks/…`. Links write ":" and "&" encoded, and nothing else is.
fn stock_in(path: &str) -> Option<String> {
    let mut rest = path.strip_prefix("/stocks/")?;
    let mut symbol = String::new();
    while let Some(c) = rest.chars().next() {
        let encoded = rest.get(..3).map(str::to_ascii_uppercase);
        let (c, used) = match encoded.as_deref() {
            Some("%3A") => (':', 3),
            Some("%26") => ('&', 3),
            _ => (c, c.len_utf8()),
        };
        let first = symbol.is_empty();
        if !(c.is_ascii_alphanumeric() || (!first && ".:&_-".contains(c))) || symbol.len() > 40 {
            return None;
        }
        symbol.push(c);
        rest = &rest[used..];
    }
    (!symbol.is_empty() && symbol.len() <= 41).then_some(symbol)
}

pub fn stock_path(symbol: &str) -> String {
    format!("/stocks/{}", symbol.replace(':', "%3A").replace('&', "%26"))
}

/// The path if it is one of the app's pages.
pub fn safe_next(path: &str) -> Option<String> {
    if is_page(path) {
        return Some(path.to_owned());
    }
    stock_in(path).map(|symbol| stock_path(&symbol))
}

/// The ticker a next path opens, for "Sign in to open AAPL". Only a plain one is printed, so a
/// link can't put its own words in our heading.
pub fn next_ticker(next: &str) -> Option<String> {
    let symbol = stock_in(next)?.to_uppercase();
    let (ticker, class) = match symbol.split_once(['.', '-']) {
        Some((ticker, class)) => (ticker, Some(class)),
        None => (symbol.as_str(), None),
    };
    let fits = (1..=10).contains(&ticker.len())
        && ticker.chars().all(|c| c.is_ascii_alphanumeric() || c == '&')
        && class.is_none_or(|c| {
            (1..=4).contains(&c.len()) && c.chars().all(|c| c.is_ascii_alphanumeric())
        });
    fits.then_some(symbol)
}

/// `/sign-in` or `/sign-up`, carrying `next` when it is safe.
pub fn with_next(page: &str, next: Option<&str>) -> String {
    match next.and_then(safe_next) {
        Some(path) => {
            let path = path.replace('%', "%25").replace('?', "%3F").replace('=', "%3D");
            format!("{page}?next={path}")
        }
        None => page.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allows_exactly_what_openstock_allows() {
        type Row = (Option<String>, Option<String>, Option<String>, String);
        let rows: Vec<Row> =
            serde_json::from_str(include_str!("../tests/fixtures/next-paths.json")).unwrap();
        for (path, next, ticker, link) in rows {
            let got = path.as_deref().and_then(safe_next);
            assert_eq!(got, next, "{path:?}");
            assert_eq!(got.as_deref().and_then(next_ticker), ticker, "{path:?}");
            assert_eq!(with_next("/sign-in", path.as_deref()), link, "{path:?}");
        }
    }
}
