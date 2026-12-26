//! Your devices (M-03, `docs/SYNC.md`): what Settings > Devices shows and does. The connection itself is in `app/sync`.

use crate::bridge::{ArrivedTab, AskedDevice, DeviceDeletes, DeviceRow, ToUi};
use crate::{CefEngine, SessionData, Shell, dirs, on_shell, profile_dir, to_ui};
use history::HistoryStore;
use serde_json::{Value, json};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use sync::marks::Marks;
use sync::parts::{self, Store};
use sync::tabs::{Page, Tabs};
use sync::{Device, Handler, Identity, PORT, Sync};

/// The name of this computer's certificate and key in the system's keyring.
const KEY_NAME: &str = "sync-identity";

#[derive(Default)]
pub struct Devices {
    link: Option<Sync>,
    /// The code on the screen, as rows of 0 and 1, and until when it works.
    code: Option<(Vec<String>, std::time::Instant)>,
    asked: Option<AskedDevice>,
    error: Option<String>,
    shared: Arc<Shared>,
}

/// What the connections see; those run on threads of their own.
#[derive(Default)]
struct Shared {
    /// None until there is something to share with.
    tabs: Mutex<Option<Tabs>>,
    /// The owner wants tabs shared.
    on: AtomicBool,
    /// Bookmarks and visits: none until a device is paired.
    marks: Mutex<Option<Marks>>,
    marks_on: AtomicBool,
    visits: Mutex<Option<HistoryStore>>,
    visits_on: AtomicBool,
    /// Sites with "Forget on close": their visits are neither told nor taken.
    forgotten: Mutex<Vec<String>>,
    /// The clocks were too far apart.
    clocks: AtomicBool,
    /// The history is cleared when the browser closes.
    clears: AtomicBool,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Shared {
    fn tabs(&self) -> MutexGuard<'_, Option<Tabs>> {
        lock(&self.tabs)
    }
}

/// The visits in the form in which they travel.
struct Visits {
    store: HistoryStore,
    forgotten: Vec<String>,
}

impl Visits {
    fn page(&self, url: &str, title: &str) -> Option<(String, String)> {
        let p = Page::new(title, url).filter(|p| p.url.len() <= 4096)?;
        let host = crate::history_host(url)?;
        let told = !self.forgotten.iter().any(|s| history::belongs_to(&host, s));
        told.then_some((p.url, p.title))
    }
    fn read(&self, v: &Value) -> Option<history::Shared> {
        let number = |k: &str| {
            v[k].as_i64()
                .filter(|n| (0..=9_000_000_000_000).contains(n))
        };
        let id = v["id"].as_str().filter(|s| {
            (1..=40).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric())
        })?;
        let gone = v["gone"] == true;
        Some(history::Shared {
            id: id.into(),
            changed: number("changed")?,
            time: if gone { 0 } else { number("time")? },
            page: match gone {
                true => None,
                false => Some(self.page(v["url"].as_str()?, v["title"].as_str().unwrap_or(""))?),
            },
        })
    }
}

impl Store for Visits {
    fn epoch(&self) -> String {
        self.store.shared_epoch().unwrap_or_default()
    }
    fn top(&self) -> u64 {
        self.store.shared_top().unwrap_or(0)
    }
    fn have(&self, peer: &str) -> (String, u64) {
        self.store.shared_have(peer).unwrap_or_default()
    }
    fn since(&self, from: u64, via: &str) -> (Vec<Value>, u64) {
        let found = self.store.shared_since(from, via, parts::MOST);
        let (items, upto) = found.unwrap_or_else(|e| {
            eprintln!("The history could not be read for your devices: {e}");
            (Vec::new(), from)
        });
        let tell = |i: history::Shared| match i.page {
            None => Some(json!({ "id": i.id, "changed": i.changed, "gone": true })),
            Some((url, title)) => {
                let (url, title) = self.page(&url, &title)?;
                Some(
                    json!({ "id": i.id, "changed": i.changed, "time": i.time, "url": url, "title": title }),
                )
            }
        };
        (items.into_iter().filter_map(tell).collect(), upto)
    }
    fn take(
        &mut self,
        peer: &str,
        epoch: &str,
        upto: u64,
        items: &[Value],
    ) -> Result<bool, String> {
        let items: Vec<_> = items.iter().filter_map(|v| self.read(v)).collect();
        let taken = self.store.shared_take(peer, epoch, upto, &items);
        taken.map_err(|e| e.to_string())
    }
}

