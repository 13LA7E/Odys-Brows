"""Uses the tappable page like a finger would (touch events, phone size), then loads it at desktop size.
Usage:  python design/mobile/check_page.py [out folder]
"""
import sys
from pathlib import Path
from playwright.sync_api import sync_playwright

HERE = Path(__file__).resolve().parent
OUT = Path(sys.argv[1]) if len(sys.argv) > 1 else HERE.parent.parent / "out" / "mobile"
OUT.mkdir(parents=True, exist_ok=True)
URL = (HERE.parent.parent / "out" / "mobile" / "page" / "index.html").as_uri()
fails = 0


def check(name, ok, seen=""):
    global fails
    fails += not ok
    print("PASS" if ok else "FAIL", name, "" if ok else seen)


with sync_playwright() as p:
    browser = p.chromium.launch()
    errors = []
    for size in ((424, 860), (360, 700)):
        ctx = browser.new_context(viewport={"width": size[0], "height": size[1]}, has_touch=True, is_mobile=True, device_scale_factor=2)
        page = ctx.new_page()
        page.set_default_timeout(3000)
        page.on("pageerror", lambda e: errors.append(str(e)))
        page.goto(URL)
        page.evaluate("document.fonts.ready")
        page.evaluate("document.getElementById('frame').scrollIntoView({block:'end'})")
        page.wait_for_timeout(200)
        cdp = ctx.new_cdp_session(page)
        ev = page.evaluate

        def touch(kind, x=None, y=None):
            cdp.send("Input.dispatchTouchEvent", {"type": kind, "touchPoints": [] if x is None else [{"x": x, "y": y}]})

        def swipe(x0, y0, x1, y1, stop=False):
            touch("touchStart", x0, y0)
            for i in range(1, 9):
                touch("touchMove", x0 + (x1 - x0) * i / 8, y0 + (y1 - y0) * i / 8)
                page.wait_for_timeout(16)
            if not stop:
                touch("touchEnd")
                page.wait_for_timeout(350)

        def middle(sel):
            b = page.locator(sel).bounding_box()
            return b["x"] + b["width"] / 2, b["y"] + b["height"] / 2

        tag = "at %d:" % size[0]
        open_ = lambda: ev("!document.getElementById('sheet').classList.contains('down')")
        small = lambda: ev("document.getElementById('helm').classList.contains('off')")
        host = lambda: ev("document.querySelector('#helm .addr').textContent")
        check(tag + " nothing wider than the screen", ev("document.documentElement.scrollWidth<=innerWidth"))
        x, y = middle("#helm .addr")
        top = ev("scrollY")
        swipe(x, y, x, y - 300, stop=True)
        at = page.locator("#sheet").bounding_box()["y"]
        page.screenshot(path=str(OUT / ("page-%d-pulling.png" % size[0])))
        touch("touchEnd")
        page.wait_for_timeout(350)
        check(tag + " the trail follows the finger", at > page.locator("#sheet").bounding_box()["y"] + 20, at)
        check(tag + " swipe up opens the trail", open_())
        check(tag + " and does not scroll the page behind", ev("scrollY") == top)
        page.screenshot(path=str(OUT / ("page-%d-trail.png" % size[0])))
        gx, gy = middle("#sheet .grab")
        swipe(gx, gy, gx, gy + 250)
        check(tag + " pulling it down closes it", not open_())
        page.locator("#helm .tr").tap(); page.wait_for_timeout(300)
        check(tag + " the number opens it too", open_())
        page.locator("#sheet [data-tab='Tide tables']").tap(); page.wait_for_timeout(300)
        check(tag + " a tab in it opens", "tides.example" in host() and not open_(), host())
        wx, wy = middle("#web")
        swipe(wx, wy + 100, wx, wy - 100)
        page.wait_for_timeout(200)
        check(tag + " scrolling down shrinks the bar", small() and ev("getComputedStyle(document.getElementById('pill')).opacity") == "1")
        page.screenshot(path=str(OUT / ("page-%d-small.png" % size[0])))
        page.locator("#pill").tap(); page.wait_for_timeout(300)
        check(tag + " a tap brings it back", not small())
        ev("web.scrollTop = 0"); page.wait_for_timeout(200)
        swipe(wx, wy + 100, wx, wy - 60)
        was = small()
        swipe(wx, wy - 100, wx, wy)
        check(tag + " so does scrolling up", was and not small())
        x, y = middle("#helm .addr")
        swipe(x + 60, y, x - 80, y)
        check(tag + " sideways goes to the next tab", "notes.example" in host(), host())
        swipe(x - 60, y, x + 80, y)
        check(tag + " and back", "tides.example" in host(), host())
        touch("touchStart", x, y); page.wait_for_timeout(650); touch("touchEnd"); page.wait_for_timeout(300)
        shown = lambda: ev("!document.getElementById('menu').classList.contains('off')")
        check(tag + " holding the bar opens the menu", shown())
        page.screenshot(path=str(OUT / ("page-%d-menu.png" % size[0])))
        fx, fy = ev("(()=>{const r=document.getElementById('frame').getBoundingClientRect();return [r.x+r.width/2,r.y+60]})()")
        page.touchscreen.tap(fx, fy); page.wait_for_timeout(300)
        check(tag + " a tap beside it closes it", not shown())
        page.locator("#helm .bk").tap(); page.wait_for_timeout(300)
        check(tag + " back shows the new tab", ev("!document.getElementById('home').hidden"))
        page.screenshot(path=str(OUT / ("page-%d-home.png" % size[0])))
        page.locator("#home [data-tab='Star chart (PDF)']").tap(); page.wait_for_timeout(300)
        check(tag + " a star opens its tab", "/star-chart" in host(), host())
        check(tag + " its title can be read", ev("getComputedStyle(web.querySelector('h1')).color") == "rgb(27, 31, 36)")
        check(tag + " no label is cut off", ev("[...document.querySelectorAll('#home .stars button')].every(b=>b.offsetLeft+b.offsetWidth<=innerWidth)"))
        page.screenshot(path=str(OUT / ("page-%d-full.png" % size[0])), full_page=True) if size[0] == 424 else None
        ctx.close()
    page = browser.new_page(viewport={"width": 1280, "height": 860})
    page.on("pageerror", lambda e: errors.append(str(e)))
    page.goto(URL)
    page.wait_for_timeout(400)
    page.screenshot(path=str(OUT / "page-wide.png"))
    page.locator("#helm .tr").click(); page.wait_for_timeout(300)
    check("wide: the mouse works too", page.evaluate("!document.getElementById('sheet').classList.contains('down')"))
    page.evaluate("document.querySelectorAll('img').forEach(i=>i.loading='eager')")
    page.wait_for_timeout(800)
    check("wide: every picture loads", page.evaluate("[...document.images].every(i=>i.naturalWidth)"))
    page.locator("h2").scroll_into_view_if_needed()
    page.screenshot(path=str(OUT / "page-wide-screens.png"), full_page=True)
    check("no script errors", not errors, errors)
    browser.close()
sys.exit(1 if fails else 0)
