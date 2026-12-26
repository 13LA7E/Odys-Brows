"""The simulated phone and the real browser, for `link.py` and `link_tabs.py`. How to start them: link.py."""
import json, os, re, shutil, sys, tempfile, time
HERE = os.path.dirname(os.path.abspath(__file__))
sys.path[:0] = [HERE, os.path.join(HERE, "../../tools/live_check")]
import phone as ph
import scenario as pc
from PIL import Image

assert "emulator" in os.environ.get("ANDROID_SERIAL", ""), "only on a simulated phone"
ph.REAL = False
CAM, SHOTS = os.environ["CAM"], os.environ.get("SHOTS")
ph.W, ph.H = map(int, re.findall(r"(\d+)x(\d+)", ph.sh("wm size"))[-1])
ph.D = int(re.findall(r"\d+", ph.sh("wm density"))[-1]) / 160
KEYRING = pc.host.fake_keyring()
os.environ["CONSTELLATIONS_SYNC_PORT"] = "47915"
ui, see, tap = pc.ui, ph.see, ph.tap


def check(name, ok, more=""):
    ph.check(name, ok, more)
    if not ok: raise SystemExit(1)  # each step stands on the one before


devices = lambda: json.loads(ui("JSON.stringify(window.__uiState.devices||{items:[],code:[]})"))
prof = tempfile.mkdtemp(prefix="cons-prof-")


def shot(name):
    if SHOTS:
        ph.adb("shell", "screencap -p /data/local/tmp/s.png"); ph.adb("pull", "/data/local/tmp/s.png", os.path.join(SHOTS, name + ".png"))


def browser(prof=prof):
    p = pc.launch([], prof)
    pc.wait(lambda: pc.ui_ws() and ui("typeof window.__uiState") == "object", 30); time.sleep(1.5)
    pc.bridge({"type": "open", "url": "constellations://settings"}); time.sleep(.8)
    ui("[...document.querySelectorAll('.settings-nav button')].find(b=>b.textContent==='Devices').click();1"); time.sleep(.5)
    return p


def button(label):
    ui("[...document.querySelectorAll('.settings-content button')].filter(b=>b.textContent==='%s').pop().click();1" % label); time.sleep(.4)


def photograph():
    """What a camera held before the screen would see: the code as the browser draws it, cut out of its window."""
    button("Show the code"); pc.wait(lambda: devices()["code"], 10, .2); time.sleep(.6)
    f = os.path.join(prof, "window"); pc.host.capture(f, 1)
    im = Image.open(f + "-00.png").convert("RGB")
    x, y, w, h, scale = json.loads(ui("(()=>{const r=document.querySelector('.device-code svg').getBoundingClientRect();return JSON.stringify([r.x,r.y,r.width,r.height,devicePixelRatio])})()"))
    im = im.crop([int(v) for v in (x * scale, y * scale, (x + w) * scale, (y + h) * scale)])
    side = Image.new("RGB", (1280, 960), (40, 44, 52)); im = im.resize((500, 500 * im.height // im.width)); side.paste(im, (110, (960 - im.height) // 2))
    # The simulator turns the picture's left 720 points into what the upright phone sees.
    side.save(CAM + ".new.png"); os.replace(CAM + ".new.png", CAM)


def app():
    ph.sh("am force-stop %s" % ph.APP); ph.sh("am start -n %s/browser.constellations.MainActivity" % ph.APP); time.sleep(2)
    if not see("Settings", 6): ph.wake(); tap("Page menu"); time.sleep(.6)  # a page is open
    tap("Settings", 15); time.sleep(.6); ph.scroll_to("Your devices"); tap("Your devices"); time.sleep(1)


def pair(more=False):
    """Shows the code, scans it and says yes."""
    app(); photograph()
    if more: ph.scroll_to("Add another computer")
    tap("Add another computer" if more else "Scan the code")
    if not pc.wait(lambda: devices().get("asked"), 20, .3): check("the code is read", False)
    button("Add"); check("paired", see("Here now", 12))


def finish():
    bad = [l for l in ph.adb("logcat", "-d", out=True).splitlines() if "Process: " + ph.APP in l and "AndroidRuntime" in l]
    check("the app never fell over", not bad, bad[:3] if bad else "")
    shutil.rmtree(prof, ignore_errors=True)
    print("SUMMARY %d / %d" % (sum(ph.results), len(ph.results)))
    sys.exit(ph.results.count(False) > 0)