fn now_ms() -> i64 {
    let past = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    past.map_or(0, |d| d.as_millis() as i64)
}

fn marks_file() -> std::path::PathBuf {
    dirs::data().join("device-bookmarks.json")
}

fn before_sync() -> std::path::PathBuf {
    profile_dir().join("bookmarks-before-sync.json")
}

/// Without the code: it must not end up in a log.
impl std::fmt::Debug for Devices {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Devices")
    }
}

fn file() -> std::path::PathBuf {
    dirs::data().join("devices.json")
}

/// What this computer calls itself.
fn name() -> String {
    #[cfg(windows)]
    let name = std::env::var("COMPUTERNAME").ok();
    #[cfg(not(windows))]
    let name = std::fs::read_to_string("/proc/sys/kernel/hostname").ok();
    name.map(|n| n.trim().to_string())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| "Computer".into())
}

/// The code as a picture. The page gets the squares only.
fn picture(text: &str) -> Result<Vec<String>, String> {
    let q = qrcodegen::QrCode::encode_text(text, qrcodegen::QrCodeEcc::Medium)
        .map_err(|_| "The code could not be drawn.".to_string())?;
    Ok((0..q.size())
        .map(|y| {
            (0..q.size())
                .map(|x| if q.get_module(x, y) { '1' } else { '0' })
                .collect()
        })
        .collect())
}

/// The certificate from the keyring. `make`: a new one if there is none.
fn identity(make: bool) -> Result<Option<Identity>, String> {
    if let Some(text) = vault::secrets::get(KEY_NAME)? {
        return Identity::from_text(&text)
            .map(Some)
            .ok_or_else(|| "This computer's key in the keyring is damaged.".into());
    }
    if !make {
        return Ok(None);
    }
    let new = Identity::new()?;
    vault::secrets::set(KEY_NAME, &new.to_text())?;
    Ok(Some(new))
}

struct Wire(Arc<Shared>);

impl Handler for Wire {
    fn asked(&self, number: u64, name: &str, kind: &str) {
        let asked = AskedDevice {
            number,
            name: name.into(),
            kind: kind.into(),
        };
        on_shell(move |s| {
            s.devices.code = None;
            s.devices.asked = Some(asked);
            s.send_devices();
        });
    }
    fn changed(&self) {
        on_shell(|s| {
            s.drop_removed_devices();
            s.open_stores();
            s.send_devices();
        });
    }
    fn answer(&self, d: &Device, m: &Value) -> Value {
        if m["do"] == "sync" {
            return self.sync(d, m);
        }
        if m["do"] != "tabs" {
            return json!({ "no": "later" });
        }
        if !self.0.on.load(Ordering::SeqCst) {
            return json!({ "no": "off" });
        }
        let mut tabs = self.0.tabs();
        let Some(tabs) = tabs.as_mut() else {
            return json!({ "no": "off" });
        };
        let (answer, new) = tabs.exchange(&d.id, m);
        if new {
            on_shell(|s| s.send_devices());
        }
        answer
    }
}

impl Wire {
    /// Bookmarks and history (M-03c). What is switched off here, or not open yet, is answered with null.
    fn sync(&self, d: &Device, m: &Value) -> Value {
        let now = now_ms();
        let far = (m["now"].as_i64())
            .is_none_or(|t| now.saturating_sub(t).saturating_abs() > parts::CLOCKS);
        if self.0.clocks.swap(far, Ordering::SeqCst) != far {
            on_shell(|s| s.send_devices());
        }
        if far {
            return json!({ "no": "clock" });
        }
        let on = |b: &AtomicBool| b.load(Ordering::SeqCst);
        let mut marks = Value::Null;
        if m["marks"].is_object()
            && on(&self.0.marks_on)
            && let Some(store) = lock(&self.0.marks).as_mut()
        {
            let new;
            (marks, new) = parts::answer(store, &d.id, &m["marks"]);
            if new {
                on_shell(|s| s.take_marks());
            }
        }
        let mut visits = Value::Null;
        if m["visits"].is_object()
            && on(&self.0.visits_on)
            && let Some(store) = lock(&self.0.visits).clone()
        {
            let forgotten = lock(&self.0.forgotten).clone();
            (visits, _) = parts::answer(&mut Visits { store, forgotten }, &d.id, &m["visits"]);
        }
        json!({ "ok": true, "now": now, "marks": marks, "visits": visits })
    }
}

