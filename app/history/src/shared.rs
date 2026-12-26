//! Visits on several devices (M-03c). While a device is paired, triggers note every change of `visits` in a table of
//! their own, whoever makes it. A visit is known by a random number; of a forgotten one only that number is kept, not
//! its address. The phone's half is `Visits.kt`.
//!
//! One visit can have several numbers: devices that were paired before, and are again, each number anew what both have.
//! The same address in the same second is the same visit; its numbers live and go together.

use crate::{HistoryError, HistoryStore, extract_host};
use rusqlite::{Connection, OptionalExtension, params};

const DAY: i64 = 86_400;
/// Older visits are not sent.
const RECENT: i64 = 90 * DAY;
/// More are not taken from other devices: one that is not itself any more must not fill the disk.
const MOST: i64 = 200_000;
/// So long a device can be away and still hears what was forgotten.
const REMEMBERED: i64 = 365 * DAY;

/// A visit as devices tell each other. `page`: address and title; none if it was forgotten. Times in milliseconds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shared {
    pub id: String,
    pub changed: i64,
    pub time: i64,
    pub page: Option<(String, String)>,
}

const NOW: &str = "CAST((julianday('now') - 2440587.5) * 86400000 AS INTEGER)";

fn tables() -> String {
    // `seq` numbers the changes: a changed line is written anew and gets the next number, and none is given twice.
    let line = "INSERT OR REPLACE INTO shared (id, visit, time, changed, via, gone)";
    let quiet = "(SELECT value FROM shared_state WHERE name = 'quiet') IS NULL";
    format!(
        "CREATE TABLE shared (seq INTEGER PRIMARY KEY AUTOINCREMENT, id TEXT NOT NULL UNIQUE, visit INTEGER,
            time INTEGER NOT NULL, changed INTEGER NOT NULL, via TEXT NOT NULL, gone INTEGER NOT NULL);
         CREATE INDEX shared_visit ON shared(visit);
         CREATE TABLE shared_state (name TEXT PRIMARY KEY, value TEXT NOT NULL);
         CREATE TABLE shared_have (peer TEXT PRIMARY KEY, epoch TEXT NOT NULL, upto INTEGER NOT NULL);
         INSERT INTO shared_state VALUES ('epoch', lower(hex(randomblob(12))));
         CREATE TRIGGER shared_new AFTER INSERT ON visits
            WHEN (NEW.url LIKE 'https://%' OR NEW.url LIKE 'http://%') AND {quiet} BEGIN
            {line} VALUES (lower(hex(randomblob(12))), NEW.id, NEW.timestamp * 1000, {NOW}, '', 0); END;
         CREATE TRIGGER shared_title AFTER UPDATE OF title ON visits WHEN NEW.title IS NOT OLD.title AND {quiet} BEGIN
            {line} SELECT id, visit, time, MAX({NOW}, changed + 1), '', 0 FROM shared WHERE visit = NEW.id; END;
         CREATE TRIGGER shared_gone AFTER DELETE ON visits WHEN {quiet} BEGIN
            {line} SELECT id, NULL, 0, MAX({NOW}, changed + 1), '', 1 FROM shared WHERE visit = OLD.id; END;"
    )
}

fn begun(conn: &Connection) -> Result<bool, HistoryError> {
    let sql = "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'shared'";
    Ok(conn.query_row(sql, [], |r| r.get::<_, i64>(0))? > 0)
}

