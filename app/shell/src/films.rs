//! "Download the video": which of the files that a page loaded belong to its film, in which sizes it can be
//! had, and keeping one of them, in Downloads or straight in the private folder. The page is asked which
//! video it is about (`live_page.js`); what it loaded the engine knows by itself. The UI gets names and
//! numbers, never an address. The phone does the same (`film.js`, `DownloadsPage.kt`).

use crate::bridge::{self, FilmWay, ToUi};
use crate::{Shell, on_shell, playing};
use engine_api::ViewId;
use engine_cef::{CefEngine, Loaded, Saving};
use segdl::Film;
use serde::Deserialize;

/// What the page says of the video it is about.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Source {
    /// Its file, when it has one.
    source: String,
    /// Its list of pieces, when the browser plays that by itself.
    stream: String,
    /// A script feeds it.
    fed: bool,
    length: f64,
    page: String,
    guarded: bool,
    weight: f64,
    title: String,
}

#[derive(Deserialize)]
struct Said {
    source: Source,
}

/// Something that can be kept.
#[derive(Clone, Debug)]
struct Way {
    name: String,
    note: String,
    film: Film,
    /// How the file's name ends.
    end: &'static str,
}

/// What is being asked for, from the press of the button on.
#[derive(Debug, Default)]
pub struct Finding {
    /// Grows with every question, so that a late answer is not taken for one to a newer question.
    n: u32,
    view: ViewId,
    from: Option<Source>,
    title: String,
    page: String,
    length: f64,
    rest: Vec<Loaded>,
    ways: Vec<Way>,
}

/// What belongs to the film, and the rest. What plays counts: a list, or the film's own address. One that
/// a script feeds was not asked for by any `<video>`: what a `<video>` asked for is then another one, a
/// banner or a preview. An address that stands in the page beside it may be left over and lead to a web
/// page, so it is the last resort.
fn part(list: Vec<Loaded>, v: Option<&Source>) -> (Vec<Loaded>, Vec<Loaded>) {
    let own = |list: Vec<Loaded>, url: &str, is_list: bool| {
        let (mine, rest): (Vec<_>, _) =
            (list.into_iter()).partition(|l| l.url == url || l.asked == url);
        let one = Loaded {
            url: url.into(),
            list: is_list,
            ..mine.into_iter().next().unwrap_or_default()
        };
        (vec![one], rest)
    };
    let web = |u: &str| u.starts_with("https://") || u.starts_with("http://");
    let Some(v) = v else {
        return (Vec::new(), list);
    };
    if web(&v.stream) {
        return own(list, &v.stream, true);
    }
    if web(&v.source) && !v.fed {
        return own(list, &v.source, false);
    }
    if !v.fed {
        return (Vec::new(), list);
    }
    let site = engine_cef::origin_of(&v.page).unwrap_or_default();
    let here = list.iter().any(|l| !l.media && l.frame == site);
    let fits = |l: &Loaded| !l.media && (!here || l.frame == site);
    let (mut mine, mut rest): (Vec<_>, Vec<_>) = list.into_iter().partition(fits);
    if mine.iter().any(|l| l.list) {
        let (lists, files): (Vec<_>, _) = mine.into_iter().partition(|l| l.list);
        mine = lists;
        rest.extend::<Vec<_>>(files);
    } else {
        // Without a list of pieces the largest file is the film.
        mine.sort_by_key(|l| std::cmp::Reverse(l.size));
        rest.extend(mine.split_off(mine.len().min(1)));
    }
    if mine.is_empty() && web(&v.source) {
        return own(rest, &v.source, false);
    }
    (mine, rest)
}

fn size(n: u64) -> String {
    match n {
        0 => String::new(),
        n if n >= 1 << 30 => format!("{:.1} GB", n as f64 / (1u64 << 30) as f64),
        n if n >= 1 << 20 => format!("{} MB", n >> 20),
        n => format!("{} KB", (n >> 10).max(1)),
    }
}

/// The last part of an address, and how a film's file should end.
fn file_name(url: &str, mime: &str) -> (String, &'static str) {
    let path = url.split(['?', '#']).next().unwrap_or_default();
    let name = path.rsplit('/').next().unwrap_or_default().to_string();
    let end = name.rsplit_once('.').map(|x| x.1.to_lowercase());
    const ENDS: [&str; 10] = [
        "webm", "mkv", "mov", "m4v", "ogv", "avi", "mp3", "m4a", "ogg", "opus",
    ];
    let end = ENDS.iter().find(|e| Some(**e) == end.as_deref());
    let called = match mime.to_lowercase().as_str() {
        "video/webm" => "webm",
        "video/quicktime" => "mov",
        "video/x-matroska" => "mkv",
        "video/ogg" => "ogv",
        _ => "mp4",
    };
    (name, end.copied().unwrap_or(called))
}

