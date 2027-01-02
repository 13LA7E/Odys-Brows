//! What a page plays, so that it can be kept: whole files, and lists of pieces (`segdl::stream`). Every
//! answer a page gets is looked at once, on its way; nothing is read or kept of it but its address. Also
//! the entries of the page's menu that begin a download. The phone does the same in `background.js`.

use super::*;
use std::sync::Mutex;

/// More than these a page does not load at once that matter here.
const KEEP: usize = 40;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Loaded {
    pub url: String,
    /// The address it began with, before the site sent it on.
    pub asked: String,
    /// A list of pieces; else a file.
    pub list: bool,
    /// 0: not said.
    pub size: u64,
    /// The site of the frame that loaded it.
    pub frame: String,
    /// A `<video>` itself asked for it, not a script.
    pub media: bool,
    /// What the site calls it, as video/webm.
    pub mime: String,
}

/// Newest last.
static HEARD: Mutex<Option<HashMap<ViewId, Vec<Loaded>>>> = Mutex::new(None);
/// Requests that were sent on: their number, and where they began.
static SENT: Mutex<Vec<(u64, String)>> = Mutex::new(Vec::new());

fn watched(request: &Request) -> bool {
    matches!(
        request.resource_type(),
        ResourceType::MEDIA | ResourceType::XHR | ResourceType::OBJECT | ResourceType::SUB_RESOURCE
    )
}

/// Chromium follows a redirect.
pub(crate) fn sent_on(request: &Request) {
    if watched(request) {
        let (id, mut sent) = (request.identifier(), SENT.lock().unwrap());
        if !sent.iter().any(|s| s.0 == id) {
            if sent.len() >= 60 {
                sent.remove(0);
            }
            sent.push((id, CefString::from(&request.url()).to_string()));
        }
    }
}

/// What kind of film an answer is, if it is one: `list`, and its size.
fn kind(url: &str, mime: &str, media: bool, range: &str, length: &str) -> Option<(bool, u64)> {
    let path = url.split(['?', '#']).next().unwrap_or_default();
    let (path, mime) = (path.to_lowercase(), mime.to_lowercase());
    if mime.contains("mpegurl") || path.ends_with(".m3u8") {
        return Some((true, 0));
    }
    let film = mime.starts_with("video/")
        || media && (mime.contains("octet-stream") || mime.contains("mp4"));
    let whole = range.rsplit('/').next().and_then(|n| n.trim().parse().ok());
    let size = whole.or_else(|| length.trim().parse().ok()).unwrap_or(0);
    // Pieces of a film are no film.
    let piece = mime.contains("mp2t")
        || mime.contains("iso.segment")
        || [".m4s", ".ts", ".cmfv", ".cmfa"]
            .iter()
            .any(|e| path.ends_with(e))
        || (!media && size < 3_000_000);
    (film && !piece).then_some((false, size))
}

/// An answer begins to come in.
pub(crate) fn answered(
    view: ViewId,
    frame: Option<&Frame>,
    request: &Request,
    response: &Response,
) {
    if !watched(request) || response.status() >= 400 {
        return;
    }
    let url = CefString::from(&request.url()).to_string();
    // These can't be had as files.
    let site = origin_of(&url).unwrap_or_default();
    if !url.starts_with("http") || site.ends_with(".googlevideo.com") {
        return;
    }
    let header =
        |name: &str| CefString::from(&response.header_by_name(Some(&name.into()))).to_string();
    let media = request.resource_type() == ResourceType::MEDIA;
    let mime = CefString::from(&response.mime_type()).to_string();
    let Some((list, size)) = kind(
        &url,
        &mime,
        media,
        &header("Content-Range"),
        &header("Content-Length"),
    ) else {
        return;
    };
    let id = request.identifier();
    let began = SENT
        .lock()
        .unwrap()
        .iter()
        .find(|s| s.0 == id)
        .map(|s| s.1.clone());
    let frame = frame.map(|f| CefString::from(&f.url()).to_string());
    let new = Loaded {
        asked: began.unwrap_or_else(|| url.clone()),
        url,
        list,
        size,
        frame: frame.and_then(|f| origin_of(&f)).unwrap_or_default(),
        media,
        mime,
    };
    let mut heard = HEARD.lock().unwrap();
    let all = heard.get_or_insert_default().entry(view).or_default();
    all.retain(|l| l.url != new.url);
    all.push(new);
    // A list with many previews must not push the film out: what a <video> asked for goes first.
    if all.len() > KEEP {
        let n = all.iter().position(|l| l.media).unwrap_or(0);
        all.remove(n);
    }
}

