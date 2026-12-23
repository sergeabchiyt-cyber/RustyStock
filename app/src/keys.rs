//! The keys to other services, and what each service adds. RustyStock works without any.

use crate::words::say;
use rustystock::{
    ai::AiClient,
    config::Config,
    mail::{Email, MailError, Mailer},
    market::{self, adanos, alphai, edgar, finnhub},
    messages::Lang,
};
use std::{collections::BTreeMap, path::Path};

/// By the names the website version has for them in its settings.
pub type Keys = BTreeMap<String, String>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Service {
    Finnhub,
    Sec,
    Adanos,
    Alphai,
    Email,
    Ai,
}

/// Who writes the summaries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Writer {
    Gemini,
    Minimax,
    Siray,
    /// Anything that speaks OpenAI's format, also on this computer.
    Other,
}

/// Something to fill in.
#[derive(Debug, PartialEq)]
pub struct Field {
    pub key: &'static str,
    pub label: &'static str,
    /// Shown while it is empty.
    pub example: &'static str,
    pub secret: bool,
    pub needed: bool,
}

const fn secret(key: &'static str) -> Field {
    Field { key, label: "apiKey", example: "", secret: true, needed: true }
}

const fn plain(
    key: &'static str,
    label: &'static str,
    example: &'static str,
    needed: bool,
) -> Field {
    Field { key, label, example, secret: false, needed }
}

const FINNHUB: &[Field] = &[secret("FINNHUB_API_KEYS")];
const SEC: &[Field] = &[plain("SEC_CONTACT_EMAIL", "yourEmail", "you@example.com", true)];
const ADANOS: &[Field] = &[secret("ADANOS_API_KEY")];
const ALPHAI: &[Field] = &[secret("ALPHAI_API_KEY")];
const EMAIL: &[Field] = &[
    plain("ALERT_EMAIL", "mailTo", "you@example.com", true),
    plain("SMTP_HOST", "mailHost", "smtp.gmail.com", true),
    plain("SMTP_PORT", "mailPort", "587", false),
    plain("SMTP_USER", "mailUser", "you@gmail.com", false),
    Field { key: "SMTP_PASSWORD", label: "mailPassword", example: "", secret: true, needed: false },
    plain("MAIL_FROM", "mailFrom", "you@gmail.com", false),
];
const GEMINI: &[Field] = &[
    secret("GEMINI_API_KEY"),
    plain("GEMINI_MODEL", "modelChoice", "gemini-3.5-flash-lite", false),
];
const MINIMAX: &[Field] = &[
    secret("MINIMAX_API_KEY"),
    plain("MINIMAX_MODEL", "modelChoice", "MiniMax-M3.1-Flash", false),
];
const SIRAY: &[Field] =
    &[secret("SIRAY_API_KEY"), plain("SIRAY_MODEL", "modelChoice", "siray-1.0-ultra", false)];
const OTHER: &[Field] = &[
    plain("AI_BASE_URL", "address", "http://localhost:11434/v1", true),
    plain("AI_MODEL", "model", "llama3.2", true),
    secret("AI_API_KEY"),
];
const WRITER: &str = "AI_PROVIDER";

impl Writer {
    pub const ALL: [Self; 4] = [Self::Gemini, Self::Minimax, Self::Siray, Self::Other];

    fn id(self) -> &'static str {
        match self {
            Self::Gemini => "gemini",
            Self::Minimax => "minimax",
            Self::Siray => "siray",
            Self::Other => "openai",
        }
    }

    /// The one these keys name, or else the first.
    pub fn of(keys: &Keys) -> Self {
        let chosen = keys.get(WRITER);
        let found = Self::ALL.into_iter().find(|writer| chosen.is_some_and(|c| c == writer.id()));
        found.unwrap_or(Self::Gemini)
    }

    pub fn name(self, lang: Lang) -> &'static str {
        match self {
            Self::Gemini => "Gemini",
            Self::Minimax => "MiniMax",
            Self::Siray => "Siray",
            Self::Other => say(lang, "otherAi"),
        }
    }

    fn fields(self) -> &'static [Field] {
        match self {
            Self::Gemini => GEMINI,
            Self::Minimax => MINIMAX,
            Self::Siray => SIRAY,
            Self::Other => OTHER,
        }
    }
}

