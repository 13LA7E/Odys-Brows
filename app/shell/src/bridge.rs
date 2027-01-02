//! The message bridge between our UI and Rust (P1-03). JSON objects with a `type` field.
//! Only our UI can send these (see `engine-cef`: the bridge exists only in our UI's frame, and
//! only our UI's browser listens). Anything malformed is logged and ignored, never a crash.

use engine_api::{DownloadPhase, Event, NewWindowKind, ViewId};
use serde::{Deserialize, Serialize};

/// Largest message we accept from the UI (EDGE_CASES §1: huge input).
pub const MAX_MESSAGE_BYTES: usize = 256 * 1024;
/// The one message that carries a file: the new-tab wallpaper (4 MB image as text). wallpaper.rs checks it.
pub const MAX_WALLPAPER_MESSAGE_BYTES: usize = 6 * 1024 * 1024;
/// One part of a file our own pages made (`ui/savefile.js` cuts it to 960 KB of text).
pub const MAX_PART_MESSAGE_BYTES: usize = 1024 * 1024;

/// Our own pages were `odyssey://` until 0.1.2 (D-037): an old or typed address still works.
pub fn renamed_scheme(url: String) -> String {
    match url.strip_prefix("odyssey://") {
        Some(rest) => format!("constellations://{rest}"),
        None => url,
    }
}

fn deserialize_url<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let val = serde_json::Value::deserialize(deserializer)?;
    match val {
        serde_json::Value::String(s) => Ok(renamed_scheme(s)),
        serde_json::Value::Object(map) => {
            if let Some(serde_json::Value::String(u)) = map.get("url") {
                Ok(renamed_scheme(u.clone()))
            } else {
                Ok(String::new())
            }
        }
        _ => Ok(String::new()),
    }
}

/// One saved login offered for autofill (no password).
fn one() -> f64 {
    1.0
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct FillChoice {
    pub id: String,
    pub username: String,
    /// The site it was saved on, when that is not this one but its neighbour.
    pub host: String,
}

#[derive(Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct OverlayRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    #[serde(default)]
    pub radius: f64,
    /// Its colour at the edge, if that is one plain colour: its corners are smooth then.
    #[serde(default)]
    pub colour: Option<[u8; 3]>,
    /// Over a page in full screen too.
    #[serde(default)]
    pub always: bool,
}

