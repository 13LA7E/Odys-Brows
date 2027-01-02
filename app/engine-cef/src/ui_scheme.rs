//! Serves our UI from `odyssey-ui://app/...` instead of `file://` (P1-03).
//!
//! Why: Chromium won't run ES module scripts from `file://` (opaque origin), and a custom
//! scheme gives our UI its own origin. The scheme is registered *display isolated*, so web
//! pages can't link to it or frame it. Files are read only from the UI folder; any path that
//! tries to leave it is refused.

use cef::*;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};

pub const SCHEME: &str = "odyssey-ui";
pub const HOST: &str = "app";

/// `odyssey-ui://app/`: every UI URL starts with this.
pub fn prefix() -> String {
    format!("{SCHEME}://{HOST}/")
}

/// The page that says that our interface did not load, with a button to try again. In the program
/// itself: it is needed when the files are not there.
const BROKEN: &str = include_str!("broken.html");

pub fn broken_address() -> String {
    format!("{}broken", prefix())
}

/// Scheme options: standard URL rules, treated like https, only displayable from itself,
/// may use fetch().
pub fn options() -> i32 {
    use sys::cef_scheme_options_t as O;
    (O::CEF_SCHEME_OPTION_STANDARD as i32)
        | (O::CEF_SCHEME_OPTION_SECURE as i32)
        | (O::CEF_SCHEME_OPTION_DISPLAY_ISOLATED as i32)
        | (O::CEF_SCHEME_OPTION_FETCH_ENABLED as i32)
}

fn percent_decode(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            let hex = s.get(i + 1..i + 3)?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// Where the translation models are (Q-09b): `odyssey-ui://app/translation-models/<SHA-256>`.
pub static MODELS: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

/// A file of the models folder: only a name of 64 hex digits, so nothing else can be asked for.
fn model(folder: &Path, url: &str) -> Option<PathBuf> {
    let name = url
        .strip_prefix(&prefix())?
        .strip_prefix("translation-models/")?;
    let right = name.len() == 64 && name.bytes().all(|b| b.is_ascii_hexdigit());
    right.then(|| folder.join(name)).filter(|p| p.is_file())
}

/// Files the shell hands to our own pages (Q-29), once each: `odyssey-ui://app/given/<name>`, by a
/// name nobody can guess.
static GIVEN: Mutex<Vec<(String, PathBuf)>> = Mutex::new(Vec::new());

/// The address under which our UI can read `file`, once. `name` must be random.
pub fn give(name: &str, file: PathBuf) -> String {
    let mut given = GIVEN.lock().unwrap();
    // What was never asked for does not stay open for ever.
    if given.len() >= 32 {
        given.remove(0);
    }
    given.push((name.to_string(), file));
    format!("{}given/{name}", prefix())
}

fn given(url: &str) -> Option<PathBuf> {
    let name = url.strip_prefix(&prefix())?.strip_prefix("given/")?;
    let mut all = GIVEN.lock().unwrap();
    let at = all.iter().position(|(n, _)| n == name)?;
    Some(all.remove(at).1)
}

/// Map a UI URL to a file inside `root`. `None` for anything outside the UI folder.
pub fn resolve(root: &Path, url: &str) -> Option<PathBuf> {
    let rest = url.strip_prefix(&prefix())?;
    let rest = rest.split(['?', '#']).next().unwrap_or("");
    let rest = if rest.is_empty() { "index.html" } else { rest };
    let rel = percent_decode(rest)?;
    if rel.contains('\\') || rel.contains('\0') || rel.contains(':') {
        return None;
    }
    let rel = Path::new(&rel);
    if !rel.components().all(|c| matches!(c, Component::Normal(_))) {
        return None;
    }
    let path = root.join(rel);
    // Resolve links too: the final file must still be inside the UI folder.
    let real = std::fs::canonicalize(&path).ok()?;
    let real_root = std::fs::canonicalize(root).ok()?;
    (real.starts_with(&real_root) && real.is_file()).then_some(real)
}

pub fn mime_for(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "html" => "text/html",
        "css" => "text/css",
        "js" | "mjs" => "text/javascript",
        "json" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "avif" => "image/avif",
        "bmp" => "image/bmp",
        "pdf" => "application/pdf",
        "woff2" => "font/woff2",
        "txt" => "text/plain",
        "wasm" => "application/wasm",
        "mp4" | "m4v" | "mov" => "video/mp4",
        "webm" | "mkv" => "video/webm",
        "ogv" => "video/ogg",
        "mp3" => "audio/mpeg",
        "m4a" | "aac" => "audio/mp4",
        "ogg" | "oga" | "opus" => "audio/ogg",
        "flac" => "audio/flac",
        "wav" => "audio/wav",
        _ => "application/octet-stream",
    }
}

