//! The app's words in English, Polish and Arabic, from OpenStock's `messages/*.json`.
//!
//! Messages use the ICU format: `{name}`, `{count, plural, one {# stock} other {# stocks}}`,
//! `{status, select, open {…} other {…}}`, and simple tags such as `<b>…</b>`.

use maud::{Markup, PreEscaped, html};
use serde_json::Value;
use std::{collections::HashMap, sync::LazyLock};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Lang {
    #[default]
    En,
    Pl,
    Ar,
}

impl Lang {
    pub const ALL: [Self; 3] = [Self::En, Self::Pl, Self::Ar];

    pub fn parse(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|lang| lang.code() == code)
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::Pl => "pl",
            Self::Ar => "ar",
        }
    }

    /// The language's own name.
    pub fn name(self) -> &'static str {
        match self {
            Self::En => "English",
            Self::Pl => "Polski",
            Self::Ar => "العربية",
        }
    }

    /// Arabic reads right to left. The pages use start and end spacing, so this is the only switch.
    pub fn dir(self) -> &'static str {
        if self == Self::Ar { "rtl" } else { "ltr" }
    }

    /// The first language in an `Accept-Language` header that we have.
    pub fn from_accept(header: &str) -> Option<Self> {
        header.split(',').find_map(|part| {
            let tag = part.split(';').next()?.trim().to_lowercase();
            Self::parse(tag.split('-').next()?)
        })
    }

    fn catalog(self) -> &'static HashMap<String, String> {
        &CATALOGS[self as usize]
    }

    /// The message for `key`. A missing one shows its key, and the tests make sure none is.
    pub fn t(self, key: &'static str) -> &'static str {
        self.find(key).unwrap_or(key)
    }

    /// For keys that are put together from data, such as the title of a market group.
    pub fn find(self, key: &str) -> Option<&'static str> {
        self.catalog().get(key).or_else(|| Self::En.catalog().get(key)).map(String::as_str)
    }

    pub fn f(self, key: &'static str, args: &[(&str, Arg)]) -> String {
        format(self, self.t(key), args)
    }

    /// The same for a key that is only known when the program runs.
    pub fn say(self, key: &str, args: &[(&str, Arg)]) -> Option<String> {
        self.find(key).map(|text| format(self, text, args))
    }

    /// A message with tags in it. `tag` gets the name of each one and the text inside.
    pub fn rich(
        self,
        key: &'static str,
        args: &[(&str, Arg)],
        tag: impl Fn(&str, Markup) -> Markup,
    ) -> Markup {
        rich(&self.f(key, args), &tag)
    }
}

static CATALOGS: LazyLock<[HashMap<String, String>; 3]> = LazyLock::new(|| {
    [
        include_str!("../messages/en.json"),
        include_str!("../messages/pl.json"),
        include_str!("../messages/ar.json"),
    ]
    .map(|text| {
        let mut messages = HashMap::new();
        flatten(&serde_json::from_str(text).expect("messages/*.json"), "", &mut messages);
        messages
    })
});

fn flatten(value: &Value, path: &str, into: &mut HashMap<String, String>) {
    match value {
        Value::Object(entries) => {
            for (key, value) in entries {
                let path = if path.is_empty() { key.clone() } else { format!("{path}.{key}") };
                flatten(value, &path, into);
            }
        }
        Value::String(text) => {
            into.insert(path.to_owned(), text.clone());
        }
        _ => {}
    }
}

/// "Consumer & health" is `consumerHealth` in the message files.
pub fn message_key(text: &str) -> String {
    let mut key = String::with_capacity(text.len());
    let mut upper = false;
    for c in text.chars() {
        if !c.is_ascii_alphanumeric() {
            upper = true;
        } else if upper && !key.is_empty() {
            key.push(c.to_ascii_uppercase());
            upper = false;
        } else {
            key.push(c);
            upper = false;
        }
    }
    key[..1].to_lowercase() + &key[1..]
}

#[derive(Debug, Clone)]
pub enum Arg {
    Text(String),
    Number(i64),
}