impl Shell {
    /// With a paired device, what is needed to sync bookmarks and history is opened; without one it goes.
    fn open_stores(&mut self) {
        let Some(link) = &self.devices.link else {
            return;
        };
        let ids: Vec<String> = link.devices().into_iter().map(|d| d.id).collect();
        let shared = self.devices.shared.clone();
        if ids.is_empty() {
            *lock(&shared.marks) = None;
            let _ = std::fs::remove_file(marks_file());
            if let Some(h) = lock(&shared.visits).take()
                && let Err(e) = h.unshare()
            {
                eprintln!("{e}");
            }
            return;
        }
        if lock(&shared.marks).is_none() {
            let list = profile_dir().join("bookmarks.json");
            if !marks_file().exists()
                && let Ok(text) = std::fs::read(&list)
            {
                // Before the first time devices change it.
                let _ = std::fs::write(before_sync(), text);
            }
            match Marks::load(&marks_file(), self.bookmarks.lost()) {
                Ok(m) => *lock(&shared.marks) = Some(m),
                Err(e) => eprintln!("{e}"),
            }
            self.take_marks();
        }
        self.open_visits();
        if let Some(m) = lock(&shared.marks).as_mut() {
            m.keep_only(&ids);
        }
        if let Some(h) = lock(&shared.visits).as_ref() {
            let _ = h.shared_forget_devices(&ids);
        }
        self.share_forgotten();
    }

    /// Notes what happens to the history while there is a device. Who has it cleared on closing doesn't share it, and
    /// nothing is noted: devices that hear of it later would clear theirs.
    fn open_visits(&self) {
        let shared = &self.devices.shared;
        let paired = (self.devices.link.as_ref()).is_some_and(|l| !l.devices().is_empty());
        let mut there = lock(&shared.visits);
        let Some(h) = self.history.as_ref().filter(|_| paired) else {
            return;
        };
        if shared.clears.load(Ordering::SeqCst) {
            *there = None;
            if let Err(e) = h.unshare() {
                eprintln!("{e}");
            }
        } else if there.is_none() {
            match h.share() {
                Ok(()) => *there = Some(h.clone()),
                Err(e) => eprintln!("The history can't be shared: {e}"),
            }
        }
    }

    pub(crate) fn share_forgotten(&mut self) {
        if !self.is_private && lock(&self.devices.shared.visits).is_some() {
            let sites = (self.forgotten).get_or_insert_with(|| CefEngine.forgotten_sites());
            *lock(&self.devices.shared.forgotten) = sites.clone();
        }
    }

    /// Something was changed in the bookmarks here.
    pub(crate) fn share_marks(&mut self) {
        let shared = self.devices.shared.clone();
        if let Some(m) = lock(&shared.marks).as_mut()
            && m.local(&self.bookmarks.for_devices(), now_ms())
            && let Err(e) = m.save()
        {
            eprintln!("{e}");
        }
    }

    /// A device changed bookmarks: the list here follows.
    fn take_marks(&mut self) {
        let shared = self.devices.shared.clone();
        if let Some(m) = lock(&shared.marks).as_mut() {
            m.local(&self.bookmarks.for_devices(), now_ms());
            let done = self.bookmarks.replace(m.live());
            if done.is_ok() {
                m.shown();
            }
            if let Err(e) = done.and_then(|()| m.save()) {
                eprintln!("{e}");
            }
        }
        self.send_bookmarks(None);
        self.send_devices();
    }

    /// A device wants to delete many bookmarks: here too, or keep them everywhere.
    pub(crate) fn decide_deletes(&mut self, delete: bool) {
        if let Some(m) = lock(&self.devices.shared.marks).as_mut() {
            m.decide(delete, now_ms());
            if let Err(e) = m.save() {
                eprintln!("{e}");
            }
        }
        self.send_devices();
    }