/// Messages our UI sends to Rust.
#[derive(Debug, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "kebab-case", deny_unknown_fields)]
pub enum FromUi {
    /// Open a new page view with this URL and show it.
    Open {
        #[serde(deserialize_with = "deserialize_url", alias = "target")]
        url: String,
        #[serde(default)]
        opener: Option<ViewId>,
    },
    Navigate {
        #[serde(default)]
        view: Option<ViewId>,
        #[serde(deserialize_with = "deserialize_url", alias = "target")]
        url: String,
    },
    Back {
        #[serde(default)]
        view: Option<ViewId>,
    },
    Forward {
        #[serde(default)]
        view: Option<ViewId>,
    },
    Reload {
        #[serde(default)]
        view: Option<ViewId>,
    },
    Stop {
        #[serde(default)]
        view: Option<ViewId>,
    },
    /// Show this view and hide the others (a tab switch).
    Show {
        #[serde(default)]
        view: Option<ViewId>,
    },
    Close {
        #[serde(default)]
        view: Option<ViewId>,
    },
    /// Window controls from the notch (P2-02).
    MinimizeWindow,
    MaximizeWindow,
    /// Open a private window (a second process with `--private`, AUDIT-26).
    OpenPrivateWindow,
    /// Export every saved login to a CSV file in the Downloads folder.
    VaultExport,
    /// The password check-up; `leaks` also asks the leak service.
    VaultCheck {
        leaks: bool,
    },
    /// Import logins from the text of a CSV file (Chrome, Brave, Edge, Firefox layouts).
    VaultImport {
        csv: String,
    },
    /// Offer to save passwords for this site again.
    VaultRemoveNever {
        host: String,
    },
    /// The user's answer to "Save password?": `save`, `never` or `dismiss`.
    AnswerSaveLogin {
        request: u64,
        action: String,
    },
    /// The user's choice among several saved logins to fill (`None` = none of them).
    AnswerFill {
        request: u64,
        #[serde(default)]
        id: Option<String>,
    },
    /// The picked new-tab wallpaper as a `data:` URL (checked in Rust, saved in the profile).
    SetWallpaper {
        data: String,
    },
    /// Remove the wallpaper.
    ClearWallpaper,
    /// Bind a shortcut: `combo` like `Ctrl+Shift+K` to command `id` (checked in Rust).
    SetShortcut {
        id: String,
        combo: String,
    },
    /// Put one command, or every command (no id), back to its default keys.
    ResetShortcuts {
        #[serde(default)]
        id: Option<String>,
    },
    /// A keyboard shortcut was pressed in our own window: run this command (see `shortcuts.rs`).
    RunCommand {
        id: String,
    },
    /// Bring our window forward and give it keyboard focus (a click while another app is on top).
    FocusWindow,
    /// How much of the notch is showing, in DIP from the top (it slides away over web pages).
    SetNotchHeight {
        height: f64,
        /// How wide the notch is (it grows with pinned extensions); older UIs leave it out.
        #[serde(default)]
        width: Option<f64>,
    },
    /// Where the UI draws over the page area, so the page windows leave holes there (AUDIT-06).
    SetOverlayRects {
        rects: Vec<OverlayRect>,
        /// The colour around the page and in the notch.
        #[serde(default)]
        around: Option<[u8; 3]>,
        /// How large the interface is drawn (1.1 at 110%): the notch's and the page's corners grow
        /// with it.
        #[serde(default = "one")]
        size: f64,
        /// Something of it is sliding: this comes with every frame until it stops.
        #[serde(default)]
        moving: bool,
    },
    /// The user's answer to a permission prompt (AUDIT-21).
    AnswerPermission {
        request: u64,
        allow: bool,
    },
    /// The user's answer to a certificate error (AUDIT-21).
    AnswerCertificate {
        request: u64,
        proceed: bool,
    },
    CloseWindow,
    /// Rail width change from collapse/expand (P2-05).
    SetRailWidth {
        width: i32,
    },
    /// Save settings (P2-07).
    SaveSettings {
        settings: serde_json::Value,
    },
    /// Load settings (P2-07).
    LoadSettings,
    /// Pause, resume or cancel a download (P4-01).
    DownloadControl {
        id: String,
        action: String,
    },
    /// The tab's right-click menu (N-14).
    DuplicateTab {
        view: ViewId,
    },
    /// A button of the Helm's card (live.rs).
    LiveDo {
        view: ViewId,
        press: crate::live::Press,
        #[serde(default)]
        frame: String,
        #[serde(default)]
        by: i32,
    },
    MuteTab {
        view: ViewId,
        muted: bool,
    },
    CloseOtherTabs {
        view: ViewId,
    },
    /// Bookmarks (Q-04). Bookmark a tab's page, or remove its bookmark.
    ToggleBookmark {
        view: ViewId,
    },
    QueryBookmarks,
    EditBookmark {
        key: u64,
        title: String,
        folder: String,
    },
    RemoveBookmark {
        key: u64,
    },
    UndoBookmark,
    /// From a file the UI has read; long lists come in parts.
    AddBookmarks {
        items: Vec<crate::bookmarks::Bookmark>,
    },
    /// From another browser on this computer.
    ImportBookmarks {
        source: String,
    },
    ExportBookmarks,
    /// Notes (H8).
    QueryNotes,
    SaveNote {
        id: String,
        text: String,
        folder: String,
        pinned: bool,
    },
    TrashNote {
        id: String,
        trash: bool,
    },
    /// For good, from the trash.
    DeleteNotes {
        ids: Vec<String>,
    },
    AddNotePicture {
        request: u32,
        data: String,
    },
    QueryNotePicture {
        name: String,
    },
    ExportNotes {
        ids: Vec<String>,
    },
    /// In a private window: notes may be written from it now.
    AllowNotes,
    /// The answer to `ToUi::NoteAsk`.
    AnswerNote {
        keep: bool,
    },
    /// More of the tab's menu (Q-02).
    ReadingView {
        view: ViewId,
    },
    PictureInPicture {
        view: ViewId,
    },
    /// The backup file (Q-11). The password goes one way: to lock or open the file.
    BackupSave {
        password: String,
        passwords: bool,
    },
    /// A piece of the file to restore, as base64 (a message has a size limit).
    BackupPart {
        data: String,
        first: bool,
    },
    BackupRestore {
        password: String,
    },
    /// Your devices (M-03): the list; a code to scan, or none; the answer to a device; taking one off.
    ListDevices,
    DeviceCode {
        on: bool,
    },
    DeviceDecide {
        number: u64,
        yes: bool,
    },
    DeviceRemove {
        id: String,
    },
    /// Puts this tab on its way to a device (M-03b).
    SendTab {
        view: ViewId,
        device: String,
    },
    /// What to do with a tab that a device sent: "open", "keep" (in the trail) or "discard".
    ArrivedTab {
        id: String,
        what: String,
    },
    /// Many bookmarks were deleted on a device: here too, or keep them everywhere.
    DeviceDeletes {
        delete: bool,
    },
    /// What sites may use (Q-10): the list, and taking one back.
    ListPermissions,
    /// What this tab's site keeps lasts until the browser closes (Q-13).
    ForgetOnClose {
        view: ViewId,
        on: bool,
    },
    ForgetPermission {
        site: String,
        kind: String,
    },
    /// Into the language in Settings, on this computer (Q-09). Again: back.
    TranslatePage {
        view: ViewId,
    },
    /// The answer to `translate-texts`; without `texts` it failed.
    TextsTranslated {
        job: u64,
        #[serde(default)]
        texts: Option<Vec<String>>,
        #[serde(default)]
        error: String,
    },
    /// The whole page as a picture in the downloads folder (Q-06).
    SavePicture {
        view: ViewId,
    },
    ForgetSite {
        view: ViewId,
    },
    /// Open an extension's side panel; no id closes the open one.
    SidePanel {
        #[serde(default)]
        id: Option<String>,
    },
    /// "Install" on an extension package that did not come from the store's button.
    InstallExtension {
        id: String,
    },
    /// The Performance settings ask how things stand.
    QueryPerformance,
    /// The Downloads page asks for the list.
    QueryDownloads,
    /// Take one entry off the list (the file stays).
    RemoveDownload {
        key: u64,
    },
    ClearDownloads,
    /// Go on with a download that stopped: by the list's key, or a download of this run by its id.
    ResumeDownload {
        #[serde(default)]
        key: Option<u64>,
        #[serde(default)]
        id: Option<String>,
    },
    /// "Download the video": what plays in `frame` of this tab, or the page's own film.
    FilmFind {
        view: ViewId,
        #[serde(default)]
        frame: String,
    },
    /// The other videos of the page.
    FilmMore,
    /// One of the ways that `ToUi::Films` offered under the number `n`.
    FilmKeep {
        n: u32,
        way: usize,
        private: bool,
    },
    /// Download an address the person typed in.
    DownloadAddress {
        #[serde(deserialize_with = "deserialize_url")]
        url: String,
        #[serde(default)]
        private: bool,
    },
    /// Settings: choose the folder for downloads in the system's window, or go back to the usual one.
    DownloadFolder {
        usual: bool,
    },
    /// Fetch a download again: by the list's key, or a download of this run by its id.
    RetryDownload {
        #[serde(default)]
        key: Option<u64>,
        #[serde(default)]
        id: Option<String>,
    },
    /// Work out a finished download's SHA-256, to compare with the publisher's (N-08).
    HashDownload {
        id: String,
    },
    /// A part of a file the Pictures or PDF page made, for the downloads folder (Q-29).
    SavePart {
        id: u32,
        name: String,
        first: bool,
        last: bool,
        /// The download it takes the place of (Q-31).
        #[serde(default)]
        turns: Option<u32>,
        data: String,
    },
    /// This download could not be turned into a JPG: it stays as it is.
    PictureKept {
        id: u32,
    },
    /// Open a finished download on the page of ours that can work on it (Q-29).
    EditFile {
        key: u64,
    },
    /// Move files from elsewhere to the downloads folder; they are chosen in the system's window.
    AddFiles,
    /// The private folder: open it (the system asks who it is), close it, move files in.
    PrivateOpen,
    PrivateLock,
    PrivateAdd,
    /// Move a finished download in.
    PrivateTake {
        key: u64,
    },
    /// Move one back to Downloads.
    PrivateBack {
        id: String,
    },
    PrivateDelete {
        id: String,
    },
    /// PDF to Word or Word to PDF (Q-21): an entry of the list, or without a key a file the person
    /// chooses in the system's window. The UI never names a path.
    ConvertFile {
        #[serde(default)]
        key: Option<u64>,
    },
    /// Open a completed download with the default app (P4-01).
    OpenDownload {
        path: String,
    },
    /// Show a downloaded file in the system file manager (P4-01).
    ShowInFolder {
        path: String,
    },
    /// Query history day groups (P4-02).
    QueryHistory,
    /// The UI hides the notch and Helm over pages: watch the pointer at the window edge (EdgeHover).
    EdgeWatch {
        on: bool,
        /// Where the Helm is (the setting `helmPosition`).
        #[serde(default)]
        helm: String,
    },
    /// The Helm lies over the pages (left, top, right, bottom in the window), or no longer: what
    /// they keep at their bottom goes up meanwhile.
    HelmOver {
        #[serde(default)]
        room: Option<[f32; 4]>,
    },
    /// A currency is being typed: the exchange rates, please (Q-53).
    GetRates,
    /// Address bar suggestions from history for what is being typed.
    Suggest {
        query: String,
    },
    /// Files of this computer, for what is typed after a colon in the Helm (S-02).
    SearchFiles {
        query: String,
    },
    /// Open a row of the list, or show it in the file manager.
    OpenFound {
        list: u64,
        row: usize,
        #[serde(default)]
        folder: bool,
    },
    /// "This can run code. Open it?": `open`, `folder` or anything else for no.
    AnswerRunFile {
        request: u64,
        action: String,
    },
    /// Search history (P4-02).
    SearchHistory {
        query: String,
    },
    /// Forget a specific visit (P4-02).
    ForgetVisit {
        id: i64,
    },
    /// Clear a day of history (P4-02).
    ClearHistoryDay {
        day_start_secs: i64,
    },
    /// Clear all history (P4-02).
    ClearAllHistory,
    /// Relight a closed tab (P4-04, None relights most recent).
    RelightClosedTab {
        #[serde(default)]
        id: Option<u64>,
    },
    /// Switch to next tab.
    NextTab,
    /// Switch to prev tab.
    PrevTab,
    /// Forget a closed tab from the closed earlier list (P4-04).
    ForgetClosedTab {
        id: u64,
    },
    /// Set page zoom factor (P4-06).
    SetZoom {
        view: ViewId,
        factor: f64,
    },
    /// Find text in page (P4-06).
    FindInPage {
        view: ViewId,
        text: String,
        forward: bool,
        match_case: bool,
        next: bool,
    },
    /// Stop finding in page (P4-06).
    StopFinding {
        view: ViewId,
        clear_selection: bool,
    },
    /// Print page (P4-06).
    PrintPage {
        view: ViewId,
    },
    /// Open devtools (P4-06).
    OpenDevTools {
        view: ViewId,
    },
    /// Switch active space (P4-07).
    SwitchSpace {
        space: usize,
    },
    /// Put this tab beside the one that is shown (Q-12).
    Split {
        view: ViewId,
    },
    /// The gap between two pages was dragged: 0 to 1, from the left.
    SplitAt {
        at: f32,
    },
    EndSplit,
    /// Pin or unpin a tab (N-05).
    PinTab {
        view: ViewId,
        pinned: bool,
    },
    /// The star of a pinned tab was moved to this place (G6).
    PlaceTab {
        view: ViewId,
        place: u16,
    },
    /// Open or focus a pinned site (P4-07).
    OpenPinnedSite {
        name: String,
    },
    /// Toggle ad/tracker blocking exception for host (P5-01).
    ToggleShieldsException {
        host: String,
    },
    /// Request current shields status for a view or active tab (P5-01).
    GetShieldsStatus {
        #[serde(default)]
        view: Option<ViewId>,
    },
    /// Explicitly sleep or wake a tab (P5-02).
    SetTabSleeping {
        view: ViewId,
        sleeping: bool,
    },
    /// Request installed extensions list (P6-01).
    GetExtensions,
    /// Look for a newer version (Settings > About).
    CheckUpdates,
    /// Download the update that was found and check it.
    InstallUpdate,
    /// Start the installer of a downloaded update and close the browser.
    ApplyUpdate,
    /// Open an extension's toolbar popup under the notch.
    OpenExtensionPopup {
        id: String,
    },
    /// Close the extension popup, if one is open.
    CloseExtensionPopup,
    /// Toggle an extension on/off (P6-01).
    ToggleExtension {
        id: String,
        enabled: bool,
    },
    /// Remove an extension (P6-01).
    RemoveExtension {
        id: String,
    },
    /// Load an unpacked extension folder (P6-01).
    LoadUnpackedExtension {
        path: String,
    },
    /// Ask a question in Helm ask mode (P7-01, P7-03).
    AiAsk {
        prompt: String,
        #[serde(default)]
        context: Option<String>,
        /// The conversation this belongs to (none = start a new one).
        #[serde(default)]
        chat: Option<String>,
        /// Pictures attached to the question (`data:` URLs, checked in Rust).
        #[serde(default)]
        images: Vec<String>,
        /// Let the assistant read the page you are on first.
        #[serde(default)]
        use_page: bool,
        /// Edit: drop the messages from this index on before asking.
        #[serde(default)]
        edit_from: Option<usize>,
        /// Ask the last question again (no new message is added).
        #[serde(default)]
        regenerate: bool,
        /// Files attached to the question (text, PDF, Word; read in Rust).
        #[serde(default)]
        files: Vec<crate::attachments::Upload>,
        /// What is to be made: "" (an answer), "picture" or "film".
        #[serde(default)]
        make: String,
        /// Leave the page control out for this question.
        #[serde(default)]
        hands_off: bool,
    },
    /// What the chosen model can do and what it sees of this conversation.
    AiAbout {
        #[serde(default)]
        chat: Option<String>,
    },
    /// Take a file or picture of a conversation out of the assistant's sight, or let it in again.
    ChatSeen {
        id: String,
        at: usize,
        piece: String,
        seen: bool,
    },
    /// A new conversation from this one's messages up to number `at`.
    ChatBranch {
        id: String,
        at: usize,
    },
    /// The MCP servers you added.
    McpList,
    /// Add a server, or change the one with this id. Then it is tested. A key that is left out stays.
    McpSave {
        #[serde(default)]
        id: Option<String>,
        name: String,
        url: String,
        #[serde(default)]
        key: Option<String>,
    },
    /// Ask a server for its tools.
    McpTest {
        id: String,
    },
    McpSwitch {
        id: String,
        on: bool,
    },
    /// Use a tool that only reads without asking each time, or ask again.
    McpFree {
        id: String,
        tool: String,
        free: bool,
    },
    McpRemove {
        id: String,
    },
    /// Show another version of the conversation from your message number `at` on.
    ChatSwitchAlt {
        id: String,
        at: usize,
        to: usize,
    },
    /// Show another answer to the question before message number `index`.
    ChatSwitchVariant {
        id: String,
        index: usize,
        to: usize,
    },
    /// Turn a voice recording into text (needs a speech-to-text server, see Settings > Odysseus).
    Transcribe {
        /// The recording, base64.
        audio: String,
        mime: String,
        request: u64,
    },
    /// Rename a saved conversation.
    ChatRename {
        id: String,
        title: String,
    },
    /// Pin or unpin a saved conversation.
    ChatPin {
        id: String,
        pinned: bool,
    },
    /// Search the saved conversations.
    ChatSearch {
        query: String,
    },
    /// Save a conversation as a Markdown file in Downloads.
    ChatExport {
        id: String,
    },
    /// Which models the local AI server has.
    AiListModels,
    /// Switch the model the assistant uses.
    AiSetModel {
        model: String,
    },
    /// Take the still picture of the page on screen (see `ToUi::PageStill`).
    TakeStill {
        view: ViewId,
    },
    /// Take a picture of the page being shown, to attach to a message.
    CapturePage {
        #[serde(default)]
        full: bool,
        request: u64,
    },
    /// The list of saved assistant conversations.
    ChatList,
    /// Open one saved conversation.
    ChatOpen {
        id: String,
    },
    /// Delete one saved conversation.
    ChatDelete {
        id: String,
    },
    /// Delete every saved conversation.
    ChatClearAll,
    /// Cancel active AI request (P7-01, P7-03).
    AiCancel,
    /// The user's answer to a question the assistant asked before doing something on a page.
    AgentAnswer {
        request: u64,
        allow: bool,
    },
    /// Test an AI provider connection from Settings (P7-01, P7-02).
    AiTestConnection {
        config: ai::AiConfig,
    },
    /// Save AI config from Settings (P7-02).
    AiSaveConfig {
        config: ai::AiConfig,
    },
    /// Fetch current AI configuration (P7-02).
    AiGetConfig,
    /// List saved logins (P8-02).
    VaultList,
    /// List saved logins for origin (P8-02).
    VaultListForOrigin {
        origin: String,
    },
    /// Add a new login (P8-02).
    VaultAdd {
        origin: String,
        username: String,
        password: String,
    },
    /// Update a login (P8-02).
    VaultUpdate {
        id: String,
        #[serde(default)]
        origin: Option<String>,
        #[serde(default)]
        username: Option<String>,
        #[serde(default)]
        password: Option<String>,
    },
    /// Delete a login (P8-02).
    VaultDelete {
        id: String,
    },
    /// Reveal login password (P8-02).
    VaultReveal {
        id: String,
    },
    /// Only used by `--ipc-selftest`.
    SelftestResult {
        ok: bool,
        log: Vec<String>,
    },
}

