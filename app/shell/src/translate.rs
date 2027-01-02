//! Translate a page in place (Q-09): asks the page for its next paragraphs, has them translated on
//! this computer, and hands them back, until there are none left or you stop it. Two ways to
//! translate: the built-in translator (Mozilla's Bergamot, in workers of our UI: `ui/translator.js`)
//! or your local AI. Then it waits for text the page adds later, and does that too.

use crate::bridge::{self, ToUi};
use crate::translate_models::{self as models, Model};
use crate::{SHELL_REF, agent_js, translate_language as language};
use ai::{Done, Piece, Tags};
use engine_api::ViewId;
use engine_cef::CefEngine;
use futures_util::stream::{FuturesUnordered, StreamExt};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::oneshot;

const PAGE: &str = include_str!("translate.js");
const API: &str = "window.__constellationsTranslate";
/// Characters translated at once: little at first, so something happens soon.
const FIRST: usize = 400;
const NEXT: usize = 1200;
/// Another worker of the built-in translator joins for this many characters.
const PER_WORKER: usize = 3000;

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

/// The names in Settings and of what a page can be in, with the models' codes.
const CODES: &[(&str, &str)] = &[
    ("Afrikaans", "af"),
    ("Albanian", "sq"),
    ("Arabic", "ar"),
    ("Azerbaijani", "az"),
    ("Basque", "eu"),
    ("Belarusian", "be"),
    ("Bengali", "bn"),
    ("Bosnian", "bs"),
    ("Bulgarian", "bg"),
    ("Catalan", "ca"),
    ("Chinese (Simplified)", "zh-Hans"),
    ("Chinese (Traditional)", "zh-Hant"),
    ("Croatian", "hr"),
    ("Czech", "cs"),
    ("Danish", "da"),
    ("Dutch", "nl"),
    ("English", "en"),
    ("Estonian", "et"),
    ("Filipino", "tl"),
    ("Finnish", "fi"),
    ("French", "fr"),
    ("Galician", "gl"),
    ("German", "de"),
    ("Greek", "el"),
    ("Gujarati", "gu"),
    ("Hebrew", "he"),
    ("Hindi", "hi"),
    ("Hungarian", "hu"),
    ("Icelandic", "is"),
    ("Indonesian", "id"),
    ("Italian", "it"),
    ("Japanese", "ja"),
    ("Kannada", "kn"),
    ("Korean", "ko"),
    ("Latvian", "lv"),
    ("Lithuanian", "lt"),
    ("Malay", "ms"),
    ("Malayalam", "ml"),
    ("Marathi", "mr"),
    ("Norwegian", "nb"),
    ("Persian", "fa"),
    ("Polish", "pl"),
    ("Portuguese", "pt"),
    ("Romanian", "ro"),
    ("Russian", "ru"),
    ("Serbian", "sr"),
    ("Slovak", "sk"),
    ("Slovenian", "sl"),
    ("Spanish", "es"),
    ("Swedish", "sv"),
    ("Tamil", "ta"),
    ("Telugu", "te"),
    ("Thai", "th"),
    ("Turkish", "tr"),
    ("Ukrainian", "uk"),
    ("Urdu", "ur"),
    ("Uyghur", "ug"),
    ("Vietnamese", "vi"),
];

pub fn code_of(name: &str) -> Option<&'static str> {
    CODES.iter().find(|(n, _)| *n == name).map(|(_, c)| *c)
}

/// The name of a page's language when it is not the one to translate `to`, and we know a way.
pub fn foreign(code: &str, to: &str) -> Option<String> {
    let target = code_of(to).unwrap_or("en");
    (code != target && models::way(code, target).is_some()).then(|| name_of(code).to_string())
}

fn name_of(code: &str) -> &str {
    CODES
        .iter()
        .find(|(_, c)| *c == code)
        .map_or(code, |(n, _)| *n)
}

pub enum With {
    BuiltIn,
    Ai(Arc<ai::AiClient>, Box<ai::AiConfig>),
}

