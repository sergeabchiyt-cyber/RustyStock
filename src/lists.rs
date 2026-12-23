//! Rules for watchlists and named lists. Ported from OpenStock's `lib/watchlist-lists.ts` and
//! `lib/actions/alert.actions.ts`.

/// Named lists one person may keep.
pub const MAX_LISTS: usize = 10;
/// Symbols the watchlist, or one named list, may hold.
pub const MAX_SYMBOLS: usize = 50;
pub const MAX_LIST_NAME: usize = 60;
const MAX_COMPANY: usize = 120;
pub const MAX_ACTIVE_ALERTS: usize = 50;

pub fn list_name(raw: &str) -> Option<String> {
    let name = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    (1..=MAX_LIST_NAME).contains(&name.chars().count()).then_some(name)
}

/// A symbol the lists accept: `AAPL`, `BRK.B`, `M&M.NS`, `0700.HK`, `BINANCE:BTCUSDT`.
pub fn symbol(raw: &str) -> Option<String> {
    let symbol = raw.trim().to_uppercase();
    let fits = (1..=25).contains(&symbol.len())
        && symbol.starts_with(|c: char| c.is_ascii_alphanumeric())
        && symbol.chars().all(|c| c.is_ascii_alphanumeric() || ".&:-".contains(c));
    fits.then_some(symbol)
}

/// A symbol an alert accepts. It ends up in emails, so the rule is tighter.
pub fn alert_symbol(raw: &str) -> Option<String> {
    let symbol = raw.trim().to_uppercase();
    let word = |text: &str, extra: &str| {
        text.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || extra.contains(c))
    };
    let fits = match symbol.strip_prefix("BINANCE:") {
        Some(pair) => (2..=20).contains(&pair.len()) && word(pair, ""),
        None => {
            (1..=15).contains(&symbol.len())
                && symbol.starts_with(|c: char| c.is_ascii_alphanumeric())
                && word(&symbol, ".-")
        }
    };
    fits.then_some(symbol)
}

pub fn company(raw: &str) -> String {
    raw.trim().chars().take(MAX_COMPANY).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleans_list_names() {
        assert_eq!(list_name("  my   list \n").as_deref(), Some("my list"));
        assert_eq!(list_name("   "), None);
        assert!(list_name(&"ż".repeat(60)).is_some());
        assert_eq!(list_name(&"a".repeat(61)), None);
    }

    #[test]
    fn accepts_the_symbols_the_app_can_open() {
        for good in ["aapl", "BRK.B", "M&M.NS", "0700.HK", "binance:btcusdt"] {
            assert!(symbol(good).is_some(), "{good}");
        }
        for bad in ["", ".SR", "A B", "<b>", "AAPL/../x", &"A".repeat(26)] {
            assert_eq!(symbol(bad), None, "{bad}");
        }
        assert_eq!(alert_symbol("brk.b").as_deref(), Some("BRK.B"));
        assert_eq!(alert_symbol("M&M.NS"), None);
        assert_eq!(alert_symbol("NASDAQ:AAPL"), None);
    }
}
