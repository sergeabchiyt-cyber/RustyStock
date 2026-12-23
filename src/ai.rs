//! An optional language model for the weekly digest. Works with any service that speaks
//! the OpenAI chat format, including Gemini, Mistral, Groq, OpenRouter and Ollama.

use crate::config::Ai;
use serde_json::{Value, json};
use std::time::Duration;

pub struct AiClient {
    http: reqwest::Client,
    settings: Ai,
}

impl AiClient {
    pub fn new(settings: &Ai) -> Self {
        Self {
            http: reqwest::Client::builder()
                .timeout(Duration::from_secs(60))
                .build()
                .expect("HTTP client"),
            settings: settings.clone(),
        }
    }

    pub async fn write(&self, instructions: &str, facts: &str) -> Result<String, String> {
        let response = self
            .http
            .post(format!("{}/chat/completions", self.settings.base_url))
            .bearer_auth(&self.settings.api_key)
            .json(&json!({
                "model": self.settings.model,
                "messages": [
                    {"role": "system", "content": instructions},
                    {"role": "user", "content": facts},
                ],
            }))
            .send()
            .await
            .map_err(|e| e.without_url().to_string())?;
        if !response.status().is_success() {
            return Err(format!("HTTP {}", response.status()));
        }
        let body: Value = response.json().await.map_err(|e| e.without_url().to_string())?;
        body["choices"][0]["message"]["content"]
            .as_str()
            .map(|text| text.trim().to_owned())
            .filter(|text| !text.is_empty())
            .ok_or_else(|| "empty answer".to_owned())
    }
}