#[derive(serde::Deserialize)]
struct Begin {
    /// Counts the starts on this page: an older one that is still running then stops.
    run: u64,
    /// Some of the page's text, and the language the page says it is in.
    sample: String,
    lang: String,
    /// Characters to translate.
    size: usize,
}

#[derive(serde::Deserialize)]
struct Step {
    #[serde(default)]
    /// Block and sentence, its pieces, and whether its elements may change places.
    next: Vec<((usize, usize), Vec<Piece>, bool)>,
    /// Characters that nobody has yet.
    #[serde(default)]
    left: usize,
}

/// Runs `call` on the page's side and waits for what it returns; with `later`, for what the page
/// reports under the number it is given. `None`: the page is gone, or stuck.
async fn on_page(view: ViewId, call: String, later: bool) -> Option<String> {
    // The browser can be in the middle of something else; that says nothing about the page.
    for _ in 0..50 {
        match ask_page(view, call.clone(), later).await {
            Ok(answer) => return answer,
            Err(Busy) => tokio::time::sleep(Duration::from_millis(40)).await,
        }
    }
    None
}

struct Busy;

async fn ask_page(view: ViewId, call: String, later: bool) -> Result<Option<String>, Busy> {
    let (tx, rx) = oneshot::channel();
    let number = Arc::new(AtomicU64::new(0));
    let its = number.clone();
    CefEngine.post_ui(move || {
        SHELL_REF.with(|r| {
            if let Some(shell) = r.borrow().as_ref()
                && let Ok(mut s) = shell.try_borrow_mut()
            {
                let id = s.next_agent_id();
                its.store(id, Ordering::Relaxed);
                s.agent_pending.insert(id, (view, tx));
                let script = if later {
                    agent_js::quiet(PAGE, &call.replace("$ID", &id.to_string()))
                } else {
                    agent_js::reporting(PAGE, &call, id)
                };
                // It only reads and writes words, and knows its own page by `run`.
                CefEngine.run_page_script_apart(view, script, 60_000);
            }
        });
    });
    // Chromium lets a tab in the background answer only once a minute.
    let patience = Duration::from_secs(if later { 90 } else { 10 });
    let answer = tokio::time::timeout(patience, rx).await;
    if answer.is_err() {
        let id = number.load(Ordering::Relaxed);
        CefEngine.post_ui(move || {
            SHELL_REF.with(|r| {
                if let Some(shell) = r.borrow().as_ref()
                    && let Ok(mut s) = shell.try_borrow_mut()
                {
                    s.agent_pending.remove(&id);
                }
            });
        });
    }
    match answer {
        Ok(Err(_)) if number.load(Ordering::Relaxed) == 0 => Err(Busy),
        answer => Ok(answer.ok().and_then(Result::ok)),
    }
}

fn js(value: &impl serde::Serialize) -> String {
    agent_js::literal(value).unwrap_or_else(|| "null".into())
}

type Reply = Result<Vec<String>, String>;
/// What our UI's workers were asked for.
static JOBS: Mutex<Option<HashMap<u64, oneshot::Sender<Reply>>>> = Mutex::new(None);
static LAST_JOB: AtomicU64 = AtomicU64::new(0);

/// The UI's answer to a `translate-texts`.
pub fn job_done(job: u64, texts: Option<Vec<String>>, error: String) {
    let waiting = JOBS
        .lock()
        .unwrap()
        .as_mut()
        .and_then(|jobs| jobs.remove(&job));
    if let Some(waiting) = waiting {
        let _ = waiting.send(texts.ok_or(error));
    }
}

/// The built-in translator for one pair of languages.
#[derive(Clone)]
struct BuiltIn {
    way: Vec<&'static Model>,
}

