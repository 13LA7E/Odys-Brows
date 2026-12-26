"""Open tabs between the phone and the browser (M-03b): both see each other's, a tab goes both ways and waits while the
other side is closed, and a private tab is never told. Started like `link.py`; `here`, `private`, `away` or `off` runs one part."""
import os, re, sys, time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from link_common import *
from link_common import ph, pc

BASE = "http://127.0.0.1:%d" % pc.SRV
ph.adb("reverse", "tcp:%d" % pc.SRV, "tcp:%d" % pc.SRV)
theirs = lambda: [t["url"].split("/")[-1] for i in devices()["items"] for t in i["tabs"]]
card = lambda: ui("document.querySelector('.permission-card')?.textContent||''")
trail = lambda: json.loads(ui("JSON.stringify(window.__uiState.tabs.map(t=>t.url.split('/').pop()))"))
view = lambda name: ui("(window.__uiState.tabs.find(t=>t.url.endsWith('%s'))||{}).id" % name)
send = lambda name: pc.bridge({"type": "send-tab", "view": view(name), "device": devices()["items"][0]["id"]})
front = lambda: ph.sh("am start -n %s/browser.constellations.MainActivity" % ph.APP)
visit = lambda name: (ph.sh("am start -a android.intent.action.VIEW -d '%s/%s' %s" % (BASE, name, ph.APP)), time.sleep(2))
back = lambda: (ph.back(), time.sleep(.7))
texts = lambda: [n[0] for n in ph.names()]


def press(label):
    ui("[...document.querySelectorAll('.permission-card button')].find(b=>b.textContent==='%s').click();1" % label); time.sleep(.8)


def menu(line):
    ph.wake(); tap("Page menu"); see(line); tap(line)


PARTS = sys.argv[1:]
assert len(PARTS) == 1 and PARTS[0] in ("here", "private", "away", "off"), "one part at a time: here, private, away or off"
ph.sh("pm clear %s" % ph.APP); ph.sh("pm grant %s android.permission.CAMERA" % ph.APP)
p = browser()
try:
    pc.bridge({"type": "open", "url": BASE + "/b.html"}); time.sleep(1)
    pc.bridge({"type": "show", "view": view("settings")}); time.sleep(.5)
    pair(); visit("c.html")
    if "here" in PARTS:
        check("the computer sees the phone's page", pc.wait(lambda: theirs() == ["c.html"], 12, .5), theirs())
        ph.trail_open(); n = see("1 open on", 8)
        check("the trail says what is open there", n, texts()[-8:]); shot("phone-trail"); ph.sh("input tap %d %d" % n[1:])
        check("and lists it", see("Page B", 5)); time.sleep(1.5); shot("phone-on"); back()
        if ph.names() and not see("Page menu", 1): back()

        menu("Send to your computer")
        check("sent, and said so", see("Sent to", 8)); check("the computer asks about it", pc.wait(lambda: "Page C" in card() and "From " in card(), 6, .3), card()); press("Keep in the trail")
        check("it is in the computer's trail", "c.html" in trail(), trail())
        ph.trail_open(); tap("2 open on", 12); see("Page B"); tap("Page B"); check("a tap opens it here", pc.wait(lambda: sorted(theirs()) == ["b.html", "c.html"], 12, .5), theirs())
    if "private" in PARTS:
        pc.wait(lambda: theirs() == ["c.html"], 12, .5)
        ph.trail_open(); tap("Private tabs"); time.sleep(1); visit_private = ph.see("Address", 4); ph.sh("input tap %d %d" % visit_private[1:]); time.sleep(.8)
        ph.sh("input text '127.0.0.1:%d/spam.html'" % pc.SRV); ph.sh("input keyevent ENTER"); time.sleep(8)
        ph.trail_open(); check("a private tab is open", see("Page SPAM", 4)); back(); time.sleep(6)
        check("and never told", theirs() == ["c.html"], theirs()); ph.wake(); tap("Page menu"); time.sleep(1); check("nor can it be sent", not any("Send to" in t for t in texts())); back()
    if "away" in PARTS:
        ph.sh("am force-stop %s" % ph.APP); time.sleep(1)
        send("b.html"); pc.wait(lambda: devices()["items"][0]["waiting"] == 1, 5, .2)
        front(); check("sent while the phone was closed: it is there when the app opens", see("From your computer", 15) and see("Page B"), texts()[:8]); shot("phone-arrived")
        tap("Open now"); time.sleep(2); check("opened", see("Address", 4) and pc.wait(lambda: sorted(theirs()) == ["b.html", "c.html"], 12, .5), theirs())
        check("the computer knows that it arrived", devices()["items"][0]["waiting"] == 0)
    if "off" in PARTS: check("the computer has the phone's list", pc.wait(theirs, 12, .5), theirs())
finally:
    pc.kill(p)
time.sleep(1)
if "away" in PARTS:
    menu("Send to your computer"); check("the browser is closed: said so", pc.wait(lambda: any("gets it when both are on" in t for t in texts()), 12, .1), texts()[-4:])
if "off" in PARTS:
    menu("Settings"); time.sleep(.6); ph.scroll_to("Your devices"); tap("Your devices"); see("Open tabs"); tap("Open tabs"); time.sleep(3)
if {"away", "off"} & set(PARTS):
    p = browser()
    try:
        ph.sh("input keyevent HOME"); time.sleep(1); front()
        if "off" in PARTS: check("switched off while the browser was closed: it forgets the phone's tabs", pc.wait(lambda: theirs() == [], 15, .4), theirs())
        else: check("it arrives when the browser is open again", pc.wait(lambda: "Page B" in card(), 15, .4), card())
    finally:
        pc.kill(p)
finish()
