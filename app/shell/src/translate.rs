//! Translate a page in place (Q-09): asks the page for its next paragraphs, has them translated by
//! a model on this computer, and hands them back, until there are none left or you stop it.

use crate::{SHELL_REF, agent_js};
use engine_api::ViewId;
use engine_cef::CefEngine;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

const PAGE: &str = include_str!("translate.js");
/// Characters handed to the model at once: little at first, so something happens soon.
const FIRST: usize = 400;
const NEXT: usize = 1200;

/// The languages in Settings, as the model is told them.
pub const LANGUAGES: &[&str] = &[
    "Arabic",
    "Bengali",
    "Bulgarian",
    "Chinese (Simplified)",
    "Chinese (Traditional)",
    "Croatian",
    "Czech",
    "Danish",
    "Dutch",
    "English",
    "Estonian",
    "Finnish",
    "French",
    "German",
    "Greek",
    "Hebrew",
    "Hindi",
    "Hungarian",
    "Indonesian",
    "Italian",
    "Japanese",
    "Korean",
    "Latvian",
    "Lithuanian",
    "Norwegian",
    "Persian",
    "Polish",
    "Portuguese",
    "Romanian",
    "Russian",
    "Serbian",
    "Slovak",
    "Slovenian",
    "Spanish",
    "Swedish",
    "Thai",
    "Turkish",
    "Ukrainian",
    "Urdu",
    "Vietnamese",
];

#[derive(serde::Deserialize)]
struct Step {
    #[serde(default)]
    next: Vec<(usize, Vec<ai::Piece>)>,
}

/// Runs `call` on the page's side and waits for what it returns. `None`: the page is gone.
async fn on_page(view: ViewId, call: String) -> Option<String> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    CefEngine.post_ui(move || {
        SHELL_REF.with(|r| {
            if let Some(shell) = r.borrow().as_ref()
                && let Ok(mut s) = shell.try_borrow_mut()
            {
                let id = s.next_agent_id();
                s.agent_pending.insert(id, (view, tx));
                let script = agent_js::reporting(PAGE, &call, id);
                CefEngine.run_page_script(view, &script);
            }
        });
    });
    tokio::time::timeout(Duration::from_secs(10), rx)
        .await
        .ok()?
        .ok()
}

fn js(value: &impl serde::Serialize) -> String {
    agent_js::literal(value).unwrap_or_else(|| "null".into())
}

/// Starts in the background. Chosen again on a translated page, it shows the original text.
pub fn start(view: ViewId, client: Arc<ai::AiClient>, config: ai::AiConfig, language: String) {
    std::thread::spawn(move || {
        let Ok(rt) = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        else {
            return;
        };
        rt.block_on(async move {
            const API: &str = "window.__constellationsTranslate";
            let begin = on_page(view, format!("{API}.begin({})", js(&language))).await;
            if begin.as_deref() != Some("true") {
                return;
            }
            let never = Arc::new(AtomicBool::new(false));
            let mut answers: Vec<(usize, Option<Vec<String>>)> = Vec::new();
            let mut size = FIRST;
            loop {
                let call = format!("{API}.step({}, {size})", js(&answers));
                size = NEXT;
                let Some(step) = on_page(view, call)
                    .await
                    .and_then(|json| serde_json::from_str::<Step>(&json).ok())
                else {
                    return;
                };
                if step.next.is_empty() {
                    return;
                }
                let (numbers, texts): (Vec<_>, Vec<_>) = step.next.into_iter().unzip();
                match client.translate(&config, &language, &texts, &never).await {
                    Ok(done) => answers = numbers.into_iter().zip(done).collect(),
                    Err(why) => {
                        let why = if why.starts_with("Connection error") {
                            "The AI on this computer isn't answering. Start it, then try again."
                                .to_string()
                        } else {
                            why
                        };
                        on_page(view, format!("{API}.fail({})", js(&why))).await;
                        return;
                    }
                }
            }
        });
    });
}