impl BuiltIn {
    /// `texts` (HTML) by the worker number `lane`. `fresh`: by a new one.
    async fn ask(&self, lane: usize, texts: &[String], fresh: bool) -> Reply {
        if texts.is_empty() {
            return Ok(Vec::new());
        }
        let job = LAST_JOB.fetch_add(1, Ordering::Relaxed) + 1;
        let (tx, rx) = oneshot::channel();
        JOBS.lock().unwrap().get_or_insert_default().insert(job, tx);
        let message = ToUi::TranslateTexts {
            job,
            lane,
            fresh,
            models: self
                .way
                .iter()
                .map(|m| bridge::TranslationModel {
                    from: m.from.clone(),
                    to: m.to.clone(),
                    files: m.files.iter().map(|f| (f.0.clone(), f.1.clone())).collect(),
                })
                .collect(),
            texts: texts.to_vec(),
        };
        CefEngine.post_ui(move || CefEngine.send_to_ui(&bridge::to_json(&message)));
        let reply = tokio::time::timeout(Duration::from_secs(45), rx).await;
        job_done(job, None, String::new()); // forget it
        match reply {
            Ok(Ok(Ok(done))) if done.len() == texts.len() => Ok(done),
            Ok(Ok(Err(why))) => Err(why),
            _ => Err("The translator did not answer.".into()),
        }
    }

    /// Tries again with a new worker, and then text by text, so one that breaks the translator
    /// costs only itself. An error means that nothing works.
    async fn texts(&self, lane: usize, texts: &[String]) -> Result<Vec<Option<String>>, String> {
        let mut why = String::new();
        for fresh in [false, true] {
            match self.ask(lane, texts, fresh).await {
                Ok(done) => return Ok(done.into_iter().map(Some).collect()),
                Err(e) => why = e,
            }
        }
        eprintln!("translator: {why}; now text by text");
        let mut out = Vec::new();
        for text in texts {
            let one = self
                .ask(
                    lane,
                    std::slice::from_ref(text),
                    out.last().is_none_or(Option::is_none),
                )
                .await;
            out.push(one.ok().and_then(|mut d| d.pop()));
            if out.len() == 3 && out.iter().all(Option::is_none) {
                return Err(why);
            }
        }
        if out.iter().all(Option::is_none) {
            return Err(why);
        }
        Ok(out)
    }

    async fn paragraphs(
        &self,
        lane: usize,
        paragraphs: &[(Vec<Piece>, bool)],
    ) -> Result<Vec<Option<Done>>, String> {
        let sent: Vec<String> = paragraphs
            .iter()
            .map(|(p, _)| ai::encode(p, Tags::Html))
            .collect();
        let answers = self.texts(lane, &sent).await?;
        let fit = |i: usize, alone: Option<&[String]>| {
            let (pieces, movable) = &paragraphs[i];
            ai::arrange(answers[i].as_ref()?, pieces, Tags::Html, alone)
                .filter(|d| *movable || d.order.is_none())
        };
        let mut out: Vec<Option<Done>> = (0..sent.len()).map(|i| fit(i, None)).collect();
        // Of what does not fit the page again, the pieces alone. They help to find a lost link in
        // the sentence; if that fails too, they are what there is.
        let words = |p: &&Piece| !p.2 && p.1.chars().any(char::is_alphabetic);
        let again: Vec<usize> = (0..out.len())
            .filter(|&i| out[i].is_none() && paragraphs[i].0.len() > 1)
            .collect();
        let pieces: Vec<String> = again
            .iter()
            .flat_map(|&i| paragraphs[i].0.iter().filter(words))
            .map(|p| ai::escape(&p.1))
            .collect();
        let mut alone = self.texts(lane, &pieces).await?.into_iter();
        for i in again {
            let texts: Vec<String> = paragraphs[i]
                .0
                .iter()
                .map(|p| {
                    let new = words(&p).then(|| alone.next().flatten()).flatten();
                    new.map_or(p.1.clone(), |t| ai::unescape(&t))
                })
                .collect();
            out[i] = fit(i, Some(&texts)).or(Some(Done {
                texts,
                order: None,
                whole: false,
            }));
        }
        Ok(out)
    }
}

enum Translator {
    BuiltIn(BuiltIn),
    Ai(Arc<ai::AiClient>, Box<ai::AiConfig>, String),
}

impl Translator {
    async fn paragraphs(
        &self,
        lane: usize,
        list: &[(Vec<Piece>, bool)],
    ) -> Result<Vec<Option<Done>>, String> {
        match self {
            Translator::BuiltIn(b) => b.paragraphs(lane, list).await,
            Translator::Ai(client, config, language) => {
                let never = Arc::new(AtomicBool::new(false));
                let done = client.translate(config, language, list, &never).await;
                done.map_err(|why| {
                    if why.starts_with("Connection error") {
                        "The AI on this computer isn't answering. Start it, then try again.".into()
                    } else {
                        why
                    }
                })
            }
        }
    }
}