impl Service {
    pub const ALL: [Self; 6] =
        [Self::Finnhub, Self::Sec, Self::Adanos, Self::Alphai, Self::Email, Self::Ai];

    /// Words about it: its name, what it is in short, what it adds, and what to know.
    pub fn words(self) -> [&'static str; 4] {
        match self {
            Self::Finnhub => ["Finnhub", "finnhubShort", "finnhubWhat", "finnhubNote"],
            Self::Sec => ["secName", "secShort", "secWhat", "secNote"],
            Self::Adanos => ["Adanos", "adanosShort", "adanosWhat", "adanosNote"],
            Self::Alphai => ["AlphAI", "alphaiShort", "alphaiWhat", "alphaiNote"],
            Self::Email => ["emailName", "emailShort", "emailWhat", "emailNote"],
            Self::Ai => ["aiName", "aiShort", "aiWhat", "aiNote"],
        }
    }

    pub fn fields(self, writer: Writer) -> &'static [Field] {
        match self {
            Self::Finnhub => FINNHUB,
            Self::Sec => SEC,
            Self::Adanos => ADANOS,
            Self::Alphai => ALPHAI,
            Self::Email => EMAIL,
            Self::Ai => writer.fields(),
        }
    }

    /// Where its key comes from.
    pub fn link(self, writer: Writer) -> Option<&'static str> {
        Some(match (self, writer) {
            (Self::Finnhub, _) => "https://finnhub.io/register",
            (Self::Adanos, _) => "https://adanos.com/register?signup_plan=free",
            (Self::Alphai, _) => "https://alphai.io/auth/register?returnUrl=%2Faccount%2Fapi-keys",
            (Self::Email, _) => "https://myaccount.google.com/apppasswords",
            (Self::Ai, Writer::Gemini) => "https://aistudio.google.com/apikey",
            (Self::Ai, Writer::Minimax) => "https://platform.minimax.io",
            (Self::Ai, Writer::Siray) => "https://siray.ai",
            (Self::Sec, _) | (Self::Ai, Writer::Other) => return None,
        })
    }

    /// Everything kept for it.
    pub fn names(self) -> Vec<&'static str> {
        let fields = Writer::ALL.into_iter().flat_map(|writer| self.fields(writer));
        let mut names: Vec<_> = fields.map(|field| field.key).collect();
        if self == Self::Ai {
            names.push(WRITER);
        }
        names.sort_unstable();
        names.dedup();
        names
    }

    pub fn is_on(self, keys: &Keys) -> bool {
        self.read(keys).is_ok_and(|found| match self {
            Self::Finnhub => !found.finnhub_keys.is_empty(),
            Self::Sec => found.sec_contact.is_some(),
            Self::Adanos => found.adanos_key.is_some(),
            Self::Alphai => found.alphai_key.is_some(),
            Self::Email => post(keys).is_some(),
            Self::Ai => !found.ai.is_empty(),
        })
    }

    /// The library's settings with this service's keys and no others.
    fn read(self, keys: &Keys) -> Result<Config, String> {
        let names = self.names();
        let get = |name: &str| {
            let value = names.contains(&name).then(|| keys.get(name).cloned()).flatten();
            // A mail server on this computer has nobody to hide from, and often no certificate.
            let local = matches!(
                keys.get("SMTP_HOST").map(String::as_str),
                Some("localhost" | "127.0.0.1")
            );
            value.or_else(|| (name == "SMTP_TLS" && local).then(|| "none".into()))
        };
        Config::from_lookup(&get).map_err(|error| error.to_string())
    }

    /// What was typed, ready to be tried. `Err` names a field to look at again.
    pub fn take(self, typed: &Keys, writer: Writer) -> Result<Keys, Trouble> {
        let mut keys = Keys::new();
        for field in self.fields(writer) {
            let value = typed.get(field.key).map_or("", |value| value.trim());
            if value.is_empty() {
                if field.needed {
                    return Err(Trouble::Missing(field.label));
                }
                continue;
            }
            let sound = match field.key {
                "ALERT_EMAIL" | "SEC_CONTACT_EMAIL" => {
                    value.is_ascii() && value.contains('@') && !value.contains(char::is_whitespace)
                }
                "SMTP_PORT" => value.parse::<u16>().is_ok_and(|port| port > 0),
                "AI_BASE_URL" => value.starts_with("https://") || value.starts_with("http://"),
                // They travel in a header, which takes nothing else.
                _ if field.secret && self != Self::Email => {
                    value.bytes().all(|b| b.is_ascii_graphic() || b == b' ')
                }
                _ => true,
            };
            if !sound {
                return Err(Trouble::Wrong(field.label));
            }
            keys.insert(field.key.to_owned(), value.to_owned());
        }
        if self == Self::Ai {
            keys.insert(WRITER.into(), writer.id().into());
        }
        if self == Self::Email {
            let has = |name| keys.contains_key(name);
            match (has("SMTP_USER"), has("SMTP_PASSWORD")) {
                (true, false) => return Err(Trouble::Missing("mailPassword")),
                (false, true) => return Err(Trouble::Missing("mailUser")),
                (false, false) if !has("MAIL_FROM") => return Err(Trouble::Missing("mailFrom")),
                _ => {}
            }
        }
        self.read(&keys).map_err(Trouble::Odd)?;
        Ok(keys)
    }

    /// Asks the service itself whether these keys are any good.
    pub async fn check(self, keys: Keys, lang: Lang) -> Result<(), Trouble> {
        let config = config(&keys);
        let up = &config.upstreams;
        match self {
            Self::Finnhub => {
                for key in &config.finnhub_keys {
                    let one = finnhub::Finnhub::new(&up.finnhub, std::slice::from_ref(key));
                    one.quote("AAPL").await?;
                }
            }
            Self::Sec => {
                let contact = config.sec_contact.as_deref().unwrap_or_default();
                edgar::Edgar::new(&up.sec, contact).company("0000320193").await?;
            }
            Self::Adanos => {
                let key = config.adanos_key.as_deref().unwrap_or_default();
                let ask = adanos::Adanos::new(&up.adanos, key);
                ask.source(adanos::Source::Reddit, "AAPL").await?;
            }
            Self::Alphai => {
                let key = config.alphai_key.as_deref().unwrap_or_default();
                alphai::Alphai::new(&up.alphai, key).news("AAPL").await?;
            }
            Self::Email => {
                let post = post(&keys).ok_or(Trouble::Wrong("mailHost"))?;
                let text = say(lang, "testMail");
                post.send(Email {
                    to: post.to.clone(),
                    subject: say(lang, "testMailTitle").into(),
                    text: text.into(),
                    html: format!("<p dir=\"{}\">{text}</p>", lang.dir()),
                    unsubscribe: None,
                })
                .await?;
            }
            Self::Ai => {
                let asked = AiClient::new(&config.ai).write("Reply with the word hello.").await;
                asked.map_err(|error| {
                    match error.strip_prefix("HTTP ").and_then(|e| e.get(..3)) {
                        Some("400" | "401" | "403") => Trouble::Refused,
                        Some("429") => Trouble::Busy,
                        _ => Trouble::Odd(error),
                    }
                })?;
            }
        }
        Ok(())
    }
}

