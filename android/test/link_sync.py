"""Bookmarks and history on three devices (M-03c): the simulated phone and two browsers that never run at the same time.
Started like `link.py`. `many SEED`: random changes everywhere, connections and programs that break off; in the end all
three have the same, and nothing deleted is back. `page` and `off`: what is seen of it on the phone, and its switches. `again`: removed and paired again."""
import glob, json, os, random, socket, sqlite3, subprocess, sys, tempfile, time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from link_common import *
from link_common import ph, pc

A, B = prof, tempfile.mkdtemp(prefix="cons-prof-")
DAY = 86400
now = lambda: int(time.time())
stop = lambda: ph.sh("am force-stop %s" % ph.APP)
front = lambda: ph.sh("am start -n %s/browser.constellations.MainActivity" % ph.APP)


def computer(which):
    """Its own keyring, so its own certificate."""
    open(os.path.join(KEYRING, "computer"), "w").write(os.path.basename(which))
    return browser(which)


def book(sql):
    r = subprocess.run(["adb", "shell", "run-as %s sqlite3 -json databases/book.db" % ph.APP], input=sql, capture_output=True, text=True, timeout=30)
    assert not r.stderr, r.stderr
    return json.loads(r.stdout) if r.stdout.strip() else []


def trail(which, sql=None, rows=()):
    f = next(f for f in glob.glob(which + "/**/*.db", recursive=True) + glob.glob(which + "/**/*.sqlite*", recursive=True) if "history" in os.path.basename(f) and f[-3:] not in ("wal", "shm"))
    c = sqlite3.connect(f, timeout=10)
    try:
        if not sql: return c.execute("SELECT id, url, title, timestamp FROM visits WHERE url LIKE 'http%'").fetchall()
        c.executemany(sql, rows); c.commit()
    finally: c.close()


