"""Draws the phone screens: design/mobile/preview/*.html, and out/mobile/page/ (not in git) with the tappable version.
Run render.py, then this once more: the page shows the pictures render.py makes.

The star, the icons and the sky are copied from design/generator/gen2.py (that script writes files when run).
Every layout stretches with the width, so the same files serve 360, 412 and 424 points.
Usage:  python design/mobile/generator/mobile.py
"""
import base64
import random
import shutil
from pathlib import Path

HERE = Path(__file__).resolve().parent
MOBILE = HERE.parent
FONTS = MOBILE.parent / "fonts"
CSS = (HERE / "mobile.css").read_text(encoding="utf-8")

STAR = "M12 2C12.8 8.5 15.5 11.2 22 12C15.5 12.8 12.8 15.5 12 22C11.2 15.5 8.5 12.8 2 12C8.5 11.2 11.2 8.5 12 2Z"
I = {
    "back": "M15 6l-6 6 6 6", "fwd": "M9 6l6 6-6 6", "reload": "M20 12a8 8 0 1 1-2.3-5.6M20 4v5h-5",
    "plus": "M12 5v14M5 12h14", "dl": "M12 7v8m0 0l-3-3m3 3l3-3", "shield": "M12 3l7 3v5c0 5-3 8-7 10-4-2-7-5-7-10V6z",
    "close": "M6 6l12 12M18 6L6 18", "note": "M6 4h9l3 3v13H6zM9 11h6M9 15h6", "up": "M12 19V6m0 0l-5 5m5-5l5 5",
    "moon": "M20 14.5A8 8 0 1 1 9.5 4a6.5 6.5 0 0 0 10.5 10.5z",
    # new here, in the same stroke
    "share": "M12 15V4m0 0L8 8m4-4l4 4M5 13v6h14v-6", "find": "M20 20l-4.5-4.5", "send": "M4 12h15m0 0l-5-5m5 5l-5 5",
    "mark": "M7 4h10v16l-5-4-5 4z", "copy": "M5 15V5h10",
    "finger": "M7 19c1-2 1.2-4 1.2-7a3.8 3.8 0 0 1 7.6 0c0 3-.3 5.500-1.200 8M12 12c0 3.500-.4 6-1.500 8.500M4.700 15c.4-1.200.5-2 .5-3.500a6.800 6.800 0 0 1 11.500-4.900M18.800 11.500c0 2-.1 3.800-.5 5.500",
}


def ico(name, size=20, extra="", sw=1.6):
    d = '<path d="%s"/>' % I[name] if name in I else ""
    return ('<svg width="%d" height="%d" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="%s" '
            'stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">%s%s</svg>' % (size, size, sw, d, extra))


GEAR = ico("", 20, '<path d="M4 7h9M17 7h3M4 17h3M11 17h9"/><circle cx="15" cy="7" r="2"/><circle cx="9" cy="17" r="2"/>')
LOCK = '<span style="color:var(--muted)">%s</span>' % ico("", 14, '<rect x="5" y="11" width="14" height="9" rx="2"/><path d="M8 11V8a4 4 0 0 1 8 0v3"/>')
FIND = ico("find", 20, '<circle cx="11" cy="11" r="6"/>')
COPY = ico("copy", 18, '<rect x="9" y="9" width="10" height="11" rx="2"/>')


def star(size=20, fill="var(--accent)", hollow=False):
    look = 'fill="none" stroke="%s" stroke-width="1.7"' % fill if hollow else 'fill="%s"' % fill
    return '<svg width="%d" height="%d" viewBox="0 0 24 24" aria-hidden="true"><path d="%s" %s/></svg>' % (size, size, STAR, look)


def ib(label, inner, cls="", attrs=""):
    return '<button class="ib %s" aria-label="%s" %s>%s</button>' % (cls, label, attrs, inner)