    /// From the settings.
    pub(crate) fn share_lists(&mut self, settings: &Value) {
        let s = &self.devices.shared;
        s.marks_on
            .store(settings["syncBookmarks"] != false, Ordering::SeqCst);
        s.visits_on
            .store(settings["syncHistory"] != false, Ordering::SeqCst);
        let clears = settings["clearHistoryOnExit"] == true;
        if s.clears.swap(clears, Ordering::SeqCst) != clears && !self.is_private {
            self.open_visits();
            self.share_forgotten();
        }
    }

    /// At the start: listens again if there is a device to listen to.
    pub(crate) fn start_sync(&mut self) {
        // What was deleted since is still in that copy, so it doesn't stay for good.
        let old = std::fs::metadata(before_sync()).and_then(|m| m.modified());
        let month = std::time::Duration::from_secs(30 * 86_400);
        if !self.is_private && old.is_ok_and(|t| t.elapsed().is_ok_and(|e| e > month)) {
            let _ = std::fs::remove_file(before_sync());
        }
        if !self.is_private && file().exists() {
            self.open_sync(false);
        }
    }

    /// `show`: with a code on the screen afterwards.
    fn open_sync(&mut self, show: bool) {
        self.vault.run(move |_| {
            let got = identity(show);
            on_shell(move |s| {
                match got {
                    Ok(Some(me)) if s.devices.link.is_none() => {
                        let shared = s.devices.shared.clone();
                        *shared.tabs() = Some(Tabs::load(&dirs::data().join("device-tabs.json")));
                        s.share_open_tabs(&s.to_session_data());
                        let wire = Box::new(Wire(shared));
                        s.devices.link = Some(Sync::new(me, &file(), &name(), port(), wire));
                        s.open_stores();
                    }
                    Ok(_) => {}
                    Err(e) => s.devices.error = Some(e),
                }
                if show && s.devices.link.is_some() {
                    s.show_device_code(true);
                } else {
                    s.send_devices();
                }
            });
        });
    }

    pub(crate) fn show_device_code(&mut self, on: bool) {
        if self.is_private {
            return;
        }
        self.devices.error = None;
        self.devices.code = None;
        let Some(link) = self.devices.link.clone() else {
            if on {
                self.open_sync(true);
            }
            return;
        };
        if on {
            let code = link.offer();
            // The live check plays the phone and can't read a picture.
            #[cfg(debug_assertions)]
            if let (Ok(text), Ok(file)) = (&code, std::env::var("CONSTELLATIONS_TEST_CODE")) {
                let _ = std::fs::write(file, text);
            }
            match code.and_then(|text| picture(&text)) {
                Ok(rows) => {
                    self.devices.code = Some((rows, std::time::Instant::now() + sync::CODE_LASTS));
                }
                Err(e) => self.devices.error = Some(e),
            }
        } else {
            link.withdraw();
        }
        self.send_devices();
    }

    pub(crate) fn decide_device(&mut self, number: u64, yes: bool) {
        self.devices.asked = None;
        if let Some(l) = &self.devices.link {
            l.decide(number, yes);
        }
        self.send_devices();
    }

    pub(crate) fn remove_device(&mut self, id: &str) {
        if let Some(l) = self.devices.link.clone()
            && let Err(e) = l.remove(id)
        {
            self.devices.error = Some(e);
        }
        self.drop_removed_devices();
        self.open_stores();
        self.send_devices();
    }

    fn drop_removed_devices(&self) {
        if let (Some(l), Some(t)) = (&self.devices.link, self.devices.shared.tabs().as_mut()) {
            t.keep_only(&l.devices().into_iter().map(|d| d.id).collect::<Vec<_>>());
        }
    }

    /// From the settings: whether tabs are shared at all.
    pub(crate) fn share_tabs(&self, on: bool) {
        // A private window has no devices.
        if self.is_private {
            return;
        }
        let was = self.devices.shared.on.swap(on, Ordering::SeqCst);
        if was == on {
            return;
        }
        if on {
            self.share_open_tabs(&self.to_session_data());
        } else if let Some(t) = self.devices.shared.tabs().as_mut() {
            t.clear();
        }
        self.send_devices();
    }

