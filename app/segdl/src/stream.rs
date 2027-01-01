//! Videos that a site sends in many small pieces (HLS), as most do: reading their lists, fetching the
//! pieces and making one MP4 of them. The phone's `Stream.kt` and `Downloads.kt` do the same. Also whole
//! files of a page that a server gives only in one go.

use crate::fetch::{PAUSE, RUN, allow, client, control_of, jobs, runtime, turns};
use crate::mp4::{self, NO, PROTECTED, Res, STOPPED};
use crate::{Emit, Phase, Report, Request, part_path, path_key, ts};
use futures_util::StreamExt;
use reqwest::{StatusCode, Url};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::File;
use std::io::{Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};
use tokio::sync::oneshot;

const LIVE: &str = "This is a live broadcast; only finished videos can be saved";
const GONE: &str =
    "The site doesn’t give this video any more. Open its page and download it again.";
/// A list of pieces longer than this is none.
const LIST: usize = 16 << 20;
/// A piece of a film is a few seconds long.
const PIECE: u64 = 512 << 20;
/// Pieces that are fetched at the same time.
const AT_ONCE: usize = 5;

#[derive(Clone, Debug, PartialEq)]
pub struct Quality {
    pub name: String,
    pub url: String,
    /// The list of the sound, when the picture comes without it.
    pub sound: String,
    pub height: u32,
    /// Bits in a second; 0 when nobody says.
    pub rate: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Key {
    url: String,
    iv: Option<[u8; 16]>,
}

/// `head`: what has to stand before it, where pieces don't describe themselves. It can change on the way,
/// at an insertion.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Piece {
    url: String,
    from: u64,
    size: Option<u64>,
    key: Option<Key>,
    number: u64,
    seconds: f64,
    head: Option<Arc<Piece>>,
}

/// What stands behind a line's name: BANDWIDTH=1280000,CODECS="a,b".
fn marks(line: &str) -> HashMap<&str, &str> {
    let mut out = HashMap::new();
    let mut rest = line.split_once(':').map_or("", |x| x.1);
    while let Some((name, after)) = rest.split_once('=') {
        let (value, next) = match after.strip_prefix('"') {
            Some(a) => a.split_once('"').unwrap_or((a, "")),
            None => after.split_at(after.find(',').unwrap_or(after.len())),
        };
        out.insert(name.trim_matches([',', ' ']), value);
        rest = next;
    }
    out
}

/// A page on the web has nothing to say about what this computer and its network give out.
fn at_home(url: &Url) -> bool {
    match url.host() {
        Some(reqwest_host) => {
            let host = reqwest_host.to_string();
            let host = host
                .trim_matches(['[', ']'])
                .trim_end_matches('.')
                .to_lowercase();
            if let Ok(ip) = host.parse::<std::net::Ipv4Addr>() {
                return ip.is_loopback()
                    || ip.is_private()
                    || ip.is_link_local()
                    || ip.is_unspecified();
            }
            if let Ok(ip) = host.parse::<std::net::Ipv6Addr>() {
                let first = ip.segments()[0];
                let old = ip.to_ipv4_mapped();
                return ip.is_loopback()
                    || ip.is_unspecified()
                    || first & 0xFE00 == 0xFC00
                    || first & 0xFFC0 == 0xFE80
                    || old.is_some_and(|ip| {
                        ip.is_loopback() || ip.is_private() || ip.is_link_local()
                    });
            }
            host == "localhost" || host.ends_with(".localhost") || host.ends_with(".local")
        }
        None => true,
    }
}

/// The address `url` means in the list at `base`.
fn at(base: &str, url: &str) -> Res<String> {
    let base = Url::parse(base).map_err(|_| NO)?;
    let full = base.join(url).map_err(|_| NO)?;
    if !matches!(full.scheme(), "http" | "https") || (at_home(&full) && !at_home(&base)) {
        return Err(NO.into());
    }
    Ok(full.into())
}

fn is_list(text: &str) -> bool {
    text.trim_start_matches(['\u{FEFF}', ' ', '\n', '\r'])
        .starts_with("#EXTM3U")
}

