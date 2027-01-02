//! What a model can take and make, and how much fits into one conversation. Asked from the server
//! that runs it; for a few models whose makers say so, known by name. Nobody says: nothing is hidden.

use crate::{AiClient, AiConfig, ChatMessage, ProviderKind, cloud_root, local_root};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::time::Duration;

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Abilities {
    pub known: bool,
    /// Of "image", "audio", "video"; text always.
    pub sees: Vec<String>,
    /// Of "text", "image", "video".
    pub makes: Vec<String>,
    /// Tokens of one conversation, question and answer together.
    pub context: Option<u64>,
}

fn able(sees: &[&str], makes: &[&str], context: Option<u64>) -> Abilities {
    let all = |l: &[&str]| l.iter().map(|s| s.to_string()).collect();
    Abilities {
        known: true,
        sees: all(sees),
        makes: all(makes),
        context,
    }
}

impl Abilities {
    /// Whether it may be given this: also when nobody says.
    pub fn takes(&self, kind: &str) -> bool {
        // Sound and film are only offered where somebody says so: a wrong guess uploads megabytes.
        self.sees.iter().any(|s| s == kind) || !self.known && kind == "image"
    }
    pub fn creates(&self, kind: &str) -> bool {
        self.makes.iter().any(|s| s == kind) || !self.known && kind == "text"
    }
}

/// Models whose makers' pages say what they can do (read on 2 Jan 2027).
fn by_name(model: &str) -> Option<Abilities> {
    let m = model.to_ascii_lowercase().replace('_', "-");
    if m.contains("nemotron-3-nano-omni") {
        Some(able(&["image", "audio", "video"], &["text"], Some(256_000)))
    } else if m.contains("gpt-image-") {
        Some(able(&["image"], &["image"], None))
    } else {
        None
    }
}

/// From an entry of a provider's list, where it says so (OpenRouter and those that copy it).
fn by_entry(e: &Value) -> Option<Abilities> {
    let list = |k: &str| -> Option<Vec<&str>> {
        Some(
            e["architecture"][k]
                .as_array()?
                .iter()
                .filter_map(Value::as_str)
                .collect(),
        )
    };
    let context = e["context_length"]
        .as_u64()
        .or_else(|| e["max_model_len"].as_u64())
        .filter(|n| *n > 0);
    match (list("input_modalities"), list("output_modalities")) {
        (Some(i), Some(o)) => Some(able(&i, &o, context)),
        _ => None,
    }
}

/// From Ollama: `/api/show`, and `/api/ps` for how much a loaded model really holds.
fn by_ollama(show: &Value, ps: &Value, model: &str) -> Option<Abilities> {
    let can: Vec<&str> = show["capabilities"]
        .as_array()?
        .iter()
        .filter_map(Value::as_str)
        .collect();
    let sees: Vec<&str> = [("vision", "image"), ("audio", "audio")]
        .iter()
        .filter(|(c, _)| can.contains(c))
        .map(|(_, s)| *s)
        .collect();
    let running = ps["models"].as_array().into_iter().flatten().find(|m| {
        crate::model_installed(&[m["name"].as_str().unwrap_or_default().to_string()], model)
    });
    // Not loaded: what it could hold says little, Ollama gives it much less by itself.
    let context = running.and_then(|m| m["context_length"].as_u64());
    Some(able(&sees, &["text"], context.filter(|n| *n > 0)))
}

