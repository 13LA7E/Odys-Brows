"""The phone and the browser together (M-03a): the phone reads the code off a picture of the browser's window, is let in,
comes back after both were restarted, and is shut out once it is removed.
    CAM=<file.png> python android/test/link.py
The simulated phone has to be started with that file as its camera: emulator ... -camera-back imagefile:<file.png>
"""
import os, re, sys, time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from link_common import *
from link_common import ph, pc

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
    ph.sh("input tap %d %d" % n[1:]); time.sleep(.8); ph.tap_exact("Remove"); see("This phone and that"); shot("phone-remove"); ph.tap_exact("Remove"); check("forgotten on the phone", see("Scan the code", 12))
finally:
    pc.kill(p)
finish()
