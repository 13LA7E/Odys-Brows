//! Films, sound and pictures of the Downloads page, played and shown right there, and the private
//! folder beside it. Our UI gets an address nobody can guess for each one, never a path; what is
//! in the private folder has one only while the folder is open.

use crate::bridge::{self, FromUi, PrivateItem, ToUi};
use crate::private_folder::{self, About, Folder, Reader};
use crate::{Shell, auth, dirs, downloads, on_shell, to_ui, unix_now};
use engine_cef::CefEngine;
use engine_cef::ui_scheme::{self, Source};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, Weak};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum What {
    File(PathBuf),
    Private(String),
}

/// The open private folder, and the names given out. Films are read on the engine's threads.
#[derive(Default)]
struct Open {
    folder: Option<Arc<Folder>>,
    names: HashMap<What, String>,
}
static OPEN: Mutex<Option<Open>> = Mutex::new(None);

fn with<T>(f: impl FnOnce(&mut Open) -> T) -> T {
    f(OPEN.lock().unwrap().get_or_insert_default())
}

/// Read only as long as the folder is open, also when it was begun before.
struct Private(Reader, Weak<Folder>);

impl Source for Private {
    fn size(&self) -> u64 {
        self.0.size()
    }

    fn read_at(&mut self, at: u64, out: &mut [u8]) -> Result<usize, String> {
        let _open = self.1.upgrade().ok_or("The private folder is closed.")?;
        self.0.read_at(at, out)
    }
}

/// Whether the page can show it. What cannot be shown gets no address.
fn shows(mime: &str) -> bool {
    ["video/", "audio/", "image/"]
        .iter()
        .any(|k| mime.starts_with(k))
}

fn address(what: What, name: &str) -> Option<String> {
    if !shows(ui_scheme::mime_for(Path::new(name))) {
        return None;
    }
    with(|o| {
        if let Some(known) = o.names.get(&what) {
            return Some(ui_scheme::play_address(known));
        }
        let new = private_folder::random_name()?;
        let url = ui_scheme::play_address(&new);
        o.names.insert(what, new);
        Some(url)
    })
}

pub fn address_of(path: &str) -> Option<String> {
    address(What::File(path.into()), path)
}

fn open(name: &str) -> Option<(Box<dyn Source>, &'static str)> {
    let (what, folder) = with(|o| {
        let what = o.names.iter().find(|(_, n)| *n == name)?.0.clone();
        Some((what, o.folder.clone()))
    })?;
    match what {
        What::File(path) => {
            let file = std::fs::File::open(&path).ok()?;
            Some((Box::new(file), ui_scheme::mime_for(&path)))
        }
        What::Private(id) => {
            let folder = folder?;
            let reader = folder.read(&id).ok()?;
            let mime = ui_scheme::mime_for(Path::new(&reader.about().name));
            Some((Box::new(Private(reader, Arc::downgrade(&folder))), mime))
        }
    }
}

/// Before the UI is loaded.
/// This is a private window.
static PRIVATE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn start(private: bool) {
    PRIVATE.store(private, std::sync::atomic::Ordering::Relaxed);
    let _ = ui_scheme::PLAY.set(Box::new(open));
}

fn opened() -> Option<Arc<Folder>> {
    with(|o| o.folder.clone())
}

fn close() {
    with(|o| {
        o.folder = None;
        o.names.retain(|w, _| matches!(w, What::File(_)));
    });
}

fn place() -> PathBuf {
    dirs::data().join("private-folder")
}

/// What the page shows of the private folder. Without an open one: only the note.
fn show(note: impl Into<String>, busy: bool) {
    let mut note = note.into();
    let folder = opened();
    let mut items = Vec::new();
    if let Some(f) = &folder {
        let (all, damaged) = f.list();
        if damaged > 0 && note.is_empty() {
            let files = if damaged == 1 { "1 file" } else { "Some files" };
            note = format!("{files} in here can't be read: damaged, or locked with another key.");
        }
        items = all
            .into_iter()
            .map(|i| PrivateItem {
                play: address(What::Private(i.id.clone()), &i.about.name),
                id: i.id,
                name: i.about.name,
                url: i.about.url,
                size: i.size,
                when: i.about.when,
            })
            .collect();
    }
    to_ui(ToUi::PrivateFolder {
        open: folder.is_some(),
        items,
        note,
        busy,
    });
}

/// The system asks who it is, then the folder is open.
fn unlock(hwnd: isize) -> Result<Arc<Folder>, String> {
    match auth::verify(hwnd, "Open the private folder") {
        auth::Auth::Verified => {}
        auth::Auth::Cancelled => return Err(String::new()),
        auth::Auth::Unavailable(_) => {
            return Err(
                "Your system didn't confirm that it's you, so the private folder stays closed."
                    .into(),
            );
        }
    }
    Folder::unlock(place()).map(Arc::new)
}