/// The sizes a video comes in, the best first; empty when `text` is not such a choice but the pieces
/// themselves.
pub(crate) fn choices(text: &str, base: &str) -> Res<Vec<Quality>> {
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    let sounds: Vec<_> = lines
        .iter()
        .filter(|l| l.starts_with("#EXT-X-MEDIA:"))
        .map(|l| marks(l))
        .filter(|m| m.get("TYPE") == Some(&"AUDIO"))
        .collect();
    let mut out: Vec<Quality> = Vec::new();
    for (i, l) in lines.iter().enumerate() {
        if !l.starts_with("#EXT-X-STREAM-INF:") {
            continue;
        }
        let m = marks(l);
        let next = lines[i + 1..]
            .iter()
            .find(|l| !l.is_empty() && !l.starts_with('#'));
        let Some(url) = next else { continue };
        let size = m.get("RESOLUTION").and_then(|r| r.split_once('x'));
        let size = size.and_then(|(w, h)| Some((w.parse::<u32>().ok()?, h.parse::<u32>().ok()?)));
        // A film that stands is named by its width.
        let high = size.map_or(0, |(w, h)| if w > 0 { w.min(h) } else { h });
        let rate = m.get("BANDWIDTH").and_then(|b| b.parse().ok()).unwrap_or(0);
        // With its own sound the pieces of the picture have none; a group without an address is in the
        // pieces already.
        let group: Vec<_> = sounds
            .iter()
            .filter(|s| m.contains_key("AUDIO") && s.get("GROUP-ID") == m.get("AUDIO"))
            .collect();
        let own = group
            .iter()
            .find(|s| s.get("DEFAULT") == Some(&"YES"))
            .or(group.first())
            .and_then(|s| s.get("URI"));
        out.push(Quality {
            name: match (high, rate) {
                (1.., _) => format!("{high}p"),
                (_, 1..) => format!("{} kbit/s", rate / 1000),
                _ => "As it comes".into(),
            },
            url: at(base, url)?,
            sound: own.map_or(Ok(String::new()), |s| at(base, s))?,
            height: high,
            rate,
        });
    }
    out.sort_by_key(|q| std::cmp::Reverse((q.height, q.rate)));
    let mut names = std::collections::HashSet::new();
    out.retain(|q| names.insert(q.name.clone()));
    Ok(out)
}

/// The pieces, in their order.
pub(crate) fn reel(text: &str, base: &str) -> Res<Vec<Piece>> {
    if !is_list(text) {
        return Err(NO.into());
    }
    let lines = || text.lines().map(str::trim).filter(|l| !l.is_empty());
    if !lines().any(|l| l == "#EXT-X-ENDLIST") {
        return Err(LIVE.into());
    }
    let (mut key, mut head, mut seconds) = (None, None, 0.0);
    let mut number = lines()
        .find_map(|l| l.strip_prefix("#EXT-X-MEDIA-SEQUENCE:")?.parse().ok())
        .unwrap_or(0u64);
    let (mut range, mut next) = (None, 0u64);
    let part = |s: &str, next: u64| -> Res<(u64, u64)> {
        let (size, from) = s.split_once('@').unwrap_or((s, ""));
        Ok((
            from.parse().unwrap_or(next),
            size.parse().map_err(|_| NO.to_string())?,
        ))
    };
    let mut out = Vec::new();
    for l in lines() {
        if let Some(x) = l.strip_prefix("#EXTINF:") {
            let s = x.split(',').next().and_then(|s| s.parse::<f64>().ok());
            seconds = s.filter(|s| s.is_finite()).unwrap_or(0.0);
        } else if let Some(x) = l.strip_prefix("#EXT-X-BYTERANGE:") {
            range = Some(part(x, next)?);
        } else if l.starts_with("#EXT-X-KEY:") {
            let m = marks(l);
            key = match m.get("METHOD") {
                Some(&"NONE") => None,
                // Films and series under copy protection; their keys are not ours to have.
                Some(&"AES-128") if m.get("KEYFORMAT").is_none_or(|k| *k == "identity") => {
                    Some(Key {
                        url: at(base, m.get("URI").ok_or(NO)?)?,
                        iv: m.get("IV").map(|iv| number_of(iv)).transpose()?,
                    })
                }
                _ => return Err(PROTECTED.into()),
            };
        } else if l.starts_with("#EXT-X-MAP:") {
            let m = marks(l);
            let r = m.get("BYTERANGE").map(|r| part(r, 0)).transpose()?;
            head = Some(Arc::new(Piece {
                url: at(base, m.get("URI").ok_or(NO)?)?,
                from: r.map_or(0, |r| r.0),
                size: r.map(|r| r.1),
                key: key.clone(),
                number,
                seconds: 0.0,
                head: None,
            }));
        } else if !l.starts_with('#') {
            let r = range.take();
            out.push(Piece {
                url: at(base, l)?,
                from: r.map_or(0, |r| r.0),
                size: r.map(|r| r.1),
                key: key.clone(),
                number,
                seconds,
                head: head.clone(),
            });
            next = r.map_or(0, |r| r.0.saturating_add(r.1));
            number += 1;
            seconds = 0.0;
        }
    }
    if out.is_empty() {
        return Err(NO.into());
    }
    Ok(out)
}