impl HistoryStore {
    /// From now on changes are noted. The visits of the last 90 days count as new to every device.
    pub fn share(&self) -> Result<(), HistoryError> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        let now = crate::current_timestamp();
        if !begun(&tx)? {
            tx.execute_batch(&tables())?;
            tx.execute(
                "INSERT INTO shared (id, visit, time, changed, via, gone)
                 SELECT lower(hex(randomblob(12))), id, timestamp * 1000, timestamp * 1000, '', 0 FROM visits
                 WHERE timestamp >= ?1 AND (url LIKE 'https://%' OR url LIKE 'http://%') ORDER BY timestamp, id",
                params![now - RECENT],
            )?;
        }
        tx.execute("DELETE FROM shared_state WHERE name = 'quiet'", [])?;
        tx.execute(
            "DELETE FROM shared WHERE gone = 1 AND changed < ?1",
            params![(now - REMEMBERED) * 1000],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// There is no device any more: nothing is noted, and what was is gone.
    pub fn unshare(&self) -> Result<(), HistoryError> {
        self.conn.lock().unwrap().execute_batch(
            "DROP TRIGGER IF EXISTS shared_new; DROP TRIGGER IF EXISTS shared_title; DROP TRIGGER IF EXISTS shared_gone;
             DROP TABLE IF EXISTS shared; DROP TABLE IF EXISTS shared_state; DROP TABLE IF EXISTS shared_have;",
        )?;
        Ok(())
    }

    pub fn shared_epoch(&self) -> Result<String, HistoryError> {
        let conn = self.conn.lock().unwrap();
        let sql = "SELECT value FROM shared_state WHERE name = 'epoch'";
        Ok(conn.query_row(sql, [], |r| r.get(0))?)
    }

    pub fn shared_top(&self) -> Result<u64, HistoryError> {
        let conn = self.conn.lock().unwrap();
        let sql = "SELECT seq FROM sqlite_sequence WHERE name = 'shared'";
        let top: Option<i64> = conn.query_row(sql, [], |r| r.get(0)).optional()?;
        Ok(top.unwrap_or(0) as u64)
    }

    /// How far the device was read.
    pub fn shared_have(&self, peer: &str) -> Result<(String, u64), HistoryError> {
        let conn = self.conn.lock().unwrap();
        let sql = "SELECT epoch, upto FROM shared_have WHERE peer = ?1";
        let row = |r: &rusqlite::Row| Ok((r.get(0)?, r.get::<_, i64>(1)? as u64));
        Ok(conn
            .query_row(sql, [peer], row)
            .optional()?
            .unwrap_or_default())
    }

    pub fn shared_forget_devices(&self, but: &[String]) -> Result<(), HistoryError> {
        let conn = self.conn.lock().unwrap();
        let mut all = conn.prepare("SELECT peer FROM shared_have")?;
        let all: Vec<String> = all.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
        for peer in all.iter().filter(|p| !but.contains(p)) {
            conn.execute("DELETE FROM shared_have WHERE peer = ?1", [peer])?;
        }
        Ok(())
    }

    /// Changes after `from`, at most `most`, and the number they go up to. Without those that came from `via` and visits
    /// that are too old by now.
    pub fn shared_since(
        &self,
        from: u64,
        via: &str,
        most: usize,
    ) -> Result<(Vec<Shared>, u64), HistoryError> {
        let old = (crate::current_timestamp() - RECENT) * 1000;
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare_cached(
            "SELECT s.seq, s.id, s.changed, s.time, s.gone, s.via, v.url, v.title
             FROM shared s LEFT JOIN visits v ON v.id = s.visit WHERE s.seq > ?1 ORDER BY s.seq LIMIT ?2",
        )?;
        let mut rows = stmt.query(params![from as i64, most as i64])?;
        let (mut out, mut seen, mut upto) = (Vec::new(), 0, from);
        while let Some(r) = rows.next()? {
            seen += 1;
            upto = r.get::<_, i64>(0)? as u64;
            let (time, gone): (i64, bool) = (r.get(3)?, r.get(4)?);
            let page = r.get::<_, Option<String>>(6)?.zip(r.get(7)?);
            if r.get::<_, String>(5)? == via || (!gone && (time < old || page.is_none())) {
                continue;
            }
            out.push(Shared {
                id: r.get(1)?,
                changed: r.get(2)?,
                time,
                page,
            });
        }
        drop(rows);
        drop(stmt);
        drop(conn);
        if seen < most {
            upto = upto.max(self.shared_top()?);
        }
        Ok((out, upto))
    }

    /// Writes down what a device told, and how far that goes. A forgotten visit never comes back; of two titles the
    /// later one stays. True: something is different now.
    pub fn shared_take(
        &self,
        peer: &str,
        epoch: &str,
        upto: u64,
        items: &[Shared],
    ) -> Result<bool, HistoryError> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        let (mut new, mut forgot) = (false, false);
        tx.execute(
            "INSERT OR REPLACE INTO shared_state VALUES ('quiet', '1')",
            [],
        )?;
        let count = "SELECT COUNT(*) FROM shared";
        let mut room = MOST - tx.query_row(count, [], |r| r.get::<_, i64>(0))?;
        for i in items {
            type Row = (Option<i64>, i64, bool, i64);
            let there: Option<Row> = tx
                .prepare_cached("SELECT visit, changed, gone, time FROM shared WHERE id = ?1")?
                .query_row([&i.id], |r| {
                    Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
                })
                .optional()?;
            if there.is_none() {
                if room <= 0 {
                    continue;
                }
                room -= 1;
            }
            let line = |visit: Option<i64>, time: i64, gone: bool| {
                tx.prepare_cached(
                    "INSERT OR REPLACE INTO shared (id, visit, time, changed, via, gone) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                )?
                .execute(params![i.id, visit, time, i.changed, epoch, gone])
            };
            match (&i.page, there) {
                (_, Some((_, _, true, _))) => continue,
                (None, there) => {
                    if let Some((Some(visit), ..)) = there {
                        tx.execute(
                            "UPDATE visits SET opener_id = NULL WHERE opener_id = ?1",
                            [visit],
                        )?;
                        tx.execute("DELETE FROM visits WHERE id = ?1", [visit])?;
                        // Its other numbers go too, and everyone is told.
                        tx.execute(
                            "INSERT OR REPLACE INTO shared (id, visit, time, changed, via, gone)
                             SELECT id, NULL, 0, MAX(?2, changed + 1), '', 1 FROM shared WHERE visit = ?1 AND id <> ?3",
                            params![visit, i.changed, i.id],
                        )?;
                        forgot = true;
                    }
                    line(None, 0, true)?;
                }
                (Some((url, title)), None) => {
                    let same: Option<(i64, String, i64)> = tx
                        .prepare_cached(
                            "SELECT v.id, v.title, (SELECT IFNULL(MAX(changed), 0) FROM shared WHERE visit = v.id)
                             FROM visits v WHERE v.url = ?1 AND v.timestamp = ?2 ORDER BY v.id LIMIT 1",
                        )?
                        .query_row(params![url, i.time.div_euclid(1000)], |r| {
                            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
                        })
                        .optional()?;
                    if let Some((visit, old, changed)) = same {
                        if !title.is_empty()
                            && (i.changed, title.as_bytes()) > (changed, old.as_bytes())
                        {
                            tx.execute(
                                "UPDATE visits SET title = ?1 WHERE id = ?2",
                                params![title, visit],
                            )?;
                        }
                        line(Some(visit), i.time, false)?;
                        new = true;
                        continue;
                    }
                    let host = extract_host(url);
                    let title = if title.is_empty() { &host } else { title };
                    tx.prepare_cached(
                        "INSERT INTO visits (url, title, host, timestamp, came_back)
                         VALUES (?1, ?2, ?3, ?4, EXISTS (SELECT 1 FROM visits WHERE url = ?1 AND timestamp < ?4))",
                    )?
                    .execute(params![url, title, host, i.time.div_euclid(1000)])?;
                    line(Some(tx.last_insert_rowid()), i.time, false)?;
                }
                (Some((_, title)), Some((Some(visit), changed, false, time))) => {
                    let sql = "SELECT title FROM visits WHERE id = ?1";
                    let old: String = tx.query_row(sql, [visit], |r| r.get(0))?;
                    if (i.changed, title.as_bytes()) <= (changed, old.as_bytes())
                        || title.is_empty()
                    {
                        continue;
                    }
                    tx.execute(
                        "UPDATE visits SET title = ?1 WHERE id = ?2",
                        params![title, visit],
                    )?;
                    line(Some(visit), time, false)?;
                }
                (Some(_), Some((None, ..))) => continue,
            }
            new = true;
        }
        tx.execute(
            "INSERT OR REPLACE INTO shared_have VALUES (?1, ?2, ?3)",
            params![peer, epoch, upto as i64],
        )?;
        tx.execute("DELETE FROM shared_state WHERE name = 'quiet'", [])?;
        tx.commit()?;
        if forgot {
            Self::empty_journal(&conn);
        }
        Ok(new)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> HistoryStore {
        let s = HistoryStore::open_in_memory().unwrap();
        s.share().unwrap();
        s
    }
    fn talk(a: &HistoryStore, an: &str, b: &HistoryStore, bn: &str) {
        for (from, name, to) in [(a, an, b), (b, bn, a), (a, an, b)] {
            loop {
                let (epoch, mine) = (from.shared_epoch().unwrap(), to.shared_epoch().unwrap());
                let have = to.shared_have(name).unwrap();
                let at = if have.0 == epoch { have.1 } else { 0 };
                let (items, upto) = from.shared_since(at, &mine, 3).unwrap();
                if upto == at {
                    break;
                }
                to.shared_take(name, &epoch, upto, &items).unwrap();
            }
        }
    }
    fn all(s: &HistoryStore) -> Vec<(String, String, i64)> {
        let mut v: Vec<_> = (s.query_recent(9999).unwrap().into_iter())
            .map(|v| (v.url, v.title, v.timestamp))
            .collect();
        v.sort();
        v
    }

    #[test]
    fn visits_titles_and_forgetting_travel() {
        let (a, b, c) = (store(), store(), store());
        let one = a.record("https://one.example/", "", None).unwrap();
        a.record("https://two.example/x", "Two", Some(one)).unwrap();
        a.record("constellations://settings", "Settings", None)
            .unwrap();
        a.update_title(one, "One").unwrap();
        talk(&a, "a", &b, "b");
        talk(&b, "b", &c, "c");
        assert_eq!(all(&c).len(), 2, "not the browser's own pages");
        assert!(all(&c).iter().any(|v| v.1 == "One"));
        c.forget_site("two.example").unwrap();
        talk(&b, "b", &c, "c");
        talk(&a, "a", &b, "b");
        assert_eq!((all(&a).len(), all(&b).len(), all(&c).len()), (2, 1, 1));
        // And it stays away, whoever talks to whom.
        for _ in 0..2 {
            talk(&a, "a", &c, "c");
            talk(&b, "b", &c, "c");
        }
        assert_eq!((all(&b), all(&c).len()), (all(&c), 1));
        // Nothing of its address is left in what is noted.
        let left: i64 = b
            .conn
            .lock()
            .unwrap()
            .query_row(
                "SELECT COUNT(*) FROM shared WHERE gone = 1 AND time = 0 AND visit IS NULL",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(left, 1);
    }

    #[test]
    fn what_was_there_before_counts_as_new_unless_old() {
        let s = HistoryStore::open_in_memory().unwrap();
        s.record("https://new.example/", "New", None).unwrap();
        s.record("https://old.example/", "Old", None).unwrap();
        s.conn
            .lock()
            .unwrap()
            .execute(
                "UPDATE visits SET timestamp = timestamp - 91 * 86400 WHERE title = 'Old'",
                [],
            )
            .unwrap();
        s.share().unwrap();
        s.share().unwrap();
        let (items, _) = s.shared_since(0, "x", 100).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].page.as_ref().unwrap().1, "New");
        s.unshare().unwrap();
        s.record("https://later.example/", "Later", None).unwrap();
        s.clear_all().unwrap();
        assert!(s.shared_epoch().is_err());
    }

    #[test]
    fn paired_again_nothing_is_there_twice() {
        let (a, b, c) = (store(), store(), store());
        for n in 0..5 {
            a.record(&format!("https://a.example/{n}"), "", None)
                .unwrap();
            b.record(&format!("https://b.example/{n}"), "", None)
                .unwrap();
        }
        talk(&a, "a", &b, "b");
        let before = all(&a);
        assert_eq!((before.len(), &before), (10, &all(&b)));
        for s in [&a, &b] {
            s.unshare().unwrap();
            s.share().unwrap();
        }
        a.record("https://a.example/new", "", None).unwrap();
        talk(&a, "a", &b, "b");
        talk(&b, "b", &c, "c");
        assert_eq!((all(&a).len(), all(&b), all(&c)), (11, all(&a), all(&a)));
        // One that has two numbers is forgotten as a whole, wherever that happens.
        let visit = |s: &HistoryStore, end: &str| {
            let all = s.query_recent(99).unwrap();
            all.iter().find(|v| v.url.ends_with(end)).unwrap().id
        };
        c.forget(visit(&c, "a.example/1")).unwrap();
        a.forget(visit(&a, "b.example/2")).unwrap();
        for _ in 0..2 {
            talk(&b, "b", &c, "c");
            talk(&a, "a", &b, "b");
        }
        assert_eq!((all(&a).len(), all(&b), all(&c)), (9, all(&a), all(&a)));
    }

    #[test]
    fn a_number_is_never_given_twice() {
        let s = store();
        let id = s.record("https://one.example/", "One", None).unwrap();
        s.forget(id).unwrap();
        let top = s.shared_top().unwrap();
        s.conn
            .lock()
            .unwrap()
            .execute("DELETE FROM shared", [])
            .unwrap();
        s.record("https://two.example/", "Two", None).unwrap();
        assert!(s.shared_top().unwrap() > top);
    }

    #[test]
    fn three_devices_end_with_the_same_history() {
        for seed in 1..=25u64 {
            let mut r = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
            let mut dice = |n: u64| {
                r ^= r << 13;
                r ^= r >> 7;
                r ^= r << 17;
                r % n
            };
            let s = [store(), store(), store()];
            let names = ["phone", "linux", "windows"];
            let mut forgotten: Vec<String> = Vec::new();
            for n in 0..120 {
                let i = dice(3) as usize;
                let there = s[i].query_recent(500).unwrap();
                match dice(6) {
                    0..=2 => {
                        s[i].record(
                            &format!("https://s{}.example/{n}", dice(4)),
                            "",
                            there.first().map(|v| v.id),
                        )
                        .unwrap();
                    }
                    3 if !there.is_empty() => {
                        let v = &there[dice(there.len() as u64) as usize];
                        s[i].update_title(v.id, &format!("t{}", dice(9))).unwrap();
                    }
                    4 if !there.is_empty() && dice(3) == 0 => {
                        let v = &there[dice(there.len() as u64) as usize];
                        forgotten.push(v.url.clone());
                        s[i].forget(v.id).unwrap();
                    }
                    _ => {
                        let c = 1 + dice(2) as usize;
                        talk(&s[0], names[0], &s[c], names[c]);
                    }
                }
            }
            for c in [1, 2, 1, 2] {
                talk(&s[0], names[0], &s[c], names[c]);
            }
            assert_eq!(all(&s[0]), all(&s[1]), "seed {seed}");
            assert_eq!(all(&s[0]), all(&s[2]), "seed {seed}");
            assert!(
                all(&s[0]).iter().all(|v| !forgotten.contains(&v.0)),
                "seed {seed}"
            );
        }
    }
}