/// Another page, or the tab is closed.
pub(crate) fn forget(view: ViewId) {
    if let Some(heard) = HEARD.lock().unwrap().as_mut() {
        heard.remove(&view);
    }
}

fn there_is_one(view: ViewId) -> bool {
    HEARD
        .lock()
        .unwrap()
        .as_ref()
        .is_some_and(|h| h.contains_key(&view))
}

fn visitor(page: &str) -> segdl::Visitor {
    segdl::Visitor {
        page: page.to_string(),
        user_agent: user_agent(),
        cookies: Arc::new(|url, tell| {
            let url = url.to_string();
            CefEngine.post_ui(move || {
                with_cookies(&url, move |c| {
                    let _ = tell.send(c);
                });
            });
        }),
        referer: referrer,
        origin: true,
    }
}

impl CefEngine {
    /// What the page in `view` loaded, the newest first.
    pub fn loaded_films(&self, view: ViewId) -> Vec<Loaded> {
        let heard = HEARD.lock().unwrap();
        let all = heard.as_ref().and_then(|h| h.get(&view));
        all.map_or(Vec::new(), |l| l.iter().rev().cloned().collect())
    }

    /// In which sizes the lists at `urls` offer their film. `then` comes on another thread.
    pub fn look_at_films(
        &self,
        page: &str,
        urls: Vec<String>,
        then: impl FnOnce(Vec<(Vec<segdl::Quality>, f64)>, String) + Send + 'static,
    ) {
        segdl::look(visitor(page), urls, then);
    }

    /// What the file at `url` is called, for a page that leads to it. `then` comes on another thread.
    /// `None`: the site doesn't give it to us.
    pub fn name_of_file(
        &self,
        page: &str,
        url: &str,
        then: impl FnOnce(Option<String>) + Send + 'static,
    ) {
        segdl::name_of(visitor(page), url.to_string(), then);
    }

    /// Our own downloader goes past a proxy, so it must not run while there is one.
    pub fn downloads_go_past_proxy(&self) -> bool {
        proxy_in_use()
    }

    /// Fetches a film of a page. Its reports come as [`Event::Download`] with this `id`.
    pub fn fetch_film(
        &self,
        id: u32,
        view: Option<ViewId>,
        name: &str,
        film: segdl::Film,
        to: Saving,
    ) {
        let Saving { path, private } = to;
        let reports = own_reports(Known {
            id,
            view,
            url: film.page.clone(),
            name: name.to_string(),
            path: path.clone(),
            private,
        });
        reports(segdl::Report::Progress {
            received: 0,
            total: 0,
            speed: 0,
            connections: 0,
            phase: segdl::Phase::Running,
        });
        let v = visitor(&film.page);
        if film.whole {
            segdl::spawn_file(reports, v, film, path, private);
        } else {
            segdl::spawn_film(reports, v, film, path);
        }
    }

    /// The address of a link or a picture of the page, into `path` inside the private folder, by
    /// Chromium's own downloader. That one writes names and addresses down until we are closed.
    pub fn download_privately(&self, view: ViewId, url: &str, path: PathBuf) {
        begin_own(
            view,
            url,
            Own {
                from_page: true,
                private: Some(path),
            },
        );
    }
}

/// Where a film goes, and whether that is the private folder.
pub struct Saving {
    pub path: PathBuf,
    pub private: bool,
}