/// The folder for something new. Only the first time the system asks who it is: by then it is known that
/// the folder can be opened again.
fn ready(hwnd: isize) -> Result<Arc<Folder>, String> {
    let used = private_folder::used(&place());
    match opened() {
        Some(f) => Ok(f),
        None if used => Folder::unlock(place()).map(Arc::new),
        None => unlock(hwnd),
    }
}

/// Files that are still coming in. Nobody else can look into it.
fn coming() -> PathBuf {
    if PRIVATE.load(std::sync::atomic::Ordering::Relaxed) {
        dirs::private_session().join("coming")
    } else {
        place().join("coming")
    }
}

/// Where a download for the private folder is until it is whole, under a name that says nothing.
pub(crate) fn a_place(hwnd: isize) -> Result<PathBuf, String> {
    ready(hwnd)?;
    let dir = coming();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700));
    }
    let name = private_folder::random_name().ok_or("This computer gives no random numbers.")?;
    Ok(dir.join(name))
}

/// Once this copy is known to be the only one with this profile: what a crash left of unfinished ones,
/// in the clear, and the notes that older versions wrote about them.
pub(crate) fn clear_coming(notes: &std::path::Path) {
    let coming = coming();
    segdl::forget_in(notes, &coming);
    let _ = std::fs::remove_dir_all(coming);
}

/// A download for the private folder is whole: into it. `then` runs with what to say.
pub(crate) fn arrived(
    path: PathBuf,
    about: About,
    then: impl FnOnce(&mut Shell, String, bool) + Send + 'static,
) {
    let hwnd = CefEngine.main_window_handle();
    std::thread::spawn(move || {
        if !crate::scan::wait_for(&path) {
            return;
        }
        let harmful = crate::scan::scan(&path);
        let harmful = crate::scan::summary(&harmful, false).filter(|s| s.1);
        let taken = match harmful {
            Some((text, _)) => {
                let _ = std::fs::remove_file(&path);
                Err(format!("{}: {text} It was deleted.", about.name))
            }
            None => (ready(hwnd).and_then(|f| f.take(&path, &about))).map_err(|e| {
                format!(
                    "{} could not be put into the private folder: {e}",
                    about.name
                )
            }),
        };
        let (text, good) = match taken {
            Ok(_) => (format!("{} is in the private folder.", about.name), true),
            Err(e) => (e, false),
        };
        on_shell(move |s| then(s, text, good));
        if opened().is_some() {
            show("", false);
        }
    });
}

/// What happened to several files, in a sentence.
fn told(done: usize, place: &str, stayed: usize, failed: &[String]) -> String {
    let files = |n: usize| match n {
        1 => "1 file".to_string(),
        n => format!("{n} files"),
    };
    let mut out = Vec::new();
    if done > 0 {
        out.push(format!("{} moved {place}.", files(done)));
    }
    if stayed > 0 {
        out.push(format!(
            "{} could not be deleted where {} came from: do that yourself.",
            files(stayed),
            if stayed == 1 { "it" } else { "they" }
        ));
    }
    if let Some(first) = failed.first() {
        out.push(format!("{} not moved: {first}", files(failed.len())));
    }
    out.join(" ")
}

fn name_of(path: &Path) -> String {
    let name = path.file_name().unwrap_or_default();
    name.to_string_lossy().into_owned()
}

/// Moves files into the open folder, one after the other.
fn take_all(folder: &Folder, files: Vec<PathBuf>) {
    let (mut done, mut stayed, mut failed) = (0, 0, Vec::new());
    for (i, path) in files.iter().enumerate() {
        show(
            format!("Moving {} of {}: {}", i + 1, files.len(), name_of(path)),
            true,
        );
        let about = About {
            name: name_of(path),
            url: String::new(),
            when: unix_now().max(0) as u64,
        };
        match folder.take(path, &about) {
            Ok(gone) => {
                done += 1;
                stayed += usize::from(!gone);
                // One of Downloads: its name must not stay in the list there.
                let path = path.to_string_lossy().into_owned();
                on_shell(move |s| {
                    if s.downloads.forget(&path) {
                        s.send_downloads();
                    }
                });
            }
            Err(e) => failed.push(format!("{}: {e}", about.name)),
        }
    }
    show(told(done, "in here", stayed, &failed), false);
}