/// One address bar suggestion (a page you visited).
#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct Suggestion {
    pub url: String,
    pub title: String,
    /// The open tab this is (Q-03): choosing it goes there instead of loading the page again.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tab: Option<ViewId>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub bookmark: bool,
}

/// One file for the Helm's list (S-02): only what is shown, never its exact path.
#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct FoundFile {
    pub name: String,
    pub folder: String,
    /// "Folder", "Link", "Device", or nothing for a file.
    pub kind: String,
}

/// One of the built-in translator's models: the kind and the name of each of its files.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct TranslationModel {
    pub from: String,
    pub to: String,
    pub files: Vec<(String, String)>,
}

/// One line of Settings > Privacy > Site permissions.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct SitePermissionRow {
    pub site: String,
    pub kind: String,
    pub allowed: bool,
}

/// A file in the private folder, while that is open.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct PrivateItem {
    pub id: String,
    pub name: String,
    pub url: String,
    pub size: u64,
    pub when: u64,
    pub play: Option<String>,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct FilmWay {
    pub name: String,
    pub note: String,
}

/// Messages Rust sends to our UI.
#[derive(Debug, Serialize, PartialEq)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum ToUi {
    ViewOpened {
        view: ViewId,
        /// Which space (Home, Work, Personal) the tab lives in.
        space: usize,
        #[serde(skip_serializing_if = "Option::is_none")]
        opener: Option<ViewId>,
        #[serde(skip_serializing_if = "Option::is_none")]
        url: Option<String>,
    },
    ViewShown {
        view: ViewId,
    },
    /// The two tabs that are side by side (0, 0: none), and where the gap is.
    SplitChanged {
        left: ViewId,
        right: ViewId,
        at: f32,
    },
    HelmFocus,
    /// The pointer is at the top-right corner ("top"), the bottom edge ("bottom"), on a page
    /// away from our UI ("page", Linux only) or none of these ("").
    EdgeHover {
        zone: String,
    },
    /// Exchange rates, best source first; none if they could not be fetched.
    Rates {
        sets: Vec<crate::rates::Table>,
    },
    /// History matches for what is typed in the address bar.
    Suggestions {
        query: String,
        items: Vec<Suggestion>,
    },
    /// Files for what is typed after a colon (S-02). `note` is a line for the user, or empty.
    FilesFound {
        query: String,
        list: u64,
        items: Vec<FoundFile>,
        note: String,
    },
    /// The file chosen in the Helm is a program or a script.
    RunFile {
        request: u64,
        name: String,
        folder: String,
    },
    /// Switch the Helm between the address bar and asking the assistant (Ctrl+J).
    ToggleAsk,
    FindInPagePrompt {
        view: ViewId,
    },
    Url {
        view: ViewId,
        url: String,
    },
    Title {
        view: ViewId,
        title: String,
    },
    /// What goes on in a tab, for the Helm and its card (live.rs).
    LiveMedia {
        view: ViewId,
        frame: String,
        media: Option<crate::live::Media>,
    },
    LiveRead {
        view: ViewId,
        read: Option<f64>,
        left: f64,
    },
    /// The page is in another language than the owner's.
    LiveLanguage {
        view: ViewId,
        name: String,
    },
    /// It is read as it is.
    LivePassed {
        view: ViewId,
    },
    /// A new page began there.
    LiveGone {
        view: ViewId,
    },
    LiveCover {
        view: ViewId,
        cover: Option<String>,
    },
    /// 1: the camera, 2: the microphone, 3: both.
    LiveUses {
        view: ViewId,
        frame: String,
        uses: u8,
    },
    /// The tab's site icon (a small `data:image/png` URL), or none.
    Icon {
        view: ViewId,
        icon: Option<String>,
    },
    /// Whether the tab is pinned (a star of its own beside the trail), and where its star stands.
    Pinned {
        view: ViewId,
        pinned: bool,
        place: Option<u16>,
    },
    /// The shortcut the tab belongs to ("Mail", ...), or empty for a tab of the trail.
    App {
        view: ViewId,
        app: String,
    },
    /// Whether the tab makes a sound now.
    TabSound {
        view: ViewId,
        playing: bool,
    },
    Loading {
        view: ViewId,
        loading: bool,
        can_go_back: bool,
        can_go_forward: bool,
    },
    LoadFailed {
        view: ViewId,
        url: String,
        code: i32,
        text: String,
    },
    /// Your devices. `code`: the squares of a QR code, `left`: for how many seconds it works.
    Devices {
        items: Vec<DeviceRow>,
        code: Vec<String>,
        left: u64,
        asked: Option<AskedDevice>,
        error: Option<String>,
        port: u16,
        /// Tabs they sent, not looked at yet, oldest first.
        arrived: Vec<ArrivedTab>,
        /// A device wants to delete many bookmarks at once.
        deletes: Option<DeviceDeletes>,
    },
    /// How saving or restoring a backup went.
    BackupDone {
        ok: bool,
        text: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        path: Option<String>,
    },
    /// The tabs whose page gets the location now, and whether the last search found none.
    #[cfg(target_os = "linux")]
    LocationUse {
        views: Vec<ViewId>,
        trouble: bool,
    },
    /// What sites were allowed or refused.
    SitePermissions {
        items: Vec<SitePermissionRow>,
    },
    PermissionRequest {
        view: ViewId,
        request: u64,
        origin: String,
        kind: String,
    },
    CertificateError {
        view: ViewId,
        request: u64,
        url: String,
        error: String,
    },
    NewWindow {
        opener: ViewId,
        url: String,
        background: bool,
        user_gesture: bool,
    },
    Closed {
        view: ViewId,
    },
    SettingsLoaded {
        settings: serde_json::Value,
    },
    /// "Match my system": the look that all apps share, in our names and values, to be shown over
    /// the user's own settings and never saved. Linux, not in private windows.
    #[cfg(target_os = "linux")]
    SystemLook {
        look: Option<desktop::Look>,
        /// The service can not be reached or makes no sense.
        missing: bool,
    },
    /// The version of the program itself and of its engine, for Settings > About (the interface is separate files).
    ProgramVersion {
        version: String,
        engine: String,
    },
    /// Where downloads go now.
    DownloadsGoTo {
        folder: String,
    },
    /// What scans downloads on this computer.
    Scanners {
        names: Vec<&'static str>,
    },
    DownloadProgress {
        id: u32,
        url: String,
        file_name: String,
        received: i64,
        #[serde(skip_serializing_if = "Option::is_none")]
        total: Option<i64>,
        speed: i64,
        complete: bool,
        cancelled: bool,
        interrupted: bool,
        path: String,
        private: bool,
        /// It stopped, but can go on.
        kept: bool,
        /// "running", "paused" or "waiting" for our own downloader; empty for the engine's.
        phase: &'static str,
        connections: u32,
        /// Why it stopped, in words.
        #[serde(skip_serializing_if = "String::is_empty")]
        error: String,
    },
    /// Notes (H8). `asks`: a private window, from which nothing is kept before it was allowed.
    Notes {
        items: Vec<crate::notes::Note>,
        asks: bool,
    },
    NoteSaved {
        id: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        error: Option<String>,
    },
    /// `request`: the picture just added. Without `data` there is none.
    NotePicture {
        request: u32,
        name: String,
        data: Option<String>,
        error: Option<String>,
    },
    /// Something happened to notes, to be said on their page.
    NoteNote {
        text: String,
        path: Option<String>,
    },
    /// Kept from a page.
    NoteKept {
        view: ViewId,
        id: String,
        title: String,
        error: Option<String>,
    },
    /// May this go from a private window into the notes?
    NoteAsk {
        view: ViewId,
        title: String,
    },
    /// Open this note, or a new one.
    NoteOpen {
        id: Option<String>,
    },
    Bookmarks {
        items: Vec<crate::bookmarks::Bookmark>,
        /// Other browsers they can be taken from; only when the page asked.
        #[serde(skip_serializing_if = "Option::is_none")]
        sources: Option<Vec<String>>,
        undo: bool,
        read_only: bool,
    },
    /// What came of an import, an export or a failed change.
    BookmarkNote {
        text: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        added: Option<usize>,
        #[serde(skip_serializing_if = "Option::is_none")]
        path: Option<String>,
    },
    HistoryLoaded {
        groups: Vec<history::DayGroup>,
    },
    ClosedTabsUpdated {
        tabs: Vec<ClosedTabInfo>,
    },
    SpaceChanged {
        space: usize,
    },
    /// Shields status update (P5-01).
    ShieldsStatus {
        view: ViewId,
        count: u64,
        enabled: bool,
    },
    /// Tab sleeping state update (P5-02).
    TabSleeping {
        view: ViewId,
        sleeping: bool,
    },
    /// What the page on screen looks like (JPEG, base64). Our window keeps it behind the page's own
    /// window, for the desktop's window previews, which draw our window only (Q-49).
    PageStill {
        view: ViewId,
        data: String,
    },
    /// A pinned tab was closed (Q-46): it stays at `at` in the trail with its page let go, and has a
    /// new view that loads when chosen.
    PinnedPutAway {
        old: ViewId,
        view: ViewId,
        at: usize,
        url: String,
        title: String,
        icon: Option<String>,
        space: usize,
    },
    /// A line to show under a download in the list (for example that it was installed).
    DownloadNote {
        id: String,
        text: String,
        /// No "Open" button on this row: it was handled for you, or it must not be opened.
        closed: bool,
        /// An extension package: offer "Install".
        install: bool,
        /// Only for the row itself: the list does not open for it.
        quiet: bool,
    },
    Performance {
        /// The battery saver is at work.
        saving: bool,
        on_battery: bool,
        #[serde(skip_serializing_if = "Option::is_none")]
        memory_mb: Option<u64>,
        #[serde(skip_serializing_if = "Option::is_none")]
        processes: Option<usize>,
        cores: usize,
        cores_total: usize,
    },
    /// The side panel that is open (width 0: none).
    SidePanel {
        name: String,
        width: i32,
    },
    /// The answer to `SavePart`, once: where the file is, or what went wrong.
    FileSaved {
        id: u32,
        path: String,
        name: String,
        size: u64,
        error: Option<String>,
    },
    /// Turn this downloaded picture into `name`.jpg or .png and send it back (Q-31).
    TurnPicture {
        id: u32,
        name: String,
        url: String,
    },
    /// A file for one of our pages, readable once at `url`.
    FileGiven {
        page: &'static str,
        name: String,
        url: String,
    },
    /// How a conversion goes (Q-21). `missing`: LibreOffice is not on this computer.
    /// In which ways a page's video can be kept.
    Films {
        n: u32,
        title: String,
        time: String,
        ways: Vec<FilmWay>,
        more: bool,
        note: String,
        busy: bool,
    },
    ConvertNote {
        key: Option<u64>,
        text: String,
        missing: bool,
    },
    DownloadsList {
        items: Vec<crate::downloads::Entry>,
    },
    PrivateFolder {
        open: bool,
        items: Vec<PrivateItem>,
        /// What happened, or what is happening while `busy`.
        note: String,
        busy: bool,
    },
    /// Extensions list update (P6-01, P6-03).
    ExtensionsLoaded {
        extensions: Vec<crate::extensions::ExtensionInfo>,
    },
    /// Streamed AI event or answer delta (P7-01, P7-03).
    AiEvent {
        event: ai::AiEvent,
    },
    /// Loaded AI settings (keys stripped, P7-02).
    AiConfigLoaded {
        config: ai::AiSettingsUi,
    },
    /// What the model can do, how full the conversation is, and what it sees (`ai-about`).
    AiAbout {
        chat: Option<String>,
        can: ai::Abilities,
        used: u64,
        pieces: Vec<crate::chats::Piece>,
        /// Title and site of the page it could look at by itself.
        tab: Option<(String, String)>,
        /// The page you would hand over with "The page you were on".
        page: bool,
        /// Names of the servers it can use.
        servers: Vec<String>,
    },
    /// The MCP servers (without keys); `about`: the one the message is about.
    McpServers {
        servers: Vec<ai::mcp::Server>,
        about: String,
        ok: bool,
        message: String,
    },
    /// Test connection response (P7-01, P7-02).
    AiTestResult {
        ok: bool,
        message: String,
        /// Names of models that could be the one meant.
        models: Vec<String>,
    },
    /// Vault entries loaded (P8-02).
    /// The commands with their current keys (after the user's changes).
    Shortcuts {
        commands: serde_json::Value,
    },
    /// The new-tab wallpaper (a `data:` URL, or none) and, if a change was refused, why.
    Wallpaper {
        data: Option<String>,
        error: Option<String>,
    },
    /// The assistant wants to do something that needs your OK (click a button that buys, sends or
    /// deletes). Answer with `agent-answer`.
    AgentConfirm {
        request: u64,
        text: String,
    },
    /// Saved conversations, newest first.
    ChatList {
        chats: Vec<crate::chats::Summary>,
    },
    /// One saved conversation (none when it does not exist).
    ChatData {
        chat: Option<crate::chats::ChatView>,
    },
    /// Where the update stands: checking, uptodate, available, downloading, ready or error.
    UpdateStatus {
        state: String,
        version: String,
        notes: String,
        message: String,
        progress: f64,
    },
    /// The words found in a recording.
    Transcribed {
        request: u64,
        ok: bool,
        text: String,
        message: String,
    },
    /// Search results (same shape as the list).
    ChatFound {
        query: String,
        chats: Vec<crate::chats::Summary>,
    },
    /// A conversation was saved as a file.
    ChatExported {
        ok: bool,
        path: String,
        message: String,
    },
    /// The local models and the one in use.
    AiModels {
        models: Vec<String>,
        current: String,
        error: String,
    },
    /// Text for the built-in translator, which runs in workers of our UI (`ui/translator.js`).
    TranslateTexts {
        job: u64,
        lane: usize,
        fresh: bool,
        models: Vec<TranslationModel>,
        texts: Vec<String>,
    },
    /// The picture asked for with `capture-page`.
    PageCaptured {
        request: u64,
        ok: bool,
        data: String,
        title: String,
        url: String,
        message: String,
    },
    /// A question started (or continued) this conversation.
    ChatStarted {
        id: String,
    },
    /// The assistant's reply was saved.
    ChatSaved {
        id: String,
    },
    /// The answer to `set-shortcut` / `reset-shortcuts`; `shortcuts` is what is now saved.
    ShortcutResult {
        ok: bool,
        message: String,
        shortcuts: serde_json::Value,
    },
    SaveLoginPrompt {
        view: ViewId,
        request: u64,
        host: String,
        username: String,
        update: bool,
    },
    /// A question that needs no answer any more.
    PromptGone {
        request: u64,
        kind: &'static str,
    },
    FillChoices {
        view: ViewId,
        request: u64,
        host: String,
        logins: Vec<FillChoice>,
    },
    /// Windows verification failed or was cancelled, so the password was not sent.
    VaultRevealDenied {
        id: String,
        message: String,
    },
    /// Which saved logins need a new password. Never a password or its hash.
    VaultChecked {
        findings: Vec<crate::password_check::Finding>,
        total: usize,
        unreadable: usize,
        leaks: bool,
        #[serde(skip_serializing_if = "Option::is_none")]
        problem: Option<String>,
    },
    VaultExported {
        ok: bool,
        message: String,
        path: String,
    },
    VaultImported {
        added: usize,
        skipped: usize,
        error: Option<String>,
    },
    VaultLoaded {
        entries: Vec<vault::VaultEntrySummary>,
        /// Sites the user chose "Never" for.
        never: Vec<String>,
        /// Set when the saved-logins file on disk was damaged (it was kept aside).
        #[serde(skip_serializing_if = "Option::is_none")]
        notice: Option<String>,
    },
    /// Saving, filling or deleting a password (or storing an AI key) failed: shown as a card.
    VaultError {
        message: String,
    },
    /// Revealed login credentials (P8-02).
    VaultCredentials {
        id: String,
        username: String,
        password: String,
    },
}