def sky(n, seed, private=False, clear=None):
    """clear: (right, top, bottom) in percent, where text stands and no star is drawn."""
    random.seed(seed)
    out = []
    for _ in range(n):
        x, y = random.random() * 100, random.random() * 100
        if clear and x < clear[0] and clear[1] < y < clear[2]:
            continue
        if private and random.random() < .4:
            out.append('<circle cx="%.1f%%" cy="%.1f%%" r="%s" fill="none" stroke="#cdd9ee" opacity="%s"/>' % (x, y, random.choice([1.6, 2, 2.6]), random.choice([.25, .35, .5])))
        else:
            out.append('<circle cx="%.1f%%" cy="%.1f%%" r="%s" fill="%s" opacity="%s"/>' % (x, y, random.choice([.6, .7, .8, .9, 1.1, 1.3]), "#cdd9ee" if private else "#fff", random.choice([.25, .35, .45, .55, .7])))
    return '<svg class="fill" aria-hidden="true">%s</svg>' % "".join(out)


STATUS = ('<div class="status" data-system aria-hidden="true"><span>20:11</span><i></i><span style="display:flex;gap:7px">'
          '<svg width="15" height="12" viewBox="0 0 15 12" fill="currentColor"><path d="M7.500 11.500L0 3.200a11 11 0 0 1 15 0z"/></svg>'
          '<svg width="20" height="12" viewBox="0 0 20 12"><rect x=".5" y=".5" width="16" height="11" rx="3" fill="none" stroke="currentColor"/><rect x="2.500" y="2.500" width="9" height="7" rx="1.500" fill="currentColor"/><path d="M18.500 4v4" stroke="currentColor" stroke-width="1.500"/></svg></span></div>')


def strip(dark=False):
    return '<div class="strip%s" data-system></div>' % (" dark" if dark else "")


ASK = '<span class="p">Ask or enter an address</span>'


def address(host, path=""):
    return LOCK + '<span class="one">%s<span class="p">%s</span></span>' % (host, path)


SITE = address("northstar.example", "/essays")


def helm(addr, tabs=5, back=True, cls="", ident="", private=False):
    return ('<div class="helm %s" %s>%s<button class="addr" aria-label="Address">%s</button>%s%s</div>' % (
        cls, ident, ib("Back", ico("back"), "bk") if back else '<span style="width:10px"></span>', addr,
        ib("Open the trail, %d tabs" % tabs, '<span class="count">%d</span>' % tabs, "tr"),
        ib("Assistant", "<span>%s</span>" % star(16, hollow=private), "ai")))


def pill(host="northstar.example", cls="", ident=""):
    return '<button class="pill %s" %s aria-label="Show the bar"><span>%s<span style="all:unset">%s</span></span></button>' % (cls, ident, LOCK.replace('width="14" height="14"', 'width="12" height="12"'), host)


ARTICLE = ('<header><b>Northstar</b><span>Essays</span></header><article><h1>Reading the sky before there were maps</h1>'
           '<div class="by">By Ines Marlowe, 8 minute read</div>'
           '<p>Long before charts and compasses, sailors crossed open water by memorising where stars rose and set. A single bright point near the horizon could hold a heading for hours.</p>'
           '<p>Navigators learned a small set of guide stars and the order they appeared through the night. As one climbed too high to be useful, the next one took over.</p>'
           '<p>The method was less about the stars themselves than about patience: the same sky, read the same way, night after night.</p>'
           '<p>Clouds were the real test. When the guide star was hidden, they steered by the swell under the hull and the wind on one cheek until the sky opened again.</p>'
           '<p>Little of this was written down. It was sung, repeated and corrected on the water, by people who had already made the crossing.</p>'
           '<p>What survives are the names. Many of the guide stars are still called after the islands they pointed to.</p>'
           '<p>Look up on a clear night, far from the harbour lights, and the old road is still there: one bright point near the horizon, and another waiting to take its place.</p></article>')


def web(inner=ARTICLE, shift=0, attrs=""):
    body = '<div style="margin-top:-%dpx">%s</div>' % (shift, inner) if shift else inner
    return '<div class="web" data-site %s>%s</div>' % (attrs, body)


