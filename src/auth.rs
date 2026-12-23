//! Passwords, session tokens and the sign-in flow for Google and GitHub.

use crate::config::{Config, OAuthClient};
use argon2::{
    Argon2, PasswordHash, PasswordHasher, PasswordVerifier,
    password_hash::{SaltString, rand_core::OsRng},
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use rand::RngCore;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::sync::LazyLock;
use tokio::sync::Semaphore;

pub const SESSION_DAYS: i64 = 30;
pub const PASSWORD_MIN: usize = 8;
/// Hashing cost grows with length, so there is a ceiling too.
pub const PASSWORD_MAX: usize = 200;

/// 256 random bits, safe to put in a URL or cookie.
pub fn token() -> String {
    let mut bytes = [0u8; 32];
    OsRng.fill_bytes(&mut bytes);
    URL_SAFE_NO_PAD.encode(bytes)
}

/// What the database stores in place of a token.
pub fn fingerprint(token: &str) -> String {
    hex::encode(Sha256::digest(token.as_bytes()))
}

/// Argon2 uses 19 MB per hash. Two at a time keeps a burst of sign-ins from filling memory.
static HASHING: Semaphore = Semaphore::const_new(2);

async fn hashing<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    let _permit = HASHING.acquire().await.expect("never closed");
    tokio::task::spawn_blocking(work).await.expect("hashing doesn't panic")
}

fn hash_now(password: &str) -> String {
    Argon2::default()
        .hash_password(password.as_bytes(), &SaltString::generate(&mut OsRng))
        .expect("default parameters are valid")
        .to_string()
}

pub async fn hash_password(password: String) -> String {
    hashing(move || hash_now(&password)).await
}

/// Checks a password. With no stored hash it does the same work against a dummy, so the
/// response time doesn't give away which addresses have accounts.
pub async fn check_password(password: String, stored: Option<String>) -> bool {
    static DUMMY: LazyLock<String> = LazyLock::new(|| hash_now("not a real password"));
    hashing(move || {
        let known = stored.is_some();
        let hash = stored.unwrap_or_else(|| DUMMY.clone());
        let matches = PasswordHash::new(&hash).is_ok_and(|parsed| {
            Argon2::default().verify_password(password.as_bytes(), &parsed).is_ok()
        });
        known && matches
    })
    .await
}

