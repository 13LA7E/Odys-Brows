"""How smooth the app's own movement is on a phone: frames drawn, frames late, slowest ones, for each gesture.
    python android/test/smooth.py [app id] [name ...]     (adb in the PATH, one phone, unlocked)
Pages come from the test site of phone.py. The app's tabs are used: run it on the test copy, not on the owner's.
"""
import re, sys, threading, time
from http.server import ThreadingHTTPServer
import phone
from phone import adb, sh

APP = sys.argv[1] if len(sys.argv) > 1 else "browser.constellations.android.beside"
phone.APP = APP
ThreadingHTTPServer.allow_reuse_address = True
threading.Thread(target=ThreadingHTTPServer(("127.0.0.1", phone.PORT), phone.Site).serve_forever, daemon=True).start()
adb("reverse", "tcp:%d" % phone.PORT, "tcp:%d" % phone.PORT)
W, H = map(int, re.findall(r"(\d+)x(\d+)", sh("wm size"))[-1])
D = int(re.findall(r"\d+", sh("wm density"))[-1]) / 160
BAR = int(H - 60 * D)


def swipe(x1, y1, x2, y2, ms):
    sh("input swipe %d %d %d %d %d" % (x1, y1, x2, y2, ms))


def measure(name, act, times=4):
    if APP + "/" not in sh("dumpsys window | grep mCurrentFocus"):
        print("%-22s left out: another app is in front" % name)
        return
    phone.wake()  # the pill is narrower than the swipes along the bar
    sh("dumpsys gfxinfo %s reset" % APP)
    for _ in range(times):
        act()
    t = sh("dumpsys gfxinfo " + APP)
    g = lambda k: (re.search(k + r": (\d+)", t) or [0, "?"])[1]
    late = re.search(r"Janky frames: (\d+) \(([\d.]+)%\)", t)
    print("%-22s %4s frames, late %5s%%, half within %3s ms, 90%% %3s, 99%% %3s" % (name, g("Total frames rendered"), late and late[2], g("50th percentile"), g("90th percentile"), g("99th percentile")), flush=True)


def trail():
    swipe(W * .4, BAR, W * .4, H * .45, 220); time.sleep(.5); sh("input keyevent BACK"); time.sleep(.5)


def sideways():
    swipe(W * .7, BAR, W * .25, BAR, 160); time.sleep(.6); swipe(W * .25, BAR, W * .7, BAR, 160); time.sleep(.6)


def menu():
    swipe(W * .4, BAR, W * .4, BAR, 650); time.sleep(.4); sh("input keyevent BACK"); time.sleep(.4)


def typing():
    sh("input tap %d %d" % (W * .4, BAR)); time.sleep(.7); sh("input text two"); time.sleep(.5); sh("input keyevent BACK"); time.sleep(.3); sh("input keyevent BACK") if "mInputShown=true" in sh("dumpsys input_method") else None; time.sleep(.6)


def scroll():
    swipe(W / 2, H * .7, W / 2, H * .3, 200); time.sleep(.6); swipe(W / 2, H * .3, W / 2, H * .7, 200); time.sleep(.6)


ALL = {"scroll": scroll, "trail": trail, "sideways": sideways, "menu": menu, "typing": typing}
if __name__ == "__main__":
    for p in ("/two", "/hold", "/tall"):
        phone.go(p)
    print(sh("dumpsys display | grep -m1 -oE 'mActiveRenderFrameRate=[0-9.]+'").strip())
    for n in sys.argv[2:] or ALL:
        phone.wake(); BAR = int(phone.see("Page menu", 3)[2])  # it stands higher over a page with a bar of its own
        measure(n, ALL[n])