/// 0x0102 as 16 bytes.
fn number_of(iv: &str) -> Res<[u8; 16]> {
    let iv = iv.trim_start_matches("0x").trim_start_matches("0X");
    u128::from_str_radix(iv, 16)
        .map(u128::to_be_bytes)
        .map_err(|_| NO.into())
}

fn open(b: &[u8], key: [u8; 16], piece: &Piece) -> Res<Vec<u8>> {
    use aes::cipher::{BlockDecryptMut, KeyIvInit, block_padding::Pkcs7};
    let iv = piece.key.as_ref().and_then(|k| k.iv);
    let iv = iv.unwrap_or(u128::from(piece.number).to_be_bytes());
    cbc::Decryptor::<aes::Aes128>::new(&key.into(), &iv.into())
        .decrypt_padded_vec_mut::<Pkcs7>(b)
        .or_else(|_| mp4::broken())
}

/// Some sites put a small picture before each piece of a transport stream, so that it looks like one.
/// Where the stream itself begins.
fn begins(b: &[u8]) -> usize {
    let at = |i: usize| (0..5).all(|n| b.get(i + n * 188).is_none_or(|x| *x == 0x47));
    if b.len() < 188 * 5 || at(0) || !matches!(b[0], 0x89 | 0xFF | b'G' | b'B' | b'R') {
        return 0;
    }
    (1..=(b.len() - 188 * 5).min(1 << 20))
        .find(|i| at(*i))
        .unwrap_or(0)
}

/// Of several streams the one that is as long as the film that plays: a banner's or a preview's is not.
/// Without a match, the first. In seconds, 0 where nobody knows.
pub fn fitting<T>(all: Vec<(T, f64)>, long: f64) -> Option<T> {
    let off = |x: f64| (x - long).abs();
    let best = all
        .iter()
        .enumerate()
        .filter(|(_, x)| long > 0.0 && x.1 > 0.0 && off(x.1) <= (long * 0.03).max(3.0))
        .min_by(|a, b| off(a.1.1).total_cmp(&off(b.1.1)))
        .map_or(0, |x| x.0);
    all.into_iter().nth(best).map(|x| x.0)
}

// --- Fetching ---

/// Asks for the `Cookie` line for an address; may answer from another thread.
pub type Cookies = Arc<dyn Fn(&str, oneshot::Sender<Option<String>>) + Send + Sync>;

/// How the browser would ask for what belongs to a page.
#[derive(Clone)]
pub struct Visitor {
    pub page: String,
    pub user_agent: String,
    pub cookies: Cookies,
    /// From this page to this address.
    pub referer: fn(&str, &str) -> Option<String>,
}

enum No {
    /// Another try can help.
    Trouble(String),
    Final(String),
}