/// Lower-cases and checks an address. This only catches typos; mail is the real test.
pub fn clean_email(raw: &str) -> Option<String> {
    let email = raw.trim().to_lowercase();
    let (_, domain) = email.split_once('@')?;
    (email.len() <= 254 && domain.contains('.') && email.parse::<lettre::Address>().is_ok())
        .then_some(email)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Provider {
    Google,
    GitHub,
}

pub struct Identity {
    pub subject: String,
    pub email: String,
    pub name: String,
}

#[derive(Debug, thiserror::Error)]
pub enum OAuthError {
    #[error("{0}")]
    Http(#[from] reqwest::Error),
    #[error("the provider refused the code")]
    Refused,
    #[error("the account has no verified email address")]
    NoVerifiedEmail,
}

impl Provider {
    pub fn parse(id: &str) -> Option<Self> {
        match id {
            "google" => Some(Self::Google),
            "github" => Some(Self::GitHub),
            _ => None,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::Google => "google",
            Self::GitHub => "github",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Google => "Google",
            Self::GitHub => "GitHub",
        }
    }

    pub fn client(self, config: &Config) -> Option<&OAuthClient> {
        match self {
            Self::Google => config.google.as_ref(),
            Self::GitHub => config.github.as_ref(),
        }
    }

    fn callback(self, config: &Config) -> String {
        format!("{}/auth/{}/callback", config.base_url, self.id())
    }

    /// Where to send the browser. `verifier` is the PKCE secret kept in our cookie.
    pub fn authorize_url(self, config: &Config, state: &str, verifier: &str) -> Option<String> {
        let client = self.client(config)?;
        let (base, scope) = match self {
            Self::Google => (config.upstreams.google_auth.clone(), "openid email profile"),
            Self::GitHub => (
                format!("{}/login/oauth/authorize", config.upstreams.github),
                "read:user user:email",
            ),
        };
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
        let callback = self.callback(config);
        let url = reqwest::Url::parse_with_params(
            &base,
            [
                ("client_id", client.id.as_str()),
                ("redirect_uri", &callback),
                ("response_type", "code"),
                ("scope", scope),
                ("state", state),
                ("code_challenge", &challenge),
                ("code_challenge_method", "S256"),
            ],
        );
        url.ok().map(String::from)
    }

    /// Trades the code for a token and reads who signed in.
    pub async fn identify(
        self,
        config: &Config,
        http: &reqwest::Client,
        code: &str,
        verifier: &str,
    ) -> Result<Identity, OAuthError> {
        let client = self.client(config).ok_or(OAuthError::Refused)?;
        let token_url = match self {
            Self::Google => config.upstreams.google_token.clone(),
            Self::GitHub => format!("{}/login/oauth/access_token", config.upstreams.github),
        };
        let answer: Value = http
            .post(token_url)
            .header("Accept", "application/json")
            .form(&[
                ("client_id", client.id.as_str()),
                ("client_secret", &client.secret),
                ("code", code),
                ("code_verifier", verifier),
                ("redirect_uri", &self.callback(config)),
                ("grant_type", "authorization_code"),
            ])
            .send()
            .await?
            .json()
            .await?;
        let token = answer["access_token"].as_str().ok_or(OAuthError::Refused)?;
        let get = async |url: String| -> Result<Value, reqwest::Error> {
            http.get(url)
                .bearer_auth(token)
                .header("User-Agent", "RustyStock")
                .send()
                .await?
                .error_for_status()?
                .json()
                .await
        };
        match self {
            Self::Google => google_identity(&get(config.upstreams.google_user.clone()).await?),
            Self::GitHub => {
                let api = &config.upstreams.github_api;
                let user = get(format!("{api}/user")).await?;
                let emails = get(format!("{api}/user/emails")).await?;
                github_identity(&user, &emails)
            }
        }
    }
}

fn google_identity(user: &Value) -> Result<Identity, OAuthError> {
    let email = user["email"]
        .as_str()
        .filter(|_| user["email_verified"] == true)
        .and_then(clean_email)
        .ok_or(OAuthError::NoVerifiedEmail)?;
    Ok(Identity {
        subject: user["sub"].as_str().ok_or(OAuthError::Refused)?.to_owned(),
        name: user["name"].as_str().unwrap_or(&email).to_owned(),
        email,
    })
}

fn github_identity(user: &Value, emails: &Value) -> Result<Identity, OAuthError> {
    let email = emails
        .as_array()
        .into_iter()
        .flatten()
        .find(|e| e["primary"] == true && e["verified"] == true)
        .and_then(|e| clean_email(e["email"].as_str()?))
        .ok_or(OAuthError::NoVerifiedEmail)?;
    Ok(Identity {
        subject: user["id"].as_i64().ok_or(OAuthError::Refused)?.to_string(),
        name: user["name"].as_str().or_else(|| user["login"].as_str()).unwrap_or(&email).to_owned(),
        email,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[tokio::test]
    async fn passwords_round_trip() {
        let hash = hash_password("correct horse".into()).await;
        assert!(hash.starts_with("$argon2id$"));
        assert!(check_password("correct horse".into(), Some(hash.clone())).await);
        assert!(!check_password("wrong horse".into(), Some(hash)).await);
        assert!(!check_password("not a real password".into(), None).await);
    }

    #[test]
    fn emails() {
        assert_eq!(clean_email(" Ada@Example.COM "), Some("ada@example.com".into()));
        for bad in ["", "ada", "ada@", "@example.com", "a b@example.com", "ada@localhost"] {
            assert_eq!(clean_email(bad), None, "{bad}");
        }
    }

    #[test]
    fn tokens_are_long_and_different() {
        assert_eq!(token().len(), 43);
        assert_ne!(token(), token());
    }

    #[test]
    fn unverified_addresses_are_refused() {
        assert!(
            google_identity(&json!({"sub": "1", "email": "a@b.co", "email_verified": false}))
                .is_err()
        );
        let emails = json!([{"email": "a@b.co", "primary": true, "verified": false}]);
        assert!(github_identity(&json!({"id": 1, "login": "a"}), &emails).is_err());
        let emails = json!([{"email": "x@b.co", "primary": false, "verified": true},
                            {"email": "a@b.co", "primary": true, "verified": true}]);
        assert_eq!(
            github_identity(&json!({"id": 1, "login": "a"}), &emails).unwrap().email,
            "a@b.co"
        );
    }
}