    /// What is open here: the tabs that are also kept for the next start, so nothing private and no site that is to
    /// be forgotten.
    pub(crate) fn share_open_tabs(&self, open: &SessionData) {
        let d = &self.devices.shared;
        if self.is_private || !d.on.load(Ordering::SeqCst) {
            return;
        }
        if let Some(t) = d.tabs().as_mut() {
            t.set_own(
                open.tabs
                    .iter()
                    .filter_map(|t| Page::new(&t.title, &t.url))
                    .collect(),
            );
        }
    }

    pub(crate) fn send_tab(&mut self, view: engine_api::ViewId, device: &str) {
        let known = self.devices.link.iter().flat_map(|l| l.devices());
        if self.is_private || !known.into_iter().any(|d| d.id == device) {
            return;
        }
        let url = self.tab_urls.get(&view).cloned().unwrap_or_default();
        let title = self.tab_titles.get(&view).cloned().unwrap_or_default();
        let sent = match (Page::new(&title, &url), self.devices.shared.tabs().as_mut()) {
            (Some(page), Some(t)) => t.send(device, page),
            _ => Err("Only pages from the web can be sent.".into()),
        };
        if let Err(message) = sent {
            to_ui(ToUi::VaultError { message });
        }
        self.send_devices();
    }

    /// The answer to a tab that arrived. Its address, if it is to be opened.
    pub(crate) fn arrived_tab(&mut self, id: &str) -> Option<String> {
        let page = self.devices.shared.tabs().as_mut()?.looked_at(id);
        self.send_devices();
        page.map(|p| p.url)
    }

    pub(crate) fn send_devices(&self) {
        let d = &self.devices;
        let list: Vec<Device> = d.link.iter().flat_map(|l| l.devices()).collect();
        let tabs = d.shared.tabs();
        let held = |id: &str| tabs.as_ref().and_then(|t| t.held.get(id));
        let mut arrived: Vec<ArrivedTab> = list
            .iter()
            .flat_map(|d| {
                let inbox = held(&d.id).into_iter().flat_map(|h| h.inbox.iter());
                inbox.map(|s| ArrivedTab {
                    id: s.id.clone(),
                    from: d.name.clone(),
                    at: s.at,
                    title: s.page.title.clone(),
                    url: s.page.url.clone(),
                })
            })
            .collect();
        arrived.sort_by_key(|a| a.at);
        let left = d.code.as_ref().map(|(_, until)| {
            until
                .saturating_duration_since(std::time::Instant::now())
                .as_secs()
        });
        let deletes = lock(&d.shared.marks).as_ref().and_then(|m| {
            let a = m.asked.as_ref()?;
            Some(DeviceDeletes {
                name: list.iter().find(|d| d.id == a.device)?.name.clone(),
                count: a.count(),
            })
        });
        let clocks = d.shared.clocks.load(Ordering::SeqCst).then(|| {
            "The clocks of this computer and your phone are more than a day apart. Bookmarks and history sync again when both are right.".to_string()
        });
        to_ui(ToUi::Devices {
            deletes,
            items: list
                .into_iter()
                .map(|d| {
                    let h = held(&d.id).cloned().unwrap_or_default();
                    DeviceRow {
                        id: d.id,
                        name: d.name,
                        kind: d.kind,
                        seen: d.seen.max(h.at),
                        tabs: h.tabs,
                        tabs_at: h.at,
                        others: h.others,
                        waiting: h.out.len(),
                    }
                })
                .collect(),
            arrived,
            code: d
                .code
                .as_ref()
                .map(|(rows, _)| rows.clone())
                .unwrap_or_default(),
            left: left.unwrap_or(0),
            asked: d.asked.clone(),
            error: d.error.clone().or(clocks),
            port: port(),
        });
    }
}

/// Tests may use another port, so that they never meet the owner's own browser.
fn port() -> u16 {
    std::env::var("CONSTELLATIONS_SYNC_PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(PORT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_code_is_a_square_picture() {
        let text = "CNST1|".to_string() + &"x".repeat(130);
        let p = picture(&text).unwrap();
        assert!(p.len() >= 21 && p.iter().all(|r| r.len() == p.len()));
        assert!(p[0].starts_with("1111111"), "the corner of a QR code");
        assert!(picture(&"x".repeat(5000)).is_err());
    }

    #[test]
    fn this_computer_has_a_name() {
        assert!(!name().is_empty() && !name().contains('\n'));
    }
}