/// What is asked for, and where the answer came from in the end.
async fn ask(
    v: &Visitor,
    url: &str,
    range: Option<(u64, Option<u64>)>,
) -> Result<reqwest::Response, No> {
    let (tell, cookie) = oneshot::channel();
    (v.cookies)(url, tell);
    let cookie = tokio::time::timeout(Duration::from_secs(5), cookie).await;
    let mut b = client()
        .get(url)
        .header("User-Agent", &v.user_agent)
        .header("Accept", "*/*")
        .header("Accept-Encoding", "identity");
    if let Some(r) = (v.referer)(&v.page, url) {
        b = b.header("Referer", r);
    }
    let origin = |u: &str| Url::parse(u).ok().map(|u| u.origin().ascii_serialization());
    if let Some(from) = origin(&v.page).filter(|o| Some(o) != origin(url).as_ref()) {
        b = b.header("Origin", from);
    }
    // reqwest itself leaves the cookies out when it is sent on to another host.
    if let Ok(Ok(Some(c))) = cookie {
        b = b.header("Cookie", c);
    }
    if let Some((from, size)) = range {
        let to = size.map_or(String::new(), |n| (from + n).saturating_sub(1).to_string());
        b = b.header("Range", format!("bytes={from}-{to}"));
    }
    let r = tokio::time::timeout(Duration::from_secs(30), b.send()).await;
    let r = match r {
        Ok(Ok(r)) => r,
        _ => return Err(No::Trouble("The connection broke off".into())),
    };
    match r.status() {
        s if s.is_success() => Ok(r),
        StatusCode::REQUEST_TIMEOUT | StatusCode::TOO_MANY_REQUESTS => {
            Err(No::Trouble("The site asks to wait".into()))
        }
        s if s.is_client_error() => Err(No::Final(GONE.into())),
        s => Err(No::Trouble(format!(
            "The site has a problem ({})",
            s.as_u16()
        ))),
    }
}

/// Reads an answer, up to `most` bytes of it.
async fn body(r: reqwest::Response, most: u64, got: Option<&AtomicU64>) -> Result<Vec<u8>, No> {
    let (mut out, mut from) = (Vec::new(), r.bytes_stream());
    loop {
        match tokio::time::timeout(Duration::from_secs(30), from.next()).await {
            Ok(Some(Ok(b))) => {
                out.extend_from_slice(&b);
                if out.len() as u64 > most {
                    return Err(No::Final(NO.into()));
                }
                if let Some(got) = got {
                    got.fetch_add(b.len() as u64, Ordering::Relaxed);
                    allow(b.len() as u64).await;
                }
            }
            Ok(None) => return Ok(out),
            _ => {
                // It is fetched again, and counted only once.
                if let Some(got) = got {
                    got.fetch_sub(out.len() as u64, Ordering::Relaxed);
                }
                return Err(No::Trouble("The connection broke off".into()));
            }
        }
    }
}

/// A list, and where it is: a site can send us on to another place, and then that counts.
async fn list(v: &Visitor, url: &str) -> Res<(String, String)> {
    let mut why = String::new();
    for i in 0..3 {
        tokio::time::sleep(Duration::from_millis(700 * i)).await;
        match ask(v, url, None).await {
            Ok(r) => {
                let place = r.url().to_string();
                at(url, &place)?;
                match body(r, LIST as u64, None).await {
                    Ok(b) => return Ok((String::from_utf8_lossy(&b).into_owned(), place)),
                    Err(No::Trouble(w) | No::Final(w)) => why = w,
                }
            }
            Err(No::Final(w)) => return Err(w),
            Err(No::Trouble(w)) => why = w,
        }
    }
    Err(why)
}