/// Why a key isn't in use, or isn't known to work.
#[derive(Debug, Clone, PartialEq)]
pub enum Trouble {
    /// These two name a field.
    Missing(&'static str),
    Wrong(&'static str),
    Refused,
    /// The key is fine, but its requests are used up for now.
    Busy,
    Unreachable,
    Odd(String),
    NotKept(String),
}

impl Trouble {
    /// Whether the key can be kept all the same.
    pub fn is_passing(&self) -> bool {
        matches!(self, Self::Busy | Self::Unreachable)
    }
}

impl From<market::Error> for Trouble {
    fn from(error: market::Error) -> Self {
        match error {
            market::Error::Status(400 | 401 | 403) => Self::Refused,
            market::Error::Status(429) => Self::Busy,
            market::Error::Http(error) if !error.is_decode() => Self::Unreachable,
            other => Self::Odd(other.to_string()),
        }
    }
}

impl From<MailError> for Trouble {
    fn from(error: MailError) -> Self {
        match error {
            MailError::From(_) => Self::Wrong("mailFrom"),
            MailError::Address(_) => Self::Wrong("mailTo"),
            other => Self::Odd(other.to_string()),
        }
    }
}

/// The library's settings for these keys. One that doesn't make sense doesn't cost the others.
/// Email isn't in it: the app sends its own, and the library would take alerts back that it
/// can't send.
pub fn config(keys: &Keys) -> Config {
    let mut all = Config { base_url: String::new(), ..Config::default() };
    for service in Service::ALL {
        match service.read(keys) {
            Err(error) => eprintln!("{service:?} is off: {error}"),
            Ok(one) => match service {
                Service::Finnhub => all.finnhub_keys = one.finnhub_keys,
                Service::Sec => all.sec_contact = one.sec_contact,
                Service::Adanos => all.adanos_key = one.adanos_key,
                Service::Alphai => all.alphai_key = one.alphai_key,
                Service::Ai => all.ai = one.ai,
                Service::Email => {}
            },
        }
    }
    // Lets the services be played by a local server while working on the app.
    #[cfg(debug_assertions)]
    if let Ok(base) = std::env::var("RUSTYSTOCK_SERVICES") {
        let up = &mut all.upstreams;
        (up.finnhub, up.adanos, up.alphai) =
            (format!("{base}/finnhub"), format!("{base}/adanos"), format!("{base}/alphai"));
    }
    all
}

/// Sends the emails about alerts.
pub struct Post {
    mailer: Mailer,
    pub to: String,
}

impl Post {
    pub async fn send(&self, email: Email) -> Result<(), MailError> {
        self.mailer.send(email).await
    }
}

pub fn post(keys: &Keys) -> Option<Post> {
    let smtp = Service::Email.read(keys).ok()?.smtp?;
    let mailer = Mailer::new(&smtp).ok()?;
    Some(Post { mailer, to: keys.get("ALERT_EMAIL")?.clone() })
}

/// Replaces what is kept for a service. Without new keys it is off.
pub fn keep(folder: &Path, all: &mut Keys, service: Service, new: &Keys) -> Result<(), Trouble> {
    let mut next = all.clone();
    for name in service.names() {
        match new.get(name) {
            Some(value) => next.insert(name.to_owned(), value.clone()),
            None => next.remove(name),
        };
    }
    kept::save(folder, all, &next).map_err(Trouble::NotKept)?;
    *all = next;
    Ok(())
}

pub fn load(folder: &Path) -> Keys {
    kept::load(folder)
}

/// In Windows' own store for passwords, which encrypts them for whoever is signed in.
#[cfg(windows)]
mod kept {
    use super::{Keys, Service};
    use keyring::{Entry, Error};
    use std::path::Path;

    fn entry(name: &str) -> Result<Entry, Error> {
        Entry::new_with_target(&format!("RustyStock:{name}"), "RustyStock", name)
    }

    pub fn load(_: &Path) -> Keys {
        let names = Service::ALL.into_iter().flat_map(Service::names);
        names
            .filter_map(|name| match entry(name).and_then(|entry| entry.get_password()) {
                Ok(value) => Some((name.to_owned(), value)),
                Err(Error::NoEntry) => None,
                Err(error) => {
                    eprintln!("{name} can't be read: {error}");
                    None
                }
            })
            .collect()
    }

    pub fn save(_: &Path, old: &Keys, new: &Keys) -> Result<(), String> {
        let set = |name: &str, value: &str| entry(name)?.set_password(value);
        let remove = |name: &str| match entry(name)?.delete_credential() {
            Err(Error::NoEntry) => Ok(()),
            done => done,
        };
        for (name, value) in new.iter().filter(|(name, value)| old.get(*name) != Some(value)) {
            set(name, value).map_err(|error| error.to_string())?;
        }
        for name in old.keys().filter(|name| !new.contains_key(*name)) {
            remove(name).map_err(|error| error.to_string())?;
        }
        Ok(())
    }
}

/// In a file nobody else can read.
#[cfg(not(windows))]
mod kept {
    use super::Keys;
    use std::{fs, io::Write, path::Path};

    const FILE: &str = "keys.json";

    pub fn load(folder: &Path) -> Keys {
        let saved = fs::read(folder.join(FILE)).ok();
        saved.and_then(|text| serde_json::from_slice(&text).ok()).unwrap_or_default()
    }

    pub fn save(folder: &Path, _: &Keys, new: &Keys) -> Result<(), String> {
        use std::os::unix::fs::OpenOptionsExt;
        let write = || -> std::io::Result<()> {
            // Written beside the old one first, so a full disk can't leave half of it.
            let beside = folder.join("keys.json.new");
            let _ = fs::remove_file(&beside);
            let text = serde_json::to_vec_pretty(new).expect("plain keys");
            let mut file =
                fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&beside)?;
            file.write_all(&text)?;
            fs::rename(&beside, folder.join(FILE))
        };
        write().map_err(|error| error.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(all: &[(&str, &str)]) -> Keys {
        all.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect()
    }

    #[test]
    fn a_key_switches_its_own_service_on() {
        let saved = keys(&[
            ("FINNHUB_API_KEYS", "a, b"),
            ("SMTP_HOST", "mail.example.com"),
            ("ALERT_EMAIL", "me@example.com"),
            ("AI_API_KEY", "no address with it"),
        ]);
        let on: Vec<_> = Service::ALL.into_iter().filter(|service| service.is_on(&saved)).collect();
        // The mail server has nobody to send as, and that AI could be anywhere.
        assert_eq!(on, [Service::Finnhub]);
        let config = config(&saved);
        assert_eq!(config.finnhub_keys, ["a", "b"]);
        assert!(config.smtp.is_none() && config.adanos_key.is_none());
        assert!(Service::ALL.iter().all(|service| !service.is_on(&Keys::new())));
    }

    #[test]
    fn half_an_answer_is_sent_back() {
        let take =
            |service: Service, writer, typed: &[(&str, &str)]| service.take(&keys(typed), writer);
        let gemini = Writer::Gemini;
        assert_eq!(take(Service::Finnhub, gemini, &[]), Err(Trouble::Missing("apiKey")));
        assert_eq!(
            take(Service::Adanos, gemini, &[("ADANOS_API_KEY", " clé ")]),
            Err(Trouble::Wrong("apiKey"))
        );
        assert_eq!(
            take(Service::Sec, gemini, &[("SEC_CONTACT_EMAIL", "nobody")]),
            Err(Trouble::Wrong("yourEmail"))
        );
        assert_eq!(
            take(Service::Finnhub, gemini, &[("FINNHUB_API_KEYS", " a "), ("ADANOS_API_KEY", "b")]),
            Ok(keys(&[("FINNHUB_API_KEYS", "a")])),
            "only its own"
        );
        let mut mail = vec![("ALERT_EMAIL", "me@example.com"), ("SMTP_HOST", "mail.example.com")];
        mail.push(("SMTP_USER", "me@example.com"));
        assert_eq!(take(Service::Email, gemini, &mail), Err(Trouble::Missing("mailPassword")));
        mail.push(("SMTP_PASSWORD", "häns"));
        mail.push(("SMTP_PORT", "99999"));
        assert_eq!(take(Service::Email, gemini, &mail), Err(Trouble::Wrong("mailPort")));
        mail.pop();
        let taken = take(Service::Email, gemini, &mail).unwrap();
        assert!(Service::Email.is_on(&taken));
        assert_eq!(post(&taken).unwrap().to, "me@example.com");
    }

    #[test]
    fn the_chosen_writer_comes_with_its_key() {
        let typed = keys(&[("GEMINI_API_KEY", "g"), ("SIRAY_API_KEY", "s")]);
        let taken = Service::Ai.take(&typed, Writer::Siray).unwrap();
        assert_eq!(taken, keys(&[("AI_PROVIDER", "siray"), ("SIRAY_API_KEY", "s")]));
        assert_eq!(Writer::of(&taken), Writer::Siray);
        assert!(Service::Ai.is_on(&taken));
        assert_eq!(Writer::of(&Keys::new()), Writer::Gemini);
    }

    #[cfg(unix)]
    #[test]
    fn keys_are_kept_where_only_their_owner_looks() {
        use std::os::unix::fs::PermissionsExt;
        let folder = std::env::temp_dir().join(format!("rustystock-keys-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let mut all = load(&folder);
        assert!(all.is_empty());
        keep(&folder, &mut all, Service::Finnhub, &keys(&[("FINNHUB_API_KEYS", "a")])).unwrap();
        keep(&folder, &mut all, Service::Alphai, &keys(&[("ALPHAI_API_KEY", "b")])).unwrap();
        keep(&folder, &mut all, Service::Finnhub, &Keys::new()).unwrap();
        assert_eq!(all, keys(&[("ALPHAI_API_KEY", "b")]));
        assert_eq!(load(&folder), all);
        let mode = std::fs::metadata(folder.join("keys.json")).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