impl AiClient {
    /// What the chosen model can do. Short waits: the page is there before the answer.
    pub async fn abilities(&self, config: &AiConfig) -> Abilities {
        let model = config.model.trim();
        let get = async |r: reqwest::RequestBuilder| -> Value {
            match r.timeout(Duration::from_secs(8)).send().await {
                Ok(r) if r.status().is_success() => r.json().await.unwrap_or(Value::Null),
                _ => Value::Null,
            }
        };
        let found = match config.provider {
            ProviderKind::None => return Abilities::default(),
            // It has its own tools and its own models; questions go to it as text.
            ProviderKind::Odysseus => Some(able(&[], &["text"], None)),
            ProviderKind::Local => {
                let base = local_root(&config.endpoint);
                let show = get(self
                    .http
                    .post(format!("{base}/api/show"))
                    .json(&json!({"model": model})));
                let ps = get(self.http.get(format!("{base}/api/ps")));
                let (show, ps) = tokio::join!(show, ps);
                by_ollama(&show, &ps, model)
            }
            ProviderKind::Cloud => {
                let base = cloud_root(&config.endpoint);
                let key = config.api_key.as_deref().unwrap_or_default();
                let name = format!("{base} {model}");
                let kept = self.abilities.lock().unwrap().get(&name).cloned();
                if base.contains("anthropic") || by_name(model).is_some() {
                    None
                } else if kept.is_some() {
                    kept
                } else {
                    // OpenRouter lists those that don't answer in text only when asked for them.
                    let all = if on_openrouter(&base) {
                        "?output_modalities=all"
                    } else {
                        ""
                    };
                    let r = self.http.get(format!("{base}/models{all}"));
                    let list = get(r.bearer_auth(key)).await;
                    let found = list["data"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .find(|e| e["id"] == model)
                        .and_then(by_entry);
                    // A list without it is an answer too; none at all is asked for again.
                    if !list.is_null() {
                        let found = found.clone().unwrap_or_default();
                        self.abilities.lock().unwrap().insert(name, found);
                    }
                    found
                }
            }
        };
        let mut a = found
            .filter(|f| f.known)
            .or_else(|| by_name(model))
            .unwrap_or_default();
        // A model of its own looks at pictures.
        if !config.vision_model.trim().is_empty() && !a.takes("image") {
            a.sees.push("image".into());
        }
        // A film is only made where its interface is documented.
        if !(config.provider == ProviderKind::Cloud && on_openrouter(&cloud_root(&config.endpoint)))
        {
            a.makes.retain(|m| m != "video");
        }
        a
    }

    /// Makes a picture: `data:` address of it.
    pub async fn make_picture(&self, config: &AiConfig, words: &str) -> Result<String, String> {
        let base = media_root(config)?;
        let (key, model) = (
            config.api_key.as_deref().unwrap_or_default(),
            config.model.trim(),
        );
        let r = self
            .keyed
            .post(format!("{base}/images/generations"))
            .bearer_auth(key)
            .json(&json!({"model": model, "prompt": words}))
            .timeout(Duration::from_secs(240))
            .send()
            .await
            .map_err(|e| gone(&base, &e))?;
        if !r.status().is_success() {
            return Err(self.refusal(&base, model, key, r).await);
        }
        let v: Value = body(r, 60_000_000).await?;
        let p = &v["data"][0];
        let Some(b) = p["b64_json"].as_str() else {
            return Err("No picture came back.".into());
        };
        let kind = p["media_type"].as_str().unwrap_or(match b.get(..4) {
            Some("/9j/") => "image/jpeg",
            Some("UklG") => "image/webp",
            _ => "image/png",
        });
        Ok(format!("data:{kind};base64,{b}"))
    }

    /// Makes a film: its bytes (MP4). `step` hears how far it is.
    pub async fn make_film(
        &self,
        config: &AiConfig,
        words: &str,
        cancelled: &std::sync::atomic::AtomicBool,
        step: impl Fn(&str),
    ) -> Result<Vec<u8>, String> {
        use std::sync::atomic::Ordering::Relaxed;
        let base = media_root(config)?;
        if !on_openrouter(&base) {
            return Err("This service has no interface for films that is known here.".into());
        }
        let (key, model) = (
            config.api_key.as_deref().unwrap_or_default(),
            config.model.trim(),
        );
        let r = self
            .keyed
            .post(format!("{base}/videos"))
            .bearer_auth(key)
            .json(&json!({"model": model, "prompt": words}))
            .timeout(Duration::from_secs(60))
            .send()
            .await
            .map_err(|e| gone(&base, &e))?;
        if !r.status().is_success() {
            return Err(self.refusal(&base, model, key, r).await);
        }
        let v: Value = body(r, 1_000_000).await?;
        // Its own address is made here: one from the answer would get the key.
        let id = v["id"].as_str().filter(|i| {
            !i.is_empty()
                && i.len() < 200
                && i.chars()
                    .all(|c| c.is_ascii_alphanumeric() || "-_".contains(c))
        });
        let at = format!("{base}/videos/{}", id.ok_or("No film was begun.")?);
        step("Making the film. This takes a few minutes");
        for _ in 0..180 {
            for _ in 0..20 {
                if cancelled.load(Relaxed) {
                    return Err(
                        "Stopped. The service may finish it, and charge for it, all the same."
                            .into(),
                    );
                }
                tokio::time::sleep(Duration::from_millis(500)).await;
            }
            let r = self.keyed.get(&at).bearer_auth(key).send().await;
            // One lost answer is no reason to give up something already paid for.
            let Ok(r) = r else { continue };
            if !r.status().is_success() {
                if r.status().is_server_error() || r.status().as_u16() == 429 {
                    continue;
                }
                return Err(self.refusal(&base, model, key, r).await);
            }
            let v: Value = body(r, 1_000_000).await?;
            match v["status"].as_str().unwrap_or_default() {
                "completed" => {
                    let r = self
                        .keyed
                        .get(format!("{at}/content?index=0"))
                        .bearer_auth(key)
                        .timeout(Duration::from_secs(300))
                        .send()
                        .await
                        .map_err(|e| gone(&base, &e))?;
                    if !r.status().is_success() {
                        return Err(format!("The film could not be fetched ({}).", r.status()));
                    }
                    let film = bytes(r, 500_000_000).await?;
                    return if film.get(4..8) == Some(b"ftyp") {
                        Ok(film)
                    } else {
                        Err("What came back is not a film.".into())
                    };
                }
                "failed" | "cancelled" | "expired" => {
                    let why = v["error"]
                        .as_str()
                        .or_else(|| v["error"]["message"].as_str());
                    return Err(format!(
                        "The film was not made. {}",
                        crate::mcp::plain(why.unwrap_or_default(), 300)
                    ));
                }
                _ => {}
            }
        }
        Err("The film is still not done after half an hour.".into())
    }
}

fn on_openrouter(base: &str) -> bool {
    reqwest::Url::parse(base).is_ok_and(|u| {
        u.scheme() == "https"
            && u.host_str()
                .is_some_and(|h| h == "openrouter.ai" || h.ends_with(".openrouter.ai"))
    })
}

fn media_root(config: &AiConfig) -> Result<String, String> {
    if config.provider != ProviderKind::Cloud {
        return Err("Pictures and films are made by a service with a key.".into());
    }
    Ok(cloud_root(&config.endpoint))
}

fn gone(base: &str, e: &reqwest::Error) -> String {
    let host = base.split('/').nth(2).unwrap_or(base);
    if e.is_timeout() {
        format!("{host} did not answer in time.")
    } else {
        format!("{host} can’t be reached.")
    }
}

async fn bytes(r: reqwest::Response, most: usize) -> Result<Vec<u8>, String> {
    use futures_util::StreamExt;
    let mut out = Vec::new();
    let mut s = r.bytes_stream();
    while let Some(c) = s.next().await {
        out.extend_from_slice(&c.map_err(|_| "The connection broke off.")?);
        if out.len() > most {
            return Err("What came back is too large.".into());
        }
    }
    Ok(out)
}

async fn body(r: reqwest::Response, most: usize) -> Result<Value, String> {
    serde_json::from_slice(&bytes(r, most).await?)
        .map_err(|_| "The answer could not be read.".into())
}

/// About how many tokens this is. Nobody but the model knows exactly; for European languages four
/// letters are about one, for others one letter is.
pub fn tokens(text: &str) -> u64 {
    let (mut short, mut long) = (0u64, 0u64);
    for c in text.chars() {
        if (c as u32) < 0x2e80 {
            short += 1
        } else {
            long += 1
        }
    }
    short.div_ceil(4) + long
}

/// A picture in a conversation, roughly.
pub const PICTURE_TOKENS: u64 = 800;

/// Leaves out the oldest messages when a conversation no longer fits, so that the model isn't cut
/// off in the middle without a word. The last one always stays. Returns how many went.
pub fn fit(messages: &mut Vec<ChatMessage>, system: &str, context: Option<u64>) -> usize {
    let Some(context) = context else { return 0 };
    // A quarter for the answer.
    let most = (context - context / 4).saturating_sub(tokens(system));
    let of = |m: &ChatMessage| {
        tokens(&m.content) + PICTURE_TOKENS * (m.images.len() + 5 * m.media.len()) as u64 + 4
    };
    let mut all: u64 = messages.iter().map(of).sum();
    let mut go = 0;
    while all > most && go + 1 < messages.len() {
        all -= of(&messages[go]);
        go += 1;
    }
    // It begins with something you said.
    while go > 0 && go + 1 < messages.len() && messages[go].role == "assistant" {
        go += 1;
    }
    messages.drain(..go);
    go
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_list_says_counts() {
        let e = json!({"id": "a/b", "context_length": 1000, "architecture": {"input_modalities": ["text", "image"], "output_modalities": ["image", "text"]}});
        let a = by_entry(&e).unwrap();
        assert!(a.takes("image") && !a.takes("video") && a.creates("image") && a.creates("text"));
        assert_eq!(a.context, Some(1000));
        assert_eq!(by_entry(&json!({"id": "x"})), None);
    }

    #[test]
    fn nemotron_omni_hears_and_sees_but_only_writes() {
        for n in [
            "nvidia/nemotron-3-nano-omni-30b-a3b-reasoning",
            "nvidia/Nemotron-3-Nano-Omni-30B-A3B-Reasoning-NVFP4",
            "nemotron_3_nano_omni",
        ] {
            let a = by_name(n).unwrap();
            assert!(a.takes("image") && a.takes("audio") && a.takes("video"));
            assert_eq!(a.makes, ["text"]);
        }
        assert_eq!(by_name("nvidia/nemotron-3-ultra-550b-a55b"), None);
    }

    #[test]
    fn of_an_unknown_model_nothing_is_hidden_and_nothing_promised() {
        let a = Abilities::default();
        assert!(a.takes("image") && !a.takes("audio") && !a.takes("video"));
        assert!(a.creates("text") && !a.creates("image") && !a.creates("video"));
    }

    #[test]
    fn ollama_says_what_a_model_sees_and_how_much_is_loaded() {
        let show = json!({"capabilities": ["completion", "vision"], "model_info": {"llama.context_length": 131072}});
        let ps = json!({"models": [{"name": "eye:latest", "context_length": 4096}]});
        let a = by_ollama(&show, &ps, "eye").unwrap();
        assert!(a.takes("image") && !a.takes("audio"));
        assert_eq!(a.context, Some(4096));
        assert_eq!(by_ollama(&show, &json!({}), "eye").unwrap().context, None);
        let plain = by_ollama(&json!({"capabilities": ["completion"]}), &ps, "other").unwrap();
        assert!(!plain.takes("image"));
        assert_eq!(by_ollama(&json!({"error": "not found"}), &ps, "eye"), None);
    }

    #[test]
    fn the_oldest_go_first_and_the_question_stays() {
        let long = "word ".repeat(100); // 125 tokens
        let mut m = vec![
            ChatMessage::user(&long),
            ChatMessage::assistant(&long),
            ChatMessage::user(&long),
            ChatMessage::assistant(&long),
            ChatMessage::user("And now?"),
        ];
        assert_eq!(fit(&mut m, "", None), 0);
        assert_eq!(fit(&mut m, "", Some(10_000)), 0);
        assert_eq!(fit(&mut m, "", Some(400)), 2);
        assert_eq!(m[0].role, "user");
        assert_eq!(fit(&mut m, "", Some(10)), 2);
        assert_eq!(m.len(), 1);
        assert_eq!(m[0].content, "And now?");
        assert_eq!(tokens("abcd"), 1);
        assert_eq!(tokens("星夜"), 2);
    }

    #[test]
    fn a_film_only_where_its_interface_is_known() {
        assert!(
            on_openrouter("https://openrouter.ai/api/v1")
                && on_openrouter("https://eu.openrouter.ai/api/v1")
        );
        assert!(
            !on_openrouter("https://openrouter.ai.example.com/v1")
                && !on_openrouter("http://openrouter.ai/api/v1")
        );
    }
}
