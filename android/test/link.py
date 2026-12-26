"""The phone and the browser together (M-03a): the phone reads the code off a picture of the browser's window, is let in,
comes back after both were restarted, and is shut out once it is removed.
    CAM=<file.png> python android/test/link.py
The simulated phone has to be started with that file as its camera: emulator ... -camera-back imagefile:<file.png>
"""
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
pc.host.fake_keyring()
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


def browser():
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
    tap("Settings", 15); time.sleep(.6); ph.scroll_to("Your devices"); tap("Your devices"); time.sleep(1)


ph.sh("pm clear %s" % ph.APP); ph.sh("pm grant %s android.permission.CAMERA" % ph.APP)
p = browser()
try:
    app(); check("the page says what to do", see("On your computer, open Settings")); shot("phone-empty")
    photograph(); tap("Scan the code"); time.sleep(1); shot("phone-scan")
    asked = pc.wait(lambda: devices().get("asked"), 20, .3)
    check("the camera read the code and the computer asks", asked, asked)
    check("the phone says to look there", see("Now say yes")); shot("phone-waits")
    button("Add"); check("connected on both sides", see("Here now", 12) and len(devices()["items"]) == 1, [n[0] for n in ph.names()][:9]); shot("phone-paired")
finally:
    pc.kill(p)
app(); time.sleep(4); now = [n[0] for n in ph.names()]
check("the computer is off: said so", any("Not reachable now" in n for n in now), now[:9])
p = browser()
try:
    app(); check("both restarted: here again without a code", see("Here now", 12))
    # The first address it remembers is no longer right, the next one is. (That none is right: `find.sh`; the simulator
    # lets no question to everybody out.)
    ph.sh("am force-stop %s" % ph.APP); f = "shared_prefs/settings.xml"
    ph.sh("run-as %s sed -i -E 's/(&quot;at&quot;:)\\[[^]]*\\]/\\1[\\&quot;192.168.250.250\\&quot;,\\&quot;10.0.2.2\\&quot;]/' %s" % (ph.APP, f))
    kept = lambda: re.search(r"at&quot;:(\[.*?\])", ph.sh("run-as %s cat %s" % (ph.APP, f)) or "")
    check("the phone now remembers a wrong address", kept() and kept()[1].count(",") == 1 and "192.168.250.250" in kept()[1], kept() and kept()[1])
    app(); check("its first address is wrong: the next one is tried", see("Here now", 15))
    check("and the wrong one is dropped", "250.250" not in kept()[1])
    button("Remove"); button("Remove"); pc.wait(lambda: not devices()["items"], 5, .2)
    # Without devices the browser listens to nobody; it does again while it shows a code.
    button("Show the code"); app()
    check("removed at the computer: shut out, and told", see("It no longer knows", 12), [n[0] for n in ph.names()][:9])
    n = next((n for n in ph.names() if "It no longer knows" in n[0]), None)
    ph.sh("input tap %d %d" % n[1:]); time.sleep(.8); shot("phone-remove"); ph.tap_exact("Remove"); check("forgotten on the phone", see("Scan the code", 12))
finally:
    pc.kill(p)
bad = [l for l in ph.adb("logcat", "-d", out=True).splitlines() if "Process: " + ph.APP in l and "AndroidRuntime" in l]
check("the app never fell over", not bad, bad[:3] if bad else "")
shutil.rmtree(prof, ignore_errors=True)
print("SUMMARY %d / %d" % (sum(ph.results), len(ph.results)))
sys.exit(ph.results.count(False) > 0)
