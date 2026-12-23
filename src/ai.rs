//! A language model that writes the welcome note and the weekly summary. When the first provider
//! fails, the next one with a key takes over. Ported from OpenStock's `lib/ai-provider.ts`.

use serde_json::{Value, json};
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Style {
    Gemini,
    OpenAi,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Provider {
    pub name: &'static str,
    style: Style,
    base_url: String,
    model: String,
    key: String,
}

pub struct AiClient {
    http: reqwest::Client,
    providers: Vec<Provider>,
}

/// Every provider with a key, the chosen one first. `Err` names a setting that doesn't make sense.
pub fn providers(get: &dyn Fn(&str) -> Option<String>) -> Result<Vec<Provider>, &'static str> {
    let or = |name: &str, default: &str| get(name).unwrap_or_else(|| default.to_owned());
    let mut found = Vec::new();
    if let Some(key) = get("GEMINI_API_KEY") {
        found.push(Provider {
            name: "gemini",
            style: Style::Gemini,
            base_url: or(
                "GEMINI_BASE_URL",
                "https://generativelanguage.googleapis.com/v1beta/models",
            ),
            model: or("GEMINI_MODEL", "gemini-3.5-flash-lite"),
            key,
        });
    }
    if let Some(key) = get("MINIMAX_API_KEY") {
        found.push(Provider {
            name: "minimax",
            style: Style::OpenAi,
            base_url: or("MINIMAX_BASE_URL", "https://api.minimax.io/v1"),
            model: or("MINIMAX_MODEL", "MiniMax-M3.1-Flash"),
            key,
        });
    }
    if let Some(key) = get("SIRAY_API_KEY") {
        found.push(Provider {
            name: "siray",
            style: Style::OpenAi,
            base_url: or("SIRAY_BASE_URL", "https://api.siray.ai/v1"),
            model: or("SIRAY_MODEL", "siray-1.0-ultra"),
            key,
        });
    }
    // Anything else that speaks OpenAI's chat format, a local model included.
    if let Some(key) = get("AI_API_KEY") {
        found.push(Provider {
            name: "openai",
            style: Style::OpenAi,
            base_url: get("AI_BASE_URL").ok_or("AI_BASE_URL")?,
            model: get("AI_MODEL").ok_or("AI_MODEL")?,
            key,
        });
    }
    if let Some(chosen) = get("AI_PROVIDER") {
        let at = found.iter().position(|provider| provider.name == chosen).ok_or("AI_PROVIDER")?;
        found[..=at].rotate_right(1);
    }
    for provider in &mut found {
        provider.base_url.truncate(provider.base_url.trim_end_matches('/').len());
    }
    Ok(found)
}

impl AiClient {
    pub fn new(providers: &[Provider]) -> Self {
        Self {
            http: reqwest::Client::builder()
                .timeout(Duration::from_secs(60))
                .build()
                .expect("the TLS setup is fixed at compile time"),
            providers: providers.to_vec(),
        }
    }

    pub async fn write(&self, prompt: &str) -> Result<String, String> {
        let mut last = "no provider is set".to_owned();
        for provider in &self.providers {
            match self.ask(provider, prompt).await {
                Ok(text) => return Ok(text),
                Err(error) => {
                    tracing::warn!(%error, provider = provider.name, "the language model failed");
                    last = error;
                }
            }
        }
        Err(last)
    }

    async fn ask(&self, provider: &Provider, prompt: &str) -> Result<String, String> {
        let Provider { base_url, model, key, .. } = provider;
        let request = match provider.style {
            // The key goes in a header, so it can't end up in a log of addresses.
            Style::Gemini => self
                .http
                .post(format!("{base_url}/{model}:generateContent"))
                .header("x-goog-api-key", key)
                .json(&json!({"contents": [{"role": "user", "parts": [{"text": prompt}]}]})),
            Style::OpenAi => {
                let mut body = json!({
                    "model": model,
                    "messages": [{"role": "user", "content": prompt}],
                });
                // MiniMax thinks as hard as it can unless told not to, for a minute at times.
                if provider.name == "minimax" {
                    body["reasoning_effort"] = json!("low");
                }
                self.http.post(format!("{base_url}/chat/completions")).bearer_auth(key).json(&body)
            }
        };
        let response = request.send().await.map_err(|e| e.without_url().to_string())?;
        if !response.status().is_success() {
            return Err(format!("HTTP {}", response.status()));
        }
        let body: Value = response.json().await.map_err(|e| e.without_url().to_string())?;
        let text = match provider.style {
            Style::Gemini => &body["candidates"][0]["content"]["parts"][0]["text"],
            Style::OpenAi => &body["choices"][0]["message"]["content"],
        };
        text.as_str()
            .map(|text| without_thoughts(text).to_owned())
            .filter(|text| !text.is_empty())
            .ok_or_else(|| "empty answer".to_owned())
    }
}

/// Some models send what they thought first, between `<think>` and `</think>`.
fn without_thoughts(text: &str) -> &str {
    let text = text.trim();
    match text.strip_prefix("<think>") {
        Some(thoughts) => thoughts.split_once("</think>").map_or("", |(_, answer)| answer.trim()),
        None => text,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leaves_out_thoughts() {
        assert_eq!(without_thoughts(" Hello. \n"), "Hello.");
        assert_eq!(without_thoughts("<think>\nHm.\n</think>\n\nHello."), "Hello.");
        assert_eq!(without_thoughts("<think>\nCut off"), "");
    }

    fn names(vars: &[(&str, &str)]) -> Result<Vec<&'static str>, &'static str> {
        let get = |name: &str| {
            vars.iter().find(|(key, _)| *key == name).map(|(_, value)| (*value).to_owned())
        };
        providers(&get).map(|found| found.iter().map(|provider| provider.name).collect())
    }

    #[test]
    fn the_chosen_provider_comes_first() {
        let keys = [("GEMINI_API_KEY", "a"), ("MINIMAX_API_KEY", "b"), ("SIRAY_API_KEY", "c")];
        assert_eq!(names(&keys), Ok(vec!["gemini", "minimax", "siray"]));
        let chosen = [&keys[..], &[("AI_PROVIDER", "minimax")]].concat();
        assert_eq!(names(&chosen), Ok(vec!["minimax", "gemini", "siray"]));
        assert_eq!(names(&[]), Ok(vec![]));
    }

    #[test]
    fn a_provider_without_its_settings_is_an_error() {
        assert_eq!(names(&[("AI_PROVIDER", "gemini")]), Err("AI_PROVIDER"));
        assert_eq!(names(&[("AI_API_KEY", "x"), ("AI_MODEL", "m")]), Err("AI_BASE_URL"));
    }
}