/// Everything there is to translate now, by up to `most` workers. More of them join as soon as
/// there is enough text: when it is chosen early, most of the page is still on its way.
async fn team(
    view: ViewId,
    run: u64,
    by: &Translator,
    most: usize,
    size: usize,
) -> Result<(), String> {
    // A page that was stuck for a moment loses what it was asked; twice is enough.
    for _ in 0..3 {
        let (tell, mut left) = tokio::sync::mpsc::unbounded_channel();
        let mut free: Vec<usize> = (0..most).rev().collect();
        let mut going = FuturesUnordered::new();
        let mut result = Ok(());
        let mut wanted = lanes(size, most);
        loop {
            while going.len() < wanted
                && result.is_ok()
                && let Some(lane) = free.pop()
            {
                let work = work(view, run, by, lane, tell.clone());
                going.push(async move { (lane, work.await) });
            }
            tokio::select! {
                Some(size) = left.recv() => wanted = lanes(size, most),
                Some((lane, done)) = going.next() => {
                    free.push(lane);
                    result = result.and(done);
                    wanted = 0;
                    if going.is_empty() {
                        break;
                    }
                }
            }
        }
        result?;
        let missed = on_page(view, format!("{API}.missed({run})"), false).await;
        if missed.as_deref() != Some("true") {
            break;
        }
    }
    Ok(())
}

/// How many workers for this many characters.
fn lanes(size: usize, most: usize) -> usize {
    (1 + size / PER_WORKER).min(most)
}

/// Worker number `lane`, until nothing is left. `tell`: how many characters nobody has yet.
async fn work(
    view: ViewId,
    run: u64,
    by: &Translator,
    lane: usize,
    tell: tokio::sync::mpsc::UnboundedSender<usize>,
) -> Result<(), String> {
    let mut answers: Vec<((usize, usize), Option<Done>)> = Vec::new();
    let mut size = FIRST;
    loop {
        let call = format!("{API}.step({run}, {}, {size})", js(&answers));
        size = NEXT;
        let Some(step) = on_page(view, call, false)
            .await
            .and_then(|json| serde_json::from_str::<Step>(&json).ok())
        else {
            return Ok(());
        };
        if step.next.is_empty() {
            return Ok(());
        }
        let _ = tell.send(step.left);
        let mut numbers = Vec::new();
        let mut list = Vec::new();
        for (number, pieces, movable) in step.next {
            numbers.push(number);
            list.push((pieces, movable));
        }
        answers = numbers
            .into_iter()
            .zip(by.paragraphs(lane, &list).await?)
            .collect();
    }
}

/// Finds out the page's language and gets the models. `Ok(None)`: stopped meanwhile.
async fn built_in(view: ViewId, begin: &Begin, to: &str) -> Result<Option<BuiltIn>, String> {
    let target = code_of(to).unwrap_or("en");
    let Some(from) = language::detect(&begin.sample, &begin.lang) else {
        return Err("Could not tell which language this page is in.".into());
    };
    if from == target {
        return Err(format!("This page is already in {to}."));
    }
    let Some(way) = models::way(&from, target) else {
        return Err(format!(
            "The built-in translator does not know this language ({}).",
            name_of(&from)
        ));
    };
    let list = way.clone();
    let all = tokio::task::spawn_blocking(move || models::missing(&list))
        .await
        .unwrap_or(0);
    if all > 0 {
        let got = AtomicU64::new(0);
        let fetch = models::fetch(&way, &got);
        tokio::pin!(fetch);
        loop {
            tokio::select! {
                done = &mut fetch => { done?; break; }
                () = tokio::time::sleep(Duration::from_millis(300)) => {
                    let part = (got.load(Ordering::Relaxed).min(all) * 100).checked_div(all).unwrap_or(100);
                    let note = format!(
                        "Getting {} from Mozilla, only this once: {part}% of {} MB",
                        name_of(&from),
                        all.div_ceil(1_000_000)
                    );
                    let call = format!("{API}.note({}, {})", begin.run, js(&note));
                    if on_page(view, call, false).await.as_deref() != Some("true") {
                        return Ok(None);
                    }
                }
            }
        }
        on_page(view, format!("{API}.note({}, '')", begin.run), false).await;
    }
    Ok(Some(BuiltIn { way }))
}