/// A device that is paired.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct DeviceRow {
    pub id: String,
    pub name: String,
    pub kind: String,
    /// When it was here last, in seconds since 1970.
    pub seen: i64,
    /// What is open on it, and when that was heard.
    pub tabs: Vec<sync::tabs::Page>,
    pub tabs_at: i64,
    /// Other computers it knows, with their tabs.
    pub others: Vec<sync::tabs::Other>,
    /// Tabs on their way to it.
    pub waiting: usize,
}

/// A device that wants to delete many bookmarks at once.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct DeviceDeletes {
    pub name: String,
    pub count: usize,
}

/// A tab that a device sent.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct ArrivedTab {
    pub id: String,
    pub from: String,
    pub at: i64,
    pub title: String,
    pub url: String,
}

/// A device that has the right code and waits for your yes.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct AskedDevice {
    pub number: u64,
    pub name: String,
    pub kind: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ClosedTabInfo {
    pub id: u64,
    pub title: String,
    pub url: String,
    pub host: String,
    pub closed_ago: String,
}

/// Parse one message from the UI. `Err` carries a short reason for the log.
pub fn parse(json: &str) -> Result<FromUi, String> {
    let limit = if json.starts_with(r#"{"type":"set-wallpaper""#) {
        MAX_WALLPAPER_MESSAGE_BYTES
    } else if json.starts_with(r#"{"type":"save-part""#)
        || json.starts_with(r#"{"type":"save-note""#)
        || json.starts_with(r#"{"type":"add-note-picture""#)
    {
        MAX_PART_MESSAGE_BYTES
    } else {
        MAX_MESSAGE_BYTES
    };
    if json.len() > limit {
        return Err(format!("message too large ({} bytes)", json.len()));
    }
    serde_json::from_str(json).map_err(|e| e.to_string())
}

/// What the UI needs to hear about an engine event (`None`: nothing).
pub fn event_to_ui(e: &Event) -> Option<ToUi> {
    Some(match e.clone() {
        Event::UrlChanged { view, url } => ToUi::Url { view, url },
        Event::TitleChanged { view, title } => ToUi::Title { view, title },
        Event::FaviconChanged { view, url } => ToUi::Icon { view, icon: url },
        Event::CoverChanged { view, url } => ToUi::LiveCover { view, cover: url },

        Event::LoadingChanged {
            view,
            loading,
            can_go_back,
            can_go_forward,
        } => ToUi::Loading {
            view,
            loading,
            can_go_back,
            can_go_forward,
        },
        Event::LoadFailed {
            view,
            url,
            code,
            text,
        } => ToUi::LoadFailed {
            view,
            url,
            code,
            text,
        },
        Event::NewWindowRequested {
            opener,
            url,
            kind,
            user_gesture,
        } => ToUi::NewWindow {
            opener,
            url,
            background: kind == NewWindowKind::BackgroundTab,
            user_gesture,
        },
        Event::PermissionRequested {
            view,
            request,
            origin,
            kind,
        } => ToUi::PermissionRequest {
            view,
            request,
            origin,
            kind: format!("{kind:?}").to_lowercase(),
        },
        Event::CertificateError {
            view,
            request,
            url,
            error,
        } => ToUi::CertificateError {
            view,
            request,
            url,
            error,
        },
        Event::Closed { view } => ToUi::Closed { view },
        Event::ShieldsCountChanged { view, count } => ToUi::ShieldsStatus {
            view,
            count,
            enabled: true,
        },
        Event::Download(info) => ToUi::DownloadProgress {
            id: info.id,
            url: info.url,
            file_name: info.file_name,
            received: info.received_bytes,
            total: info.total_bytes,
            speed: info.bytes_per_second,
            complete: info.complete,
            cancelled: info.cancelled,
            interrupted: info.interrupted,
            // In the private folder nothing is opened by its path.
            path: if info.private {
                String::new()
            } else {
                info.path
            },
            private: info.private,
            kept: info.kept,
            phase: match info.phase {
                None => "",
                Some(DownloadPhase::Running) => "running",
                Some(DownloadPhase::Paused) => "paused",
                Some(DownloadPhase::Waiting) => "waiting",
            },
            connections: info.connections,
            error: info.error,
        },
        _ => return None,
    })
}

pub fn to_json(m: &ToUi) -> String {
    serde_json::to_string(m).unwrap_or_else(|_| "{\"type\":\"error\"}".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_known_messages() {
        assert_eq!(
            parse(r#"{"type":"open","url":"https://example.com"}"#),
            Ok(FromUi::Open {
                url: "https://example.com".into(),
                opener: None,
            })
        );
        assert_eq!(
            parse(r#"{"type":"open","url":"https://example.com","opener":42}"#),
            Ok(FromUi::Open {
                url: "https://example.com".into(),
                opener: Some(42),
            })
        );
        assert_eq!(
            parse(r#"{"type":"back","view":3}"#),
            Ok(FromUi::Back { view: Some(3) })
        );
        assert_eq!(parse(r#"{"type":"back"}"#), Ok(FromUi::Back { view: None }));
        assert_eq!(
            parse(r#"{"type":"navigate","target":"https://example.com"}"#),
            Ok(FromUi::Navigate {
                view: None,
                url: "https://example.com".into()
            })
        );
        assert_eq!(
            parse(
                r#"{"type":"navigate","target":{"kind":"search","url":"https://duckduckgo.com/?q=test"}}"#
            ),
            Ok(FromUi::Navigate {
                view: None,
                url: "https://duckduckgo.com/?q=test".into()
            })
        );
        assert_eq!(
            parse(r#"{"type":"minimize-window"}"#),
            Ok(FromUi::MinimizeWindow)
        );
        assert_eq!(
            parse(r#"{"type":"maximize-window"}"#),
            Ok(FromUi::MaximizeWindow)
        );
        assert_eq!(parse(r#"{"type":"close-window"}"#), Ok(FromUi::CloseWindow));
        assert_eq!(
            parse(r#"{"type":"set-rail-width","width":264}"#),
            Ok(FromUi::SetRailWidth { width: 264 })
        );
        assert_eq!(
            parse(r#"{"type":"load-settings"}"#),
            Ok(FromUi::LoadSettings)
        );
        assert_eq!(
            parse(r#"{"type":"save-settings","settings":{"accent":"Sea"}}"#),
            Ok(FromUi::SaveSettings {
                settings: serde_json::json!({"accent": "Sea"})
            })
        );
        assert_eq!(
            parse(r#"{"type":"download-control","id":"C:/Downloads/foo.pdf","action":"pause"}"#),
            Ok(FromUi::DownloadControl {
                id: "C:/Downloads/foo.pdf".into(),
                action: "pause".into()
            })
        );
        assert_eq!(
            parse(r#"{"type":"open-download","path":"C:/Downloads/foo.pdf"}"#),
            Ok(FromUi::OpenDownload {
                path: "C:/Downloads/foo.pdf".into()
            })
        );
        assert_eq!(
            parse(r#"{"type":"show-in-folder","path":"C:/Downloads/foo.pdf"}"#),
            Ok(FromUi::ShowInFolder {
                path: "C:/Downloads/foo.pdf".into()
            })
        );
        assert_eq!(
            parse(r#"{"type":"switch-space","space":1}"#),
            Ok(FromUi::SwitchSpace { space: 1 })
        );
        assert_eq!(
            parse(r#"{"type":"open-pinned-site","name":"Mail"}"#),
            Ok(FromUi::OpenPinnedSite {
                name: "Mail".into()
            })
        );
    }

    #[test]
    fn rejects_bad_messages_without_panicking() {
        for bad in [
            "",
            "null",
            "[]",
            "{}",
            r#"{"type":"open"}"#,
            r#"{"type":"nope"}"#,
            r#"{"type":"open","url":"x","extra":1}"#,
            r#"{"type":"back","view":-1}"#,
            "{\"type\":\"open\",\"url\":\"\u{0}\"",
        ] {
            assert!(parse(bad).is_err(), "should reject {bad:?}");
        }
        let huge = format!(
            r#"{{"type":"open","url":"{}"}}"#,
            "a".repeat(MAX_MESSAGE_BYTES)
        );
        assert!(parse(&huge).unwrap_err().contains("too large"));
        // only the wallpaper and the parts of a file may be big, and not without limit
        let part = |n: usize| {
            let data = "a".repeat(n);
            format!(
                r#"{{"type":"save-part","id":1,"name":"a.jpg","first":true,"last":true,"data":"{data}"}}"#
            )
        };
        assert!(parse(&part(960 * 1024)).is_ok());
        assert!(
            parse(&part(MAX_PART_MESSAGE_BYTES))
                .unwrap_err()
                .contains("too large")
        );
        let wp = |n: usize| format!(r#"{{"type":"set-wallpaper","data":"{}"}}"#, "a".repeat(n));
        assert!(parse(&wp(MAX_MESSAGE_BYTES * 4)).is_ok());
        assert!(
            parse(&wp(MAX_WALLPAPER_MESSAGE_BYTES))
                .unwrap_err()
                .contains("too large")
        );
    }

    #[test]
    fn unicode_and_long_titles_survive_round_trip() {
        let title = "Звёзды 🌌 ".repeat(500) + "\u{2028}end";
        let json = to_json(&ToUi::Title {
            view: 1,
            title: title.clone(),
        });
        let back: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(back["title"], title);
        assert_eq!(back["type"], "title");
    }

    #[test]
    fn engine_events_map_to_ui_messages() {
        let e = Event::NewWindowRequested {
            opener: 2,
            url: "https://a".into(),
            kind: NewWindowKind::BackgroundTab,
            user_gesture: true,
        };
        assert_eq!(
            event_to_ui(&e),
            Some(ToUi::NewWindow {
                opener: 2,
                url: "https://a".into(),
                background: true,
                user_gesture: true
            })
        );
        assert_eq!(
            event_to_ui(&Event::AudioChanged {
                view: 1,
                playing: true
            }),
            None
        );
    }

    /// Every message the UI source sends must be accepted by `FromUi`: known type, known field
    /// names. (A dash/underscore mix-up once silently broke find-in-page.)
    #[test]
    fn ui_messages_match_the_bridge_contract() {
        let ui = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ui");
        let mut checked = 0;
        for entry in std::fs::read_dir(&ui).unwrap().filter_map(Result::ok) {
            let path = entry.path();
            let name = path.file_name().unwrap().to_string_lossy().to_string();
            if path.extension().and_then(|e| e.to_str()) != Some("js")
                || name == "fixtures.js"
                || name == "selftest.js"
            {
                continue;
            }
            let src = std::fs::read_to_string(&path).unwrap();
            for (ty, keys) in sent_messages(&src) {
                checked += 1;
                let bare = format!(r#"{{"type":"{ty}"}}"#);
                if let Err(e) = parse(&bare) {
                    assert!(
                        !e.contains("unknown variant"),
                        "{name}: unknown message type '{ty}'"
                    );
                }
                for key in keys {
                    let msg = format!(r#"{{"type":"{ty}","{key}":null}}"#);
                    if let Err(e) = parse(&msg) {
                        assert!(
                            !e.contains("unknown field"),
                            "{name}: message '{ty}' sends field '{key}' that Rust does not accept ({e})"
                        );
                    }
                }
            }
        }
        assert!(
            checked > 20,
            "expected to find UI messages, found {checked}"
        );
    }

    /// Finds `{ type: 'x', a, b: 1 }` objects passed to `odysseyBridge(JSON.stringify(` or `send(`.
    fn sent_messages(src: &str) -> Vec<(String, Vec<String>)> {
        let bytes = src.as_bytes();
        let mut out = Vec::new();
        let mut from = 0;
        while let Some(rel) = src[from..].find("type: '") {
            let at = from + rel;
            from = at + 7;
            let end_ty = match src[from..].find('\'') {
                Some(e) => from + e,
                None => break,
            };
            let ty = src[from..end_ty].to_string();
            // Walk back to the unmatched `{`.
            let mut depth = 0i32;
            let mut start = None;
            for i in (0..at).rev() {
                match bytes[i] {
                    b'}' => depth += 1,
                    b'{' if depth == 0 => {
                        start = Some(i);
                        break;
                    }
                    b'{' => depth -= 1,
                    _ => {}
                }
            }
            let Some(start) = start else { continue };
            let before = &src[start.saturating_sub(40)..start];
            if !(before.contains("JSON.stringify(") || before.trim_end().ends_with("send(")) {
                continue;
            }
            // Walk forward to the matching `}` collecting top-level keys.
            let mut depth = 0i32;
            let mut keys = Vec::new();
            let mut token = String::new();
            let mut quote: Option<u8> = None;
            let mut expecting_key = true;
            for &b in &bytes[start + 1..] {
                if let Some(q) = quote {
                    if b == q {
                        quote = None;
                        if depth == 0 && expecting_key && q != b'`' {
                            // quoted key such as 'match-case'
                        }
                    } else if depth == 0 && expecting_key {
                        token.push(b as char);
                    }
                    continue;
                }
                match b {
                    b'\'' | b'"' | b'`' => quote = Some(b),
                    b'{' | b'(' | b'[' => depth += 1,
                    b'}' | b')' | b']' => {
                        if depth == 0 {
                            let t = token.trim().to_string();
                            if expecting_key && !t.is_empty() {
                                keys.push(t);
                            }
                            break;
                        }
                        depth -= 1;
                    }
                    b':' if depth == 0 && expecting_key => {
                        keys.push(token.trim().to_string());
                        token.clear();
                        expecting_key = false;
                    }
                    b',' if depth == 0 => {
                        let t = token.trim().to_string();
                        if expecting_key && !t.is_empty() {
                            keys.push(t); // shorthand `{ id }`
                        }
                        token.clear();
                        expecting_key = true;
                    }
                    _ if depth == 0 && expecting_key => token.push(b as char),
                    _ => {}
                }
            }
            keys.retain(|k| k != "type" && !k.is_empty());
            out.push((ty, keys));
        }
        out
    }
}
