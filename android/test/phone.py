"""Uses the app on a simulated or real phone over adb, with a test site served from this computer.
    python android/test/phone.py [name ...]     (adb in the PATH, the app installed, one phone connected)
The phone reaches this computer at 127.0.0.1:<port> through `adb reverse`. Pages report by asking for /said?...
"""
import os, re, subprocess, sys, threading, time, urllib.parse
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

APP = os.environ.get("APP", "browser.constellations.android")
PORT = int(os.environ.get("PORT", 8765))
BASE = "http://127.0.0.1:%d" % PORT
said, hits, results = [], [], []

PAGES = {
    "/": "<h1>Start</h1><a id=a href=/two>two</a>",
    "/two": "<h1>Two</h1>",
    "/tall": "<body style='height:9000px;margin:0'><script>say('tall')</script><p style='padding-top:300px'>tall page</p>"
             "<button id=foot style='position:fixed;left:0;right:0;bottom:0;height:60px;width:100%' onclick=\"say('foot')\">foot</button>",
    "/ask": "<script>onclick=()=>{const c=confirm('Go on?');say('confirm='+c);const p=prompt('Name?','abc');say('prompt='+p);alert('Hello there');say('alert')}</script><h1>tap me</h1>",
    "/pick": "<select id=s style='font-size:40px;margin:40px' onchange=\"say('select='+s.value)\"><option>one<option>two<option>three</select>",
    "/ads": "<div class='ad-container-middle' id=box style='height:50px'>ad</div><img src='/x.png?' onerror=\"say('own')\">"
            "<script>const t=(n,u)=>{const s=document.createElement('script');s.src=u;s.onload=()=>say(n+'=loaded');s.onerror=()=>say(n+'=stopped');document.head.append(s)};"
            "t('ga','https://www.google-analytics.com/analytics.js');t('dc','https://securepubads.g.doubleclick.net/tag/js/gpt.js');"
            "setTimeout(()=>say('box='+getComputedStyle(box).display),2500)</script>",
    "/window": "<script>onclick=()=>{const w=open('/child');say('open='+!!w)};setTimeout(()=>{const w=open('/uninvited');say('uninvited='+!!w)},300)</script><h1>window</h1>",
    "/child": "<script>say('child opener='+!!opener);setTimeout(()=>close(),2500)</script><h1>child</h1>",
    "/uninvited": "<script>say('uninvited shown')</script>",
    "/file": "<a href=/get style='font-size:40px;display:block;padding:80px 20px'>get the file</a><a href=/get target=_blank style='font-size:40px;display:block;padding:80px 20px'>get it beside</a>",
    "/apps": "<a href='tel:123456' style='font-size:40px;display:block;padding:60px 20px'>call</a><script>setTimeout(()=>{location='intent://x#Intent;scheme=mailto;end'},400);"
             "setTimeout(()=>{location='file:///sdcard/x'},900);setTimeout(()=>say('still here'),1800)</script>",
    "/powers": "<script>navigator.geolocation.getCurrentPosition(()=>say('place=given'),()=>say('place=refused'));Notification.requestPermission().then(r=>say('notes='+r));"
               "say('gpc='+navigator.globalPrivacyControl);say('port='+(typeof browser)+typeof chrome);"
               "(navigator.mediaDevices?navigator.mediaDevices.getUserMedia({audio:true}):Promise.reject()).then(()=>say('mic=given'),()=>say('mic=refused'))</script>",
    "/full": "<video id=v style='width:100%' ></video><h1>full</h1><script>onclick=()=>document.documentElement.requestFullscreen().then(()=>say('full '+innerWidth+'x'+innerHeight))</script>",
    "/type": "<input id=i style='position:absolute;top:70vh;font-size:30px;width:90%'><script>i.onfocus=()=>{const t=Date.now(),h=innerHeight,k=setInterval(()=>{const r=i.getBoundingClientRect(),v=visualViewport,s=v.height<h-100&&r.bottom<=v.height+v.offsetTop;if(s||Date.now()-t>4000){clearInterval(k);say('field '+(s?'seen':'covered')+' after '+(Date.now()-t))}},50)};i.oninput=()=>say('typed='+i.value)</script>",
    "/hold": "<body style='margin:0'><a href=/two style='display:block;font-size:40px;padding:120px 20px'>held link</a>",
}
HEAD = "<!doctype html><meta name=viewport content='width=device-width'><title>%s</title><script>const say=x=>fetch('/said?'+encodeURIComponent(x),{keepalive:true})</script>"