POINTS = [(22, 31, "New tab"), (54, 7, "Tide tables"), (48, 44, "Lecture notes, week 9"), (66, 25, "Train timetable"), (36, 70, "Recipe: lentil soup"), (13, 90, "Search: celestial navigation")]
PROTO = [(16, 8, "New tab"), (30, 34, "Search: celestial navigation"), (44, 14, "Reading the sky before maps"), (62, 50, "Star chart (PDF)"), (22, 66, "Tide tables"), (38, 88, "Lecture notes, week 9")]
EDGES = [(0, 1), (1, 2), (2, 3), (2, 4), (4, 5)]


def constellation(points=POINTS, edges=EDGES, private=False, extra="", label=True):
    ink = "#cdd9ee" if private else "#fff"
    out = "".join('<line x1="%s%%" y1="%s%%" x2="%s%%" y2="%s%%" stroke="%s" stroke-opacity="%s" %s/>' % (
        points[a][:2] + points[b][:2] + (ink, ".25" if private else ".18", 'stroke-dasharray="3 4"' if private else "")) for a, b in edges)
    for i, (x, y, _) in enumerate(points):
        if i == 0:
            out += '<circle cx="%s%%" cy="%s%%" r="14" fill="var(--bg)" stroke="var(--accent)" stroke-opacity=".45"/>' % (x, y)
            look = 'fill="none" stroke="var(--accent)" stroke-width="1.700"' if private else 'fill="var(--accent)"'
            out += '<svg x="%s%%" y="%s%%" width="20" height="20" viewBox="0 0 24 24" overflow="visible" style="transform:translate(-10px,-10px)"><path d="%s" %s/></svg>' % (x, y, STAR, look)
        elif private:
            out += '<circle cx="%s%%" cy="%s%%" r="4" fill="var(--bg)" stroke="var(--pnode)" stroke-width="1.400"/>' % (x, y)
        else:
            out += '<circle cx="%s%%" cy="%s%%" r="%s" fill="#fff" opacity=".92"/>' % (x, y, [0, 3, 3.6, 3, 3.3, 2.8, 3][i])
    names = "".join('<button class="%s" style="left:%s%%;top:%s%%" data-tab="%s">%s</button>' % ("on" if i == 0 else "", x, y, t, t) for i, (x, y, t) in enumerate(points)) if label else ""
    return '<div class="stars"><svg class="fill" aria-hidden="true">%s%s</svg>%s</div>' % (out, extra, names)


HELLO = ('<div class="hello">Good evening<b>20:11</b>Wednesday, 18 November%s</div>')
HINT = "<p>Your open tabs, drawn as a trail. Tap a star to jump back to it.</p>"


def newtab(hint=True, stars=None):
    return sky(120, 21, clear=(68, 7, 29)) + HELLO % (HINT if hint else "") + ib("Settings", GEAR, "gear") + (constellation() if stars is None else stars)


ROWS = [("Search: celestial navigation", 0), ("Reading the sky before maps", 1), ("Star chart (PDF)", 1), ("Tide tables", 0), ("Lecture notes, week 9", 0)]


