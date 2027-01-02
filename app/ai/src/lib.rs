//! AI provider layer (Phase 7: P7-01, P7-02, P7-03 / EDGE_CASES §11).
//!
//! Providers: None (default), Local (Ollama/LM Studio/OpenAI-compatible),
//! Cloud (OpenAI-compatible & Anthropic), and Odysseus (ported from Odyssey).

mod agent;
pub mod mcp;
mod model;
mod pieces;
mod translate;
pub use agent::*;
pub use model::*;
pub use pieces::*;
pub use translate::*;

use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "kebab-case")]
pub enum ProviderKind {
    #[default]
    None,
    Local,
    Cloud,
    Odysseus,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct AiConfig {
    pub provider: ProviderKind,
    pub endpoint: String,
    pub model: String,
    /// A model that can look at pictures (for screenshots). Empty = use `model`.
    #[serde(default)]
    pub vision_model: String,
    /// A speech-to-text server (OpenAI-style `/audio/transcriptions`, such as a Whisper server).
    /// Empty = the cloud provider's own address when that is OpenAI, otherwise none.
    #[serde(default)]
    pub speech_endpoint: String,
    #[serde(default)]
    pub speech_model: String,
    #[serde(default, skip_serializing)]
    pub api_key: Option<String>,
    /// Whether a key is in the OS secure store, so it can be shown as saved without asking the
    /// store (on Linux that can mean a password dialog). `None`: not known yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key_stored: Option<bool>,
    /// The server the stored key was entered for ([`key_home`]): no other one is ever sent it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key_for: Option<String>,
}

impl Default for AiConfig {
    fn default() -> Self {
        Self {
            provider: ProviderKind::None,
            endpoint: String::new(),
            model: String::new(),
            vision_model: String::new(),
            speech_endpoint: String::new(),
            speech_model: String::new(),
            api_key: None,
            key_stored: None,
            key_for: None,
        }
    }
}

/// Settings as communicated to the UI (keys never leave Rust, EDGE_CASES §11).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct AiSettingsUi {
    pub provider: ProviderKind,
    pub endpoint: String,
    pub model: String,
    pub vision_model: String,
    pub speech_endpoint: String,
    pub speech_model: String,
    pub has_key: bool,
}

