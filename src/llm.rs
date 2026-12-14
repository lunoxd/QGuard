//! Rapid Router client. Every AI call in QGuard goes through here.
//!
//! Rapid Router speaks the standard chat-completions HTTP shape. Settings come
//! from `.env` (git-ignored):
//!   RAPID_ROUTER_BASE_URL  https://rapidrouter.ai/api/v1
//!   RAPID_ROUTER_API_KEY   the Rapid Router key
//!
//! The model is picked in the app (sidebar or Scenarios page) and defaults to
//! GPT-6 Luna. Every model in `MODELS` is served by Rapid Router.

use serde::{Deserialize, Serialize};
use std::sync::Mutex;
use std::time::Duration;

/// The default model: OpenAI GPT-6 Luna.
pub const DEFAULT_MODEL: &str = "openai/gpt-6-luna";

/// Models offered in the picker, as (Rapid Router id, display name). Default first.
pub const MODELS: &[(&str, &str)] = &[
    ("openai/gpt-6-luna", "GPT-6 Luna"),
    ("openai/gpt-6.1-sol", "GPT-6.1 Sol"),
    ("openai/gpt-6.1-terra", "GPT-6.1 Terra"),
    ("openai/gpt-6-astra", "GPT-6 Astra"),
    ("anthropic/claude-opus-5-5", "Claude Opus 5.5"),
    ("anthropic/claude-sonnet-5-5", "Claude Sonnet 5.5"),
    ("anthropic/claude-haiku-5-5", "Claude Haiku 5.5"),
    ("google/gemini-4-carbon", "Gemini 4 Carbon"),
    ("google/gemini-3.8-flash", "Gemini 3.8 Flash"),
    ("x-ai/grok-4.7", "Grok 4.7"),
    ("deepseek/deepseek-v4-pro-0813", "DeepSeek V4 Pro"),
    ("moonshotai/kimi-k3.1-pro", "Kimi K3.1 Pro"),
    ("qwen/qwen4-max", "Qwen 4 Max"),
    ("z-ai/glm-5.3", "GLM 5.3"),
];

static SELECTED: Mutex<Option<String>> = Mutex::new(None);

/// The model every AI call uses right now.
pub fn model() -> String {
    SELECTED.lock().unwrap().clone().unwrap_or_else(|| DEFAULT_MODEL.to_string())
}

pub fn set_model(id: &str) {
    *SELECTED.lock().unwrap() = Some(id.to_string());
}

/// Friendly name for a model id; unknown ids are shown as they are.
pub fn model_name(id: &str) -> &str {
    MODELS.iter().find(|(m, _)| *m == id).map(|(_, n)| *n).unwrap_or(id)
}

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
            model: model(),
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