def trail(active=1, rows=ROWS, attrs=""):
    mid = lambda i: 24 + 48 * i
    lines = '<line x1="28" y1="%d" x2="28" y2="%d" stroke="#fff" stroke-opacity=".16"/>' % (mid(0), mid(len(rows)))
    parent = 0
    for i, (_, lvl) in enumerate(rows):
        if lvl == 0:
            parent = i
        else:
            lines += '<path d="M28 %d V%d Q28 %d 36 %d H48" fill="none" stroke="#fff" stroke-opacity=".16"/>' % (mid(parent), mid(i) - 8, mid(i), mid(i))
    first = mid(len(rows)) + 24 + 36 + 24
    lines += '<line x1="28" y1="%d" x2="28" y2="%d" stroke="#fff" stroke-opacity=".12" stroke-dasharray="2 5"/>' % (first, first + 48)
    out = "".join('<div class="row %s %s" data-row="%s"><span class="n">%s</span><button class="t one" data-tab="%s">%s</button>%s</div>' % (
        "kid" if lvl else "", "on" if i == active else "", t, star(16), t, t, ib("Close this tab", ico("close", 18), "x")) for i, (t, lvl) in enumerate(rows))
    out += '<div class="row new" data-row="New tab"><span class="n">%s</span><button class="t" data-tab="New tab">New tab</button></div>' % ico("plus", 11, sw=2.4)
    out += '<div class="earlier">Closed earlier</div>'
    for t, old in (("Train timetable", ""), ("Recipe: lentil soup", "old")):
        out += '<div class="row gone %s"><span class="n"></span><button class="t one">%s</button><button class="again">Relight</button></div>' % (old, t)
    spaces = ('<div class="spaces">%s</div>' % (
        "".join('<button class="sp %s">%s<i></i>%s</button>' % ("on" if n == "Home" else "", star(13, "var(--strong)"), n) for n in ("Home", "Work", "Personal")) + '<span class="gap"></span>'
        + ib("New private tab", ico("moon", 19)) + ib("Settings", GEAR)))
    return '<div class="sheet" %s>%s<div class="grab"></div>%s<div class="list"><svg width="60" height="480">%s</svg>%s</div></div>' % (attrs, sky(34, 9), spaces, lines, out)


def li(icon, name, right="", tag="button"):
    return '<%s class="li">%s<b>%s</b>%s</%s>' % (tag, icon, name, right, tag)


RING = ('<svg width="20" height="20" viewBox="4 4 24 24" aria-hidden="true"><circle cx="16" cy="16" r="11" fill="none" stroke="#fff" stroke-opacity=".14" stroke-width="3"/>'
        '<circle cx="16" cy="16" r="11" fill="none" stroke="var(--accent)" stroke-width="3" stroke-linecap="round" stroke-dasharray="42.800 26.300" transform="rotate(-90 16 16)"/></svg>')


def menu(cls="", ident=""):
    acts = "".join('<button>%s%s</button>' % (i, n) for i, n in ((ico("back"), "Back"), (ico("fwd"), "Forward"), (ico("reload"), "Reload"), (ico("share"), "Share")))
    return ('<div class="card %s" %s><div style="padding:18px 18px 8px"><div class="one" style="font-weight:500">Reading the sky before maps</div><div class="sub">northstar.example</div></div>'
            '<div class="acts">%s</div><div class="hair"></div>%s</div>' % (cls, ident, acts, "".join((
                li(ico("shield"), "Shields", '<small>12 blocked</small><span class="sw on" role="img" aria-label="On"></span>'),
                li(ico("send"), "Send to your computer"), li(FIND, "Find in page"), li(ico("note"), "Reading view"),
                li(ico("mark"), "Add to bookmarks"), li(RING, "Downloads", "<small>62%</small>")))))


def keyboard():
    row = lambda s: "<div>%s</div>" % "".join("<span>%s</span>" % c for c in s)
    return ('<div class="keys" data-system aria-hidden="true">%s%s<div><span class="m">&#8679;</span>%s<span class="m">&#9003;</span></div>'
            '<div><span class="m">?123</span><span>,</span><span class="w"></span><span>.</span><span class="m">Go</span></div></div>'
            % (row("qwertyuiop"), row("asdfghjkl"), "".join("<span>%s</span>" % c for c in "zxcvbnm")))


def typing():
    card = ('<div class="card" style="bottom:380px;overflow:hidden"><button class="li" style="min-height:68px"><span style="flex:1;color:var(--text)"><span style="font-size:22px;color:var(--strong)">= 180.34 cm</span></span><small>Copy</small>%s</button>'
            '<div class="hair"></div>%s</div>' % (COPY, li(FIND, "5 ft 11 in to cm", "<small>Search</small>")))
    bar = ('<div class="helm" style="bottom:312px"><span class="ib">%s</span><span class="addr"><span class="one" style="color:var(--text)">5 ft 11 in to cm<i class="caret"></i></span></span>%s%s</div>'
           % (star(16), ib("Clear", ico("close", 18)), ib("Go", '<span style="background:var(--accent);color:var(--on)">%s</span>' % ico("up", 18, sw=2), "ai")))
    return newtab(hint=False, stars="") + card + bar + keyboard()


