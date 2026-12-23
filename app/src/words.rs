//! The app's own words. The rest come from the website's messages.

use rustystock::messages::Lang;
use std::{collections::HashMap, sync::LazyLock};

static WORDS: LazyLock<HashMap<&'static str, [&'static str; 3]>> =
    LazyLock::new(|| serde_json::from_str(include_str!("../words.json")).expect("words.json"));

pub fn say(lang: Lang, key: &'static str) -> &'static str {
    match WORDS.get(key) {
        Some([en, pl, ar]) => match lang {
            Lang::En => en,
            Lang::Pl => pl,
            Lang::Ar => ar,
        },
        None => lang.t(key),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_word_is_there_in_every_language() {
        for (key, words) in WORDS.iter() {
            let holes = |text: &str| text.matches('{').count();
            assert!(
                words.iter().all(|word| !word.is_empty() && holes(word) == holes(words[0])),
                "{key}"
            );
        }
        assert_eq!(say(Lang::Pl, "alerts"), "Alerty");
        assert_ne!(say(Lang::En, "StockHeader.pe"), "StockHeader.pe");
    }
}
