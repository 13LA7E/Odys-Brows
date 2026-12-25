"""Draws design/mobile/preview/*.html to design/mobile/png/*.png (424 x 933 points at 3x) and checks the layout.

At 360, 412 and 424 points wide: no page errors, no text cut off that should not be, nothing outside the screen,
every button at least 48 x 48 points and none on top of another, and only the colours of docs/DESIGN.md.
Usage:  python design/mobile/generator/mobile.py && python design/mobile/render.py [--check]
"""
import re
import sys
from pathlib import Path
from playwright.sync_api import sync_playwright

HERE = Path(__file__).resolve().parent
PROBLEMS = r"""() => {
  const out = [], W = innerWidth, H = innerHeight, sys = e => e.closest('[data-system],[data-site]');
  const seen = [];
  for (const b of document.querySelectorAll('.phone button')) {
    const r = b.getBoundingClientRect(), n = b.getAttribute('aria-label') || b.textContent.trim();
    if (!r.width) continue;
    if (r.width < 47.5 || r.height < 47.5) out.push(`small button ${n}: ${r.width.toFixed(0)}x${r.height.toFixed(0)}`);
    const inList = b.closest('.list');
    if (!inList && (r.left < -13 || r.right > W + .5 || r.top < 0 || r.bottom > H + .5)) out.push(`outside: ${n}`);
    // what a finger at its middle hits, unless something covers it on purpose
    seen.push([b, r, n]);
  }
  for (let i = 0; i < seen.length; i++) for (let j = i + 1; j < seen.length; j++) {
    const [a, p, n] = seen[i], [b, q, m] = seen[j];
    if (a.parentElement !== b.parentElement || a.contains(b)) continue;
    const w = Math.min(p.right, q.right) - Math.max(p.left, q.left), h = Math.min(p.bottom, q.bottom) - Math.max(p.top, q.top);
    if (w > 1 && h > 1) out.push(`overlap: ${n} / ${m} ${w.toFixed(0)}x${h.toFixed(0)}`);
  }
  for (const e of document.querySelectorAll('.phone *')) {
    if (sys(e) || e.closest('svg') || !e.childNodes.length) continue;
    const own = [...e.childNodes].some(c => c.nodeType === 3 && c.textContent.trim());
    if (!own) continue;
    const g = document.createRange(); g.selectNodeContents(e);
    const r = g.getBoundingClientRect();
    if (r.right > W + .5 || r.left < 0) out.push(`text outside: ${e.textContent.trim().slice(0, 40)}`);
    if (e.scrollWidth > e.clientWidth + 1 && getComputedStyle(e).display !== 'inline' && !e.closest('.addr')) out.push(`cut off: ${e.textContent.trim().slice(0, 40)}`);
  }
  return out;
}"""


def colours():
    allowed = set(re.findall(r"#[0-9a-f]{3,6}\b", (HERE.parent.parent / "docs" / "DESIGN.md").read_text(encoding="utf-8").lower())) | {"#fff"}
    css = (HERE / "generator" / "mobile.css").read_text(encoding="utf-8")
    ours = "\n".join(l for l in css.splitlines() if not re.match(r"\.(web|keys|status|strip)", l))
    py = (HERE / "generator" / "mobile.py").read_text(encoding="utf-8")
    return sorted(set(re.findall(r"#[0-9a-f]{6}\b|#[0-9a-f]{3}\b", (ours + py).lower())) - allowed)


def main():
    bad = ["colour not in DESIGN.md: " + c for c in colours()]
    with sync_playwright() as p:
        browser = p.chromium.launch()
        for width, height in ((424, 933), (412, 892), (360, 780)):
            page = browser.new_page(viewport={"width": width, "height": height}, device_scale_factor=3)
            page.on("pageerror", lambda e: bad.append(str(e)))
            for f in sorted((HERE / "preview").glob("*.html")):
                page.goto(f.resolve().as_uri())
                page.evaluate("document.fonts.ready")
                bad += ["%s at %d: %s" % (f.stem, width, x) for x in page.evaluate(PROBLEMS)]
                out = HERE / "png" if width == 424 else HERE.parent.parent / "out" / "mobile" / str(width)
                if width != 424 or "--check" not in sys.argv:
                    out.mkdir(parents=True, exist_ok=True)
                    page.screenshot(path=str(out / (f.stem + ".png")))
        browser.close()
    print("\n".join(bad) or "all screens fine at 424, 412 and 360")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
