//! Rapid Router client. Every AI call in QGuard goes through here.
//!
//! Rapid Router speaks the standard chat-completions HTTP shape. Settings come
//! from `.env` (git-ignored):
//!   RAPID_ROUTER_BASE_URL  https://rapidrouter.ai/api/v1
//!   RAPID_ROUTER_API_KEY   the Rapid Router key
//!   RAPID_ROUTER_MODEL     author/model id, e.g. openai/gpt-6-luna

use serde::{Deserialize, Serialize};
use std::time::Duration;

#[derive(Debug, Clone)]
pub struct LlmConfig {
    pub base_url: String,
    pub api_key: String,
    pub model: String,
}

impl LlmConfig {
    pub fn from_env() -> Result<Self, String> {
        let get = |k: &str| {
            std::env::var(k)
                .ok()
                .map(|v| v.trim().to_string())
                .filter(|v| !v.is_empty())
                .ok_or_else(|| format!("{k} is not set (add it to .env)"))
        };
        Ok(Self {
            base_url: get("RAPID_ROUTER_BASE_URL")?.trim_end_matches('/').to_string(),
            api_key: get("RAPID_ROUTER_API_KEY")?,
            model: get("RAPID_ROUTER_MODEL")?,
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: String,
    pub content: String,
}

impl ChatMessage {
    pub fn system(text: impl Into<String>) -> Self {
        Self { role: "system".into(), content: text.into() }
    }
    pub fn user(text: impl Into<String>) -> Self {
        Self { role: "user".into(), content: text.into() }
    }
}

#[derive(Serialize)]
struct ChatRequest<'a> {
    model: &'a str,
    messages: &'a [ChatMessage],
    max_tokens: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    response_format: Option<serde_json::Value>,
}

#[derive(Deserialize)]
struct ChatResponse {
    choices: Vec<Choice>,
}

#[derive(Deserialize)]
struct Choice {
    message: ResponseMessage,
    #[serde(default)]
    finish_reason: Option<String>,
}

#[derive(Deserialize)]
struct ResponseMessage {
    #[serde(default)]
    content: Option<String>,
}

/// Send a chat request and return the reply text. Blocking: call it off the UI thread.
/// `json` asks Rapid Router for a JSON-object reply.
pub fn chat(cfg: &LlmConfig, messages: &[ChatMessage], json: bool) -> Result<String, String> {
    let http = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(180))
        .build()
        .map_err(|e| format!("could not start HTTP client: {e}"))?;
    let body = ChatRequest {
        model: &cfg.model,
        messages,
        // Generous: reasoning models spend part of the budget thinking.
        max_tokens: 16_000,
        response_format: json.then(|| serde_json::json!({ "type": "json_object" })),
    };
    let resp = http
        .post(format!("{}/chat/completions", cfg.base_url))
        .bearer_auth(&cfg.api_key)
        .json(&body)
        .send()
        .map_err(|e| format!("could not reach Rapid Router: {e}"))?;

    let status = resp.status();
    if !status.is_success() {
        let text = resp.text().unwrap_or_default();
        let text: String = text.chars().take(400).collect();
        return Err(format!("Rapid Router returned {status}: {text}"));
    }
    let parsed: ChatResponse = resp
        .json()
        .map_err(|e| format!("could not read Rapid Router's reply: {e}"))?;
    let choice = parsed.choices.into_iter().next().ok_or("Rapid Router's reply had no choices")?;
    match choice.message.content.filter(|c| !c.trim().is_empty()) {
        Some(c) => Ok(c),
        None => Err(format!(
            "Rapid Router returned an empty message (finish reason: {})",
            choice.finish_reason.unwrap_or_else(|| "unknown".into())
        )),
    }
}