/// What can be had of the streams at `urls`, in its sizes, for each with its length in seconds; and why
/// not, if nothing can. `then` runs on a thread of its own.
pub fn look(
    v: Visitor,
    urls: Vec<String>,
    then: impl FnOnce(Vec<(Vec<Quality>, f64)>, String) + Send + 'static,
) {
    runtime().spawn(async move {
        let (mut out, mut why) = (Vec::new(), String::new());
        let all = futures_util::stream::iter(urls.into_iter().take(8)).map(|u| look_at(&v, u));
        for x in all.buffered(4).collect::<Vec<_>>().await {
            match x {
                Ok(x) => out.push(x),
                Err(e) if why.is_empty() => why = e,
                Err(_) => {}
            }
        }
        // The pieces' own lists are loaded too, beside the one that offers them.
        let offered: Vec<String> = out
            .iter()
            .filter(|x: &&(Vec<Quality>, f64)| x.0.len() > 1 || x.0.iter().any(|q| q.rate > 0))
            .flat_map(|x| x.0.iter().flat_map(|q| [q.url.clone(), q.sound.clone()]))
            .collect();
        out.retain(|x| {
            x.0.iter().any(|q| q.rate > 0) || !x.0.iter().all(|q| offered.contains(&q.url))
        });
        then(out, why);
    });
}

