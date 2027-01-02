# G-01: blur over a live page

Shows that our own HTML can be see-through and blur the page and a playing video behind it, live, with the
ready-made CEF 158 and no patch. `run.py` (Linux, pictures), `cost.py` (Linux, what it costs), `windows.py`.

- CSS `backdrop-filter` sees nothing of a page in another window (how the program stacks them today, D-017).
- Inside **one** window Chromium's display compositor merges the views' drawings before it applies filters
  (`SurfaceAggregator`, "merge_pass"), so the filter of an overlay view sees the page below it.
- CEF gives windowed browsers an opaque background (`BrowserSettings.background_color`, alpha is ignored).
  DevTools' `Emulation.setDefaultBackgroundColorOverride` with alpha 0 takes it away again, after each load.