impl Shell {
    pub(crate) fn on_playing(&mut self, engine: &CefEngine, msg: FromUi) {
        match msg {
            FromUi::AddFiles => engine.choose_files("Move files to Downloads", |files| {
                std::thread::spawn(move || {
                    let dir = segdl::default_download_dir();
                    let (mut there, mut stayed, mut failed) = (Vec::new(), 0, Vec::new());
                    for f in files {
                        match private_folder::move_into(&f, &dir) {
                            Ok((path, gone)) => {
                                there.push(path);
                                stayed += usize::from(!gone);
                            }
                            Err(e) => failed.push(format!("{}: {e}", name_of(&f))),
                        }
                    }
                    on_shell(move |s| {
                        for path in &there {
                            let path_text = path.to_string_lossy();
                            // One that was there already stands in the list once.
                            if !s.downloads.has(&path_text) {
                                s.list_made_file(path);
                            }
                        }
                        s.send_downloads();
                        CefEngine.send_to_ui(&bridge::to_json(&ToUi::ConvertNote {
                            key: None,
                            text: told(there.len(), "to Downloads", stayed, &failed),
                            missing: false,
                        }));
                    });
                });
            }),
            FromUi::PrivateOpen => {
                let hwnd = engine.main_window_handle();
                std::thread::spawn(move || match unlock(hwnd) {
                    Ok(folder) => {
                        with(|o| o.folder = Some(folder));
                        show("", false);
                    }
                    Err(e) => show(e, false),
                });
            }
            FromUi::PrivateLock => close(),
            FromUi::PrivateAdd => {
                if opened().is_some() {
                    engine.choose_files("Move files to the private folder", |files| {
                        std::thread::spawn(move || {
                            if let Some(folder) = opened() {
                                take_all(&folder, files);
                            }
                        });
                    });
                }
            }
            FromUi::PrivateTake { key } => self.make_private(engine, key),
            FromUi::PrivateBack { id } => {
                std::thread::spawn(move || {
                    let Some(folder) = opened() else { return };
                    show("Moving back to Downloads", true);
                    match folder.give_back(&id, &segdl::default_download_dir()) {
                        Ok((path, about)) => {
                            show(format!("{} is back in Downloads.", name_of(&path)), false);
                            on_shell(move |s| {
                                s.list_made_file(&path);
                                s.downloads.came_from(&path.to_string_lossy(), &about.url);
                                s.send_downloads();
                            });
                        }
                        Err(e) => show(format!("Not moved: {e}"), false),
                    }
                });
            }
            FromUi::PrivateDelete { id } => {
                if let Some(folder) = opened() {
                    let note = folder.delete(&id).err();
                    show(
                        note.map_or(String::new(), |e| format!("Not deleted: {e}")),
                        false,
                    );
                }
            }
            _ => {}
        }
    }

    /// One of the list goes into the private folder.
    fn make_private(&mut self, engine: &CefEngine, key: u64) {
        let Some(entry) = self
            .downloads
            .get(key)
            .filter(|e| e.state == downloads::State::Done)
            .cloned()
        else {
            return;
        };
        let hwnd = engine.main_window_handle();
        let note = move |text: String| {
            to_ui(ToUi::ConvertNote {
                key: Some(key),
                text,
                missing: false,
            });
        };
        std::thread::spawn(move || {
            let folder = ready(hwnd);
            let about = About {
                name: entry.name.clone(),
                url: entry.url.clone(),
                when: unix_now().max(0) as u64,
            };
            let moved = folder.and_then(|f| {
                note("Moving to the private folder…".into());
                f.take(Path::new(&entry.path), &about)
            });
            match moved {
                Ok(gone) => on_shell(move |s| {
                    let text = if gone {
                        format!("{} is in the private folder.", entry.name)
                    } else {
                        told(1, "to the private folder", 1, &[])
                    };
                    s.downloads.remove(key);
                    s.send_downloads();
                    to_ui(ToUi::ConvertNote {
                        key: None,
                        text,
                        missing: false,
                    });
                }),
                Err(e) if e.is_empty() => note("Not moved.".into()),
                Err(e) => note(format!("Not moved: {e}")),
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_can_be_shown_has_an_address_and_it_stays_the_same() {
        assert_eq!(address_of("/nowhere/a.zip"), None);
        assert_eq!(address_of("/nowhere/a.html"), None);
        let a = address_of("/nowhere/a.mp4").unwrap();
        assert_eq!(address_of("/nowhere/a.mp4"), Some(a.clone()));
        assert_ne!(address_of("/nowhere/b.mp4"), Some(a.clone()));
        // The file is not there: nothing to play, and nothing for a made-up name.
        assert!(open(a.rsplit('/').next().unwrap()).is_none());
        assert!(open("0123").is_none());
    }

    #[test]
    fn what_happened_is_said_in_words() {
        assert_eq!(told(1, "in here", 0, &[]), "1 file moved in here.");
        assert_eq!(
            told(2, "in here", 1, &["a.mp4: full".into()]),
            "2 files moved in here. 1 file could not be deleted where it came from: do that \
             yourself. 1 file not moved: a.mp4: full"
        );
    }
}