const VIDEO: i32 = sys::cef_menu_id_t::MENU_ID_USER_FIRST as i32;
const PRIVATELY: i32 = VIDEO + 1;
const NOTE: i32 = VIDEO + 2;

wrap_context_menu_handler! {
    pub(crate) struct PageMenu { id: ViewId }

    impl ContextMenuHandler {
        fn on_before_context_menu(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            params: Option<&mut ContextMenuParams>,
            model: Option<&mut MenuModel>,
        ) {
            let (Some(params), Some(model)) = (params, model) else { return };
            let video = params.media_type() == ContextMenuMediaType::VIDEO;
            let file = to_keep(params).is_some();
            let words = !CefString::from(&params.selection_text()).to_string().trim().is_empty();
            let page = CefString::from(&params.page_url()).to_string();
            // Not in a text field: what is selected there is being written.
            let note = page.starts_with("http") && params.is_editable() == 0;
            if !(video || file || note || there_is_one(self.id)) {
                return;
            }
            model.add_separator();
            if note {
                let name = if words { "Save the selection to Notes" } else { "Save this page to Notes" };
                model.add_item(NOTE, Some(&name.into()));
            }
            if video || there_is_one(self.id) {
                model.add_item(VIDEO, Some(&"Download the video…".into()));
            }
            if file {
                model.add_item(PRIVATELY, Some(&"Download privately".into()));
            }
        }

        fn on_context_menu_command(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            params: Option<&mut ContextMenuParams>,
            command_id: ::std::os::raw::c_int,
            _event_flags: EventFlags,
        ) -> ::std::os::raw::c_int {
            let keep = match command_id {
                VIDEO => None,
                PRIVATELY => match params.and_then(|p| to_keep(p)) {
                    Some(url) => Some(url),
                    None => return 1,
                },
                NOTE => {
                    let words = params.map(|p| CefString::from(&p.selection_text()).to_string());
                    emit(Event::NotePressed { view: self.id, words: words.unwrap_or_default() });
                    return 1;
                }
                _ => return 0,
            };
            emit(Event::KeepPressed { view: self.id, url: keep });
            1
        }
    }
}

/// The link or the picture that was pointed at.
fn to_keep(p: &ContextMenuParams) -> Option<String> {
    let picture = p.media_type() == ContextMenuMediaType::IMAGE;
    let link = CefString::from(&p.link_url()).to_string();
    let source = CefString::from(&p.source_url()).to_string();
    let url = if picture { source } else { link };
    (url.starts_with("https://") || url.starts_with("http://")).then_some(url)
}

#[cfg(test)]
mod tests {
    use super::kind;

    #[test]
    fn films_and_their_lists_but_not_their_pieces() {
        let of = |url, mime, media| kind(url, mime, media, "", "5000000");
        assert_eq!(
            of("https://a.example/x.m3u8?t=1", "text/plain", false),
            Some((true, 0))
        );
        assert_eq!(
            of(
                "https://a.example/x",
                "application/vnd.apple.mpegurl",
                false
            ),
            Some((true, 0))
        );
        assert_eq!(
            of("https://a.example/x.mp4", "video/mp4", true),
            Some((false, 5_000_000))
        );
        assert_eq!(
            of(
                "https://a.example/get?id=1",
                "application/octet-stream",
                true
            ),
            Some((false, 5_000_000))
        );
        assert_eq!(
            of("https://a.example/data", "application/octet-stream", false),
            None
        );
        assert_eq!(of("https://a.example/1.ts", "video/mp2t", false), None);
        assert_eq!(of("https://a.example/1.m4s", "video/mp4", false), None);
        assert_eq!(
            kind("https://a.example/p", "video/mp4", false, "", "90000"),
            None
        );
        // Asked for in parts: how large all of it is.
        assert_eq!(
            kind(
                "https://a.example/p",
                "video/mp4",
                true,
                "bytes 0-9/77",
                "10"
            ),
            Some((false, 77))
        );
    }
}