fn files(list: &[Loaded], page: &str, main: bool) -> Vec<Way> {
    let files = list.iter().filter(|l| !l.list);
    files
        .map(|l| {
            let (name, end) = file_name(&l.url, &l.mime);
            let name = if main || name.is_empty() {
                "The video that plays".to_string()
            } else {
                name.chars().take(60).collect()
            };
            Way {
                name,
                note: size(l.size),
                end,
                film: Film {
                    url: l.url.clone(),
                    page: page.to_string(),
                    whole: true,
                    ..Default::default()
                },
            }
        })
        .collect()
}

fn streams(l: Vec<segdl::Quality>, page: &str, long: f64) -> Vec<Way> {
    l.into_iter()
        .map(|q| Way {
            note: match (q.rate as f64 / 8.0 * long) as u64 {
                0 => "MP4".into(),
                n => format!("up to {}", size(n)),
            },
            name: q.name,
            end: "mp4",
            film: Film {
                url: q.url,
                sound: q.sound,
                page: page.to_string(),
                whole: false,
            },
        })
        .collect()
}

fn urls(list: &[Loaded]) -> Vec<String> {
    let lists = list.iter().filter(|l| l.list);
    lists.map(|l| l.url.clone()).collect()
}

fn clock(s: f64) -> String {
    let s = s.round() as u64;
    let (h, m, s) = (s / 3600, s / 60 % 60, s % 60);
    match (h, m, s) {
        (0, 0, 0) => String::new(),
        (0, m, s) => format!("{m}:{s:02}"),
        (h, m, s) => format!("{h}:{m:02}:{s:02}"),
    }
}

const PAST_PROXY: &str = "Videos can’t be saved while a VPN extension or a proxy is on: the site would see your real address.";

impl Shell {
    /// The button was pressed: in the card for what plays in `frame`, else for the video that was pointed
    /// at or that the page is about.
    pub(crate) fn find_film(&mut self, view: ViewId, frame: &str) {
        let n = self.finding.n + 1;
        self.finding = Finding {
            n,
            view,
            ..Default::default()
        };
        self.show_films("Looking at the page…", true);
        let word = serde_json::json!({ "do": "source", "f": frame });
        CefEngine.tell_live(view, &word.to_string());
        CefEngine.after(400, move || on_shell(move |s| s.film_found(n, 4)));
    }

    pub(crate) fn film_said(&mut self, view: ViewId, json: &str) {
        if view != self.finding.view || !json.contains("\"source\"") {
            return;
        }
        let Ok(Said { source }) = serde_json::from_str::<Said>(json) else {
            return;
        };
        let best = self.finding.from.as_ref().map_or(-1.0, |f| f.weight);
        if source.weight.is_finite() && source.weight > best {
            self.finding.from = Some(source);
        }
    }

    /// Each document of the page can answer; one that is busy gets some more time.
    fn film_found(&mut self, n: u32, more: u32) {
        if self.finding.n != n {
            return;
        }
        if self.finding.from.is_none() && more > 0 {
            return CefEngine.after(300, move || on_shell(move |s| s.film_found(n, more - 1)));
        }
        let view = self.finding.view;
        let from = self.finding.from.take();
        let here = self.tab_urls.get(&view).cloned().unwrap_or_default();
        let title = self.tab_titles.get(&view).cloned().unwrap_or_default();
        let (mine, rest) = part(CefEngine.loaded_films(view), from.as_ref());
        let v = from.unwrap_or_default();
        let site = engine_cef::origin_of(&here).unwrap_or_default();
        let f = &mut self.finding;
        f.length = if v.length.is_finite() {
            v.length.clamp(0.0, 1e6)
        } else {
            0.0
        };
        // A player in a frame asks in the name of that frame's site.
        f.page = Some(v.page)
            .filter(|p| p.starts_with("http"))
            .unwrap_or(here);
        f.title = [v.title, title]
            .into_iter()
            .map(|t| {
                t.chars()
                    .filter(|c| !c.is_control())
                    .take(150)
                    .collect::<String>()
            })
            .map(|t| t.trim().to_string())
            .find(|t| !t.is_empty())
            .unwrap_or_else(|| "Video".into());
        f.rest = rest;
        let why = if site.ends_with("youtube.com") {
            "YouTube doesn’t hand out its videos as files"
        } else if v.guarded {
            "This video is copy-protected and can’t be saved"
        } else {
            ""
        };
        if CefEngine.downloads_go_past_proxy() {
            return self.show_films(PAST_PROXY, false);
        }
        if v.guarded && mine.iter().all(|l| !l.list) {
            self.finding.rest.clear();
            return self.show_films(why, false);
        }
        if mine.is_empty() {
            return self.more_films(why.to_string());
        }
        let (page, long) = (f.page.clone(), f.length);
        let whole = files(&mine, &page, true);
        CefEngine.look_at_films(&page.clone(), urls(&mine), move |all, no| {
            on_shell(move |s| {
                if s.finding.n != n {
                    return;
                }
                let found = segdl::fitting(all, long).unwrap_or_default();
                s.finding.ways = [streams(found, &page, long), whole].concat();
                if s.finding.ways.is_empty() {
                    s.more_films(no);
                } else {
                    s.show_films("", false);
                }
            });
        });
    }

