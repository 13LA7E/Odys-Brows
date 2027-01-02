//! SQLite history store with visits, branch links and day grouping (P4-02).
//!
//! Stores visited pages, Trail branches (opener links), and "came back" flags.
//! Private windows must never record visits here (EDGE_CASES §6).

mod shared;
pub use shared::Shared;

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Visit {
    pub id: i64,
    pub url: String,
    pub title: String,
    pub host: String,
    pub timestamp: i64,
    pub opener_id: Option<i64>,
    pub came_back: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DayGroup {
    pub label: String,       // "Today", "Yesterday", or "2026-11-18"
    pub day_start_secs: i64, // Local or UTC day boundary in unix seconds
    pub visits: Vec<Visit>,
}

#[derive(Debug)]
pub enum HistoryError {
    Sqlite(rusqlite::Error),
    Io(std::io::Error),
}

impl std::fmt::Display for HistoryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            HistoryError::Sqlite(e) => write!(f, "SQLite error: {e}"),
            HistoryError::Io(e) => write!(f, "I/O error: {e}"),
        }
    }
}

impl std::error::Error for HistoryError {}

impl From<rusqlite::Error> for HistoryError {
    fn from(e: rusqlite::Error) -> Self {
        HistoryError::Sqlite(e)
    }
}

impl From<std::io::Error> for HistoryError {
    fn from(e: std::io::Error) -> Self {
        HistoryError::Io(e)
    }
}

#[derive(Clone)]
pub struct HistoryStore {
    conn: Arc<Mutex<Connection>>,
}

impl std::fmt::Debug for HistoryStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HistoryStore").finish()
    }
}

fn current_timestamp() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn extract_host(url: &str) -> String {
    let s = url.trim();
    let rest = if let Some(stripped) = s.strip_prefix("https://") {
        stripped
    } else if let Some(stripped) = s.strip_prefix("http://") {
        stripped
    } else if let Some(stripped) = s.strip_prefix("constellations://") {
        stripped
    } else {
        s
    };
    rest.split(['/', ':', '?', '#'])
        .next()
        .unwrap_or(url)
        .to_lowercase()
}

/// The bookmarks in a Firefox `places.sqlite`: address, title and folder name. Read only and
/// without its locks, so it works while Firefox runs (what it added last may be missing).
pub fn firefox_bookmarks(file: &Path) -> Result<Vec<(String, String, String)>, HistoryError> {
    use rusqlite::OpenFlags;
    let path = file.to_string_lossy().replace('\\', "/");
    let mut address = String::from(if path.starts_with('/') {
        "file:"
    } else {
        "file:/"
    });
    for c in path.chars() {
        match c {
            '%' => address.push_str("%25"),
            '?' => address.push_str("%3f"),
            '#' => address.push_str("%23"),
            c => address.push(c),
        }
    }
    address.push_str("?immutable=1");
    let conn = Connection::open_with_flags(
        address,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI,
    )?;
    // Tags are kept as folders too, under a root of their own. The roots have fixed ids.
    let mut rows = conn.prepare(
        "SELECT p.url, IFNULL(b.title, ''),
                CASE WHEN f.guid LIKE '%\\_\\_\\_\\_' ESCAPE '\\' THEN '' ELSE IFNULL(f.title, '') END
         FROM moz_bookmarks b
         JOIN moz_places p ON p.id = b.fk
         JOIN moz_bookmarks f ON f.id = b.parent
         LEFT JOIN moz_bookmarks g ON g.id = f.parent
         WHERE b.type = 1 AND p.url LIKE 'http%' AND IFNULL(g.guid, '') <> 'tags________'
         ORDER BY b.parent, b.position",
    )?;
    let found = rows
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<Result<_, _>>()?;
    Ok(found)
}