impl From<&AiConfig> for AiSettingsUi {
    fn from(c: &AiConfig) -> Self {
        Self {
            provider: c.provider,
            endpoint: c.endpoint.clone(),
            model: c.model.clone(),
            vision_model: c.vision_model.clone(),
            speech_endpoint: c.speech_endpoint.clone(),
            speech_model: c.speech_model.clone(),
            has_key: key_fits(c)
                && (c.api_key.as_ref().is_some_and(|k| !k.is_empty())
                    || c.key_stored == Some(true)),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", content = "data", rename_all = "kebab-case")]
pub enum AiEvent {
    Delta(String),
    Source {
        title: String,
        url: String,
    },
    /// What the assistant is doing right now ("Searching the web for ...").
    Step(String),
    /// A tool was used: its name, for the list under the answer.
    Used(String),
    /// A picture was made (a `data:` address).
    Picture(String),
    /// Something for the browser to do for the assistant (open a tab).
    Action {
        kind: String,
        url: String,
    },
    Done,
    Error(String),
}

/// `llama3` matches `llama3:latest` (Ollama adds a tag).
pub fn model_installed(models: &[String], wanted: &str) -> bool {
    models
        .iter()
        .any(|m| m == wanted || m.strip_suffix(":latest") == Some(wanted))
}

pub fn missing_model_message(model: &str) -> String {
    format!("Model {model} isn't installed. Run `ollama pull {model}` or pick another model.")
}

/// Root of an Ollama-style server: no trailing slash and no `/v1` (so `/api/tags` and
/// `/v1/chat/completions` both work whichever form the user typed).
pub fn local_root(endpoint: &str) -> String {
    let t = endpoint.trim().trim_end_matches('/');
    let t = t.strip_suffix("/v1").unwrap_or(t);
    if t.is_empty() {
        "http://127.0.0.1:11434".to_string()
    } else {
        t.to_string()
    }
}

/// Root of a cloud provider, whichever form was typed: the bare host, `/v1`, or the whole address
/// of the chat (`/v1/chat/completions`), as providers show it in their examples.
pub fn cloud_root(endpoint: &str) -> String {
    let typed = endpoint.trim().trim_end_matches('/');
    if typed.is_empty() {
        return "https://api.openai.com/v1".to_string();
    }
    // Anthropic's addresses are built from the host.
    if typed.contains("anthropic") {
        let t = typed.strip_suffix("/messages").unwrap_or(typed);
        return t.strip_suffix("/v1").unwrap_or(t).to_string();
    }
    let mut root = typed;
    for end in ["/chat/completions", "/completions", "/models"] {
        root = root.strip_suffix(end).unwrap_or(root);
    }
    let host = root.split_once("://").map_or(root, |(_, h)| h);
    if host.contains('/') {
        root.to_string()
    } else {
        let path = match host {
            "openrouter.ai" => "/api/v1",
            "api.groq.com" => "/openai/v1",
            _ => "/v1",
        };
        format!("{root}{path}")
    }
}

/// The names most like `wanted`, best first: people type the name they see ("Nemotron 3 Nano"),
/// providers want theirs ("nvidia/nemotron-3-nano-30b-a3b").
pub fn closest_models(models: &[String], wanted: &str) -> Vec<String> {
    fn pairs(name: &str) -> Vec<(char, char)> {
        let name = name.rsplit('/').next().unwrap_or(name).to_lowercase();
        let c: Vec<char> = name.chars().filter(|c| c.is_alphanumeric()).collect();
        c.windows(2).map(|w| (w[0], w[1])).collect()
    }
    let want = pairs(wanted);
    let mut found: Vec<(f64, &String)> = models
        .iter()
        .map(|m| {
            let mut left = pairs(m);
            let all = (left.len() + want.len()).max(1) as f64;
            let same = want
                .iter()
                .filter(|p| {
                    let at = left.iter().position(|q| q == *p);
                    at.map(|i| left.swap_remove(i)).is_some()
                })
                .count();
            (2.0 * same as f64 / all, m)
        })
        .filter(|(score, _)| *score >= 0.45)
        .collect();
    found.sort_by(|a, b| b.0.total_cmp(&a.0));
    found.into_iter().take(4).map(|(_, m)| m.clone()).collect()
}

/// Why a connection does not work, and model names that would.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Trouble {
    pub message: String,
    pub models: Vec<String>,
}

impl From<String> for Trouble {
    fn from(message: String) -> Self {
        Self {
            message,
            models: Vec::new(),
        }
    }
}

/// The server a config sends its key to, `https://api.example.com`; empty for those that get none.
pub fn key_home(config: &AiConfig) -> String {
    let root = match config.provider {
        ProviderKind::Cloud => cloud_root(&config.endpoint),
        ProviderKind::Odysseus => config.endpoint.trim().to_string(),
        _ => return String::new(),
    };
    server_of(&root)
}

/// Scheme, name and port.
fn server_of(root: &str) -> String {
    let scheme = root.split_once("://").map_or("", |(s, _)| s);
    format!("{scheme}://{}", host_of(root)).to_lowercase()
}

/// Whether the stored key was entered for the server in this config.
pub fn key_fits(config: &AiConfig) -> bool {
    config
        .key_for
        .as_ref()
        .is_none_or(|home| *home == key_home(config))
}

/// The host of an address, for messages.
fn host_of(root: &str) -> &str {
    let host = root.split_once("://").map_or(root, |(_, h)| h);
    host.split('/').next().unwrap_or(host)
}

fn key_refused(base: &str, status: reqwest::StatusCode) -> String {
    format!("{} refused the API key ({status}).", host_of(base))
}

/// What a provider says about an error, shortened.
async fn provider_words(resp: reqwest::Response) -> String {
    let body: Value = resp.json().await.unwrap_or(Value::Null);
    let said = [
        &body["error"]["message"],
        &body["message"],
        &body["detail"],
        &body["error"],
    ];
    let said = said.into_iter().find_map(Value::as_str).unwrap_or_default();
    said.chars()
        .filter(|c| !c.is_control())
        .take(240)
        .collect::<String>()
}

#[derive(Debug, Clone)]
pub struct AiClient {
    http: reqwest::Client,
    /// For a key in a header of its own, which would go along to whoever the server sends us on to.
    keyed: reqwest::Client,
    /// For what is out on the web, never this computer or its network.
    outside: reqwest::Client,
    /// What the models of a service can do, by service and model: its list is long.
    abilities: std::sync::Arc<std::sync::Mutex<std::collections::HashMap<String, Abilities>>>,
}

impl Default for AiClient {
    fn default() -> Self {
        Self::new()
    }
}

impl AiClient {
    pub fn new() -> Self {
        let builder = || {
            reqwest::Client::builder()
                .timeout(Duration::from_secs(30))
                .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) Constellations/0.1")
        };
        let same = reqwest::redirect::Policy::custom(|to| {
            let first = to.previous().first().map(reqwest::Url::origin);
            if to.previous().len() > 5 || first != Some(to.url().origin()) {
                to.stop()
            } else {
                to.follow()
            }
        });
        Self {
            http: builder().build().unwrap_or_default(),
            keyed: builder()
                .redirect(same)
                .build()
                .expect("a client without a file of its own"),
            outside: agent::outside(),
            abilities: Default::default(),
        }
    }

    /// Test whether the configured provider is reachable and credentials are valid.
    pub async fn test_connection(&self, config: &AiConfig) -> Result<String, Trouble> {
        match config.provider {
            ProviderKind::None => Ok("AI is disabled.".to_string()),
            ProviderKind::Local => {
                let base = local_root(&config.endpoint);
                let url = format!("{base}/api/tags");
                let resp = self
                    .http
                    .get(&url)
                    .timeout(Duration::from_secs(5))
                    .send()
                    .await
                    .map_err(|e| format!("Cannot reach local AI at {base}: {e}"))?;
                if !resp.status().is_success() {
                    return Err(format!("Local AI returned status {}", resp.status()).into());
                }
                let body: Value = resp.json().await.unwrap_or(Value::Null);
                let models: Vec<String> = body["models"]
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .filter_map(|m| m["name"].as_str().map(str::to_string))
                            .collect()
                    })
                    .unwrap_or_default();
                let wanted = config.model.trim();
                if !wanted.is_empty() && !model_installed(&models, wanted) {
                    return Err(missing_model_message(wanted).into());
                }
                if models.is_empty() {
                    Ok("Connected to local AI, but no models are installed yet.".to_string())
                } else {
                    Ok(format!(
                        "Connected to local AI. Models: {}",
                        models.join(", ")
                    ))
                }
            }
            ProviderKind::Cloud => {
                if config
                    .api_key
                    .as_ref()
                    .map(|k| k.trim().is_empty())
                    .unwrap_or(true)
                {
                    return Err("API key is missing.".to_string().into());
                }
                let base = cloud_root(&config.endpoint);
                let key = config.api_key.as_deref().unwrap_or_default();
                if base.contains("anthropic") {
                    return self.test_anthropic(&base, key).await;
                }
                let models = self.cloud_models(&base, key).await?;
                let wanted = config.model.trim();
                if !wanted.is_empty() && !models.is_empty() && !models.iter().any(|m| m == wanted) {
                    return Err(Trouble {
                        message: format!(
                            "{} answers, but has no model called \u{201c}{wanted}\u{201d}.",
                            host_of(&base)
                        ),
                        models: closest_models(&models, wanted),
                    });
                }
                // Some providers list their models to anyone: only a question tells whether the
                // key is right. A small one, and only a clear no counts.
                let model = if wanted.is_empty() {
                    "gpt-4o-mini"
                } else {
                    wanted
                };
                let question = json!({"model": model, "messages": [{"role": "user", "content": "Hi"}], "max_tokens": 1});
                let answer = self
                    .http
                    .post(format!("{base}/chat/completions"))
                    .bearer_auth(key)
                    .json(&question)
                    .timeout(Duration::from_secs(12))
                    .send()
                    .await;
                match answer {
                    Ok(r) if matches!(r.status().as_u16(), 401 | 403) => {
                        Err(key_refused(&base, r.status()).into())
                    }
                    Ok(r) if r.status().as_u16() == 404 => {
                        let words = provider_words(r).await;
                        Err(format!(
                            "{} does not answer with this model. {words}",
                            host_of(&base)
                        )
                        .trim()
                        .to_string()
                        .into())
                    }
                    _ => Ok(format!("Connected to {}.", host_of(&base))),
                }
            }
            ProviderKind::Odysseus => {
                let base = config.endpoint.trim().trim_end_matches('/');
                if base.is_empty() {
                    return Err("Odysseus address is not configured.".to_string().into());
                }
                let key = config.api_key.as_deref().unwrap_or_default();
                let url = format!("{base}/api/tokens/self");
                let resp = self
                    .http
                    .get(&url)
                    .bearer_auth(key)
                    .timeout(Duration::from_secs(8))
                    .send()
                    .await
                    .map_err(|e| format!("Cannot reach Odysseus at {base}: {e}"))?;
                let status = resp.status();
                if status.is_success() {
                    Ok("Connected to Odysseus.".to_string())
                } else if status.as_u16() == 401 {
                    Err("Odysseus token rejected. Please reconnect in Settings."
                        .to_string()
                        .into())
                } else {
                    Err(format!("Odysseus returned status {status}").into())
                }
            }
        }
    }

    async fn test_anthropic(&self, base: &str, key: &str) -> Result<String, Trouble> {
        let resp = self
            .keyed
            .get(format!("{base}/v1/models"))
            .header("x-api-key", key)
            .header("anthropic-version", "2023-06-01")
            .timeout(Duration::from_secs(8))
            .send()
            .await
            .map_err(|e| format!("Cannot reach {}: {e}", host_of(base)))?;
        let status = resp.status();
        if status.is_success() {
            Ok(format!("Connected to {}.", host_of(base)))
        } else if matches!(status.as_u16(), 401 | 403) {
            Err(key_refused(base, status).into())
        } else {
            Err(format!("{} answered {status}.", host_of(base)).into())
        }
    }

    /// The names of the models a cloud provider has; empty when it doesn't say.
    async fn cloud_models(&self, base: &str, key: &str) -> Result<Vec<String>, String> {
        let resp = self
            .http
            .get(format!("{base}/models"))
            .bearer_auth(key)
            .timeout(Duration::from_secs(8))
            .send()
            .await
            .map_err(|e| format!("Cannot reach {}: {e}", host_of(base)))?;
        let status = resp.status();
        match status.as_u16() {
            200..=299 => {}
            401 | 403 => return Err(key_refused(base, status)),
            429 => return Err("Too many requests for now (429). Try again in a minute.".into()),
            // Not everyone has a list. The question that follows tells more.
            404 | 405 => return Ok(Vec::new()),
            _ => return Err(format!("{} answered {status}.", host_of(base))),
        }
        let body: Value = resp.json().await.unwrap_or(Value::Null);
        let list = body["data"].as_array().or_else(|| body.as_array());
        Ok(list
            .into_iter()
            .flatten()
            .filter_map(|m| m["id"].as_str().map(str::to_string))
            .collect())
    }

    /// A refused question, in words that say what to change.
    pub(crate) async fn refusal(
        &self,
        base: &str,
        model: &str,
        key: &str,
        resp: reqwest::Response,
    ) -> String {
        let status = resp.status();
        if status.as_u16() == 404 && base.contains("11434") {
            return missing_model_message(model);
        }
        if status.as_u16() == 401 {
            return key_refused(base, status);
        }
        let words = provider_words(resp).await;
        if status.as_u16() == 404 {
            let models = self.cloud_models(base, key).await.unwrap_or_default();
            if !models.is_empty() && !models.iter().any(|m| m == model) {
                let near = closest_models(&models, model);
                let near = near
                    .first()
                    .map_or(String::new(), |m| format!(" The closest is `{m}`."));
                return format!(
                    "{} has no model called \u{201c}{model}\u{201d}.{near} Change it under Settings > Odysseus.",
                    host_of(base)
                );
            }
        }
        format!("{} answered {status}. {words}", host_of(base))
            .trim()
            .to_string()
    }

    /// Turns a recording into text with a speech-to-text server (`POST {base}/audio/transcriptions`).
    pub async fn transcribe(
        &self,
        config: &AiConfig,
        audio: Vec<u8>,
        mime: &str,
    ) -> Result<String, String> {
        let custom = config.speech_endpoint.trim().trim_end_matches('/');
        let (base, key) = if !custom.is_empty() {
            (
                custom.to_string(),
                config
                    .api_key
                    .clone()
                    // Only to the same server: a speech server of your own has no use for it.
                    .filter(|_| {
                        config.provider == ProviderKind::Cloud
                            && server_of(custom) == key_home(config)
                    }),
            )
        } else if config.provider == ProviderKind::Cloud && !config.endpoint.contains("anthropic") {
            (cloud_root(&config.endpoint), config.api_key.clone())
        } else {
            return Err("Voice input needs a speech-to-text server. Add one under Settings > Odysseus (for example a local Whisper server), or use an OpenAI key.".into());
        };
        if audio.is_empty() || audio.len() > 25 * 1024 * 1024 {
            return Err("The recording is empty or too long.".into());
        }
        let ext = if mime.contains("ogg") {
            "ogg"
        } else if mime.contains("mp4") || mime.contains("aac") {
            "m4a"
        } else if mime.contains("wav") {
            "wav"
        } else {
            "webm"
        };
        let part = reqwest::multipart::Part::bytes(audio)
            .file_name(format!("voice.{ext}"))
            .mime_str(if mime.is_empty() { "audio/webm" } else { mime })
            .map_err(|e| e.to_string())?;
        let model = if config.speech_model.trim().is_empty() {
            "whisper-1".to_string()
        } else {
            config.speech_model.trim().to_string()
        };
        let form = reqwest::multipart::Form::new()
            .part("file", part)
            .text("model", model)
            .text("response_format", "json");
        let mut req = self
            .http
            .post(format!("{base}/audio/transcriptions"))
            .multipart(form)
            .timeout(Duration::from_secs(90));
        if let Some(k) = key.filter(|k| !k.is_empty()) {
            req = req.bearer_auth(k);
        }
        let resp = req
            .send()
            .await
            .map_err(|e| format!("Cannot reach the speech server at {base}: {e}"))?;
        let status = resp.status();
        let body: Value = resp.json().await.unwrap_or(Value::Null);
        if !status.is_success() {
            let msg = body["error"]["message"].as_str().unwrap_or("");
            return Err(format!("The speech server answered {status}. {msg}")
                .trim()
                .to_string());
        }
        let text = body["text"].as_str().unwrap_or("").trim().to_string();
        if text.is_empty() {
            Err("I could not hear any words in that recording.".into())
        } else {
            Ok(text)
        }
    }

    /// The models an Ollama-style local server has installed (empty for other providers).
    pub async fn list_local_models(&self, config: &AiConfig) -> Result<Vec<String>, String> {
        if config.provider != ProviderKind::Local {
            return Ok(Vec::new());
        }
        let url = format!("{}/api/tags", local_root(&config.endpoint));
        let resp = self
            .http
            .get(&url)
            .timeout(Duration::from_secs(5))
            .send()
            .await
            .map_err(|e| format!("Cannot reach the local AI at {url}: {e}"))?;
        let body: Value = resp.json().await.map_err(|e| e.to_string())?;
        Ok(body["models"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|m| m["name"].as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default())
    }

    /// Ask a question and stream response events to `sink`.
    pub async fn ask(
        &self,
        config: &AiConfig,
        prompt: &str,
        context: Option<&str>,
        cancelled: Arc<AtomicBool>,
        sink: impl Fn(AiEvent) + Send + 'static,
    ) {
        if config.provider == ProviderKind::None {
            sink(AiEvent::Error(
                "No AI provider configured. Open Settings > Odysseus to choose one.".to_string(),
            ));
            sink(AiEvent::Done);
            return;
        }

        // Limit reference context to 12,000 chars to avoid model context overflow (EDGE_CASES §11)
        let clean_context = context.map(|c| {
            if c.len() > 12_000 {
                let mut s = c.chars().take(12_000).collect::<String>();
                s.push_str("\n... [reference text truncated]");
                s
            } else {
                c.to_string()
            }
        });

        match config.provider {
            ProviderKind::None => unreachable!(),
            ProviderKind::Local => {
                self.stream_openai_compatible(
                    &format!("{}/v1", local_root(&config.endpoint)),
                    if config.model.trim().is_empty() {
                        "llama3"
                    } else {
                        &config.model
                    },
                    "",
                    prompt,
                    clean_context.as_deref(),
                    cancelled,
                    sink,
                )
                .await;
            }
            ProviderKind::Cloud => {
                let key = config.api_key.as_deref().unwrap_or_default();
                let base = &cloud_root(&config.endpoint);
                let model = if config.model.trim().is_empty() {
                    if base.contains("anthropic") {
                        "claude-3-5-sonnet-20241022"
                    } else {
                        "gpt-4o-mini"
                    }
                } else {
                    &config.model
                };
                if base.contains("anthropic") {
                    self.stream_anthropic(
                        base,
                        model,
                        key,
                        prompt,
                        clean_context.as_deref(),
                        cancelled,
                        sink,
                    )
                    .await;
                } else {
                    self.stream_openai_compatible(
                        base,
                        model,
                        key,
                        prompt,
                        clean_context.as_deref(),
                        cancelled,
                        sink,
                    )
                    .await;
                }
            }
            ProviderKind::Odysseus => {
                self.stream_odysseus(config, prompt, clean_context.as_deref(), cancelled, sink)
                    .await;
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    async fn stream_anthropic(
        &self,
        base_url: &str,
        model: &str,
        key: &str,
        prompt: &str,
        context: Option<&str>,
        cancelled: Arc<AtomicBool>,
        sink: impl Fn(AiEvent) + Send + 'static,
    ) {
        let endpoint = if base_url.ends_with("/messages") {
            base_url.to_string()
        } else {
            format!("{base_url}/v1/messages")
        };

        let system_prompt = if let Some(ctx) = context {
            format!(
                "You are an AI browser assistant. Use the following page context as reference:\n\n{ctx}"
            )
        } else {
            "You are Constellations browser assistant. Answer concisely and clearly.".to_string()
        };

        let payload = json!({
            "model": model,
            "max_tokens": 1024,
            "system": system_prompt,
            "messages": [
                { "role": "user", "content": prompt }
            ],
            "stream": true
        });

        let resp = match self
            .keyed
            .post(&endpoint)
            .header("x-api-key", key)
            .header("anthropic-version", "2023-06-01")
            .header("content-type", "application/json")
            .json(&payload)
            .send()
            .await
        {
            Ok(r) => r,
            Err(e) => {
                sink(AiEvent::Error(format!("Connection error: {e}")));
                sink(AiEvent::Done);
                return;
            }
        };

        if !resp.status().is_success() {
            let status = resp.status();
            sink(AiEvent::Error(format!("Anthropic responded with {status}")));
            sink(AiEvent::Done);
            return;
        }

        let mut stream = resp.bytes_stream();
        let mut buf = Vec::new();

        while let Some(chunk_result) = stream.next().await {
            if cancelled.load(Ordering::Relaxed) {
                break;
            }
            let chunk = match chunk_result {
                Ok(c) => c,
                Err(e) => {
                    sink(AiEvent::Error(format!("Stream interrupted: {e}")));
                    break;
                }
            };
            buf.extend_from_slice(&chunk);

            while let Some(pos) = buf.iter().position(|&b| b == b'\n') {
                let line: Vec<u8> = buf.drain(..=pos).collect();
                let line_str = String::from_utf8_lossy(&line).trim().to_string();
                let Some(data) = line_str.strip_prefix("data:") else {
                    continue;
                };
                let data = data.trim();
                if let Ok(val) = serde_json::from_str::<Value>(data) {
                    if val["type"] == "content_block_delta" {
                        if let Some(text) = val["delta"]["text"].as_str().filter(|t| !t.is_empty())
                        {
                            sink(AiEvent::Delta(text.to_string()));
                        }
                    } else if val["type"] == "message_stop" {
                        break;
                    }
                }
            }
        }

        sink(AiEvent::Done);
    }

    #[allow(clippy::too_many_arguments)]
    async fn stream_openai_compatible(
        &self,
        base_url: &str,
        model: &str,
        key: &str,
        prompt: &str,
        context: Option<&str>,
        cancelled: Arc<AtomicBool>,
        sink: impl Fn(AiEvent) + Send + 'static,
    ) {
        let endpoint = if base_url.ends_with("/chat/completions") {
            base_url.to_string()
        } else {
            format!("{base_url}/chat/completions")
        };

        let mut messages = Vec::new();
        if let Some(ctx) = context {
            messages.push(json!({
                "role": "system",
                "content": format!("You are an AI browser assistant. Use the following page context as reference:\n\n{ctx}")
            }));
        } else {
            messages.push(json!({
                "role": "system",
                "content": "You are Constellations browser assistant. Answer concisely and clearly."
            }));
        }
        messages.push(json!({
            "role": "user",
            "content": prompt
        }));

        let payload = json!({
            "model": model,
            "messages": messages,
            "stream": true,
            "temperature": 0.3
        });

        let mut req = self.http.post(&endpoint).json(&payload);
        if !key.is_empty() {
            req = req.bearer_auth(key);
        }

        let resp = match req.send().await {
            Ok(r) => r,
            Err(e) => {
                sink(AiEvent::Error(format!("Connection error: {e}")));
                sink(AiEvent::Done);
                return;
            }
        };

        if !resp.status().is_success() {
            let msg = self.refusal(base_url, model, key, resp).await;
            sink(AiEvent::Error(msg));
            sink(AiEvent::Done);
            return;
        }

        let mut stream = resp.bytes_stream();
        let mut buf = Vec::new();

        while let Some(chunk_result) = stream.next().await {
            if cancelled.load(Ordering::Relaxed) {
                break;
            }
            let chunk = match chunk_result {
                Ok(c) => c,
                Err(e) => {
                    sink(AiEvent::Error(format!("Stream interrupted: {e}")));
                    break;
                }
            };
            buf.extend_from_slice(&chunk);

            while let Some(pos) = buf.iter().position(|&b| b == b'\n') {
                let line: Vec<u8> = buf.drain(..=pos).collect();
                let line_str = String::from_utf8_lossy(&line).trim().to_string();
                let Some(data) = line_str.strip_prefix("data:") else {
                    continue;
                };
                let data = data.trim();
                if data == "[DONE]" {
                    break;
                }
                if let Ok(val) = serde_json::from_str::<Value>(data)
                    && let Some(delta) = val["choices"][0]["delta"]["content"]
                        .as_str()
                        .filter(|d| !d.is_empty())
                {
                    sink(AiEvent::Delta(delta.to_string()));
                }
            }
        }

        sink(AiEvent::Done);
    }

    async fn stream_odysseus(
        &self,
        config: &AiConfig,
        prompt: &str,
        context: Option<&str>,
        cancelled: Arc<AtomicBool>,
        sink: impl Fn(AiEvent) + Send + 'static,
    ) {
        let base = config.endpoint.trim().trim_end_matches('/');
        let key = config.api_key.as_deref().unwrap_or_default();
        let mut form = reqwest::multipart::Form::new()
            .text("message", prompt.to_string())
            .text("mode", "chat");

        if let Some(ctx) = context {
            form = form.text("search_context", ctx.to_string());
        }

        let resp = match self
            .http
            .post(format!("{base}/api/chat_stream"))
            .bearer_auth(key)
            .multipart(form)
            .send()
            .await
        {
            Ok(r) => r,
            Err(e) => {
                sink(AiEvent::Error(format!("Cannot reach Odysseus: {e}")));
                sink(AiEvent::Done);
                return;
            }
        };

        if !resp.status().is_success() {
            let status = resp.status();
            sink(AiEvent::Error(format!("Odysseus answered {status}")));
            sink(AiEvent::Done);
            return;
        }

        let mut stream = resp.bytes_stream();
        let mut buf = Vec::new();

        while let Some(chunk_result) = stream.next().await {
            if cancelled.load(Ordering::Relaxed) {
                break;
            }
            let chunk = match chunk_result {
                Ok(c) => c,
                Err(e) => {
                    sink(AiEvent::Error(format!("Stream error: {e}")));
                    break;
                }
            };
            buf.extend_from_slice(&chunk);

            while let Some(pos) = buf.iter().position(|&b| b == b'\n') {
                let line: Vec<u8> = buf.drain(..=pos).collect();
                let line_str = String::from_utf8_lossy(&line).trim().to_string();
                let Some(data) = line_str.strip_prefix("data:") else {
                    continue;
                };
                let data = data.trim();
                if data == "[DONE]" {
                    break;
                }
                if let Ok(ev) = serde_json::from_str::<Value>(data) {
                    if let Some(t) = ev["delta"].as_str() {
                        sink(AiEvent::Delta(t.to_string()));
                    } else if let Some(sources) = ev["sources"].as_array() {
                        for s in sources {
                            let title = s["title"].as_str().unwrap_or_default().to_string();
                            let url = s["url"].as_str().unwrap_or_default().to_string();
                            if !url.is_empty() {
                                sink(AiEvent::Source { title, url });
                            }
                        }
                    }
                }
            }
        }

        sink(AiEvent::Done);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_root_accepts_both_forms() {
        assert_eq!(local_root(""), "http://127.0.0.1:11434");
        assert_eq!(
            local_root("http://127.0.0.1:11434/"),
            "http://127.0.0.1:11434"
        );
        assert_eq!(
            local_root("http://127.0.0.1:11434/v1"),
            "http://127.0.0.1:11434"
        );
        assert!(model_installed(&["llama3:latest".to_string()], "llama3"));
        assert!(!model_installed(&["mistral:latest".to_string()], "llama3"));
    }

    #[test]
    fn cloud_root_accepts_every_form() {
        for (typed, root) in [
            ("", "https://api.openai.com/v1"),
            (
                "https://integrate.api.nvidia.com/v1/chat/completions",
                "https://integrate.api.nvidia.com/v1",
            ),
            (
                "https://integrate.api.nvidia.com/",
                "https://integrate.api.nvidia.com/v1",
            ),
            ("https://openrouter.ai", "https://openrouter.ai/api/v1"),
            (
                " https://api.groq.com/openai/v1/ ",
                "https://api.groq.com/openai/v1",
            ),
            (
                "http://127.0.0.1:8772/v1/models",
                "http://127.0.0.1:8772/v1",
            ),
            (
                "https://api.anthropic.com/v1/messages",
                "https://api.anthropic.com",
            ),
        ] {
            assert_eq!(cloud_root(typed), root, "{typed}");
        }
    }

    #[test]
    fn the_name_people_see_finds_the_name_the_provider_wants() {
        let models: Vec<String> = [
            "nvidia/llama-3.1-nemotron-safety-guard-8b-v3",
            "nvidia/nemotron-3.5-lightning-30b-a3b",
            "nvidia/nemotron-3-nano-omni-30b-a3b-reasoning",
            "openai/gpt-oss-120b",
        ]
        .map(String::from)
        .to_vec();
        let near = closest_models(&models, "Nemotron 3 Nano Omni 308 A38");
        assert_eq!(near[0], "nvidia/nemotron-3-nano-omni-30b-a3b-reasoning");
        assert!(!near.iter().any(|m| m.contains("gpt")));
        assert!(closest_models(&models, "whatever").is_empty());
    }

    #[tokio::test]
    async fn disabled_provider_reports_graceful_error() {
        let client = AiClient::new();
        let config = AiConfig::default();
        let cancelled = Arc::new(AtomicBool::new(false));

        let events = Arc::new(std::sync::Mutex::new(Vec::new()));
        let ev_clone = events.clone();
        client
            .ask(
                &config,
                "What is the speed of light?",
                None,
                cancelled,
                move |ev| {
                    ev_clone.lock().unwrap().push(ev);
                },
            )
            .await;

        let res = events.lock().unwrap().clone();
        assert_eq!(res.len(), 2);
        match &res[0] {
            AiEvent::Error(msg) => assert!(msg.contains("No AI provider configured")),
            _ => panic!("Expected Error event"),
        }
        assert_eq!(res[1], AiEvent::Done);
    }

    #[test]
    fn settings_serialization_never_includes_keys() {
        let config = AiConfig {
            vision_model: String::new(),
            speech_endpoint: String::new(),
            speech_model: String::new(),
            provider: ProviderKind::Cloud,
            endpoint: "https://api.openai.com/v1".into(),
            model: "gpt-4o-mini".into(),
            api_key: Some("sk-secret-12345".into()),
            key_stored: None,
            key_for: None,
        };
        let ui = AiSettingsUi::from(&config);
        assert!(ui.has_key);
        let json_str = serde_json::to_string(&ui).unwrap();
        assert!(!json_str.contains("sk-secret-12345"));
        assert!(!json_str.contains("api_key"));
    }

    #[tokio::test]
    async fn mock_server_stream_openai_compatible() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();

        tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut req_buf = [0u8; 1024];
            let _ = socket.read(&mut req_buf).await;

            let sse_body = "data: {\"choices\":[{\"delta\":{\"content\":\"Hello \"}}]}\n\ndata: {\"choices\":[{\"delta\":{\"content\":\"stars!\"}}]}\n\ndata: [DONE]\n\n";
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{}",
                sse_body.len(),
                sse_body
            );
            socket.write_all(response.as_bytes()).await.unwrap();
            socket.flush().await.unwrap();
        });

        let client = AiClient::new();
        let config = AiConfig {
            vision_model: String::new(),
            speech_endpoint: String::new(),
            speech_model: String::new(),
            provider: ProviderKind::Local,
            endpoint: format!("http://127.0.0.1:{port}"),
            model: "test-model".into(),
            api_key: None,
            key_stored: None,
            key_for: None,
        };
        let cancelled = Arc::new(AtomicBool::new(false));

        let events = Arc::new(std::sync::Mutex::new(Vec::new()));
        let ev_clone = events.clone();
        client
            .ask(&config, "Greeting", None, cancelled, move |ev| {
                ev_clone.lock().unwrap().push(ev);
            })
            .await;

        let res = events.lock().unwrap().clone();
        let deltas: Vec<String> = res
            .iter()
            .filter_map(|ev| match ev {
                AiEvent::Delta(d) => Some(d.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(deltas.join(""), "Hello stars!");
        assert_eq!(res.last(), Some(&AiEvent::Done));
    }
}