q = lambda s: "'" + s.replace("'", "''") + "'"
host = lambda u: u.split("/")[2]
phone_marks = lambda: sorted((m["url"], m["title"], m["folder"]) for m in book("SELECT url, title, folder FROM mark"))
phone_visits = lambda: sorted((v["url"], v["title"] or host(v["url"]), v["time"] // 1000) for v in book("SELECT v.url, s.title, v.time FROM visit v JOIN shared s ON s.visit = v.id GROUP BY v.id"))
pc_marks = lambda which: sorted((m["url"], m["title"], m["folder"]) for m in json.load(open(glob.glob(which + "/**/bookmarks.json", recursive=True)[0])))
pc_visits = lambda which, since=0: sorted((v[1], v[2], v[3]) for v in trail(which) if v[3] >= since)
switches = lambda: [n for n in ph.names() if n[0].startswith(("Open tabs, on", "Bookmarks, on", "History, on"))]
V = lambda e: json.loads(ui("JSON.stringify(%s||[])" % e))
kind = sys.argv[1] if len(sys.argv) > 1 else ""
assert kind in ("many", "page", "off", "again"), "many SEED, page, off or again"
ph.sh("pm clear %s" % ph.APP); ph.sh("pm grant %s android.permission.CAMERA" % ph.APP)

if kind == "many":
    seed = int(sys.argv[2]) if len(sys.argv) > 2 else 1
    dice = random.Random(seed); n = 0; forgotten, deleted = set(), set()
    p = computer(A); pc.bridge({"type": "add-bookmarks", "items": [{"url": "https://a.example/%d" % i, "title": "A %d" % i, "folder": "F%d" % (i % 3)} for i in range(900)]}); time.sleep(1); pc.kill(p)
    trail(A, "INSERT INTO visits (url, title, host, timestamp, came_back) VALUES (?, ?, ?, ?, 0)", [("https://old.example/%d" % i, "Old %d" % i, "old.example", now() - i * DAY // 10) for i in range(1000)])
    p = computer(A); pair()
    ok = pc.wait(lambda: phone_marks() == pc_marks(A) and len(phone_visits()) >= 899, 30, 1)
    check("the first time: 900 bookmarks and the visits of 90 days are on the phone", ok, (len(phone_marks()), len(phone_visits())))
    pc.kill(p); p = computer(B); pair(more=True); check("the phone brings them to the other computer", pc.wait(lambda: pc_marks(B) == pc_marks(A) and len(pc_visits(B)) >= 899, 40, 1), (len(pc_marks(B)), len(pc_visits(B)))); pc.kill(p)
    for step in range(7):
        which = dice.choice([A, B]); stop()
        # On the phone, while the app is closed:
        sql = ""; marks = phone_marks(); visits = book("SELECT id, url FROM visit WHERE time > %d ORDER BY id" % ((now() - 80 * DAY) * 1000))
        for _ in range(6):
            n += 1; m = dice.choice(marks)[0]; v = dice.choice(visits)
            sql += dice.choice([
                "INSERT INTO mark (url, title, folder, time) VALUES ('https://p.example/%d', 'P ''%d', 'Phone', %d);" % (n, n, time.time() * 1000 + n),
                "UPDATE mark SET title = 'phone %d' WHERE url = %s;" % (n, q(m)), "DELETE FROM mark WHERE url = %s;" % q(m),
                "INSERT INTO visit (url, time) VALUES ('https://v.example/%d', %d); INSERT INTO page VALUES ('https://v.example/%d', 'Visit ü %d', 1, %d);" % (n, time.time() * 1000, n, n, time.time() * 1000),
                "DELETE FROM visit WHERE id = %d;" % v["id"]])
            if "DELETE FROM visit WHERE id = %d;" % v["id"] in sql: forgotten.add(v["url"])
        book(sql)
        # On the computer: visits while it is closed, bookmarks while it runs.
        trail(which, "INSERT INTO visits (url, title, host, timestamp, came_back) VALUES (?, ?, ?, ?, 0)", [("https://c.example/%d-%d" % (step, i), "C %d" % i, "c.example", now()) for i in range(dice.randrange(5))])
        for v in dice.sample(trail(which), 2): trail(which, "DELETE FROM visits WHERE id = ?", [(v[0],)]); forgotten.add(v[1])
        cut = dice.random() < .4
        if cut: front()  # it is already asking when the browser comes
        p = computer(which); pc.bridge({"type": "query-bookmarks"}); time.sleep(.5)
        have = V("window.__uiState.bookmarks")
        for b in dice.sample(have, 3):
            n += 1
            pc.bridge(dice.choice([{"type": "remove-bookmark", "key": b["key"]}, {"type": "edit-bookmark", "key": b["key"], "title": "computer %d" % n, "folder": "Käse"}, {"type": "add-bookmarks", "items": [{"url": "https://c.example/%d" % n, "title": "C", "folder": ""}]}]))
        if not cut: front()
        if cut:
            time.sleep(dice.random() * 2); dice.choice([stop, lambda: None])()
        else:
            since = now() - 80 * DAY; differ = lambda: (set(phone_marks()) ^ set(pc_marks(which)), sorted({v for v in phone_visits() if v[2] > since} ^ {v for v in pc_visits(which) if v[2] > since}))
            check("round %d: the phone and the computer have the same" % step, pc.wait(lambda: differ() == (set(), []), 25, 1), differ())
        pc.kill(p)
    for which in (A, B, A):
        stop(); p = computer(which); front(); pc.wait(lambda: phone_marks() == pc_marks(which) and phone_visits() == pc_visits(which, now() - 89 * DAY), 12, 1); time.sleep(1); pc.kill(p)
    since = now() - 89 * DAY; recent = lambda l: [v for v in l if v[2] >= since]
    lists = [phone_marks(), pc_marks(A), pc_marks(B)]; check("in the end the bookmarks are the same on all three", lists[0] == lists[1] == lists[2], [len(l) for l in lists])
    lists = [recent(phone_visits()), pc_visits(A, since), pc_visits(B, since)]; check("and the history", lists[0] == lists[1] == lists[2], [len(l) for l in lists] + [sorted(set(lists[0]) ^ set(l))[:4] for l in lists[1:]])
    back = [v[0] for l in lists for v in l if v[0] in forgotten]; check("nothing forgotten is back", forgotten and not back, (len(forgotten), back[:3]))
    check("nothing is there twice", len(lists[0]) == len(set(lists[0])))

if kind == "page":
    p = computer(A)
    try:
        pc.bridge({"type": "add-bookmarks", "items": [{"url": "https://a.example/%d" % i, "title": "A %d" % i, "folder": ""} for i in range(40)]}); pair()
        check("the page has the three switches", len(switches()) == 3, switches()); shot("phone-sync-page")
        check("the bookmarks are there", pc.wait(lambda: len(phone_marks()) == 40, 15, .5))
        base = "http://127.0.0.1:%d" % pc.SRV; ph.adb("reverse", "tcp:%d" % pc.SRV, "tcp:%d" % pc.SRV)
        ph.sh("am start -a android.intent.action.VIEW -d '%s/b.html' %s" % (base, ph.APP)); time.sleep(2)
        check("a page visited on the phone is in the computer's history, with its title", pc.wait(lambda: any(v[0].endswith("b.html") and v[1] == "Page B" for v in pc_visits(A)), 15, .5), pc_visits(A))
        tap("Page menu"); tap("Add to bookmarks"); check("a page bookmarked there is here", pc.wait(lambda: any(m[0].endswith("b.html") for m in pc_marks(A)), 12, .5)); time.sleep(4)
        pc.bridge({"type": "query-bookmarks"}); time.sleep(.5); have = V("window.__uiState.bookmarks")
        # The phone comes back while they are still being deleted.
        ph.sh("input keyevent HOME"); time.sleep(1)
        for i, b in enumerate(have[:30]):
            if i == 24: front(); time.sleep(3)
            pc.bridge({"type": "remove-bookmark", "key": b["key"]})
        check("many deletions: the phone asks, with the whole number", see("Delete 30 bookmarks", 20) and len(phone_marks()) == 41, (len(phone_marks()), [x[0] for x in ph.names()][:4])); shot("phone-sync-many")
        tap("Keep them everywhere"); check("kept: they are back on the computer", pc.wait(lambda: len(pc_marks(A)) == 41, 12, .5), len(pc_marks(A)))
        pc.bridge({"type": "query-bookmarks"}); time.sleep(.5)
        ph.sh("input keyevent HOME"); time.sleep(1)
        for b in V("window.__uiState.bookmarks")[:30]: pc.bridge({"type": "remove-bookmark", "key": b["key"]})
        front(); see("Delete 30 bookmarks", 15); tap("Delete them"); check("or gone here too", pc.wait(lambda: len(phone_marks()) == 11, 8, .5), len(phone_marks()))
    finally:
        pc.kill(p)

if kind == "off":
    p = computer(A)
    try:
        pc.bridge({"type": "add-bookmarks", "items": [{"url": "https://a.example/%d" % i, "title": "A %d" % i, "folder": ""} for i in range(11)]}); pair(); pc.wait(lambda: len(phone_marks()) == 11, 15, .5)
        trail(A, "INSERT INTO visits (url, title, host, timestamp, came_back) VALUES (?, ?, ?, ?, 0)", [("https://before.example/", "B", "before.example", now())]); ph.back(); ph.back(); time.sleep(.5)
        # Switched off, and a phone that clears its history.
        tap("Settings"); time.sleep(.6); ph.scroll_to("Your devices"); tap("Your devices"); see("Bookmarks"); tap("Bookmarks"); tap("Open tabs"); time.sleep(1)
        pc.bridge({"type": "add-bookmarks", "items": [{"url": "https://later.example/", "title": "Later", "folder": ""}]}); trail(A, "INSERT INTO visits (url, title, host, timestamp, came_back) VALUES (?, ?, ?, ?, 0)", [("https://later.example/v", "V", "later.example", now())])
        check("bookmarks and tabs off: the history still goes", pc.wait(lambda: any(v[0].endswith("/v") for v in phone_visits()), 15, .5)); check("and no bookmarks", len(phone_marks()) == 11, (len(phone_marks()), [x[0][:20] for x in ph.names()]))
        tap("Bookmarks"); check("on again: it is there", pc.wait(lambda: len(phone_marks()) == 12, 12, .5), len(phone_marks()))
        n = len(pc_visits(A)); ph.back(); ph.back(); time.sleep(.5); stop()
        ph.sh("run-as %s sed -i 's#</map>#<boolean name=\"clearHistoryOnExit\" value=\"true\" /></map>#' shared_prefs/settings.xml" % ph.APP); front(); time.sleep(9)
        check("a phone that clears its history: cleared here, and not on the computer", not book("SELECT 1 FROM visit WHERE url LIKE '%later%'") and len(pc_visits(A)) >= n, (n, len(pc_visits(A))))
        check("nothing is noted any more", not book("SELECT 1 FROM sqlite_master WHERE name = 'shared'"))
        app(); shot("phone-sync-clears"); check("and the page says why", see("Not shared, because this phone") or any("this phone clears" in x[0] for x in ph.names()), [x[0] for x in ph.names()])
    finally:
        pc.kill(p)
if kind == "again":
    p = computer(A); pc.kill(p)
    trail(A, "INSERT INTO visits (url, title, host, timestamp, came_back) VALUES (?, ?, ?, ?, 0)", [("https://c.example/%d" % i, "C %d" % i, "c.example", now() - i * 60) for i in range(30)])
    p = computer(A)
    try:
        pc.bridge({"type": "add-bookmarks", "items": [{"url": "https://c.example/%d" % i, "title": "C %d" % i, "folder": ""} for i in range(5)]}); pair()
        base = "http://127.0.0.1:%d" % pc.SRV; ph.adb("reverse", "tcp:%d" % pc.SRV, "tcp:%d" % pc.SRV)
        for page in ("b", "c"): ph.sh("am start -a android.intent.action.VIEW -d '%s/%s.html' %s" % (base, page, ph.APP)); time.sleep(3)
        same = lambda n: pc.wait(lambda: phone_visits() == pc_visits(A) and len(set(pc_visits(A))) == len(pc_visits(A)) and len({v[0] for v in pc_visits(A)}) == n and all(len([v for v in pc_visits(A) if v[0] == "https://c.example/%d" % i]) < 2 for i in range(30)), 15, .5)
        check("32 visits on both", same(32), (len(phone_visits()), len(pc_visits(A))))
        pc.bridge({"type": "device-remove", "id": devices()["items"][0]["id"]}); time.sleep(1)
        app(); tap(socket.gethostname()); time.sleep(.8); ph.tap_exact("Remove"); see("This phone and that"); ph.tap_exact("Remove"); see("Scan the code", 12); time.sleep(3)
        check("no computer: nothing is noted", not book("SELECT 1 FROM sqlite_master WHERE name IN ('shared', 'mark_known')")); seen = book("SELECT url FROM visit"); left = len({v["url"] for v in seen})
        check("and nothing is lost", left == 32 and len(phone_marks()) == 5, (left, len(phone_marks())))
        # Opening the app loads its page again: a visit of its own.
        pair(); time.sleep(8); check("paired again: nothing is there twice", same(32) and phone_marks() == pc_marks(A) and len(phone_marks()) == 5, (len(phone_visits()), len(pc_visits(A)), len(phone_marks()), sorted(set(phone_visits()) ^ set(pc_visits(A)))[:4]))
        stop(); book("DELETE FROM visit WHERE url = 'https://c.example/3'"); trail(A, "DELETE FROM visits WHERE url = ?", [("https://c.example/4",)]); front()
        check("forgotten on either side: gone on both, whatever number it had", same(30), (len(phone_visits()), len(pc_visits(A))))
    finally:
        pc.kill(p)
shutil.rmtree(B, ignore_errors=True)
finish()