class Site(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def do_GET(self):
        path, _, query = self.path.partition("?")
        hits.append(path)
        if path == "/said":
            said.append(urllib.parse.unquote(query))
        body, code, more = b"", 200, {}
        if path in PAGES:
            body, more = (HEAD % ("Page " + path.strip("/") or "start") + PAGES[path]).encode(), {"Content-Type": "text/html"}
        elif path == "/get":
            body, more = b"x" * 300000, {"Content-Type": "application/octet-stream", "Content-Disposition": 'attachment; filename="../test-file.bin"'}
        elif path != "/said":
            code = 404
        self.send_response(code)
        for k, v in more.items():
            self.send_header(k, v)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *a):
        pass


def adb(*a, out=False):
    r = subprocess.run(["adb", *a], capture_output=True, text=True, timeout=40)
    return r.stdout if out else r.returncode


def sh(cmd):
    return adb("shell", cmd, out=True)


def names():
    """[(name, x, y)] of what is on the screen."""
    found = []
    for n in re.findall(r"<node [^>]*>", adb("exec-out", "uiautomator dump /dev/tty", out=True)):
        g = lambda k: (re.search(k + r'="([^"]*)"', n) or [0, ""])[1]
        b = [int(v) for v in re.findall(r"\d+", g("bounds"))]
        for t in {g("content-desc"), g("text")} - {""}:
            found.append((t.replace("&#8217;", "’").replace("&amp;", "&"), (b[0] + b[2]) // 2, (b[1] + b[3]) // 2))
    return found


def see(start, wait=4):
    end = time.time() + wait
    while True:
        for n in names():
            if n[0].startswith(start):
                return n
        if time.time() > end:
            return None


def tap(start, wait=4):
    n = see(start, wait)
    if n:
        sh("input tap %d %d" % n[1:])
    return bool(n)


def heard(what, wait=6):
    end = time.time() + wait
    while time.time() < end:
        for s in said:
            if s.startswith(what):
                return s
        time.sleep(.05)
    return None


def go(path):
    said.clear()
    hits.clear()
    # `</dev/null` and the quotes: the address goes through the phone's shell.
    sh("am start -a android.intent.action.VIEW -d '%s' %s" % (path if "://" in path else BASE + path, APP))
    end = time.time() + 8
    while "://" not in path and path not in hits and time.time() < end:
        time.sleep(.05)
    time.sleep(.8)


def check(name, ok, more=""):
    results.append(bool(ok))
    print("%s %s%s" % ("PASS" if ok else "FAIL", name, " :: %s" % (more,) if more != "" else ""), flush=True)


W, H = 0, 0
bar = lambda: int(H - 60 * D)
back = lambda: sh("input keyevent BACK")


def t_scroll():
    go("/tall")
    check("a page loads", heard("tall"))
    foot = see("foot")
    check("what a page fixes to its bottom stands above the bar", foot and foot[2] < H - 96 * D, foot)
    tap("foot")
    check("... and can be tapped", heard("foot"))
    sh("input swipe %d %d %d %d 250" % (W / 2, H * .6, W / 2, H * .25)); time.sleep(1)
    n = names()
    check("scrolling down: the bar becomes the site's name", any(t[0] == "Show the bar" for t in n) and not any(t[0] == "Page menu" for t in n))
    said.clear()
    sh("input tap %d %d" % (40 * D, H - 78 * D))  # below where it stood before
    check("... and the fixed part comes down with it", heard("foot", 2))
    tap("Show the bar")
    check("a tap brings the bar back", see("Page menu"))


def t_ask():
    go("/ask")
    sh("input tap %d %d" % (W / 2, H * .4))
    q = see("127.0.0.1 asks")
    check("a question says which site asks", q)
    tap("OK"); check("... and gets its answer", heard("confirm=true"))
    see("Name?"); tap("Cancel"); check("a text question can be refused", heard("prompt=null"))
    see("Hello there"); back(); check("Back closes a message", heard("alert"))


def t_pick():
    go("/pick")
    sh("input tap %d %d" % (90 * D, 90 * D)); 
    if not see("three", 2):
        tap("one", 1)
    check("a list opens as a card", see("three"))
    tap("three"); check("... and the choice arrives", heard("select=three"))


def t_ads():
    go("/ads")
    check("Google Analytics is stopped", heard("ga=") == "ga=stopped", said)
    check("DoubleClick is stopped", heard("dc=") == "dc=stopped")
    check("an ad's empty place is hidden", heard("box=") == "box=none", heard("box="))
    tap("Page menu")
    n = see("Shields on")
    time.sleep(.5)
    n = see("Shields on")
    check("the page menu counts them", n and re.search(r"on, [1-9]\d* blocked", n[0]), n)
    said.clear()
    tap("Shields on")
    check("switched off for this site, they load", heard("ga=", 9) == "ga=loaded", said)
    tap("Page menu"); see("Shields off"); said.clear(); tap("Shields off")
    check("... and on again they don't", heard("ga=", 9) == "ga=stopped", said)


def t_window():
    go("/window")
    q = see("127.0.0.1 wants to open a window", 3)
    check("a window nobody asked for is held back", q and not heard("uninvited shown", .2), q)
    tap("Block")
    said.clear()
    sh("input tap %d %d" % (W / 2, H * .5))
    check("a tap may open one", heard("child opener=true"), said)
    check("... which is a tab of its own", see("Open the trail, "))
    time.sleep(3)
    check("... and may close itself", any("window" in t[0] for t in names()))


def t_file():
    sh("rm -f /sdcard/Download/_test-file*")
    go("/file")
    tap("get the file")
    check("a download asks first, with a safe name", see("Download _test-file.bin?"))
    tap_exact("Download")
    check("... and says when it is there", see("_test-file.bin is in Downloads", 8))
    size = sh("stat -c %s /sdcard/Download/_test-file.bin").strip()
    check("... whole", size == "300000", size)
    sh("rm -f /sdcard/Download/_test-file*")
    tap("get it beside")
    check("a file link that opens a tab: asks", see("Download _test-file.bin?"))
    tap_exact("Download"); see("_test-file.bin is in Downloads", 8)
    size = sh("stat -c %s /sdcard/Download/_test-file.bin").strip()
    check("... is saved whole", size == "300000", size)
    check("... and leaves no empty tab", see("get it beside", 1))
    sh("rm -f /sdcard/Download/_test-file.bin")


def tap_exact(name):
    for n in names():
        if n[0] == name:
            sh("input tap %d %d" % n[1:])
            return True
    return False


def t_apps():
    go("/apps")
    check("a page can't open another app or a file by itself", heard("still here") and not see("Open another app?", 0))
    tap("call")
    check("a tapped telephone link asks", see("Open another app?"))
    tap("Stay here")


def t_powers():
    go("/powers")
    check("no place", heard("place=") == "place=refused")
    check("no notifications", heard("notes=") in ("notes=denied", "notes=default"), heard("notes="))
    check("no microphone", heard("mic=") == "mic=refused")
    check("sites are told not to sell data", heard("gpc=") == "gpc=true", heard("gpc="))
    check("a page sees nothing of the extension", heard("port=") == "port=undefinedundefined", heard("port="))


def t_full():
    go("/full")
    sh("input tap %d %d" % (W / 2, H * .5))
    f = heard("full ")
    time.sleep(1)
    check("full screen has no bar", f and not any(n[0] in ("Page menu", "Show the bar") for n in names()), f)
    back()
    check("Back ends it", see("Page menu"))


def t_type():
    go("/type")
    sh("input tap %d %d" % (W / 2, 24 * D + (H - 24 * D) * .7 + 20 * D))
    check("the keyboard doesn't cover the field", (heard("field ") or "").startswith("field seen"), heard("field "))
    sh("input text hello")
    check("typing in a page", heard("typed=hello"), said[-1:])
    check("... with the bar out of the way", not any(n[0] == "Page menu" for n in names()))
    back()
    check("... until the keyboard is gone", see("Page menu"))


def t_tabs():
    go("/hold")
    sh("input swipe %d %d %d %d 800" % (W / 4, 190 * D, W / 4, 190 * D))
    check("holding a link opens its card", see("Open in a new tab"))
    tap("Open in a new tab"); time.sleep(1.5)
    sh("input swipe %d %d %d %d 250" % (W * .4, bar(), W * .4, H * .5)); time.sleep(.6)
    n = names()
    held = [t for t in n if t[0] in ("held link", "Page two")]
    check("swiping up on the bar opens the trail", any(t[0] == "Trail" for t in n) and any(t[0] == "New tab" for t in n))
    check("... with the new tab in it", held, held)
    back()
    time.sleep(.6)
    check("Back closes the trail", not any(t[0] == "Trail" for t in names()))
    sh("input swipe %d %d %d %d 120" % (W * .7, bar(), W * .2, bar()))
    check("swiping sideways: the next tab", see("Two", 6))
    back(); time.sleep(.8)
    check("Back from a first page: its parent", see("held link", 6))
    sh("input swipe %d %d %d %d 700" % (W * .4, bar(), W * .4, bar()))
    check("holding the bar: page menu", see("Find in page"))
    tap("Find in page"); time.sleep(1); sh("input text held")
    check("finding in the page", see("1 of 1"))
    back(); back() if see("Close find in page", 0) else None
    time.sleep(.5)


def t_move():
    go("/two"); go("/hold"); go("/tall")
    side = lambda a, b, ms: sh("input swipe %d %d %d %d %d" % (W * a, bar(), W * b, bar(), ms))
    side(.5, .62, 400); time.sleep(.8)
    check("a short push sideways stays on the page", see("foot", 1))
    hits.clear()
    sh("input swipe %d %d %d %d 300; input swipe %d %d %d %d 300" % ((W * .3, bar(), W * .8, bar()) * 2)); time.sleep(1)
    check("two quick swipes: two tabs back", see("Two", 6), [n[0] for n in names()][:4])
    side(.8, .3, 160); time.sleep(1)
    check("... and one forward", see("held link", 6))
    hits.clear()
    sh("input swipe %d %d %d %d 400" % (W / 2, H * .3, W / 2, H * .75)); time.sleep(1.5)
    check("pulled down at its top, a page loads again", "/hold" in hits, hits)
    go("/tall")
    sh("input swipe %d %d %d %d 250" % (W / 2, H * .6, W / 2, H * .25)); time.sleep(1)
    hits.clear()
    sh("input swipe %d %d %d %d 300" % (W / 2, H * .5, W / 2, H * .55)); time.sleep(.8)
    check("... but not from further down", "/tall" not in hits, hits)
    sh("input swipe %d %d %d %d 250" % (W / 2, H * .6, W / 2, H * .25)); time.sleep(1)
    pill = see("Show the bar")
    if pill:
        sh("input swipe %d %d %d %d 250" % (pill[1], pill[2], pill[1], H * .5)); time.sleep(.8)
    check("the trail comes up from the pill too", pill and any(t[0] == "Trail" for t in names()))
    count = lambda n: next((int(re.findall(r"\d+", t[0])[0]) for t in n if t[0].startswith("Open the trail, ")), None)
    n = names()
    x = [t for t in n if t[0].startswith("Close ")]
    if x:
        sh("input tap %d %d" % x[0][1:]); time.sleep(1)
    after = count(names())
    check("a tab closed there leaves the trail", x and after == count(n) - 1, (count(n), after))
    back(); time.sleep(.5)


def t_error():
    go("http://127.0.0.1:1/")
    check("a site that isn't there: our own page", see("Try again", 8))
    go("https://expired.badssl.com/")
    n = see("This connection isn’t safe", 12)
    check("a false certificate is not opened", n)


def t_again():
    go("/two")
    time.sleep(1.5)
    before = see("Open the trail")
    # As when Android wants the memory: the page's process goes, the app stays. Needs a simulated phone (root).
    adb("root"); time.sleep(1.5); adb("wait-for-device"); adb("reverse", "tcp:%d" % PORT, "tcp:%d" % PORT)
    pids = [l.split()[0] for l in sh("ps -A -o PID,NAME").splitlines() if APP + ":" in l and re.search("tab|solated", l) and "zygote" not in l]
    app = sh("pidof " + APP).split()
    hits.clear()
    sh("kill -9 " + " ".join(pids or ["0"]))
    time.sleep(3)
    check("a page whose process was ended comes back", pids and see("Two", 8) and sh("pidof " + APP).split() == app, len(pids))
    sh("input keyevent HOME"); time.sleep(1.5)
    sh("am force-stop " + APP)
    sh("am start -W -n %s/browser.constellations.MainActivity" % APP)
    after = see("Open the trail", 8)
    check("after a restart the tabs are there", before and after and before[0] == after[0], (before, after))
    check("... and the page", see("Two", 10))


TESTS = {k[2:]: v for k, v in list(globals().items()) if k.startswith("t_")}

if __name__ == "__main__":
    ThreadingHTTPServer.allow_reuse_address = True
    server = ThreadingHTTPServer(("127.0.0.1", PORT), Site)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    adb("reverse", "tcp:%d" % PORT, "tcp:%d" % PORT)
    W, H = map(int, re.findall(r"(\d+)x(\d+)", sh("wm size"))[-1])
    D = int(re.findall(r"\d+", sh("wm density"))[-1]) / 160
    adb("logcat", "-c")
    if sh("getprop ro.kernel.qemu").strip() == "1" or sh("getprop ro.boot.qemu").strip() == "1":  # a real phone's settings are left alone
        sh("settings put secure immersive_mode_confirmations confirmed")  # Android's own hint would lie on top
    sh("am force-stop %s; run-as %s rm -f files/tabs.json" % (APP, APP))  # an empty trail; only a debug build allows it
    go("/two")
    check("the app starts with a page", see("Two", 15))
    for name in sys.argv[1:] or TESTS:
        start = time.time()
        print("== " + name)
        try:
            TESTS[name]()
        except Exception as e:  # one broken test must not hide the others
            check(name + " ran", False, repr(e))
        print("   %.0f s" % (time.time() - start))
    bad = [l for l in adb("logcat", "-d", out=True).splitlines() if "FATAL EXCEPTION" in l or "ANR in " + APP in l]
    check("the app never fell over", not bad, bad[:3] if bad else "")
    print("SUMMARY %d / %d" % (sum(results), len(results)))
    sys.exit(results.count(False) > 0)