def answer():
    mini = ('<svg width="76" height="30" viewBox="0 0 76 30" aria-hidden="true"><path d="M8 21L36 8L66 20" fill="none" stroke="#fff" stroke-opacity=".25"/>'
            '<circle cx="8" cy="21" r="3" fill="#fff" opacity=".9"/><circle cx="36" cy="8" r="3.400" fill="#fff" opacity=".9"/><circle cx="66" cy="20" r="2.600" fill="#fff" opacity=".9"/></svg>')
    card = ('<div class="card" style="bottom:118px;padding:20px 20px 4px"><div style="display:flex;gap:8px"><div style="font-size:15.5px;line-height:1.6;flex:1">They fell back on other guide stars that rose or set near the same point on the horizon, and on swell direction and wind. The essay describes it as reading the same sky in a different order.</div>'
            '<span style="margin:-14px -14px 0 0">%s</span></div><div class="chips">%s<span class="chip">northstar.example</span><span class="chip">Star chart (PDF)</span></div>'
            '<div style="display:flex;align-items:center;justify-content:space-between;margin:8px -14px 0 0"><span class="sub" style="font-size:12.5px">Answered by your Odysseus server</span><button class="tap go">Continue</button></div></div>' % (ib("Close the answer", ico("close", 18)), mini))
    bar = ('<div class="helm" style="min-height:78px"><span class="ib">%s</span><span style="flex:1;padding:0 4px">What did navigators use when the guide star was hidden?</span>%s</div>'
           % (star(16), ib("Ask again", '<span style="background:var(--accent);color:var(--on)">%s</span>' % ico("up", 18, sw=2), "ai")))
    return sky(8, 14) + web() + '<div class="dim"></div>' + card + bar + strip()


def private():
    pts = [(14, 45, "Private tab"), (40, 8, "Gift ideas"), (62, 62, "Clinic opening hours")]
    return (sky(90, 5, True, (97, 14, 43)) + '<span style="position:absolute;left:24px;top:84px;color:var(--accent)">%s</span>' % ico("moon", 24, sw=1.7)
            + '<div class="voyage"><h1>Private voyage</h1><p>These tabs leave no trail behind. Nothing you open here is kept once you close them.</p>'
              '<ul><li>History is not saved</li><li>Cookies and site data are cleared on close</li><li>Shields stay on</li></ul></div>'
            + constellation(pts, [(0, 1), (0, 2)], True).replace('class="stars"', 'class="stars" style="top:500px;bottom:130px"')
            + helm(ASK, 3, False, private=True) + strip())


def signin():
    form = ('<header><b style="font-family:inherit">Harbour Library</b><span>Help</span></header><article><h1 style="font-family:inherit;font-size:28px">Sign in</h1>'
            '<label>Email<span></span></label><label>Password<span></span></label><div class="go">Sign in</div></article>')
    card = ('<div class="card" style="padding:18px"><div style="display:flex;align-items:center;gap:14px"><span style="color:var(--accent)">%s</span><div style="flex:1;min-width:0"><div style="font-weight:500">Sign in to harbour.example</div>'
            '<div class="sub one">reader@harbour.example</div></div></div><button class="fillbtn" style="margin-top:16px">Fill with fingerprint</button>'
            '<div style="display:flex;justify-content:space-between;margin:4px -10px -12px"><button class="tap">Another login</button><button class="tap">Not now</button></div></div>' % ico("finger", 30, sw=1.5))
    return sky(8, 14) + web(form) + card + helm(address("harbour.example", "/login"), 5) + strip(True)