impl HistoryStore {
    /// Open or create SQLite history database file at `path`.
    pub fn open(path: &Path) -> Result<Self, HistoryError> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(path)?;
        Self::init(conn)
    }

    /// In-memory store (for testing or ephemeral use).
    pub fn open_in_memory() -> Result<Self, HistoryError> {
        let conn = Connection::open_in_memory()?;
        Self::init(conn)
    }

    fn init(conn: Connection) -> Result<Self, HistoryError> {
        // WAL mode for performance and concurrent read safety
        let _ = conn.pragma_update(None, "journal_mode", "WAL");
        let _ = conn.pragma_update(None, "synchronous", "NORMAL");
        // What is deleted is overwritten, not only marked as free.
        let _ = conn.pragma_update(None, "secure_delete", true);

        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS visits (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                url TEXT NOT NULL,
                title TEXT NOT NULL,
                host TEXT NOT NULL,
                timestamp INTEGER NOT NULL,
                opener_id INTEGER,
                came_back INTEGER NOT NULL DEFAULT 0
            );
            CREATE INDEX IF NOT EXISTS idx_visits_timestamp ON visits(timestamp DESC);
            CREATE INDEX IF NOT EXISTS idx_visits_url ON visits(url);
            CREATE INDEX IF NOT EXISTS idx_visits_opener ON visits(opener_id);
            ",
        )?;

        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    /// Record a visit.
    ///
    /// If this URL was previously visited, mark this visit as `came_back = true`
    /// (draws a brighter star in the Trail / History side panel, DESIGN.md §9).
    pub fn record(
        &self,
        url: &str,
        title: &str,
        opener_id: Option<i64>,
    ) -> Result<i64, HistoryError> {
        let conn = self.conn.lock().unwrap();
        let host = extract_host(url);
        let safe_title = if title.trim().is_empty() {
            &host
        } else {
            title.trim()
        };
        let now = current_timestamp();

        // Check if previously visited
        let prev_count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM visits WHERE url = ?1",
            params![url],
            |row| row.get(0),
        )?;
        let came_back = prev_count > 0;

        conn.execute(
            "INSERT INTO visits (url, title, host, timestamp, opener_id, came_back)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![url, safe_title, host, now, opener_id, came_back as i32],
        )?;

        let id = conn.last_insert_rowid();
        Ok(id)
    }

    /// Query visits within a day range [start_timestamp, end_timestamp).
    pub fn query_range(&self, start: i64, end: i64) -> Result<Vec<Visit>, HistoryError> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, url, title, host, timestamp, opener_id, came_back
             FROM visits
             WHERE timestamp >= ?1 AND timestamp < ?2
             ORDER BY timestamp DESC, id DESC",
        )?;

        let rows = stmt.query_map(params![start, end], |row| {
            Ok(Visit {
                id: row.get(0)?,
                url: row.get(1)?,
                title: row.get(2)?,
                host: row.get(3)?,
                timestamp: row.get(4)?,
                opener_id: row.get(5)?,
                came_back: row.get::<_, i32>(6)? != 0,
            })
        })?;

        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    /// Query recent visits up to `limit`.
    pub fn query_recent(&self, limit: usize) -> Result<Vec<Visit>, HistoryError> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, url, title, host, timestamp, opener_id, came_back
             FROM visits
             ORDER BY timestamp DESC, id DESC
             LIMIT ?1",
        )?;

        let rows = stmt.query_map(params![limit as i64], |row| {
            Ok(Visit {
                id: row.get(0)?,
                url: row.get(1)?,
                title: row.get(2)?,
                host: row.get(3)?,
                timestamp: row.get(4)?,
                opener_id: row.get(5)?,
                came_back: row.get::<_, i32>(6)? != 0,
            })
        })?;

        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    /// Up to `limit` visits, the last first, that are older than the one with this time and id.
    pub fn older_than(
        &self,
        place: Option<(i64, i64)>,
        limit: usize,
    ) -> Result<Vec<Visit>, HistoryError> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare_cached(
            "SELECT id, url, title, host, timestamp, opener_id, came_back
             FROM visits
             WHERE timestamp <= ?1 AND (timestamp < ?1 OR id < ?2)
             ORDER BY timestamp DESC, id DESC
             LIMIT ?3",
        )?;
        let (time, id) = place.unwrap_or((i64::MAX, i64::MAX));
        let rows = stmt.query_map(params![time, id, limit as i64], |row| {
            Ok(Visit {
                id: row.get(0)?,
                url: row.get(1)?,
                title: row.get(2)?,
                host: row.get(3)?,
                timestamp: row.get(4)?,
                opener_id: row.get(5)?,
                came_back: row.get::<_, i32>(6)? != 0,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Search visits by title, URL or host (case-insensitive substring match).
    pub fn search(&self, query: &str) -> Result<Vec<Visit>, HistoryError> {
        let conn = self.conn.lock().unwrap();
        let pattern = format!("%{}%", query.trim().to_lowercase());
        let mut stmt = conn.prepare(
            "SELECT id, url, title, host, timestamp, opener_id, came_back
             FROM visits
             WHERE LOWER(title) LIKE ?1 OR LOWER(url) LIKE ?1 OR LOWER(host) LIKE ?1
             ORDER BY timestamp DESC, id DESC
             LIMIT 100",
        )?;

        let rows = stmt.query_map(params![pattern], |row| {
            Ok(Visit {
                id: row.get(0)?,
                url: row.get(1)?,
                title: row.get(2)?,
                host: row.get(3)?,
                timestamp: row.get(4)?,
                opener_id: row.get(5)?,
                came_back: row.get::<_, i32>(6)? != 0,
            })
        })?;

        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    /// Update title of a recorded visit (e.g. when page title loads after navigation).
    pub fn update_title(&self, id: i64, title: &str) -> Result<(), HistoryError> {
        let trimmed = title.trim();
        if trimmed.is_empty() {
            return Ok(());
        }
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE visits SET title = ?1 WHERE id = ?2",
            params![trimmed, id],
        )?;
        Ok(())
    }

    /// Query visits grouped into day sections ("Today", "Yesterday", or formatted dates).
    pub fn query_day_groups(&self) -> Result<Vec<DayGroup>, HistoryError> {
        let visits = self.query_recent(500)?;
        Ok(Self::group_visits(visits))
    }

    /// Group any slice or vector of visits into day sections.
    pub fn group_visits(visits: Vec<Visit>) -> Vec<DayGroup> {
        if visits.is_empty() {
            return Vec::new();
        }

        let now = current_timestamp();
        // Day length in seconds
        const DAY_SECS: i64 = 86400;
        let today_start = (now / DAY_SECS) * DAY_SECS;
        let yesterday_start = today_start - DAY_SECS;

        let mut groups: Vec<DayGroup> = Vec::new();

        for v in visits {
            let day_start = (v.timestamp / DAY_SECS) * DAY_SECS;
            let label = if day_start >= today_start {
                "Today".to_string()
            } else if day_start >= yesterday_start {
                "Yesterday".to_string()
            } else {
                format_day_label(day_start)
            };

            if let Some(last) = groups.last_mut().filter(|g| g.day_start_secs == day_start) {
                last.visits.push(v);
                continue;
            }

            groups.push(DayGroup {
                label,
                day_start_secs: day_start,
                visits: vec![v],
            });
        }

        groups
    }

    /// Forget / remove one visit. Re-parents any children to grandparent so branches don't orphan.
    pub fn forget(&self, id: i64) -> Result<(), HistoryError> {
        let conn = self.conn.lock().unwrap();

        // Find parent of the visit to be removed
        // A root visit has a NULL opener_id: read it as Option<i64> inside the row, or the
        // whole forget fails on every top-level visit.
        let parent_opener: Option<i64> = conn
            .query_row(
                "SELECT opener_id FROM visits WHERE id = ?1",
                params![id],
                |row| row.get::<_, Option<i64>>(0),
            )
            .optional()?
            .flatten();

        // Re-attach children
        conn.execute(
            "UPDATE visits SET opener_id = ?1 WHERE opener_id = ?2",
            params![parent_opener, id],
        )?;

        // Delete the visit
        conn.execute("DELETE FROM visits WHERE id = ?1", params![id])?;
        Self::empty_journal(&conn);

        Ok(())
    }

    /// Clear all visits within one day boundary [day_start_secs, day_start_secs + 86400).
    pub fn clear_day(&self, day_start_secs: i64) -> Result<(), HistoryError> {
        let conn = self.conn.lock().unwrap();
        const DAY_SECS: i64 = 86400;
        conn.execute(
            "DELETE FROM visits WHERE timestamp >= ?1 AND timestamp < ?2",
            params![day_start_secs, day_start_secs + DAY_SECS],
        )?;
        Self::empty_journal(&conn);
        Ok(())
    }

    /// Deleted visits also stand in the journal until it is written over: do that now.
    fn empty_journal(conn: &Connection) {
        let _ = conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()));
    }

    /// Forget every visit to one host. Visits opened from it stay, as visits of their own.
    pub fn forget_host(&self, host: &str) -> Result<usize, HistoryError> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        tx.execute(
            "UPDATE visits SET opener_id = NULL WHERE opener_id IN (SELECT id FROM visits WHERE host = ?1)",
            params![host],
        )?;
        let gone = tx.execute("DELETE FROM visits WHERE host = ?1", params![host])?;
        tx.commit()?;
        Self::empty_journal(&conn);
        Ok(gone)
    }

    /// Forget every visit to a whole site: its host and all below it.
    pub fn forget_site(&self, site: &str) -> Result<usize, HistoryError> {
        let hosts: Vec<String> = {
            let conn = self.conn.lock().unwrap();
            let mut all = conn.prepare("SELECT DISTINCT host FROM visits")?;
            let hosts = all.query_map([], |r| r.get::<_, String>(0))?;
            hosts.filter_map(Result::ok).collect()
        };
        let mut gone = 0;
        for host in hosts.iter().filter(|h| belongs_to(h, site)) {
            gone += self.forget_host(host)?;
        }
        Ok(gone)
    }

    /// Clear all history.
    pub fn clear_all(&self) -> Result<(), HistoryError> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM visits", [])?;
        Self::empty_journal(&conn);
        Ok(())
    }
}