impl From<&str> for Arg {
    fn from(text: &str) -> Self {
        Self::Text(text.to_owned())
    }
}

impl From<String> for Arg {
    fn from(text: String) -> Self {
        Self::Text(text)
    }
}

impl From<i64> for Arg {
    fn from(number: i64) -> Self {
        Self::Number(number)
    }
}

impl From<usize> for Arg {
    fn from(number: usize) -> Self {
        Self::Number(number as i64)
    }
}

/// CLDR's plural categories for whole numbers.
fn plural(lang: Lang, n: i64) -> &'static str {
    let n = n.unsigned_abs();
    let (tens, hundreds) = (n % 10, n % 100);
    match lang {
        Lang::En if n == 1 => "one",
        Lang::En => "other",
        Lang::Pl if n == 1 => "one",
        Lang::Pl if (2..=4).contains(&tens) && !(12..=14).contains(&hundreds) => "few",
        Lang::Pl => "many",
        Lang::Ar => match (n, hundreds) {
            (0, _) => "zero",
            (1, _) => "one",
            (2, _) => "two",
            (_, 3..=10) => "few",
            (_, 11..=99) => "many",
            _ => "other",
        },
    }
}

/// A whole number the way the language groups it.
pub fn grouped(lang: Lang, n: i64) -> String {
    let digits = n.unsigned_abs().to_string();
    let separator = match lang {
        Lang::Pl if digits.len() < 5 => "",
        Lang::Pl => "\u{a0}",
        _ => ",",
    };
    let mut text = String::from(if n < 0 { "-" } else { "" });
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at) % 3 == 0 {
            text.push_str(separator);
        }
        text.push(digit);
    }
    text
}

fn format(lang: Lang, message: &str, args: &[(&str, Arg)]) -> String {
    fill(lang, message, args, None)
}

/// The text up to the brace that closes the one just opened, and what comes after it.
fn braced(text: &str) -> Option<(&str, &str)> {
    let mut depth = 1;
    for (at, c) in text.char_indices() {
        match c {
            '{' => depth += 1,
            '}' => depth -= 1,
            _ => continue,
        }
        if depth == 0 {
            return Some((&text[..at], &text[at + 1..]));
        }
    }
    None
}

fn fill(lang: Lang, message: &str, args: &[(&str, Arg)], number: Option<i64>) -> String {
    let mut out = String::with_capacity(message.len());
    let mut rest = message;
    while let Some(at) = rest.find(['{', '#']) {
        out.push_str(&rest[..at]);
        let after = &rest[at + 1..];
        if rest[at..].starts_with('#') {
            match number {
                Some(n) => out.push_str(&grouped(lang, n)),
                None => out.push('#'),
            }
            rest = after;
            continue;
        }
        let Some((inside, after)) = braced(after) else {
            break;
        };
        rest = after;
        let mut parts = inside.splitn(3, ',').map(str::trim);
        let name = parts.next().unwrap_or_default();
        let value = args.iter().find(|(key, _)| *key == name).map(|(_, value)| value);
        match (parts.next(), parts.next()) {
            (Some(kind), Some(choices)) => {
                let (chosen, number) = match (kind, value) {
                    ("plural", Some(Arg::Number(n))) => (plural(lang, *n), Some(*n)),
                    (_, Some(Arg::Text(text))) => (text.as_str(), number),
                    _ => ("other", number),
                };
                if let Some(choice) = choose(choices, chosen) {
                    out.push_str(&fill(lang, choice, args, number));
                }
            }
            _ => match value {
                Some(Arg::Text(text)) => out.push_str(text),
                Some(Arg::Number(n)) => out.push_str(&n.to_string()),
                None => {
                    debug_assert!(false, "no {name} for {message:?}");
                }
            },
        }
    }
    out + rest
}