def sync():
    random.seed(3)
    cells = ""
    eye = lambda x, y: '<path d="M%d %dh7v7h-7z" fill="none" stroke="#e8ecef"/><path d="M%d %dh3v3h-3z" fill="#e8ecef"/>' % (x, y, x + 2, y + 2)
    for y in range(21):
        for x in range(21):
            if (x < 8 and y < 8) or (x > 12 and y < 8) or (x < 8 and y > 12):
                continue
            if random.random() < .48:
                cells += "M%d %dh1v1h-1z" % (x, y)
    code = ('<svg width="128" height="128" viewBox="-.5 -.5 22 22" style="position:absolute;left:34px;top:34px;opacity:.55" aria-hidden="true"><path d="%s" fill="#e8ecef"/>%s</svg>' % (cells, eye(0, 0) + eye(14, 0) + eye(0, 14)))
    frame = ('<svg class="fill" viewBox="0 0 196 196" fill="none" stroke="var(--accent)" stroke-width="2" stroke-linecap="round" aria-hidden="true"><path d="M2 40V22a20 20 0 0 1 20-20h18M156 2h18a20 20 0 0 1 20 20v18M194 156v18a20 20 0 0 1-20 20h-18M40 194H22a20 20 0 0 1-20-20v-18"/></svg>')
    rows = "".join('<div class="set"><div><b>%s</b><small>%s</small></div><button class="ib" role="switch" aria-checked="%s" aria-label="%s"><span class="sw %s"></span></button></div>' % (n, d, "true" if on else "false", n, "on" if on else "") for n, d, on in (
        ("Open tabs", "See and send tabs both ways.", 1), ("Bookmarks", "The same list on every device.", 1), ("History", "Private tabs are never included.", 1), ("Passwords", "Asks for your fingerprint first.", 0)))
    return (sky(8, 14) + '<div class="own"><h1>Your devices</h1><p class="sub">On your computer, open Settings, then Devices, and point the camera at the code.</p>'
            '<div class="scan">%s%s</div><p class="sub" style="text-align:center;font-size:13px;margin:0 0 14px">Encrypted between your devices. No server of ours in between.</p>%s</div>' % (frame, code, rows)
            + helm('<span class="p">constellations://</span><span style="margin-left:-9px">devices</span>', 5) + strip())


def sent():
    pts = [(22, 24, "New tab"), (54, 5, "Tide tables"), (48, 36, "Lecture notes, week 9"), (30, 58, "Recipe: lentil soup")]
    x, y = 74, 60
    extra = ('<line x1="48%%" y1="36%%" x2="%d%%" y2="%d%%" stroke="var(--accent)" stroke-opacity=".4" stroke-dasharray="3 4"/><circle cx="%d%%" cy="%d%%" r="11" fill="var(--bg)" stroke="var(--accent)" stroke-opacity=".5"/><circle cx="%d%%" cy="%d%%" r="4" fill="var(--accent)"/>' % (x, y, x, y, x, y))
    card = ('<div class="card" style="padding:18px 18px 6px"><div class="sub">From your computer, just now</div><div class="one" style="font-size:16px;font-weight:500;margin-top:6px">Star chart (PDF)</div><div class="sub">northstar.example</div>'
            '<div style="display:flex;margin:4px 0 0 -14px"><button class="tap go">Open now</button><button class="tap">Keep in the trail</button></div></div>')
    return newtab(stars=constellation(pts, [(0, 1), (1, 2), (2, 3)], extra=extra).replace('class="stars"', 'class="stars" style="bottom:246px"')) + card + helm(ASK, 5, False) + strip()