/// Whether `host` is `site` or below it.
pub fn belongs_to(host: &str, site: &str) -> bool {
    host.strip_suffix(site)
        .is_some_and(|rest| rest.is_empty() || rest.ends_with('.'))
}

/// The host of an address, without its port.
fn host_in(url: &str) -> &str {
    let rest = url.split_once("://").map_or("", |(_, r)| r);
    let place = rest.split(['/', '?', '#']).next().unwrap_or("");
    let place = place.rsplit('@').next().unwrap_or("");
    match place.rsplit_once(':') {
        Some((host, port)) if port.bytes().all(|b| b.is_ascii_digit()) => host,
        _ => place,
    }
}

/// Takes `sites` out of the history and icons that Chromium keeps for itself (`History` and
/// `Favicons` in `folder`), while it is not running. Its tables change over time: what isn't there
/// is left out.
pub fn forget_in_chromium(folder: &Path, sites: &[String]) -> Result<usize, HistoryError> {
    let ours = |url: &str| sites.iter().any(|s| belongs_to(host_in(url), s));
    let mut gone = 0;
    // The table with addresses, its key, and then what hangs on that key.
    let ids = |conn: &Connection, sql: &str| -> Vec<i64> {
        let Ok(mut all) = conn.prepare(sql) else {
            return Vec::new();
        };
        let rows = all.query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1).unwrap_or_default(),
            ))
        });
        let rows = rows.into_iter().flatten().filter_map(Result::ok);
        rows.filter(|(_, url)| ours(url))
            .map(|(id, _)| id)
            .collect()
    };
    let history = folder.join("History");
    if history.is_file() {
        let mut conn = Connection::open(&history)?;
        conn.pragma_update(None, "secure_delete", true)?;
        let urls = ids(&conn, "SELECT id, url FROM urls");
        let links = ids(&conn, "SELECT id, top_level_url FROM visited_links");
        let frames = ids(&conn, "SELECT id, frame_url FROM visited_links");
        let chains = ids(&conn, "SELECT id, url FROM downloads_url_chains");
        let tabs = ids(&conn, "SELECT id, tab_url FROM downloads");
        let tx = conn.transaction()?;
        for id in &urls {
            for sql in [
                "DELETE FROM content_annotations WHERE visit_id IN (SELECT id FROM visits WHERE url = ?1)",
                "DELETE FROM context_annotations WHERE visit_id IN (SELECT id FROM visits WHERE url = ?1)",
                "DELETE FROM clusters_and_visits WHERE visit_id IN (SELECT id FROM visits WHERE url = ?1)",
                "DELETE FROM visit_source WHERE id IN (SELECT id FROM visits WHERE url = ?1)",
                "DELETE FROM segment_usage WHERE segment_id IN (SELECT id FROM segments WHERE url_id = ?1)",
                "DELETE FROM segments WHERE url_id = ?1",
                "DELETE FROM keyword_search_terms WHERE url_id = ?1",
                "DELETE FROM visited_links WHERE link_url_id = ?1",
                "DELETE FROM visits WHERE url = ?1",
            ] {
                let _ = tx.execute(sql, params![id]);
            }
            gone += tx.execute("DELETE FROM urls WHERE id = ?1", params![id])?;
        }
        for id in links.iter().chain(&frames) {
            tx.execute("DELETE FROM visited_links WHERE id = ?1", params![id])?;
        }
        for id in chains.iter().chain(&tabs) {
            for sql in [
                "DELETE FROM downloads_url_chains WHERE id = ?1",
                "DELETE FROM downloads_slices WHERE download_id = ?1",
                "DELETE FROM downloads WHERE id = ?1",
            ] {
                let _ = tx.execute(sql, params![id]);
            }
        }
        tx.commit()?;
        conn.execute("VACUUM", [])?;
    }
    let icons = folder.join("Favicons");
    if icons.is_file() {
        let mut conn = Connection::open(&icons)?;
        conn.pragma_update(None, "secure_delete", true)?;
        let pages = ids(&conn, "SELECT id, page_url FROM icon_mapping");
        let own = ids(&conn, "SELECT id, url FROM favicons");
        let tx = conn.transaction()?;
        for id in &pages {
            gone += tx.execute("DELETE FROM icon_mapping WHERE id = ?1", params![id])?;
        }
        for id in &own {
            tx.execute("DELETE FROM icon_mapping WHERE icon_id = ?1", params![id])?;
            tx.execute("DELETE FROM favicons WHERE id = ?1", params![id])?;
        }
        // Icons no page uses any more.
        tx.execute(
            "DELETE FROM favicons WHERE id NOT IN (SELECT icon_id FROM icon_mapping)",
            [],
        )?;
        tx.execute(
            "DELETE FROM favicon_bitmaps WHERE icon_id NOT IN (SELECT id FROM favicons)",
            [],
        )?;
        tx.commit()?;
        conn.execute("VACUUM", [])?;
    }
    Ok(gone)
}