/// `%C3%BC` as the letters it stands for.
fn decoded(s: &str) -> String {
    let (b, mut out, mut i) = (s.as_bytes(), Vec::new(), 0);
    while i < b.len() {
        let code = (b[i] == b'%').then(|| b.get(i + 1..i + 3)).flatten();
        let code = code.and_then(|h| u8::from_str_radix(std::str::from_utf8(h).ok()?, 16).ok());
        out.push(code.unwrap_or(b[i]));
        i += if code.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// What a file is called: as the server says, else the last part of its address.
fn called(disposition: &str, url: &str) -> String {
    let said = |name: &str| {
        disposition.split(';').find_map(|p| {
            let (n, v) = p.split_once('=')?;
            let v = v.trim().trim_matches('"');
            (n.trim().eq_ignore_ascii_case(name) && !v.is_empty()).then(|| v.to_string())
        })
    };
    let name = said("filename*")
        .and_then(|v| Some(decoded(v.split_once("''")?.1)))
        .or_else(|| said("filename").map(|v| decoded(&v)));
    let last = || {
        let url = Url::parse(url).ok()?;
        Some(decoded(url.path_segments()?.next_back()?))
    };
    crate::sanitize_filename(&name.or_else(last).unwrap_or_default())
}

/// The name of the file at `url`. `then` runs on a thread of its own.
pub fn name_of(v: Visitor, url: String, then: impl FnOnce(String) + Send + 'static) {
    runtime().spawn(async move {
        let asked = ask(&v, &url, None);
        let name = match tokio::time::timeout(Duration::from_secs(10), asked).await {
            Ok(Ok(r)) => {
                let said = r.headers().get("content-disposition");
                let said = said.map(|h| String::from_utf8_lossy(h.as_bytes()).into_owned());
                called(&said.unwrap_or_default(), r.url().as_str())
            }
            // The download itself will say what is wrong.
            _ => called("", &url),
        };
        then(name);
    });
}

async fn look_at(v: &Visitor, url: String) -> Res<(Vec<Quality>, f64)> {
    let (text, place) = list(v, &url).await?;
    let sizes = choices(&text, &place)?;
    let long = |r: Vec<Piece>| r.iter().map(|p| p.seconds).sum::<f64>();
    let Some(best) = sizes.first() else {
        let one = Quality {
            name: "As it comes".into(),
            url,
            sound: String::new(),
            height: 0,
            rate: 0,
        };
        return Ok((vec![one], long(reel(&text, &place)?)));
    };
    let (text, place) = list(v, &best.url).await?;
    let seconds = long(reel(&text, &place)?);
    Ok((sizes, seconds))
}

/// A video to keep. Written down with the download, so that it can be tried again.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Film {
    /// Its list of pieces; or the file itself (`whole`).
    pub url: String,
    #[serde(default)]
    pub sound: String,
    /// The page it was on.
    pub page: String,
    #[serde(default)]
    pub whole: bool,
}

/// Deletes what is there of an unfinished film.
pub fn forget_film(path: &Path) {
    for p in parts(path) {
        let _ = std::fs::remove_file(p);
    }
}
/// The picture, the sound, what is taken out of its packets, and the film itself while it is made.
fn parts(path: &Path) -> [PathBuf; 4] {
    let part = part_path(path);
    ["", ".sound", ".side", ".film"].map(|end| {
        let mut p = part.clone().into_os_string();
        p.push(end);
        p.into()
    })
}

struct Job {
    emit: Emit,
    v: Visitor,
    path: PathBuf,
    key: String,
    ctl: Arc<crate::fetch::Ctl>,
    got: AtomicU64,
    /// Bytes that are expected, as far as that can be said.
    total: AtomicU64,
    keys: tokio::sync::Mutex<HashMap<String, [u8; 16]>>,
}

/// Fetches a film to `path`, on threads of its own. Pause and cancel as with any other download.
pub fn spawn_film(emit: Emit, v: Visitor, film: Film, path: PathBuf) {
    runtime().spawn(async move {
        let key = path_key(&path.to_string_lossy());
        let ctl = control_of();
        if jobs()
            .lock()
            .unwrap()
            .insert(key.clone(), ctl.clone())
            .is_some()
        {
            return;
        }
        let j = Arc::new(Job {
            emit,
            v,
            path,
            key,
            ctl,
            got: AtomicU64::new(0),
            total: AtomicU64::new(0),
            keys: Default::default(),
        });
        let (stop, mut stopped) = oneshot::channel::<()>();
        let tell = {
            let j = j.clone();
            async move {
                let (mut was, mut since) = (0, Instant::now());
                while tokio::time::timeout(Duration::from_millis(400), &mut stopped)
                    .await
                    .is_err()
                {
                    let got = j.got.load(Ordering::Relaxed);
                    let speed = (got - was) as f64 / since.elapsed().as_secs_f64().max(0.001);
                    (was, since) = (got, Instant::now());
                    j.say(speed as u64);
                }
            }
        };
        let tell = tokio::spawn(tell);
        let result = if film.whole {
            j.file(&film).await
        } else {
            j.film(&film).await
        };
        drop(stop);
        let _ = tell.await;
        turns().leave(&j.key);
        let result = match result {
            _ if j.ctl.cancelled() => Report::Cancelled,
            Ok(()) => Report::Done,
            Err(error) => Report::Failed { error, kept: false },
        };
        forget_film(&j.path);
        jobs().lock().unwrap().remove(&j.key);
        (j.emit)(result);
    });
}

impl Job {
    fn say(&self, speed: u64) {
        let received = self.got.load(Ordering::Relaxed);
        let phase = match self.ctl.state.load(Ordering::SeqCst) {
            RUN if self.ctl.turn.load(Ordering::SeqCst) => Phase::Running,
            RUN => Phase::Waiting,
            _ => Phase::Paused,
        };
        (self.emit)(Report::Progress {
            received,
            total: self.total.load(Ordering::Relaxed).max(received),
            speed,
            connections: if phase == Phase::Running { AT_ONCE } else { 0 },
            phase,
        });
    }

    /// Waits while it is paused or others come first. An error: it was cancelled.
    async fn may(&self) -> Res<()> {
        loop {
            if self.ctl.cancelled() {
                return Err(STOPPED.into());
            }
            if self.ctl.state.load(Ordering::SeqCst) == PAUSE {
                turns().leave(&self.key);
                self.ctl.turn.store(false, Ordering::SeqCst);
            } else if turns().ask(&self.key, crate::fetch::at_once()) {
                self.ctl.turn.store(true, Ordering::SeqCst);
                return Ok(());
            }
            tokio::time::sleep(Duration::from_millis(150)).await;
        }
    }

    /// After many tries the download stands still instead of being lost; it can be gone on with.
    async fn stand(&self, tries: &mut u32, why: No) -> Res<()> {
        match why {
            No::Final(w) => return Err(w),
            No::Trouble(_) if *tries >= 7 => {
                *tries = 0;
                let _ =
                    self.ctl
                        .state
                        .compare_exchange(RUN, PAUSE, Ordering::SeqCst, Ordering::SeqCst);
            }
            No::Trouble(_) => {
                *tries += 1;
                tokio::time::sleep(Duration::from_millis(500 << (*tries).min(5))).await;
            }
        }
        Ok(())
    }

    async fn bytes(&self, p: &Piece) -> Res<Vec<u8>> {
        let mut tries = 0;
        loop {
            self.may().await?;
            let range = p.size.map(|n| (p.from, Some(n)));
            let b = match ask(&self.v, &p.url, range).await {
                Ok(r) => {
                    let part = r.status() == StatusCode::PARTIAL_CONTENT;
                    body(r, PIECE, Some(&self.got)).await.map(|b| (b, part))
                }
                Err(e) => Err(e),
            };
            match b {
                Ok((b, part)) => {
                    let Some(n) = p.size else { return Ok(b) };
                    // A server that gives the whole file all the same.
                    let from = if part { 0 } else { p.from as usize };
                    return match b.get(from..from.saturating_add(n as usize)) {
                        Some(x) => Ok(x.to_vec()),
                        None => mp4::broken(),
                    };
                }
                Err(e) => self.stand(&mut tries, e).await?,
            }
        }
    }

    /// A piece as it belongs into the file: unlocked, and without what stands before it only to hide it.
    async fn piece(&self, p: &Piece) -> Res<Vec<u8>> {
        let b = self.bytes(p).await?;
        let Some(k) = &p.key else { return Ok(b) };
        // Held while it is fetched: the pieces beside this one wait for the same key.
        let mut keys = self.keys.lock().await;
        let key = match keys.get(&k.url) {
            Some(k) => *k,
            None => {
                let of = Piece {
                    url: k.url.clone(),
                    from: 0,
                    size: None,
                    key: None,
                    number: 0,
                    seconds: 0.0,
                    head: None,
                };
                let key = <[u8; 16]>::try_from(self.bytes(&of).await?).map_err(|_| NO)?;
                keys.insert(k.url.clone(), key);
                key
            }
        };
        drop(keys);
        open(&b, key, p)
    }

    async fn film(&self, film: &Film) -> Res<()> {
        self.may().await?;
        let [picture, sound, side, whole] = parts(&self.path);
        let mut reels = Vec::new();
        for (url, to) in [(&film.url, &picture), (&film.sound, &sound)] {
            if !url.is_empty() {
                let (text, place) = list(&self.v, url).await?;
                reels.push((reel(&text, &place)?, to.clone()));
            }
        }
        let all: f64 = reels.iter().flat_map(|r| &r.0).map(|p| p.seconds).sum();
        let mut done = 0.0;
        for (reel, to) in &reels {
            let mut file = File::create(to).map_err(mp4::say)?;
            let mut head: Option<Arc<Piece>> = None;
            let mut pieces = futures_util::stream::iter(0..reel.len())
                .map(|n| async move { (n, self.piece(&reel[n]).await) })
                .buffered(AT_ONCE);
            while let Some((n, b)) = pieces.next().await {
                let (p, b) = (&reel[n], b?);
                if p.head != head {
                    head = p.head.clone();
                    if let Some(h) = &head {
                        file.write_all(&self.piece(h).await?).map_err(mp4::say)?;
                    }
                }
                file.write_all(&b[begins(&b)..]).map_err(mp4::say)?;
                done += p.seconds;
                if done > 0.0 && all > 0.0 {
                    let got = self.got.load(Ordering::Relaxed) as f64;
                    self.total
                        .store((got * all / done) as u64, Ordering::Relaxed);
                }
            }
        }
        // Paused with the last pieces on their way: it does not finish by itself.
        self.may().await?;
        let from: Vec<PathBuf> = reels.into_iter().map(|r| r.1).collect();
        let (ctl, to) = (self.ctl.clone(), whole.clone());
        let made = tokio::task::spawn_blocking(move || {
            join(&from, &side, &to, &|| !ctl.cancelled())
                .map(|as_it_is| as_it_is.then(|| from[0].clone()))
        })
        .await
        .map_err(|_| NO)??;
        match made {
            None => self.keep(&whole, &self.path),
            // Nothing that an MP4 is made of here: kept as it came, which most players know.
            Some(picture) => self.keep(&picture, &self.path),
        }
    }

    /// A file in one go, for servers that don't give parts of it. It goes on where it broke off if it can.
    async fn file(&self, film: &Film) -> Res<()> {
        self.may().await?;
        let part = parts(&self.path)[0].clone();
        let mut file = File::create(&part).map_err(mp4::say)?;
        let (mut at, mut tries) = (0u64, 0);
        loop {
            self.may().await?;
            let r = match ask(&self.v, &film.url, (at > 0).then_some((at, None))).await {
                Ok(r) => r,
                Err(e) => {
                    self.stand(&mut tries, e).await?;
                    continue;
                }
            };
            if r.status() != StatusCode::PARTIAL_CONTENT && at > 0 {
                at = 0;
                file.set_len(0).map_err(mp4::say)?;
                file.seek(SeekFrom::Start(0)).map_err(mp4::say)?;
            }
            let end = r.content_length().map(|n| at + n);
            self.total.store(end.unwrap_or(0), Ordering::Relaxed);
            self.got.store(at, Ordering::Relaxed);
            let mut from = r.bytes_stream();
            let broke = loop {
                self.may().await?;
                match tokio::time::timeout(Duration::from_secs(30), from.next()).await {
                    Ok(Some(Ok(b))) => {
                        file.write_all(&b).map_err(mp4::say)?;
                        at += b.len() as u64;
                        tries = 0;
                        self.got.store(at, Ordering::Relaxed);
                        allow(b.len() as u64).await;
                    }
                    Ok(None) => break end.is_some_and(|n| at < n),
                    _ => break true,
                }
            };
            if !broke {
                return self.keep(&part, &self.path);
            }
            self.stand(&mut tries, No::Trouble(String::new())).await?;
        }
    }

    fn keep(&self, from: &Path, to: &Path) -> Res<()> {
        if self.ctl.cancelled() {
            return Err(STOPPED.into());
        }
        std::fs::rename(from, to).map_err(mp4::say)
    }
}

/// Makes the MP4. `true`: what is in the stream has no place in one here, and it is better left as it is.
fn join(from: &[PathBuf], side: &Path, to: &Path, go: mp4::Go) -> Res<bool> {
    let mut files = Vec::new();
    for p in from {
        files.push(File::open(p).map_err(mp4::say)?);
    }
    let number = files.len();
    let mut taken = File::create_new(side)
        .or_else(|_| File::create(side))
        .map_err(mp4::say)?;
    let (mut tracks, mut at) = (Vec::new(), 0);
    for (i, f) in files.iter_mut().enumerate() {
        if mp4::is_one(f) {
            mp4::fragments(i, f, &mut tracks, go)?;
            continue;
        }
        let mut side = ts::Side {
            file: &mut taken,
            number,
            at,
        };
        match ts::streams(f, &mut side, &mut tracks, go) {
            Ok(()) => at = side.at,
            Err(e) if e == ts::OTHER && number == 1 => return Ok(true),
            Err(e) if e == ts::OTHER => return Err(NO.into()),
            Err(e) => return Err(e),
        }
    }
    drop(taken);
    files.push(File::open(side).map_err(mp4::say)?);
    let mut out = File::create(to).map_err(mp4::say)?;
    mp4::write(tracks, &mut files, &mut out, go)?;
    out.sync_all().map_err(mp4::say)?;
    Ok(false)
}

/// Fetches a whole file over several connections if the server gives parts of it, else in one go.
pub fn spawn_file(emit: Emit, v: Visitor, film: Film, path: PathBuf) {
    runtime().spawn(async move {
        let (tell, cookie) = oneshot::channel();
        (v.cookies)(&film.url, tell);
        let req = Request {
            url: film.url.clone(),
            path: path.clone(),
            cookie: cookie.await.ok().flatten(),
            referer: (v.referer)(&v.page, &film.url),
            user_agent: v.user_agent.clone(),
            expect: None,
            replaces: false,
        };
        let mut parts = true;
        crate::run(emit.clone(), req, |yes| parts = yes).await;
        if !parts {
            spawn_film(
                emit,
                v,
                Film {
                    whole: true,
                    ..film
                },
                path,
            );
        }
    });
}

#[cfg(test)]
#[path = "stream_tests.rs"]
mod tests;