/// How many workers at most: each takes a processor core and 150 to 250 MB while it works.
fn most_workers(two_models: bool, saving: bool) -> usize {
    let cores = std::thread::available_parallelism().map_or(2, |n| n.get());
    let most = (cores / 3).clamp(1, 4);
    match (saving, two_models) {
        (true, _) => 1,
        (_, true) => most.min(2),
        _ => most,
    }
}

/// Starts in the background. Chosen again on a translated page, it shows the original text.
pub fn start(view: ViewId, with: With, to: String, saving: bool) {
    std::thread::spawn(move || {
        let Ok(rt) = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
        else {
            return;
        };
        rt.block_on(async move {
            let Some(begin) = on_page(view, format!("{API}.begin({})", js(&to)), false)
                .await
                .and_then(|json| serde_json::from_str::<Begin>(&json).ok())
            else {
                return;
            };
            if let Err(why) = translate(view, &begin, with, &to, saving).await {
                let call = format!("{API}.fail({}, {})", begin.run, js(&why));
                on_page(view, call, false).await;
            }
        });
    });
}

async fn translate(
    view: ViewId,
    begin: &Begin,
    with: With,
    to: &str,
    saving: bool,
) -> Result<(), String> {
    let run = begin.run;
    let (by, most) = match with {
        With::Ai(client, config) => (Translator::Ai(client, config, to.to_string()), 1),
        // Nothing to translate: `step` says so.
        With::BuiltIn if begin.size == 0 => (Translator::BuiltIn(BuiltIn { way: Vec::new() }), 1),
        With::BuiltIn => match built_in(view, begin, to).await? {
            Some(b) => {
                let most = most_workers(b.way.len() > 1, saving);
                (Translator::BuiltIn(b), most)
            }
            None => return Ok(()),
        },
    };
    let mut result = team(view, run, &by, most, begin.size).await;
    if result.is_err()
        && let Translator::BuiltIn(b) = &by
    {
        // The files may have been damaged on the disk: they are checked again, and replaced.
        models::doubt(&b.way);
        models::fetch(&b.way, &AtomicU64::new(0)).await?;
        on_page(view, format!("{API}.missed({run})"), false).await;
        result = team(view, run, &by, 1, 0).await;
    }
    result?;
    // Text that comes later: more of a list, an opened menu, the next page of an app.
    loop {
        match on_page(view, format!("{API}.idle({run}, $ID)"), true)
            .await
            .as_deref()
        {
            Some("true") => team(view, run, &by, most, 0).await?,
            Some("false") => {}
            _ => return Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_language_has_a_code_and_a_name() {
        for name in LANGUAGES {
            assert_eq!(name_of(code_of(name).unwrap()), *name);
        }
        assert_eq!(name_of("xx"), "xx");
    }

    #[test]
    fn more_text_gets_more_workers() {
        assert_eq!(lanes(0, 4), 1);
        assert_eq!(lanes(1341, 4), 1);
        assert_eq!(lanes(7000, 4), 3);
        assert_eq!(lanes(180_000, 4), 4);
        assert_eq!(lanes(180_000, 1), 1);
    }

    #[test]
    fn an_answer_reaches_the_one_who_asked_once() {
        let (tx, mut rx) = oneshot::channel();
        JOBS.lock().unwrap().get_or_insert_default().insert(77, tx);
        job_done(78, Some(vec!["other".into()]), String::new());
        assert!(rx.try_recv().is_err());
        job_done(77, Some(vec!["a".into()]), String::new());
        assert_eq!(rx.try_recv().unwrap(), Ok(vec!["a".to_string()]));
        job_done(77, None, "late".into());
    }
}