SCREENS = [
    ("NewTab", "New tab", "Your open tabs are stars. Tap one to go back to it.", newtab() + helm(ASK, 6, False) + strip()),
    ("Reading", "Reading", "The page gets the whole screen, with one bar near your thumb.", sky(8, 14) + web() + helm(SITE) + strip(True)),
    ("ReadingScrolled", "Reading, scrolled down", "The bar shrinks to the site’s name. Scroll up or tap it to bring it back.", sky(8, 14) + web(shift=236) + pill() + strip(True)),
    ("Trail", "The trail", "Swipe up on the bar. Spaces on top, open tabs with their branches, closed ones below.", sky(8, 14) + web() + '<div class="dim"></div>' + trail() + helm(SITE) + strip()),
    ("Typing", "Typing", "Suggestions and answers sit right above the keyboard.", typing()),
    ("Answer", "Asking the AI", "The bar grows into your question, and the answer comes above it with its sources.", answer()),
    ("PageMenu", "Page menu", "Hold the bar. Shields, sharing and sending the page to your computer.", sky(8, 14) + web() + '<div class="dim"></div>' + menu() + helm(SITE) + strip()),
    ("Private", "Private tabs", "Hollow stars, a dashed trail and lilac, as on the computer.", private()),
    ("SignIn", "Signing in", "A saved login is filled in after your fingerprint.", signin()),
    ("Devices", "Pairing with your computer", "Scan one code, then choose what is shared.", sync()),
    ("SentTab", "A tab arrives", "A page sent from your computer shows up as a new star.", sent()),
]


def fonts(embed):
    out = ""
    for w in (400, 500, 600, 700):
        f = "familjen-grotesk-latin-%d-normal.woff2" % w
        src = "data:font/woff2;base64," + base64.b64encode((FONTS / f).read_bytes()).decode() if embed else "../../fonts/" + f
        out += "@font-face{font-family:'Familjen Grotesk';font-weight:%d;font-display:block;src:url('%s') format('woff2')}\n" % (w, src)
    if not embed:
        for fam, f, w in (("Serif", "LiberationSerif-Regular", 400), ("Serif", "LiberationSerif-Bold", 700), ("Sans", "LiberationSans-Regular", 400)):
            out += "@font-face{font-family:'Fixture %s';font-weight:%d;src:url('../../../ui/fixtures/fonts/%s.ttf') format('truetype')}\n" % (fam, w, f)
    return out


def phone(name, body):
    return '<div class="phone%s">%s%s</div>' % (" private" if name == "Private" else "", body, STATUS)


def main():
    out = MOBILE / "preview"
    out.mkdir(exist_ok=True)
    for name, title, _, body in SCREENS:
        (out / (name + ".html")).write_text('<!doctype html>\n<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width">\n<title>%s</title>\n<style>\n%s%shtml,body{margin:0;height:100%%;background:#000}\n</style></head>\n<body>%s</body></html>\n' % (title, fonts(False), CSS, phone(name, body)), encoding="utf-8")
    print(len(SCREENS), "screens")
    template = HERE / "page.html"
    if template.exists():
        page = template.read_text(encoding="utf-8")
        proto = phone("proto", '<div class="layer" id="home">%s</div><div class="layer" id="site" hidden>%s%s</div><div class="dim off" id="dim"></div>%s%s%s%s%s' % (
            newtab(stars=constellation(PROTO, [(0, 1), (1, 2), (1, 3), (1, 4), (4, 5)])), sky(8, 14), web(attrs='id="web" tabindex="0"'), trail(-1, attrs='id="sheet"'), menu("off", 'id="menu"'), helm(ASK, 5, True, ident='id="helm"'), pill(cls="off", ident='id="pill"'), strip()))
        shots = "".join('<figure><img src="png/%s.png" width="424" height="933" loading="lazy" alt="%s"><figcaption><b>%s</b>%s</figcaption></figure>' % (n, t, t, d) for n, t, d, _ in SCREENS)
        dest = MOBILE.parent.parent / "out" / "mobile" / "page"
        (dest / "png").mkdir(parents=True, exist_ok=True)
        for f in (MOBILE / "png").glob("*.png"):
            shutil.copy(f, dest / "png")
        (dest / "index.html").write_text(page.replace("/*FONTS*/", fonts(True)).replace("/*CSS*/", CSS).replace("<!--PROTO-->", proto).replace("<!--SHOTS-->", shots), encoding="utf-8")


if __name__ == "__main__":
    main()