/// Something our UI reads from any place: a film is not loaded whole, and it can be wound on.
pub trait Source: Send {
    fn size(&self) -> u64;
    /// Bytes from `at` on, as many as are at hand. 0: the end.
    fn read_at(&mut self, at: u64, out: &mut [u8]) -> Result<usize, String>;
}

impl Source for Vec<u8> {
    fn size(&self) -> u64 {
        self.len() as u64
    }

    fn read_at(&mut self, at: u64, out: &mut [u8]) -> Result<usize, String> {
        let rest = self.get(at as usize..).unwrap_or_default();
        let n = rest.len().min(out.len());
        out[..n].copy_from_slice(&rest[..n]);
        Ok(n)
    }
}

impl Source for std::fs::File {
    fn size(&self) -> u64 {
        self.metadata().map_or(0, |m| m.len())
    }

    fn read_at(&mut self, at: u64, out: &mut [u8]) -> Result<usize, String> {
        use std::io::{Read, Seek, SeekFrom};
        self.seek(SeekFrom::Start(at))
            .and_then(|_| self.read(out))
            .map_err(|e| e.to_string())
    }
}

/// What to play for a name, and of what kind it is.
type Opener = Box<dyn Fn(&str) -> Option<(Box<dyn Source>, &'static str)> + Send + Sync>;
/// `odyssey-ui://app/play/<name>`, as often as wanted. The shell gives the names; nobody can guess
/// one.
pub static PLAY: std::sync::OnceLock<Opener> = std::sync::OnceLock::new();

pub fn play_address(name: &str) -> String {
    format!("{}play/{name}", prefix())
}

fn to_play(url: &str) -> Option<(Box<dyn Source>, &'static str)> {
    let name = url.strip_prefix(&prefix())?.strip_prefix("play/")?;
    // "#t=" and the like stay with the page, but not every loader cuts them off.
    PLAY.get()?(name.split(['?', '#']).next()?)
}

/// The part a `Range` header asks for: the first byte and the one after the last. `None`: all.
/// CEF skips to the first byte by itself, the answer's head is ours to write. It does not skip for
/// "the last N bytes", so that gets everything, as HTTP allows.
fn part(range: &str, size: u64) -> Option<(u64, u64)> {
    let (first, last) = range.trim().strip_prefix("bytes=")?.split_once('-')?;
    let first: u64 = first.trim().parse().ok()?;
    let end = match last.trim() {
        "" => size,
        last => last.parse::<u64>().ok()?.saturating_add(1).min(size),
    };
    (first < end).then_some((first, end))
}

struct Body {
    status: i32,
    mime: &'static str,
    source: Box<dyn Source>,
    size: u64,
    at: u64,
    end: u64,
    range: Option<String>,
}

impl Body {
    fn new(status: i32, mime: &'static str, source: Box<dyn Source>) -> Self {
        let size = source.size();
        Self {
            status,
            mime,
            source,
            size,
            at: 0,
            end: size,
            range: None,
        }
    }

    fn only(mut self, range: &str) -> Self {
        if let Some((first, end)) = part(range, self.size) {
            self.status = 206;
            self.range = Some(format!("bytes {first}-{}/{}", end - 1, self.size));
            self.end = end;
        }
        self
    }

    /// How much is sent: from the first byte asked for, wherever the reading has got to.
    fn length(&self) -> i64 {
        (self.end - self.at) as i64
    }
}

/// A second wall behind our UI's own care with foreign text: whatever got in could load no code from
/// elsewhere and send nothing out. Inline scripts stay allowed, as the closed frames that read PDF
/// files and pictures are written into the page and inherit this.
const POLICY: &str = "default-src 'self' data: blob:; \
    script-src 'self' data: blob: 'unsafe-inline' 'wasm-unsafe-eval'; \
    style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; \
    object-src 'none'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

wrap_resource_handler! {
    struct UiResource { body: Arc<Mutex<Body>> }

    impl ResourceHandler {
        fn open(&self, _request: Option<&mut Request>, handle_request: Option<&mut i32>, _callback: Option<&mut Callback>) -> i32 {
            if let Some(h) = handle_request {
                *h = 1; // answered right here, synchronously
            }
            1
        }

        fn response_headers(&self, response: Option<&mut Response>, response_length: Option<&mut i64>, _redirect_url: Option<&mut CefString>) {
            let body = self.body.lock().unwrap();
            if let Some(r) = response {
                r.set_status(body.status);
                r.set_mime_type(Some(&CefString::from(body.mime)));
                if body.mime.starts_with("text/") || body.mime == "application/json" {
                    r.set_charset(Some(&CefString::from("utf-8")));
                }
                let say = |name: &str, value: &str| r.set_header_by_name(Some(&CefString::from(name)), Some(&CefString::from(value)), 1);
                // Our UI must not be cached between versions, and it never runs other origins' code.
                say("Cache-Control", "no-store");
                say("Accept-Ranges", "bytes");
                say("Content-Security-Policy", POLICY);
                say("X-Content-Type-Options", "nosniff");
                if let Some(range) = &body.range {
                    say("Content-Range", range);
                }
            }
            if let Some(len) = response_length {
                *len = body.length();
            }
        }

        fn skip(&self, bytes_to_skip: i64, bytes_skipped: Option<&mut i64>, _callback: Option<&mut ResourceSkipCallback>) -> i32 {
            let mut body = self.body.lock().unwrap();
            let to = body.at.saturating_add(bytes_to_skip.max(0) as u64);
            // Past the end: "can't be satisfied" (ERR_FAILED).
            let there = to <= body.size;
            if there {
                body.at = to;
            }
            if let Some(n) = bytes_skipped {
                *n = if there { bytes_to_skip } else { -2 };
            }
            there as i32
        }

        fn read(&self, data_out: *mut u8, bytes_to_read: i32, bytes_read: Option<&mut i32>, _callback: Option<&mut ResourceReadCallback>) -> i32 {
            let mut body = self.body.lock().unwrap();
            let want = (body.end.saturating_sub(body.at)).min(bytes_to_read.max(0) as u64) as usize;
            let mut n = 0;
            let mut failed = false;
            if want > 0 && !data_out.is_null() {
                // SAFETY: CEF gives us a buffer of `bytes_to_read` bytes, which is at least `want`; it is
                // filled with zeros first, so that nothing reads what was never written.
                let out = unsafe {
                    std::ptr::write_bytes(data_out, 0, want);
                    std::slice::from_raw_parts_mut(data_out, want)
                };
                let at = body.at;
                match body.source.read_at(at, out) {
                    Ok(k) => n = k,
                    Err(e) => {
                        eprintln!("ui scheme: reading stopped: {e}");
                        failed = true;
                    }
                }
                body.at += n as u64;
            }
            if let Some(r) = bytes_read {
                *r = if failed { -2 } else { n as i32 };
            }
            (n > 0) as i32
        }
    }
}

wrap_scheme_handler_factory! {
    pub struct UiSchemeFactory { root: PathBuf }

    impl SchemeHandlerFactory {
        fn create(&self, _browser: Option<&mut Browser>, _frame: Option<&mut Frame>, _scheme_name: Option<&CefString>, request: Option<&mut Request>) -> Option<ResourceHandler> {
            let (url, range) = request.map(|r| (
                CefString::from(&r.url()).to_string(),
                CefString::from(&r.header_by_name(Some(&CefString::from("Range")))).to_string(),
            )).unwrap_or_default();
            let file = || resolve(&self.root, &url).or_else(|| model(MODELS.get()?, &url)).or_else(|| given(&url)).and_then(|p| std::fs::read(&p).ok().map(|d| (p, d)));
            let body = if let Some((source, mime)) = to_play(&url) {
                Body::new(200, mime, source).only(&range)
            } else if url == broken_address() {
                Body::new(200, "text/html", Box::new(BROKEN.as_bytes().to_vec()))
            } else if let Some((path, data)) = file() {
                Body::new(200, mime_for(&path), Box::new(data))
            } else {
                eprintln!("ui scheme: not found or refused: {url}");
                Body::new(404, "text/plain", Box::new(b"Not found".to_vec()))
            };
            Some(UiResource::new(Arc::new(Mutex::new(body))))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static TEST_DIR_COUNTER: AtomicU64 = AtomicU64::new(0);

    fn tree() -> PathBuf {
        let n = TEST_DIR_COUNTER.fetch_add(1, Ordering::Relaxed);
        let root =
            std::env::temp_dir().join(format!("ui-scheme-test-{}-{}", std::process::id(), n));
        std::fs::create_dir_all(root.join("ui").join("fonts")).unwrap();
        std::fs::write(root.join("ui").join("index.html"), "<p>").unwrap();
        std::fs::write(root.join("ui").join("fonts").join("a b.woff2"), "x").unwrap();
        std::fs::write(root.join("secret.txt"), "no").unwrap();
        root
    }

    #[test]
    fn serves_files_inside_the_ui_folder() {
        let root = tree();
        let ui = root.join("ui");
        assert!(
            resolve(&ui, "odyssey-ui://app/")
                .unwrap()
                .ends_with("index.html")
        );
        assert!(
            resolve(&ui, "odyssey-ui://app/index.html?fixture=Main#x")
                .unwrap()
                .ends_with("index.html")
        );
        assert!(
            resolve(&ui, "odyssey-ui://app/fonts/a%20b.woff2")
                .unwrap()
                .ends_with("a b.woff2")
        );
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn refuses_anything_outside_or_odd() {
        let root = tree();
        let ui = root.join("ui");
        for url in [
            "odyssey-ui://app/../secret.txt",
            "odyssey-ui://app/%2e%2e/secret.txt",
            "odyssey-ui://app/fonts/..%2f..%2fsecret.txt",
            "odyssey-ui://app/..\\secret.txt",
            "odyssey-ui://app/C:/Windows/win.ini",
            "odyssey-ui://app//etc/passwd",
            "odyssey-ui://app/missing.js",
            "odyssey-ui://app/fonts",
            "odyssey-ui://app/%zz",
            "odyssey-ui://other/index.html",
            "https://app/index.html",
        ] {
            assert_eq!(resolve(&ui, url), None, "{url}");
        }
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn a_given_file_is_read_once_and_only_by_its_name() {
        let file = PathBuf::from("/somewhere/a.png");
        let url = give("0123abcd", file.clone());
        assert_eq!(url, "odyssey-ui://app/given/0123abcd");
        assert_eq!(given("odyssey-ui://app/given/0123abce"), None);
        assert_eq!(given("odyssey-ui://app/given/"), None);
        assert_eq!(given(&url), Some(file));
        assert_eq!(given(&url), None);
    }

    #[test]
    fn only_models_come_from_the_models_folder() {
        let root = tree();
        let name = "0123456789abcdef".repeat(4);
        std::fs::write(root.join(&name), "m").unwrap();
        let at = |path: &str| model(&root, &format!("odyssey-ui://app/{path}"));
        assert_eq!(
            at(&format!("translation-models/{name}")),
            Some(root.join(&name))
        );
        for bad in [
            name.clone(),
            format!("translation-models/{}", "f".repeat(64)),
            "translation-models/secret.txt".to_string(),
            format!("translation-models/../{name}"),
            format!("translation-models/{name}?x"),
        ] {
            assert_eq!(at(&bad), None, "{bad}");
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_part_of_a_file_is_what_was_asked_for() {
        assert_eq!(part("bytes=0-", 10), Some((0, 10)));
        assert_eq!(part("bytes=3-5", 10), Some((3, 6)));
        assert_eq!(part("bytes=3-99", 10), Some((3, 10)));
        assert_eq!(part("bytes=9-9", 10), Some((9, 10)));
        for odd in [
            "",
            "bytes=10-",
            "bytes=5-3",
            "bytes=-4",
            "bytes=x-",
            "items=0-1",
        ] {
            assert_eq!(part(odd, 10), None, "{odd}");
        }
        let mut data = b"0123456789".to_vec();
        let mut out = [0; 4];
        assert_eq!(data.read_at(8, &mut out), Ok(2));
        assert_eq!(&out[..2], b"89");
        assert_eq!(data.read_at(10, &mut out), Ok(0));
        assert_eq!(data.read_at(99, &mut out), Ok(0));
        let b = Body::new(200, "video/mp4", Box::new(data)).only("bytes=2-4");
        assert_eq!((b.status, b.range.as_deref()), (206, Some("bytes 2-4/10")));
    }

    #[test]
    fn the_page_for_a_broken_interface_needs_no_other_file() {
        assert!(broken_address().starts_with(&prefix()));
        for other in ["src=", "href=", "url(", "@import", "http:", "https:"] {
            assert!(!BROKEN.contains(other), "{other}");
        }
        // Nothing to type into, and a way to try again.
        assert!(!BROKEN.contains("<input") && !BROKEN.contains("<textarea"));
        assert!(BROKEN.contains("id=\"reload\""));
    }

    #[test]
    fn mime_types() {
        assert_eq!(mime_for(Path::new("a.JS")), "text/javascript");
        assert_eq!(mime_for(Path::new("f.woff2")), "font/woff2");
        assert_eq!(mime_for(Path::new("noext")), "application/octet-stream");
    }
}