/// Empties the list of downloads that Chromium keeps for itself in `folder`, while it is not running.
pub fn forget_downloads_in_chromium(folder: &Path) -> Result<(), HistoryError> {
    let file = folder.join("History");
    if !file.is_file() {
        return Ok(());
    }
    let conn = Connection::open(&file)?;
    conn.pragma_update(None, "secure_delete", true)?;
    for table in [
        "downloads_url_chains",
        "downloads_slices",
        "downloads_reroute_info",
        "downloads",
    ] {
        // Its tables change over time: what isn't there is left out.
        match conn.execute(&format!("DELETE FROM {table}"), []) {
            Err(e) if !e.to_string().contains("no such table") => return Err(e.into()),
            _ => {}
        }
    }
    Ok(())
}

fn format_day_label(secs: i64) -> String {
    let days = secs / 86400;
    let years = 1970 + days / 365;
    let day_of_year = days % 365;
    let month = (day_of_year / 30) + 1;
    let day = (day_of_year % 30) + 1;
    format!("{years:04}-{month:02}-{day:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_site_is_its_host_and_all_below() {
        for (host, yes) in [
            ("shop.org", true),
            ("www.shop.org", true),
            ("myshop.org", false),
            ("shop.org.evil.com", false),
            ("", false),
        ] {
            assert_eq!(belongs_to(host, "shop.org"), yes, "{host}");
        }
        assert_eq!(
            host_in("https://me@www.shop.org:8080/a?b=c.org"),
            "www.shop.org"
        );
        let h = HistoryStore::open_in_memory().unwrap();
        for url in [
            "https://shop.org/a",
            "https://my.shop.org/b",
            "https://myshop.org/c",
        ] {
            h.record(url, "", None).unwrap();
        }
        assert_eq!(h.forget_site("shop.org").unwrap(), 2);
        let left = h.query_recent(9).unwrap();
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].url, "https://myshop.org/c");
    }

    #[test]
    fn a_site_leaves_no_trace_in_the_files() {
        let dir = std::env::temp_dir().join(format!("forget-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // Our own.
        let h = HistoryStore::open(&dir.join("history.db")).unwrap();
        h.record("https://www.secret-shop.org/x", "", None).unwrap();
        h.record("https://other.org/", "", None).unwrap();
        h.forget_site("secret-shop.org").unwrap();
        // Chromium's, with the tables that matter here; others are missing on purpose.
        let c = Connection::open(dir.join("History")).unwrap();
        c.execute_batch(
            "CREATE TABLE urls(id INTEGER PRIMARY KEY, url TEXT);
             CREATE TABLE visits(id INTEGER PRIMARY KEY, url INTEGER);
             CREATE TABLE keyword_search_terms(url_id INTEGER, term TEXT);
             INSERT INTO urls VALUES(1,'https://secret-shop.org/a'),(2,'https://other.org/');
             INSERT INTO visits VALUES(5,1),(6,2);
             INSERT INTO keyword_search_terms VALUES(1,'secret-shop.org things');",
        )
        .unwrap();
        drop(c);
        let c = Connection::open(dir.join("Favicons")).unwrap();
        c.execute_batch(
            "CREATE TABLE icon_mapping(id INTEGER PRIMARY KEY, page_url TEXT, icon_id INTEGER);
             CREATE TABLE favicons(id INTEGER PRIMARY KEY, url TEXT);
             CREATE TABLE favicon_bitmaps(id INTEGER PRIMARY KEY, icon_id INTEGER);
             INSERT INTO icon_mapping VALUES(1,'https://secret-shop.org/a',1),(2,'https://other.org/',2);
             INSERT INTO favicons VALUES(1,'https://cdn.net/1.ico'),(2,'https://other.org/2.ico');
             INSERT INTO favicon_bitmaps VALUES(1,1),(2,2);",
        )
        .unwrap();
        drop(c);
        assert_eq!(
            forget_in_chromium(&dir, &["secret-shop.org".into()]).unwrap(),
            2
        );
        let c = Connection::open(dir.join("Favicons")).unwrap();
        let left: i64 = c
            .query_row("SELECT count(*) FROM favicon_bitmaps", [], |r| r.get(0))
            .unwrap();
        assert_eq!(left, 1);
        drop(c);
        for file in std::fs::read_dir(&dir).unwrap().flatten() {
            let data = std::fs::read(file.path()).unwrap();
            let named = data.windows(11).any(|w| w == b"secret-shop");
            assert!(!named, "{:?}", file.path());
        }
        assert_eq!(h.query_recent(9).unwrap().len(), 1);
        drop(h);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn forgetting_a_host_leaves_the_others_and_what_was_opened_from_it() {
        let h = HistoryStore::open_in_memory().unwrap();
        let a = h.record("https://a.test/1", "A", None).unwrap();
        h.record("https://b.test/", "B", Some(a)).unwrap();
        h.record("https://a.test/2", "A2", None).unwrap();
        h.record("https://sub.a.test/", "S", None).unwrap();
        assert_eq!(h.forget_host("a.test").unwrap(), 2);
        let left = h.query_recent(10).unwrap();
        assert_eq!(left.len(), 2);
        assert!(left.iter().all(|v| v.opener_id.is_none()));
        assert!(!left.iter().any(|v| v.url.contains("//a.test")));
    }

    #[test]
    fn record_and_query_recent() {
        let store = HistoryStore::open_in_memory().unwrap();
        let id1 = store
            .record("https://example.com/page1", "Page 1", None)
            .unwrap();
        let id2 = store
            .record("https://example.com/page2", "Page 2", Some(id1))
            .unwrap();

        let recent = store.query_recent(10).unwrap();
        assert_eq!(recent.len(), 2);
        assert_eq!(recent[0].id, id2);
        assert_eq!(recent[0].opener_id, Some(id1));
        assert!(!recent[0].came_back);
        assert_eq!(recent[1].id, id1);
        assert!(!recent[1].came_back);
    }

    #[test]
    fn detects_came_back_on_revisit() {
        let store = HistoryStore::open_in_memory().unwrap();
        let _id1 = store
            .record("https://example.com/star", "Star essay", None)
            .unwrap();
        let id2 = store
            .record("https://example.com/other", "Other", None)
            .unwrap();
        let id3 = store
            .record("https://example.com/star", "Star essay", Some(id2))
            .unwrap();

        let v3 = store.query_recent(1).unwrap().into_iter().next().unwrap();
        assert_eq!(v3.id, id3);
        assert!(v3.came_back, "Re-visited URL must have came_back = true");
    }

    #[test]
    fn going_back_in_steps_meets_every_visit_once() {
        let store = HistoryStore::open_in_memory().unwrap();
        // All within a second or two, so times alone do not tell them apart.
        let mut all: Vec<_> = (0..25)
            .map(|n| store.record(&format!("https://example.org/{n}"), "", None))
            .map(Result::unwrap)
            .collect();
        all.reverse();
        let (mut met, mut place) = (Vec::new(), None);
        loop {
            let some = store.older_than(place, 4).unwrap();
            let Some(last) = some.last() else { break };
            place = Some((last.timestamp, last.id));
            met.extend(some.iter().map(|visit| visit.id));
        }
        assert_eq!(met, all);
    }

    #[test]
    fn search_case_insensitive() {
        let store = HistoryStore::open_in_memory().unwrap();
        store
            .record("https://northstar.example/essay", "Reading the sky", None)
            .unwrap();
        store
            .record("https://tides.example/table", "Tide tables 2026", None)
            .unwrap();

        let s1 = store.search("reading").unwrap();
        assert_eq!(s1.len(), 1);
        assert_eq!(s1[0].title, "Reading the sky");

        let s2 = store.search("NORTHSTAR").unwrap();
        assert_eq!(s2.len(), 1);
        assert_eq!(s2[0].host, "northstar.example");

        let s3 = store.search("nonexistent").unwrap();
        assert!(s3.is_empty());
    }

    #[test]
    fn forget_reparents_branches() {
        let store = HistoryStore::open_in_memory().unwrap();
        let id1 = store.record("https://a.com", "A", None).unwrap();
        let id2 = store.record("https://b.com", "B", Some(id1)).unwrap();
        let id3 = store.record("https://c.com", "C", Some(id2)).unwrap();

        // Forget middle node id2 (B)
        store.forget(id2).unwrap();

        let recent = store.query_recent(10).unwrap();
        assert_eq!(recent.len(), 2);

        let c = recent.iter().find(|v| v.id == id3).unwrap();
        assert_eq!(
            c.opener_id,
            Some(id1),
            "Child should re-attach to grandparent"
        );
    }

    #[test]
    fn forgetting_a_root_visit_works_and_reparents_children() {
        let store = HistoryStore::open_in_memory().unwrap();
        let root = store.record("https://root.example", "Root", None).unwrap();
        let child = store
            .record("https://child.example", "Child", Some(root))
            .unwrap();
        store.forget(root).unwrap();
        let left = store.query_recent(10).unwrap();
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].id, child);
        assert_eq!(left[0].opener_id, None);
    }

    #[test]
    fn query_day_groups_and_clear_day() {
        let store = HistoryStore::open_in_memory().unwrap();
        let _id1 = store.record("https://today.com", "Today", None).unwrap();

        let groups = store.query_day_groups().unwrap();
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].label, "Today");
        assert_eq!(groups[0].visits.len(), 1);

        let day_start = groups[0].day_start_secs;
        store.clear_day(day_start).unwrap();

        let after = store.query_recent(10).unwrap();
        assert!(after.is_empty(), "Cleared day should remove its visits");
    }

    #[test]
    fn clear_all_clears_database() {
        let store = HistoryStore::open_in_memory().unwrap();
        store.record("https://a.com", "A", None).unwrap();
        store.record("https://b.com", "B", None).unwrap();

        assert_eq!(store.query_recent(10).unwrap().len(), 2);
        store.clear_all().unwrap();
        assert!(store.query_recent(10).unwrap().is_empty());
    }

    #[test]
    fn update_title_updates_recorded_visit() {
        let store = HistoryStore::open_in_memory().unwrap();
        let id = store
            .record("https://example.com", "example.com", None)
            .unwrap();
        store.update_title(id, "Real Example Title").unwrap();

        let visits = store.query_recent(1).unwrap();
        assert_eq!(visits[0].title, "Real Example Title");
    }

    #[test]
    fn firefox_bookmarks_are_read_without_tags_and_root_names() {
        let file = std::env::temp_dir().join(format!("ody #places-{}.sqlite", std::process::id()));
        let _ = std::fs::remove_file(&file);
        let c = Connection::open(&file).unwrap();
        c.execute_batch(
            "CREATE TABLE moz_places (id INTEGER PRIMARY KEY, url TEXT);
             CREATE TABLE moz_bookmarks (id INTEGER PRIMARY KEY, type INTEGER, fk INTEGER,
                parent INTEGER, position INTEGER, title TEXT, guid TEXT);
             INSERT INTO moz_places VALUES (1,'https://a.org/'),(2,'https://b.org/'),(3,'place:x');
             INSERT INTO moz_bookmarks VALUES
                (1,2,NULL,0,0,'','root________'), (2,2,NULL,1,0,'menu','menu________'),
                (3,2,NULL,1,1,'tags','tags________'), (4,2,NULL,2,0,'Work','abcdefghijkl'),
                (5,2,NULL,3,0,'a tag','bbcdefghijkl'), (6,1,1,2,1,'A','c'), (7,1,2,4,0,NULL,'d'),
                (8,1,1,5,0,NULL,'e'), (9,1,3,2,2,'Recent','f');",
        )
        .unwrap();
        drop(c);
        let row = |a: &str, b: &str, c: &str| (a.to_string(), b.to_string(), c.to_string());
        assert_eq!(
            firefox_bookmarks(&file).unwrap(),
            [
                row("https://a.org/", "A", ""),
                row("https://b.org/", "", "Work")
            ]
        );
        let _ = std::fs::remove_file(file);
    }
}