/// Picks one of `one {…} other {…}`, or `other` when the name isn't among them.
fn choose<'a>(choices: &'a str, wanted: &str) -> Option<&'a str> {
    let mut rest = choices;
    let mut other = None;
    while let Some(at) = rest.find('{') {
        let name = rest[..at].trim();
        let (inside, after) = braced(&rest[at + 1..])?;
        if name == wanted {
            return Some(inside);
        }
        if name == "other" {
            other = Some(inside);
        }
        rest = after;
    }
    other
}

fn rich(text: &str, tag: &dyn Fn(&str, Markup) -> Markup) -> Markup {
    let found = text.find('<').and_then(|at| {
        let (name, after) = text[at + 1..].split_once('>')?;
        let (inside, after) = after.split_once(&format!("</{name}>"))?;
        Some((&text[..at], name, inside, after))
    });
    match found {
        Some((before, name, inside, after)) => {
            let inside = rich(inside, tag);
            html! { (before) (tag(name, inside)) (rich(after, tag)) }
        }
        None => html! { (text) },
    }
}

/// Raw JSON of the messages the browser scripts need, for a `<script type="application/json">`.
pub fn for_scripts(lang: Lang, keys: &[&'static str]) -> Markup {
    let messages: serde_json::Map<String, Value> =
        keys.iter().map(|key| ((*key).to_owned(), Value::from(lang.t(key)))).collect();
    PreEscaped(Value::Object(messages).to_string().replace('<', "\\u003c"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_like_intl_messageformat() {
        // Printed by the ICU library OpenStock uses, from its own messages.
        type Case = (String, String, String, serde_json::Map<String, Value>, String);
        let cases: Vec<Case> =
            serde_json::from_str(include_str!("../tests/fixtures/messages.json")).unwrap();
        assert!(cases.len() > 400);
        for (lang, key, message, args, expected) in cases {
            let args: Vec<(&str, Arg)> = args
                .iter()
                .map(|(name, value)| {
                    let arg = match value {
                        Value::Number(n) => Arg::Number(n.as_i64().unwrap()),
                        other => Arg::from(other.as_str().unwrap()),
                    };
                    (name.as_str(), arg)
                })
                .collect();
            let got = format(Lang::parse(&lang).unwrap(), &message, &args);
            assert_eq!(got, expected, "{lang} {key} {args:?}");
        }
    }

    #[test]
    fn every_language_has_the_same_messages() {
        let mut keys: Vec<_> = Lang::ALL
            .iter()
            .map(|lang| {
                let mut keys: Vec<_> = lang.catalog().keys().collect();
                keys.sort();
                keys
            })
            .collect();
        let english = keys.remove(0);
        assert!(english.len() > 400);
        for other in keys {
            assert_eq!(english, other);
        }
    }

    #[test]
    fn messages_say_the_name_of_this_app() {
        for lang in Lang::ALL {
            for (key, text) in lang.catalog() {
                let text = text.to_lowercase();
                assert!(!text.contains("openstock") && !text.contains("cloud"), "{key}: {text}");
            }
        }
    }

    #[test]
    fn tags_become_markup_and_the_rest_is_escaped() {
        let made = rich("a <b>bold <i>x</i></b> & <c", &|name, inside| {
            html! { span class=(name) { (inside) } }
        });
        assert_eq!(
            made.into_string(),
            r#"a <span class="b">bold <span class="i">x</span></span> &amp; &lt;c"#
        );
    }

    #[test]
    fn group_titles_find_their_message() {
        assert_eq!(message_key("Consumer & health"), "consumerHealth");
        assert_eq!(message_key("Commodity FX"), "commodityFX");
        for market in crate::markets::MARKETS.iter() {
            for group in &market.groups {
                let key = format!("Markets.groups.{}", message_key(&group.title));
                assert!(Lang::Pl.find(&key).is_some(), "{key}");
            }
        }
    }

    #[test]
    fn reads_the_browsers_languages() {
        assert_eq!(Lang::from_accept("de-DE, pl;q=0.8, en;q=0.5"), Some(Lang::Pl));
        assert_eq!(Lang::from_accept("ar-LB"), Some(Lang::Ar));
        assert_eq!(Lang::from_accept("fr"), None);
    }
}
