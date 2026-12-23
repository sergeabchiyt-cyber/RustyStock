//! Runtime configuration. Everything comes from environment variables (or a `.env` file)
//! and every variable is optional: with none set, RustyStock runs on `localhost:3000`.

use std::{env, net::SocketAddr, path::PathBuf, time::Duration};

#[derive(Debug, Clone)]
pub struct Smtp {
    pub host: String,
    pub port: u16,
    pub user: Option<String>,
    pub password: Option<String>,
    pub from: String,
    pub tls: SmtpTls,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SmtpTls {
    /// TLS from the first byte (port 465).
    Implicit,
    /// Upgrade with STARTTLS (port 587).
    StartTls,
    /// Plain text. Only for a relay on the same machine.
    None,
}

#[derive(Debug, Clone)]
pub struct Ai {
    pub base_url: String,
    pub api_key: String,
    pub model: String,
}

#[derive(Debug, Clone)]
pub struct OAuthClient {
    pub id: String,
    pub secret: String,
}

/// Upstream hosts. Only the tests change these.
#[derive(Debug, Clone)]
pub struct Upstreams {
    pub yahoo: String,
    pub yahoo_cookie: String,
    pub finnhub: String,
    pub sec: String,
    pub google_auth: String,
    pub google_token: String,
    pub google_user: String,
    pub github: String,
    pub github_api: String,
}

impl Default for Upstreams {
    fn default() -> Self {
        Self {
            yahoo: "https://query1.finance.yahoo.com".into(),
            yahoo_cookie: "https://fc.yahoo.com".into(),
            finnhub: "https://finnhub.io/api/v1".into(),
            sec: "https://data.sec.gov".into(),
            google_auth: "https://accounts.google.com/o/oauth2/v2/auth".into(),
            google_token: "https://oauth2.googleapis.com/token".into(),
            google_user: "https://openidconnect.googleapis.com/v1/userinfo".into(),
            github: "https://github.com".into(),
            github_api: "https://api.github.com".into(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Config {
    pub bind: SocketAddr,
    /// Public address, used in emails and OAuth callbacks. No trailing slash.
    pub base_url: String,
    pub database: PathBuf,
    pub allow_signups: bool,
    pub require_login: bool,
    /// Lets other sites show RustyStock in an iframe. Off unless you need it.
    pub allow_embed: bool,
    /// Where visitors can get the source of this copy, which the AGPL asks for.
    pub source_url: Option<String>,
    /// Read the client address from `X-Forwarded-For`. Only enable behind your own proxy.
    pub trust_proxy: bool,
    pub quote_ttl: Duration,
    pub alert_interval: Duration,
    pub finnhub_keys: Vec<String>,
    pub sec_contact: Option<String>,
    pub smtp: Option<Smtp>,
    pub ai: Option<Ai>,
    pub google: Option<OAuthClient>,
    pub github: Option<OAuthClient>,
    pub upstreams: Upstreams,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            bind: ([127, 0, 0, 1], 3000).into(),
            base_url: "http://localhost:3000".into(),
            database: "rustystock.db".into(),
            allow_signups: true,
            require_login: false,
            allow_embed: false,
            source_url: Some(env!("CARGO_PKG_REPOSITORY").to_owned()).filter(|url| !url.is_empty()),
            trust_proxy: false,
            quote_ttl: Duration::from_secs(30),
            alert_interval: Duration::from_secs(300),
            finnhub_keys: vec![],
            sec_contact: None,
            smtp: None,
            ai: None,
            google: None,
            github: None,
            upstreams: Upstreams::default(),
        }
    }
}

#[derive(Debug, thiserror::Error)]
#[error("{name}: {problem}")]
pub struct ConfigError {
    name: String,
    problem: String,
}

fn bad(name: &str, problem: impl Into<String>) -> ConfigError {
    ConfigError { name: name.into(), problem: problem.into() }
}

type Lookup<'a> = &'a dyn Fn(&str) -> Option<String>;

fn parse<T: std::str::FromStr>(get: Lookup, name: &str, default: T) -> Result<T, ConfigError> {
    match get(name) {
        None => Ok(default),
        Some(raw) => raw.parse().map_err(|_| bad(name, format!("can't read \"{raw}\""))),
    }
}

fn flag(get: Lookup, name: &str, default: bool) -> Result<bool, ConfigError> {
    match get(name).as_deref().map(str::to_ascii_lowercase).as_deref() {
        None => Ok(default),
        Some("1" | "true" | "yes" | "on") => Ok(true),
        Some("0" | "false" | "no" | "off") => Ok(false),
        Some(other) => Err(bad(name, format!("expected true or false, got \"{other}\""))),
    }
}

fn is_web_address(url: &str) -> bool {
    url.starts_with("http://") || url.starts_with("https://")
}

/// Two settings that only make sense together.
fn pair(get: Lookup, a: &str, b: &str) -> Result<Option<(String, String)>, ConfigError> {
    match (get(a), get(b)) {
        (Some(x), Some(y)) => Ok(Some((x, y))),
        (None, None) => Ok(None),
        (Some(_), None) => Err(bad(b, format!("needed because {a} is set"))),
        (None, Some(_)) => Err(bad(a, format!("needed because {b} is set"))),
    }
}

impl Config {
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::from_lookup(&|name| env::var(name).ok())
    }

    pub fn from_lookup(raw: Lookup) -> Result<Self, ConfigError> {
        let get = |name: &str| raw(name).map(|v| v.trim().to_owned()).filter(|v| !v.is_empty());
        let get: Lookup = &get;
        let defaults = Self::default();

        let mut bind = parse(get, "BIND", defaults.bind)?;
        // Hosts such as Railway and Render hand over a port and expect every interface.
        if get("BIND").is_none() && get("PORT").is_some() {
            bind = ([0, 0, 0, 0], parse(get, "PORT", 3000u16)?).into();
        }

        let base_url = get("BASE_URL")
            .unwrap_or_else(|| format!("http://localhost:{}", bind.port()))
            .trim_end_matches('/')
            .to_owned();
        if !is_web_address(&base_url) {
            return Err(bad("BASE_URL", "must start with http:// or https://"));
        }

        let smtp = match get("SMTP_HOST") {
            None => None,
            Some(host) => {
                let port = parse(get, "SMTP_PORT", 587u16)?;
                let tls = match get("SMTP_TLS").as_deref() {
                    Some("implicit") => SmtpTls::Implicit,
                    Some("starttls") => SmtpTls::StartTls,
                    Some("none") => SmtpTls::None,
                    None if port == 465 => SmtpTls::Implicit,
                    None => SmtpTls::StartTls,
                    Some(_) => {
                        return Err(bad("SMTP_TLS", "expected starttls, implicit or none"));
                    }
                };
                let login = pair(get, "SMTP_USER", "SMTP_PASSWORD")?;
                let from = get("MAIL_FROM")
                    .or_else(|| login.as_ref().map(|(user, _)| user.clone()))
                    .ok_or_else(|| bad("MAIL_FROM", "needed because SMTP_HOST is set"))?;
                let (user, password) = login.unzip();
                Some(Smtp { host, port, user, password, from, tls })
            }
        };

        let ai = match get("AI_API_KEY") {
            None => None,
            Some(api_key) => Some(Ai {
                api_key,
                base_url: get("AI_BASE_URL")
                    .ok_or_else(|| bad("AI_BASE_URL", "needed because AI_API_KEY is set"))?
                    .trim_end_matches('/')
                    .to_owned(),
                model: get("AI_MODEL")
                    .ok_or_else(|| bad("AI_MODEL", "needed because AI_API_KEY is set"))?,
            }),
        };

        let client = |a: &str, b: &str| {
            pair(get, a, b).map(|found| found.map(|(id, secret)| OAuthClient { id, secret }))
        };

        let source_url = get("SOURCE_URL").or(defaults.source_url);
        if source_url.as_ref().is_some_and(|url| !is_web_address(url)) {
            return Err(bad("SOURCE_URL", "must start with http:// or https://"));
        }

        let sec_contact = get("SEC_CONTACT_EMAIL");
        if sec_contact.as_ref().is_some_and(|c| !c.is_ascii() || !c.contains('@')) {
            return Err(bad("SEC_CONTACT_EMAIL", "must be an email address"));
        }

        Ok(Self {
            bind,
            base_url,
            database: get("DATABASE_PATH").map_or(defaults.database, PathBuf::from),
            allow_signups: flag(get, "ALLOW_SIGNUPS", true)?,
            require_login: flag(get, "REQUIRE_LOGIN", false)?,
            allow_embed: flag(get, "ALLOW_EMBED", false)?,
            source_url,
            trust_proxy: flag(get, "TRUST_PROXY", false)?,
            quote_ttl: Duration::from_secs(parse(get, "QUOTE_TTL_SECS", 30u64)?.max(5)),
            alert_interval: Duration::from_secs(parse(get, "ALERT_INTERVAL_SECS", 300u64)?.max(15)),
            finnhub_keys: get("FINNHUB_API_KEYS")
                .or_else(|| get("FINNHUB_API_KEY"))
                .map(|keys| {
                    keys.split(',')
                        .map(|key| key.trim().to_owned())
                        .filter(|key| !key.is_empty())
                        .collect()
                })
                .unwrap_or_default(),
            sec_contact,
            smtp,
            ai,
            google: client("GOOGLE_CLIENT_ID", "GOOGLE_CLIENT_SECRET")?,
            github: client("GITHUB_CLIENT_ID", "GITHUB_CLIENT_SECRET")?,
            upstreams: Upstreams::default(),
        })
    }

    pub fn secure_cookies(&self) -> bool {
        self.allow_embed || self.base_url.starts_with("https://")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(vars: &[(&str, &str)]) -> Result<Config, ConfigError> {
        let vars: Vec<(String, String)> =
            vars.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        Config::from_lookup(&move |name| {
            vars.iter().find(|(key, _)| key == name).map(|(_, value)| value.clone())
        })
    }

    #[test]
    fn runs_with_nothing_set() {
        let config = with(&[]).unwrap();
        assert_eq!(config.bind.to_string(), "127.0.0.1:3000");
        assert!(config.smtp.is_none() && config.ai.is_none() && config.finnhub_keys.is_empty());
    }

    #[test]
    fn port_alone_binds_every_interface() {
        assert_eq!(with(&[("PORT", "8080")]).unwrap().bind.to_string(), "0.0.0.0:8080");
    }

    #[test]
    fn half_a_pair_is_an_error() {
        let error = with(&[("GITHUB_CLIENT_ID", "x")]).unwrap_err().to_string();
        assert!(error.contains("GITHUB_CLIENT_SECRET"), "{error}");
    }

    #[test]
    fn splits_finnhub_keys_and_ignores_blanks() {
        let config = with(&[("FINNHUB_API_KEYS", " a, b,,c "), ("SMTP_HOST", "  ")]).unwrap();
        assert_eq!(config.finnhub_keys, ["a", "b", "c"]);
        assert!(config.smtp.is_none());
    }

    #[test]
    fn the_source_link_must_be_a_web_address() {
        assert!(with(&[("SOURCE_URL", "javascript:alert(1)")]).is_err());
        let config = with(&[("SOURCE_URL", "https://code.example/fork")]).unwrap();
        assert_eq!(config.source_url.as_deref(), Some("https://code.example/fork"));
    }

    #[test]
    fn rejects_typos_in_flags() {
        assert!(with(&[("REQUIRE_LOGIN", "ture")]).is_err());
    }
}