    /// Everything else that the page loaded.
    pub(crate) fn more_films(&mut self, why: String) {
        let rest = std::mem::take(&mut self.finding.rest);
        self.finding.ways.clear();
        if rest.is_empty() {
            let none = "There is no video on this page that can be saved. Play it for a moment and try again.";
            return self.show_films(if why.is_empty() { none } else { &why }, false);
        }
        self.show_films("Looking at the page…", true);
        let (n, page) = (self.finding.n, self.finding.page.clone());
        let whole = files(&rest, &page, false);
        CefEngine.look_at_films(&page.clone(), urls(&rest), move |all, no| {
            on_shell(move |s| {
                if s.finding.n != n {
                    return;
                }
                let found = all.into_iter().flat_map(|(q, long)| {
                    let mut ways = streams(q, &page, long);
                    let time = clock(long);
                    // Several films: their length tells them apart.
                    for w in ways.iter_mut().filter(|_| !time.is_empty()) {
                        w.note = format!("{time}, {}", w.note);
                    }
                    ways
                });
                s.finding.ways = found.chain(whole).take(12).collect();
                let why = if why.is_empty() && s.finding.ways.is_empty() {
                    no
                } else {
                    why
                };
                s.show_films(&why, false);
            });
        });
    }

    fn show_films(&self, note: &str, busy: bool) {
        let f = &self.finding;
        let msg = ToUi::Films {
            n: f.n,
            title: f.title.clone(),
            time: clock(f.length),
            ways: (f.ways.iter())
                .map(|w| FilmWay {
                    name: w.name.clone(),
                    note: w.note.clone(),
                })
                .collect(),
            more: !busy && !f.rest.is_empty(),
            note: note.into(),
            busy,
        };
        CefEngine.send_to_ui(&bridge::to_json(&msg));
    }

    pub(crate) fn keep_film(&mut self, n: u32, way: usize, private: bool) {
        if self.finding.n != n {
            return;
        }
        let Some(w) = self.finding.ways.get(way).cloned() else {
            return;
        };
        let name = segdl::sanitize_filename(&format!("{}.{}", self.finding.title, w.end));
        self.fetch_film(Some(self.finding.view), name, w.film, private);
    }

    /// Also another try of one on the list.
    pub(crate) fn fetch_film(
        &mut self,
        view: Option<ViewId>,
        name: String,
        film: Film,
        private: bool,
    ) {
        // Our own downloader goes past a VPN extension or a proxy, also at another try.
        if CefEngine.downloads_go_past_proxy() {
            match view {
                Some(view) if private && film.whole => self.in_private(move |_, path| {
                    CefEngine.download_privately(view, &film.url, path);
                }),
                _ => {
                    self.finding = Finding {
                        n: self.finding.n + 1,
                        ..Default::default()
                    };
                    self.show_films(PAST_PROXY, false);
                }
            }
            return;
        }
        let path = segdl::place_for(&name);
        let begin = move |s: &mut Shell, path| {
            s.resumed += 1;
            let id = 0x2000_0000 + s.resumed;
            s.films.insert(id, film.clone());
            CefEngine.fetch_film(id, view, &name, film, Saving { path, private });
        };
        if private {
            self.in_private(begin);
        } else {
            begin(self, path);
        }
    }

    /// A link or a picture of a page, straight into the private folder.
    pub(crate) fn keep_privately(&mut self, view: ViewId, url: String) {
        let web = url.starts_with("http://") || url.starts_with("https://");
        let page = self.tab_urls.get(&view).cloned().unwrap_or_default();
        // The folder first: whoever leaves it closed has asked the site for nothing.
        self.in_private(move |_, path| {
            if !web || CefEngine.downloads_go_past_proxy() {
                return CefEngine.download_privately(view, &url, path);
            }
            // Our own downloader, which leaves no trace outside the private folder. What it isn't given
            // (behind a password of the server, a certificate) Chromium may get.
            CefEngine.name_of_file(&page.clone(), &url.clone(), move |name| {
                on_shell(move |s| match name {
                    None => CefEngine.download_privately(view, &url, path),
                    Some(name) => {
                        let film = Film {
                            url,
                            page,
                            whole: true,
                            ..Default::default()
                        };
                        s.fetch_film(Some(view), name, film, true);
                    }
                });
            });
        });
    }

    /// Makes sure that the private folder can be opened, then says where a file goes until it is whole.
    fn in_private(&self, then: impl FnOnce(&mut Shell, std::path::PathBuf) + Send + 'static) {
        let hwnd = CefEngine.main_window_handle();
        std::thread::spawn(move || match playing::a_place(hwnd) {
            Ok(path) => on_shell(move |s| then(s, path)),
            Err(e) => on_shell(move |s| {
                s.finding = Finding {
                    n: s.finding.n + 1,
                    ..Default::default()
                };
                let why = if e.is_empty() {
                    "the private folder stayed closed."
                } else {
                    &e
                };
                s.show_films(&format!("Not downloaded: {why}"), false);
            }),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(list: &[(&str, bool, u64, &str, bool)]) -> Vec<Loaded> {
        list.iter()
            .map(|(url, list, size, frame, media)| Loaded {
                url: url.to_string(),
                asked: url.to_string(),
                list: *list,
                size: *size,
                frame: frame.to_string(),
                media: *media,
                mime: String::new(),
            })
            .collect()
    }
    fn names(l: &[Loaded]) -> Vec<&str> {
        l.iter().map(|l| &l.url[..]).collect()
    }

    /// The cases of the phone's film.js.
    #[test]
    fn what_belongs_to_the_film() {
        let site = "https://a.example";
        let all = || {
            of(&[
                ("https://x.example/ad.mp4", false, 900, site, true),
                ("https://x.example/film.m3u8", true, 0, site, false),
                (
                    "https://x.example/other.m3u8",
                    true,
                    0,
                    "https://ads.example",
                    false,
                ),
                ("https://x.example/part", false, 400, site, false),
            ])
        };
        let fed = Source {
            fed: true,
            page: "https://a.example/watch".into(),
            ..Default::default()
        };
        let (mine, rest) = part(all(), Some(&fed));
        assert_eq!(names(&mine), ["https://x.example/film.m3u8"]);
        assert_eq!(rest.len(), 3);
        // Its own file: the size of the answer, wherever the site sent the request on to.
        let own = Source {
            source: "https://x.example/ad.mp4".into(),
            ..Default::default()
        };
        let (mine, rest) = part(all(), Some(&own));
        assert_eq!((mine[0].size, mine[0].list, rest.len()), (900, false, 3));
        let stream = Source {
            stream: "https://x.example/film.m3u8".into(),
            fed: true,
            ..Default::default()
        };
        assert!(part(all(), Some(&stream)).0[0].list);
        // Only files: the largest that a script asked for.
        let files = of(&[
            ("https://x.example/1", false, 10, site, false),
            ("https://x.example/2", false, 99, site, false),
            ("https://x.example/3", false, 500, site, true),
        ]);
        let (mine, rest) = part(files, Some(&fed));
        assert_eq!((names(&mine), rest.len()), (vec!["https://x.example/2"], 2));
        // No video that the page is about, and one that gives nothing away.
        assert_eq!(part(all(), None).1.len(), 4);
        assert!(part(all(), Some(&Source::default())).0.is_empty());
        let odd = Source {
            source: "file:///etc/passwd".into(),
            stream: "blob:x".into(),
            ..Default::default()
        };
        assert!(part(all(), Some(&odd)).0.is_empty());
    }

    #[test]
    fn names_and_sizes() {
        assert_eq!(
            file_name("https://a.example/v/film.WEBM?x=1", ""),
            ("film.WEBM".into(), "webm")
        );
        assert_eq!(
            file_name("https://a.example/get.php?id=3", "video/webm"),
            ("get.php".into(), "webm")
        );
        assert_eq!(size(5 << 20), "5 MB");
        assert_eq!(
            (clock(3725.0), clock(65.2), clock(0.0)),
            ("1:02:05".into(), "1:05".into(), String::new())
        );
    }
}
