# Decisions

Each decision has an ID, a status and its reasons. Statuses:

- **Accepted**: the owner agreed. Build on it; don't reopen it without the owner.
- **Proposed**: an agent's recommendation waiting for the owner.
- **Open**: not decided; a Phase 0 task or the owner settles it.
- **Superseded by D-xxx**: kept for history.

Research for the original decisions was done on 18–19 Nov 2026. Facts marked *unverified* were not confirmed then; check them before relying on them. Sources are at the end.

---

## D-001 Platforms: Windows and Linux only. Accepted

The owner doesn't care about macOS. That removes Apple signing and notarization and the need for Mac hardware.

## D-002 Separate product on its own branch. Accepted

Not part of Odyssey. The code lives in the same GitHub repo, `13LA7E/Odys-Brows`, on the branch **`Constellations`** (the owner created it on 19 Nov 2026). Odyssey stays on `main`, untouched. P0-00 removes Odyssey's files from the Constellations branch and adds this project. Useful Odyssey code is copied in, not linked. Agents push every finished task to `Constellations` and never touch `main`.

## D-003 Engine: bundled Chromium through CEF, "Chrome runtime / Chrome style". Accepted (confirm in Phase 0)

Why:
- The built-in webview on Linux is WebKitGTK, which is weaker than Chromium. Bundling one engine gives the same behaviour on both systems.
- **The owner wants extensions.** That rules out Electron: Electron says it does not support arbitrary Chrome Web Store extensions and that full compatibility is a non-goal. It loads only unpacked extensions, doesn't remember them between runs, and supports only a subset of the APIs.
- A CEF maintainer said extensions will be fully supported with the **Chrome runtime** (not the older Alloy runtime). Since CEF M125 the Chrome bootstrap is the path forward. Switching is `CefSettings.chrome_runtime = true`.

Risks to settle in Phase 0:
- Does Chrome style let us draw our own UI with no Chrome toolbar or tab strip? *Unverified.*
- How complete is extension support in current CEF builds? *Unverified.*
- If CEF can't do both, the next option is a Chromium fork (much heavier). Don't go there without the owner.
- **P0-05 results (Windows, 19 Nov 2026; Linux not tested).** Details and screenshots: `spike/p0-05-extensions/README.md`.

  | Check | Windows | Linux |
  |---|---|---|
  | No Chrome toolbar / tab strip in our window | Yes, by default (Views + Chrome style, toolbar type NONE) | Yes (own frameless windows; CEF 156.0.31, 14 Dec 2026) |
  | Install from the Chrome Web Store page | Works ("Add to Chrome" → Chrome's prompt → installed), despite a "Switch to Chrome" banner | Works: Chrome's prompt appears; the app installs its own copy and Chromium's is cancelled (`linux_webstore.py`, Dark Reader) |
  | Install unpacked (`--load-extension`) | Works (per launch) | Works, while running, over the private DevTools pipe (`extensions.py`, `ext_live.py`) |
  | Background service worker (uBOL, Bitwarden, Dark Reader) | Running | Running (Dark Reader and test extensions; uBOL and Bitwarden not tried) |
  | Content scripts (Dark Reader) | Work | Work |
  | Network blocking (uBOL, declarativeNetRequest) | Works | Works with a test extension's rules (uBOL not tried) |
  | Options page | Works as a tab | Works as a tab |
  | Action popup | No button to open it (no toolbar); the popup page works as a tab | Opens from our notch button in a window of its own |

  **Linux (L-13, 14 Dec 2026):** done with the results above. Extension-opened tabs and windows become tabs (Chromium's window is made transparent for the moment it exists); extensions registered by other programs are not taken in (`--disable-default-apps`, which covers the Windows registry too: unverified on Windows). Our copies of extensions do not update themselves and their CRX signature is not checked (both OSes).

  **D-003 re-confirmed on Windows** for what extensions need. Problems written up for the owner: extension-opened tabs appear in a native Chrome window outside our UI; Chrome's registry-registered external extensions are picked up and even downloaded into our profile; the popup needs our own button (P6-02). Linux: see above.
- Found in P0-04: a Chrome style window can host **only one Chrome style BrowserView at a time** (`cef_types_runtime.h`). Tabs therefore need to swap the page view in and out of the window. Swapping without losing the page is *unverified*; test it in P1-02.

## D-004 Own engine: no. Accepted

Writing a browser engine is a decade-scale effort for funded teams. Servo started in 2012 and is still 0.x; Ladybird is pre-alpha with a full-time team. We build everything **above** the engine.

## D-005 Thin engine interface. Accepted

All browser code talks to the engine through our own small trait (`engine-api` crate), never to CEF directly. One implementation now (`engine-cef`). Reasons: keeps CEF details in one place, makes the code testable, and leaves the door open to Servo later (it reached crates.io as v0.1.0 in April 2026). Keep the trait small: only what the browser uses.

## D-006 App language: Rust. Accepted

Keeps Odyssey's Rust code (segmented downloader, Shields/adblock, vault logic) and the owner's existing toolchain. CEF bindings for Rust exist from the Tauri team (`tauri-apps/cef-rs`, listed for Windows and Linux on x64 and ARM64).

## D-007 Shell framework: Tauri + CEF, or plain Rust + cef-rs. Open (settled by P0-08)

- Tauri+CEF: as far as found, not an official stable path yet. One project ships a forked Tauri CEF runtime and notes that the stock Tauri CLI produces a broken bundle.
- Plain Rust + cef-rs: more of our own window and packaging code, fewer moving parts we don't control.
- This also decides installers and the auto-updater (see D-013).

**Proposed (P0-08, 19 Nov 2026): plain Rust + cef-rs.** Needs the owner's OK. Reasons, from the Phase 0 spikes:
- Every spike needed direct control of CEF Views that a Tauri runtime layer hides: the order in which Chrome and Alloy style BrowserViews are added (P0-04), overlay views and box layouts, `ChromeToolbarType` (P0-05), windowless rendering into a layered window we own (P0-04b), Chrome commands and popup callbacks for extension-opened tabs (P0-05). All of this works today with the `cef` crate alone (P0-02 to P0-07 are built on it).
- Tauri's CEF runtime (`tauri-runtime-cef`) appeared with Tauri v3.0.0-alpha; its runtime API is documented as unstable, and a March 2026 issue said CEF webviews lacked back/forward/reload/stop in Tauri's API. Current state not rechecked beyond that (*unverified*). We'd depend on an alpha for the core of the product.
- What Tauri would add (windowing, IPC to a webview UI, bundling) we already have in CEF Views and CEF's own process messages; the bundling part is covered by a Tauri-independent packager (D-013).
- Cost: we write our own window, IPC bridge and packaging glue. The spikes show that is small (a few hundred lines each).

## D-008 UI technology: HTML/CSS/JS for the browser chrome. Accepted

Same approach as Odyssey, and the design boards are already HTML, so tokens and markup carry straight over. Rules: one CSS token file from DESIGN.md §3; no entrance animations on elements that re-render; the UI never gets secrets.

## D-009 The Helm floats over the page. Accepted as the goal; fallback Open (P0-04)

The design has the command bar floating over the page. With native child views this is a z-order problem: a similar Tauri+WebView2 browser had to turn popups into separate borderless windows. Phase 0 tests options (CEF off-screen rendering compositing, an overlay window, or a reserved strip at the bottom as fallback). Any fallback needs the owner's OK because it changes the design.

**P0-04 results on Windows (19 Nov 2026, evidence in `spike/p0-04-helm/README.md` and `spike/shots/p0-04-*.png`). Linux not tested.**

- The page is a Chrome style CEF BrowserView, the window's only normal child. Our UI (rail, Helm, popovers) is Alloy style BrowserViews. CEF allows one Chrome style BrowserView per window, and it must be added before any other BrowserView (checked in `cef_types_runtime.h` and `browser_view_impl.cc`).
- Windowed CEF browsers can't be transparent (`cef_types.h`), so a Helm drawn in a normal BrowserView is an opaque rectangle.
- (c) CEF Views overlay (`Window::add_overlay_view`): works, the Helm floats over the page, but it is square (black corners) with no shadow.
- (b) Separate frameless window parented to the main window: works, follows moves, hides on minimise. `SetWindowRgn` gives a rounded pill, but with aliased edges and no shadow. Windows only as built.
- (a) Off-screen rendering for the page: not built, because CEF says windowless is always Alloy style, which loses Chrome style extensions (D-003, D-010).
- Scrolling and input latency are the same with no Helm, (b) and (c): 144 fps, p95 frame 7.1 ms; click/key to handler under 1 ms on average.

**Proposed (needs the owner):** build the Helm and popovers as **Alloy style views drawn off-screen with a transparent background into a per-pixel-alpha window** above the page (Windows: a layered window owned by the main window; Linux: a transparent toplevel or subsurface, to be tested). Only our own UI is off-screen; the page stays Chrome style. This is the only option found that can draw the design exactly (anti-aliased 26 px pill and the drawn shadow). It needs a follow-up spike (P0-04b) to prove input, IME and focus. **Interim fallback** if that fails: (c) overlay views with square-cornered Helm and popovers. That changes the design, so it needs the owner's OK (Q-06).

**P0-04b result (19 Nov 2026, Windows): the proposed approach works.** The Helm as an Alloy windowless browser painted into a layered window owned by the main window draws exactly as designed: an anti-aliased pill with the shadow, over the live page (`spike/shots/p0-04b-osr.png`). Page scrolling is unchanged (144 fps). Clicks in the shadow reach the page (`WM_NCHITTEST` → `HTTRANSPARENT`). It follows moves and hides on minimise. Cost: input-to-paint 25–48 ms on average (frames are copied through the CPU). IME is coded but untested, accessibility of off-screen UI is *unverified*, and Linux needs its own window path. Details: `spike/p0-04-helm/README.md`. **Still Proposed: owner OK needed.**

## D-010 Extensions: supported, Manifest V3 only. Accepted

- Google removed every Manifest V2 extension, uBlock Origin included, from the Chrome Web Store on 31 Aug 2026, and Chromium itself has removed MV2 support. A bundled Chromium is MV3-only.
- Brave keeps uBlock Origin alive by hard-coding an exception for four extensions using code that Chromium dropped. We can't do that with CEF, so we don't try.
- Our built-in Shields (D-011) doesn't depend on extensions, so ad blocking stays strong.
- Installing from the Chrome Web Store in a non-Google browser: other Chromium browsers do it, but Google's terms for this were **not checked**. Settle before shipping (Q-04).

## D-011 Built-in ad and tracker blocking ("Shields"). Accepted

Port from Odyssey (`adblock` crate, Brave's engine). Hook it into CEF's request handling instead of WebView2's. Also helps memory (fewer ad frames).

## D-012 Efficiency goal: use clearly less memory than Chrome and Edge, measured. Accepted

- Pages cost the same in every Chromium browser, so the wins come from: putting background tabs to sleep early (Chrome waits until memory is low), built-in blocking, a light browser UI, and showing per-extension cost.
- Published comparisons disagree and most are vendor tests (Brave's own test: about 1.2 GB for Brave against 1.75 GB for Chrome; another puts Firefox lowest at 50 tabs). So we measure ourselves (P0-07, P5-04) before claiming anything.
- Don't use Chromium's single-process mode; it's for debugging.

## D-013 Packaging. Accepted in shape, details depend on D-007

- Windows: an installer (NSIS `-setup.exe` and/or MSI) with a signed auto-updater.
- Linux: AppImage and .deb first; rpm/Flatpak later.
- Built in CI on a Windows runner and an Ubuntu runner (Linux bundles need Linux toolchains).
- Code signing on Windows (Q-02). Without it, SmartScreen warns, and even signed apps build reputation over weeks.
- **Proposed with D-007 (P0-08):** package with `cargo-packager` (CrabNebula, Tauri-independent; 0.11.8 on crates.io; formats per its README: NSIS `.exe` and WiX `.msi` on Windows, `.deb`, AppImage and pacman on Linux; no rpm) and update with `cargo-packager-updater` (0.2.3). Still to check in P9-01: that it can ship CEF's runtime files (DLLs/.so, .pak, locales) and that the updater verifies signatures (*unverified*: its README doesn't say). Fallback: a hand-written NSIS script and our own signed-manifest updater.

**Linux runtime files (L-20, 15 Dec 2026).** One list in `tools/installer/linux_runtime.sh`, used by every Linux packaging script: `libcef.so` (stripped), `libvk_swiftshader.so`, `libvulkan.so.1`, `vk_swiftshader_icd.json`, the `.pak` files, `icudtl.dat`, `v8_context_snapshot.bin`, `locales/`, `CREDITS.html`, plus our program, `ui/` and the CEF licence. Not shipped: the CEF SDK folders (`include`, `libcef_dll`, `cmake`), `archive.json` and `chrome-sandbox` (the sandbox uses user namespaces, so no setuid helper). The program finds `libcef.so` through the rpath `$ORIGIN` (set in `app/shell/build.rs`, `readelf -d` shows `RUNPATH [$ORIGIN]`), so it needs no `LD_LIBRARY_PATH` (`tools/live_check/linux_installed.py`). **Size:** `libcef.so` 1412 MB as built, **266 MB stripped**; the installed folder is 389 MB (406,004,902 bytes), of which `libcef.so` is 278 MB on disk with the other files below 50 MB together. `build_linux.sh` (AppImage and `.deb`) does not use the list yet: L-22.

## D-014 AI: off by default, provider setting, browser works without it. Accepted

Providers: none (default); a local server (Ollama, LM Studio, any OpenAI-compatible URL); an API key for a cloud service; the owner's Odysseus server. Keys go in the OS secure store (Windows Credential Manager, Linux Secret Service), never in plain files, the UI or web pages. The Helm answer card names which provider answered.

## D-015 DRM (Widevine): wanted, not promised. Open (P0-06)

- Google's Widevine page lists CEF and Electron as supported.
- CEF disables components by default; one third-party guide enables Widevine with a `--component-updater` switch. That's a hint, not an official recipe.
- Linux was not confirmed at all.
- Test streaming playback on both systems in P0-06 and report honestly. Licensing or signing needs for a CEF app are *unverified*.

**P0-06 results (19 Nov 2026). Details: `spike/p0-06-drm/README.md`.**

| | Windows 11 | Linux |
|---|---|---|
| Widevine CDM | **Works.** Listed in `chrome://components`; version 4.10.3112.0 downloaded into the profile after "Check for update" (no switch needed). Pages see `com.widevine.alpha` (L3: `SW_SECURE_CRYPTO`/`SW_SECURE_DECODE`, `cenc` + `cbcs`) | **Works after a restart.** Same version 4.10.3112.0 (`WidevineCdm/4.10.3112.0/_platform_specific/linux_x64/libwidevinecdm.so`) downloaded after `chrome.send('checkUpdate')` for the module on `chrome://components`, no switch needed; pages see it only after the app is started again (15 Dec 2026, `tools/live_check/linux_drm.py`) |
| Widevine playback | **Works with VP9**: Shaka demo assets Angel One (VP9 768x576) and Sintel (VP9 1280x546) played with Shaka's public license proxy | **Works with VP9**: Angel One (768x576) and Sintel (1280x546) both `PLAYING`, 7.5 s and 7.2 s after 8 s, `com.widevine.alpha` |
| H.264 / AAC | **Fail: not supported** by the stock CEF build (no proprietary codecs), so H.264-only streams can't play | **Fail: not supported**, the same (MSE `avc1` and `mp4a` NOT supported; VP9, Opus, AV1 yes; Widevine + H.264 unavailable) |
| VMP signing / HD robustness for commercial services | not tried (*unverified*) | not tried (*unverified*); the module is the L3 software one |

- **Owner decision (15 Dec 2026):** the app fetches Widevine by itself the first time (one request to Google's component servers, about 20 MB), not in private windows. See STATUS and `app/shell/src/widevine.rs`.

## D-016 Agent-neutral repo. Accepted

All instructions live in `AGENTS.md`, read natively by Kimi Code, OpenCode (the harness NVIDIA documents for Nemotron), Google Antigravity (Gemini) and Codex. `CLAUDE.md` contains only `@AGENTS.md`. Claude Code reads AGENTS.md on its own only when there is no CLAUDE.md, and only from v2.1.277 on, so the import keeps it working everywhere. There is no `GEMINI.md`: Antigravity gives it priority over AGENTS.md, so it would split the rules. State lives in `docs/STATUS.md`, not in any tool's memory or chat history.

## D-017 Each tab is its own owned Chrome style window. Proposed (P1-02)

Found in P1-02 (spike `spike/p0-04-helm --swap`): after the first page view is removed from the main window, CEF refuses a new Chrome style BrowserView there ("Cannot add multiple Chrome style BrowserViews"), because the window keeps a theme profile once any BrowserView was added (`browser_view_impl.cc` AddedToWidget). Moving a view whose browser was created in a hidden helper window was tried too; the app exited without a clear error, so that path was dropped.

So each page view (tab) lives in its **own frameless Chrome style CEF window, owned by the main window** (`WindowDelegate::parent_window`) and placed over the page area in screen DIP. Switching tabs shows one page window and hides the rest. The main window holds only our Alloy style UI. Implemented in `app/engine-cef` and checked by `constellations --engine-selftest` (navigate, back, forward, reload, second view, visibility swap, close).

Consequences to handle:
- Z-order: page windows and the off-screen Helm window (D-009 proposal) are all owned by the main window; the Helm must be kept above the active page window (re-raise it when a page window activates).
- Activation: clicking a page activates its window, not the main window. Keyboard shortcuts must work in both (P2-06).
- Linux/Wayland: apps can't place top-level windows themselves; owned page windows may not work there. Test in P0-03/P1 on Linux; the fallback there may be one CEF window per tab without our overlay UI (owner decision). *Unverified.*
- Memory: one more native window per tab (small); measured again in P5-04.

## D-018 Private windows session isolation and lifecycle. Proposed (P3-02)

In accordance with EDGE_CASES §7 ("Several private windows at once: decide whether they share one session (document it)"):
- Private windows use an in-memory profile (`in_memory: true` with empty `root_cache_path`).
- Multiple private windows running concurrently share the same in-memory session (cookies, temporary cache), matching common user expectations from Chrome and Firefox.
- When all private windows close, the in-memory session is discarded completely.
- No history, session restore, settings, cookies, or cache files are written to disk.
- 14 Dec 2026 (AUDIT-45): the empty `root_cache_path` above did **not** do this: CEF's global context wrote the pages to disk anyway. Private pages now live in their own request context with no cache path, and the engine's root folder is a `Constellations-private` folder that is removed when the window closes. Asking for a private window while one is open brings that one forward.

## D-019 Sleeping tab visual representation. Proposed (P5-02)

- In accordance with PHASES.md P5-02 ("The visual for sleeping tabs is not designed: propose one, Owner OK"):
  - Collapsed rail: inactive awake tabs show a solid 7px dot (`var(--node)`). Sleeping tabs show a hollow 7px ring (`border: 1px solid var(--node); background: transparent; opacity: 0.4`) with tooltip "Sleeping tab (click to wake)".
  - Expanded rail: sleeping tab rows use `color: var(--text-muted); opacity: 0.6;` with tooltip "Sleeping tab (click to wake)".
  - Clicking or activating the tab awakens the tab immediately, restores its URL, and brings it back to full brightness.

## D-020 Extension toolbar and action placement. Proposed (P6-02)

- In accordance with PHASES.md P6-02 / DESIGN.md §10:
  - Extension action button resides in the floating top-right Notch immediately to the left of the Shields button.
  - Clicking opens the `odyssey://extensions` manager page.
  - The Extensions page displays all installed Manifest V3 extensions, shows exact memory and CPU costs per extension (P6-03), provides permission breakdowns, a quick enable/disable toggle, and an 'Unpack extension' loader.

## D-021 AI architecture and Helm ask mode. Proposed (P7-01, P7-02, P7-03)

- Implemented in `app/ai`:
  - Off by default; browser works completely offline without any AI configured.
  - Providers: `None` (default), `Local` (Ollama/LM Studio/OpenAI-compatible), `Cloud` (OpenAI & Anthropic), `Odysseus` (owner's server).
  - Background streaming executed via Tokio thread pool and delivered to the UI thread via `CefEngine::post_ui`.
  - Keys stored securely in the native OS profile without secrets ever reaching the UI frame.
  - Helm Assistant button toggles asking mode; streams answer card with source chips and dims the page.

## D-022 Password vault and comprehensive settings. Proposed (P8-01, P8-02, P8-03)

- Implemented in `app/vault` and `ui/settings.js`:
  - Password entries individually encrypted with Windows DPAPI (`CryptProtectData`), tied to current Windows login, no master password needed. Cross-platform fallback for Linux builds.
  - Plaintext password credentials never touch disk and only cross bridge when explicitly revealed.
  - All 9 settings sections completed with design-token-only styling: General, Appearance, New tab, Shields, AI, Passwords, Privacy, Shortcuts, About.
  - Keyboard navigation and visible focus accessibility verified across all interactive controls.

## D-023 Packaging, auto-updater and release pipeline. Proposed (P9-01 through P9-05)

- Windows user-level installer configured via NSIS (`tools/installer/installer.nsi`) requiring no admin privileges.
- Linux AppImage and `.deb` package generation scripts in `tools/installer/build_linux.sh`.
- Auto-update manifest schema and verification guide documented in `docs/UPDATES.md` and `tools/updater`.
- Automated CEF version monitoring in `.github/workflows/cef_check.yml`.
- Standard release checklist and verification procedures documented in `docs/RELEASE_CHECKLIST.md`.



---

## D-024 Motion and cursor-linked stars. Accepted (owner request, 20 Nov 2026)

Amends the no-extra-animation rule in AGENTS.md and the Motion bullet in DESIGN.md section 10. Implemented by AUDIT-32, 33 and 34.

- The owner approved this in the chat. The old wording stays in those files, marked as superseded.
- Superseded wording: AGENTS.md "Don't restyle, improve, add gradients, glows, glitter or extra animation" and DESIGN.md §10 "one calm transition per user action; no staggered entrance animations; never animate children that get re-rendered". What still holds: no staggered entrance animations and never animate children that get re-rendered.
- Motion is noticeable but tasteful. Every timing and amount lives in one place (the motion tokens in `ui/tokens.css`) so the owner can tune them.
- Cursor-linked stars follow Odyssey's `ui/fx.js` (AUDIT-32), with a Settings > Appearance toggle and `prefers-reduced-motion` respected. The sky stops drawing when it isn't visible (AUDIT-34).

## D-025 Stage F answers: customisation scope. Accepted (owner, 21 Nov 2026)

Answers to the four open questions in docs/AUDIT-2026-11-20.md, Stage F.

- **Themes are dark only.** No light themes (the approved design is dark). AUDIT-35 ports Odyssey's dark presets and the editor only.
- **The rail stays on the left.** No right-side option, so no mirrored layout.
- **New-tab options: clock options and wallpapers only.** Show clock, 12 h / 24 h, greeting with a name; built-in wallpapers and a custom image with dim and blur sliders. Pinned sites, search box styles, suggestions and recent questions are **not** ported.
- **Window blur and window opacity are left out** (resource goal D-012: they cost GPU and memory, and don't work well with page windows being separate windows). "Tab style" and "tab bar position" don't map to the trail and are skipped.

## D-026 Stage F: what was built differently or left out. Proposed (needs the owner's OK)

Written while finishing AUDIT-35 to 42. Each item can be reopened; none changes the approved design.

- **No extra sky types** (aurora, northern lights, warp, nebula glow, twinkle, parallax strength; AUDIT-36). They are glows and gradients, which the design and D-024 do not allow. Built instead: star density, drift speed, comet rate and Low power.
- **No built-in wallpapers** (AUDIT-37). D-025 mentions them; Odyssey's are nautical SVG pictures that do not fit this design, and flat colours add nothing over a theme. Only your own image (PNG, JPEG, WebP, 4 MB) with dim and blur is offered. Say which built-in pictures you want, or approve this.
- **No density option, no Helm button reordering** (AUDIT-39). The rail, History and the new tab are laid out at fixed coordinates taken from the design, so a density switch would only change Settings rows. Helm buttons can be hidden (back and forward, reload) but not moved; the address field and the Odysseus button always stay.
- **Left out for good (D-025):** light themes, rail on the right, tab style and tab bar position, window blur and window opacity.
- **Interface size** (90 to 125%) scales the whole interface with CSS zoom; the page windows follow because the rail width and the holes are reported in screen pixels.

## D-027 Assistant page control. Proposed (needs the owner's OK)

The assistant may run small scripts in the tab being shown to read it and to click, type, select and scroll (the shell already did this for password autofill; this is more). It is bounded by: no passwords, card numbers or code fields; a confirmation card before risky clicks; public web addresses only; a Settings switch (default on) and off in private windows; every step visible. The alternative is to ship it off by default. Decide, and say if the confirmation words list (buy, pay, send, delete, submit, subscribe, accept, install, sign out...) should be longer or shorter.

## D-028 Live extensions over a private DevTools pipe. Proposed (needs the owner's OK)

Extensions are added, turned on and off and removed while the browser runs (no restart). The shell talks to Chromium over two anonymous pipes (`--remote-debugging-pipe` with `--remote-debugging-io-pipes`, plus `--enable-unsafe-extension-debugging`), only this process holds the ends, and uses `Extensions.loadUnpacked` and `Extensions.uninstall`. There is no network port in a normal run. The pipe code is `app/engine-cef/src/dtpipe.rs`: on Windows two handles named on the command line, on Linux file descriptors 3 and 4 of our own process, close-on-exec (14 Dec 2026). Windows opened by Chromium itself (an extension's welcome page, `chrome.tabs.create`) are taken over as tabs and closed (`default_client`).

## D-029 Linux is tested on real hardware running CachyOS. Accepted (owner, 13 Dec 2026)

- Local Linux testing uses the owner's laptop with CachyOS (Arch-based, rolling), KDE Plasma on Wayland. Details in STATUS → Environment.
- Replaces the earlier assumption of an Ubuntu 24.04 dual boot or VM (P0-01, P0-01b, AUDIT-31). CI may stay on an Ubuntu runner.
- Install with `pacman`. Ask the owner before using anything from the AUR.
- D-013 (AppImage and `.deb`) stands. A `.deb` is no use on this machine, so a `PKGBUILD` is to be proposed (L-21).

## D-030 Linux window design: XWayland first, holes with XShape. Accepted (owner, 13 Dec 2026)

- The Windows design (AUDIT-01, D-017) stacks owned page windows over the UI window and cuts holes in them. On X11 the same calls exist: CEF sets `WM_TRANSIENT_FOR` on child windows, and the SHAPE extension replaces `SetWindowRgn`. So Linux starts with `--ozone-platform=x11` (XWayland in a Wayland session). Not yet run; L-05 and L-06 prove or disprove it.
- L-05 result (13 Dec 2026): the stacked windows work under KWin. Two things differ from Windows: CEF pins a window that can't be resized to its *preferred* size on X11, so page windows report the wanted size; and page windows are marked `_NET_WM_WINDOW_TYPE_UTILITY` through Xlib, so the desktop does not animate them. This links `libX11` (already loaded by libcef; CI needs `libx11-dev` and `libxext-dev`); no new crate. L-06 (holes) is still open.
- L-06 result (13 Dec 2026): XShape works, on the real desktop too. One extra piece is needed: CEF leaves `remove_standard_frame` off on Linux, so Chromium clears a window's shape whenever its size or window-manager state (focus) changes. A thread with its own X connection is told by the server when that happens and puts the shape back (`app/engine-cef/src/x11.rs`). Links `libXext` as well as `libX11`.
- L-07 result (13 Dec 2026): dragging, double-click maximise and the window buttons work as they are (Chromium asks the window manager through XWayland). CEF puts a frameless window's resize border *inside* the window on Linux, and page windows cover three sides of it, so a page window's X **input** shape stops 4 DIP short of the right, top and bottom edges while the window can be resized. Nothing visible changes.
- **Native Wayland is not possible with this design:** an application can't position its own top-level windows there. It would need the pages inside one window (CEF allows one Chrome-style BrowserView per window, see D-017) or upstream work. Reported in L-24.

## D-031 Linux: approvals for Phase L. Accepted (owner, 13 Dec 2026)

- Phase L as written in PHASES.md.
- Install with pacman: `rustup cmake ninja nodejs python-playwright python-pillow xdotool xorg-xwininfo`, the stable Rust toolchain with clippy and rustfmt, and Playwright's Chromium.
- L-03: turn the Chromium sandbox on for Linux (user namespaces; no SUID helper, no permission changes).
- L-04: live checks may capture the real screen, cropped at once to the browser window; the full capture is deleted.
- L-10: Reveal and Export are refused on Linux until an OS identity check (polkit) is built. Building it still needs its own OK (policy file, `dbus` crate).
- Still to ask first: PKGBUILD, `.desktop` file, icon and default-browser registration (L-21); anything from the AUR.

## D-032 Keyring work on one background thread; AI key read only when needed. Accepted (owner, 15 Dec 2026)

- Saved logins belong to one worker thread (`app/shell/src/vault_worker.rs`); every secure-store call runs there or in a request thread, never on the UI thread (both OSes).
- `ai.json` gets `key_stored` (true or false, never the key), so Settings can show "Saved" without opening the keyring. The key is read by the request that sends it.
- A failed save, fill, delete or key change shows a card with an OK button (not in the design).
- Linux refuses Reveal and Export until an identity check exists (D-031).
- Why: the Secret Service can take seconds or wait for a password dialog; before this the window froze and failures were silent.

## D-033 Linux folders: XDG config, data and cache. Accepted (owner, 15 Dec 2026)

- `$XDG_CONFIG_HOME/Constellations` (`~/.config`): `settings.json`, `ai.json`.
- `$XDG_DATA_HOME/Constellations` (`~/.local/share`): history, saved logins, conversations, open tabs, wallpaper, extensions, the Shields allowed-sites list and Chromium's profile.
- `$XDG_CACHE_HOME/Constellations` (`~/.cache`): Chromium's web and code caches (`--disk-cache-dir`) and the filter lists.
- Files from before the split are moved on start; a file already in the new place is never overwritten.
- Windows keeps everything in `%LOCALAPPDATA%\Constellations`. `--profile-dir=` keeps everything in the folder given.

## D-035 A fresh start opens on an empty tab with the address bar ready. Accepted (owner, 16 Dec 2026)

- Both OSes, private windows included. With "Restore tabs" the last tabs are still in the trail and load when shown; with "New tab" the empty tab is the only one.
- An empty tab left from last time is used again, so they do not pile up.
- Not when the program is started with addresses: those are shown.

## D-036 Releases sign and publish the update manifest themselves. Proposed (needs the owner's OK)

- `update_manifest.yml` signs a release with the repository secret `UPDATE_SIGNING_KEY` and commits `releases/latest.json`. Without the secret it only warns.
- Why: the updater was built but never had a manifest, because signing was a manual step on one PC.
- Cost: whoever can change workflows here, or takes over the GitHub account, can sign updates. The alternative is signing by hand (`docs/UPDATES.md`).
- Adding the secret is the owner's step; agents never handle the key.

## D-037 The browser is called Constellations. Accepted (owner, 16 Dec 2026)

- Answers Q-01. Window titles, the trail's wordmark and our own pages (`constellations://`) say so; `odyssey://` addresses from 0.1.x are rewritten.
- The design boards in `design/` still say "odyssey"; they are not edited.
- Internal names nobody sees (`odyssey-ui://`, `window.odysseyBridge`) stay.

## Open questions for the owner

| ID | Question | Needed by |
|---|---|---|
| Q-01 | ~~Product name~~ Answered 16 Dec: Constellations (D-037). Still to check: that it is free to use. | P9 |
| Q-02 | Windows code signing: Azure Artifact Signing is about $9.99/month, but individual sign-up was limited to the USA and Canada when checked; an OV certificate is about $150–300/year. Which, and under what name? Re-check before buying. | P9 |
| Q-03 | Licences of the ad-block filter lists: can we bundle them, or must we download them on first run? | P5 |
| Q-04 | Installing extensions from the Chrome Web Store: allowed by Google's terms? If not, what extension source? | P6 |
| Q-05 | Licence for this project's own code (open source or closed)? | P1 |
| Q-06 | Fallback if the Helm can't float over the page (D-009). | after P0-04 |
| Q-07 | Import bookmarks/passwords from other browsers? | P8 |
| Q-08 | H.264/AAC: the stock CEF build has none (P0-06). Build CEF with proprietary codecs (patent licensing to check), or accept VP9/AV1-only video? **Answered 24 Dec 2026: build it, D-049 (Linux; Windows still stock).** | before P9 |

---

## Sources (checked 18–19 Nov 2026)

- CEF Chrome runtime and extensions: https://github.com/chromiumembedded/cef/issues/1947, https://groups.google.com/g/cef-announce/c/s1WaovAopFo
- CEF Rust bindings: https://github.com/tauri-apps/cef-rs
- Electron extension support: https://electronjs.org/docs/latest/api/extensions
- MV2 removal: https://www.neowin.net/news/google-chrome-is-killing-all-ublock-origin-bypasses-microsoft-edge-opera-to-follow/, https://gigazine.net/gsc_news/en/20260901-manifest-v2-extensions
- Widevine support list: https://developers.google.com/widevine/drm/overview
- castLabs Electron (for comparison): https://github.com/castlabs/electron-releases
- Servo: https://servo.org/about/
- Ladybird: https://ladybird.org
- Tauri distribution formats: https://tauri.app/distribute/
- Chromium memory model: https://www.chromium.org/developers/memory-usage-backgrounder/
- Kimi Code reads AGENTS.md: https://www.kimi.com/help/kimi-code/cli-customization
- Nemotron with OpenCode and other agents: https://docs.nvidia.com/nemotron/0.1.0/usage-cookbook/Nemotron-3-Super/OpenScaffoldingResources/README.html
- Claude Code and AGENTS.md: https://devops.com/claude-code-adds-agents-md-fallback-cutting-instruction-file-sprawl/
- Antigravity rules (AGENTS.md, GEMINI.md): https://antigravity.google/docs/rules

## D-034 Native Wayland: what it would need (L-24 report). Proposed (information; no change to D-030)

- **Tried (15 Dec 2026, CachyOS, KWin 6 Wayland, CEF 156):** `constellations --ozone-platform=wayland` in the private test session. The UI window opens as a native Wayland window and draws correctly, but with Chromium's own title bar (client-side decoration, "odyssey" and Chrome-style buttons) and placed by the compositor (centred, not at the position we ask for). No X11 window exists, so the XShape holes (`x11.rs`, `shape.rs`) have nothing to act on. Opening a web page (which creates the stacked page window) **ends the process with SIGTRAP** (exit code -5; the release build prints no message) and the window disappears. Stderr also says `'--ozone-platform=wayland' is not compatible with Vulkan` (the GPU process falls back to GL).
- **Why it can't work with this design:** Wayland lets an application neither position nor stack its own top-level windows, and has no equivalent of SetWindowRgn / XShape for a window's *visible* region (a window can only set an *input* region, and CEF doesn't expose it). Our page windows depend on all three (D-017, D-030).
- **What it would need (any one of these):**
  1. **Pages inside one window.** CEF's Chrome runtime allows one Chrome-style BrowserView per window (D-017), so this needs either an Alloy-style/views embedding in the same window or upstream CEF work. This is the real fix and would also make the Windows design simpler, but it is a rewrite of `engine-cef` window handling.
  2. **Subsurfaces (`wl_subsurface`)** through the native Ozone layer: Chromium itself would have to expose child surfaces with positions. Upstream work; not in CEF's API.
  3. **Keep XWayland** (current choice). It works in every Wayland session that has XWayland, which is all the big ones today. Risk: a desktop that drops XWayland. Check again in a year or when CEF changes.
- **Also needed for native Wayland, whichever is chosen:** window decorations (draw our own, or accept Chromium's), no `_NET_WM_WINDOW_TYPE`/WM_HINTS calls (`x11.rs` is X11-only; the ghost window for assistant screenshots needs another way), the Vulkan flags, screen capture through a portal, and testing of the IME protocol (text-input-v3).
- **Recommendation:** stay on XWayland. Revisit only if (1) becomes possible upstream. Nothing to do now.

## D-038 Shields: Brave's lists, uBlock's page scripts from a fixed commit. Proposed (16 Dec 2026)

- **Lists:** Brave's default and privacy lists (its `list_catalog.json`), EasyList, EasyPrivacy, uBlock's, URLhaus, Peter Lowe. Downloaded at runtime, never shipped (Q-03). Daily for quick-fixes and URLhaus, otherwise every four days.
- **Scripts (scriptlets):** Brave's published `resources.json` has only Brave's own, so uBlock's are read from its source files at a **fixed commit** (release 1.77.4) and cut apart in Rust (`app/shields/src/ubo.rs`); Brave's at a fixed commit too. Downloaded at runtime, not shipped, so no GPL code is distributed with the app. A newer uBlock means changing the commit in `lib.rs` and running `shields_blocking.py` again. Lists may name a scriptlet that the fixed version doesn't have: that rule does nothing.
- **Injection:** DevTools `Page.addScriptToEvaluateOnNewDocument`, registered before the navigation; the page request is held (at most 600 ms) until it is confirmed. Web pages still get no channel to the app: class names for the general hiding rules are asked for from our side.
- **Not done:** procedural hiding rules (`:has-text` and such), `$redirect` stand-ins, scripts in cross-site frames, a box to edit own rules (the file `shields/my-filters.rules` in the data folder works).

## D-039 Safety: warnings from public lists and ClamAV if installed; no antivirus of our own. Proposed (16 Dec 2026)

- A page on URLhaus (malware) or phishing-filter (phishing) gets a warning page at its own address, with "Go back" and "Continue anyway" (the latter only by that warning's own link, remembered until the browser closes). Setting "Warn about dangerous sites", on by default, independent of Shields being on for a site. Checked locally; nothing is sent anywhere.
- Downloads: a caution on files that run or install, SHA-256 on request, and a scan when `clamdscan`/`clamscan` is installed; a file it names gets no Open button. We ship no scanner or signatures and the UI never calls this an antivirus.
- The ad blocker no longer cancels the page a person navigates to (it left a blank tab), only what a page loads.

## D-040 Extensions: who may install, updates, and Plasma by default. Proposed (16 Dec 2026)

- Only "Add to Chrome" on the Web Store's own page installs without another question. Before this, any page could get an extension installed just by sending the browser to a `.crx` file. Every other `.crx` now waits for "Install" on the download card.
- Extensions from the store run under the store's id (the public key from the package is written into their manifest), so what depends on the id works (Plasma's desktop helper).
- Updates: every few hours the store is asked with the ids and versions; a newer package must come from Google over HTTPS, match the SHA-256 in Google's answer and carry the key that makes the id. It starts at the next launch. Switch in Settings > General, on by default.
- Added 16 Dec 2026 (with the owner's yes): every package's signatures are verified before it is unpacked, by the rules of Chromium's `crx_verifier.cc` (CRX3 only, every proof right, one by the key the id comes from). A store package also needs Google's publisher signature; only a debug build pointed at a stand-in store (`CONSTELLATIONS_WEBSTORE`) skips that. Unsigned and CRX2 files are refused.
- Linux with KDE and `plasma-browser-integration` installed: its extension is fetched once by itself. Removing it is final. `--no-default-extensions` leaves it out.

## D-041 Extension side panels are a docked window of our own. Proposed (16 Dec 2026)

- CEF offers no side panel. The panel's page is shown in a window docked at the right (380 wide) under a header of ours; web pages give it the room. A pinned extension's button opens it (when it has no popup), and the Extensions page has "Side panel".
- Spike (16 Dec 2026, CEF 156): in such a window `chrome.sidePanel`, `chrome.tabs`, `scripting` and `debugger` work. `chrome.sidePanel.open()` resolves and shows nothing, and "current window" means the panel, because every tab here is its own window: a script in the panel points `tabs.query` and `windows.getCurrent` at the tab on screen.
- Limits: an extension cannot open its panel by itself (context menu, shortcut); `tabs.onActivated` does not fire on switching; a panel made for one tab (Claude's) stays with that tab; its service worker is not corrected.

## D-042 On Linux the desktop's password dialog confirms it's you. Proposed (23 Dec 2026)

- Showing, exporting and backing up saved passwords needs proof that it's you. On Linux there was none, so all three were refused (D-031). Now we run `/usr/bin/pkexec --user <you> /usr/bin/true`: polkit shows the desktop's own dialog and only then runs `true`, which does nothing. We never see the password.
- Why not an action of our own in polkit: it needs a file installed as root, which the AppImage can't do. Cost: the dialog speaks of running a program, and on an account without admin rights it asks for an administrator's password.
- Only the tools in `/usr/bin` or `/bin` that root owns and nobody else can write are used. No dialog, no agent or no `pkexec`: refused, as before.

## D-043 On Windows CEF's bootstrap starts the browser, with the sandbox. Proposed (23 Dec 2026)

- Since CEF 138 Chromium's Windows sandbox is linked into `bootstrap.exe`, which CEF ships. It is renamed to the program's name and loads `<name>.dll` from its own folder, calling `RunWinMain` in every process (CEF's `cef_sandbox_win.h`). So the shell is a library with a tiny ordinary program beside it.
- What is installed: `constellations.exe` (the bootstrap with our icon, version and manifest) and `constellations.dll`. Shortcuts, updates and relaunching keep using `constellations.exe`.
- Linux is unchanged: the ordinary program, with user namespaces.

## D-044 Pages are translated by Mozilla's offline translator, not by the AI, unless you choose so. Proposed (23 Dec 2026)

- The owner agreed to the component on 23 Dec 2026; how it is used is proposed here.
- Engine: Bergamot as Mozilla ships it with Firefox (WebAssembly, MPL-2.0, unchanged, `ui/translator/`, 5 MB, SHA-256 in LICENSE.txt). It runs in workers of our UI, up to four (a third of the cores; one on the battery saver), which end after 30 seconds without work. The page's text goes from the page to the shell to a worker and back; the page gets no way to call any of it, and a worker has no bridge to the shell.
- Models: 114 directions, pinned with size and SHA-256 in `app/shell/src/translate_models.json` (from Firefox Remote Settings by `tools/update_translation_models.py`). Downloaded from Mozilla on first use, 22 to 70 MB, kept in the cache folder. Mozilla's server thereby sees which language is fetched, once, and never any text.
- We made no language model of our own: that takes far more data and computing than there is here. What was slow or broke was around the model, and that part is ours.
- Local AI stays as a choice in Settings > General ("Translate with"); it still has to be on this computer.

## D-045 Fingerprint protection adds invisible noise per website, and is a choice. Proposed (23 Dec 2026)

- Built because the owner asked for protection against fingerprinting and a stronger Do Not Track (23 Dec 2026). How is proposed here.
- `app/engine-cef/src/page_guard.js` runs in every frame before the website's scripts, put there by our own code in the web page's process (`on_context_created`), so also in frames of other websites, which DevTools' script injection does not reach. What a page reads back from a canvas, WebGL or an audio buffer differs by one step in some edge pixels or by a few millionths; the same each time on one website, another one on the next website and after a restart (the idea is Brave's "farbling"). Single-coloured areas stay exact. The graphics card is "WebKit WebGL"; cores are 4 or 8 on larger computers; memory at most 8 GB.
- The rules reach page processes as a switch and a message from the browser process. The way is one-directional: pages still can't send anything to us. Websites with Shields off are exempt and are passed on as numbers, not names.
- **Off as installed.** Some "are you human" checks look for changed functions. We tried two pages and both worked, but neither proves much (one uses a dummy key), and a sign-in that stops working is worse than a fingerprint for most people. The owner can decide to switch it on for everybody.
- Not covered, and the setting doesn't claim it: workers (a worker's own OffscreenCanvas and core count are the real ones), installed typefaces, screen size, time zone, languages. Real cover for those needs changes inside Chromium.
- "Do not track" belongs to the Global Privacy Control switch (on as installed): `Sec-GPC: 1` and Chromium's own `DNT: 1`, and `navigator.globalPrivacyControl` and `navigator.doNotTrack` for scripts. Both are wishes; a website can ignore them.

## D-046 Extensions that may set a proxy (VPNs) are made permanent in Chromium. Proposed (23 Dec 2026)

- We load extensions with DevTools' `Extensions.loadUnpacked` so they work at once and can be removed while running. Chromium marks those as temporary and deletes its record of them at every start (`ExtensionPrefs::CleanUpCdpInstalledExtensions`, read in the 156 source; seen in the profile's `creation_flags`). The proxy an extension had set is part of that record: after a restart the VPN was **off without a word**, and pages opened without it.
- Extensions with the `proxy` permission and no side panel are therefore reloaded once by Chromium itself (`chrome.developerPrivate.reload` on an invisible `chrome://extensions`, `app/shell/src/extensions_keep.rs`). That drops the mark: Chromium keeps the record and starts the extension before the first page. It needs Chromium's developer mode, which is switched on for that.
- Only those, for now: extensions with a side panel need our help at their worker's first start, and all others work as they did. They do lose their record at each start (among others permissions granted later, and rules an extension added while running): task Q-23.
- While a proxy is in force, big downloads are left to Chromium: our own downloader connects by itself and would show the website the real address.
- Not through a VPN extension: what the browser fetches for itself (block lists, updates, extension updates, translation models, the password check-up) and the AI. None of it goes to the websites you visit. Private windows run no extensions, so also no VPN extension.

## D-047 PDF to Word and back use the LibreOffice on the computer; the paragraphs are put together by us. Proposed (23 Dec 2026)

- The owner asked for PDF to Word and the way back before 0.1.6. Nothing new is shipped: LibreOffice (350 MB and more) is used when it is installed; if not, the browser says so and links to it. Nothing is sent anywhere.
- Word to PDF is LibreOffice's own export.
- PDF to Word through LibreOffice alone gives one text box per line and no tables, which nobody can edit. So LibreOffice only takes the PDF apart (`draw_pdf_import`, a flat drawing with every line's place and typeface), `app/shell/src/pdf_flow.rs` puts columns, paragraphs, headings, lists, tables and pictures together again, and LibreOffice saves that as Word.
- It is a good guess, never a certainty, and the browser says "Look it over". Forms with many boxes come out rough; charts drawn with lines and text up the side are left out, and the browser says so. A scanned page stays a picture (no text recognition).
- Each run has a profile folder of its own, deleted afterwards, a time limit, and the file as an argument, never through a shell. The new file goes next to the old one and never over an existing one. Files known to be harmful are not converted.
- Microsoft Word could do both on Windows computers that have it; not built, because there is none here to test with.

## D-048 A side panel that belongs to a tab gets one page per tab, as in Chrome. Proposed (23 Dec 2026)

- Adds to D-041. Claude's panel is only ever opened for a tab: its address names the tab (`?tabId=`), and its worker refuses a panel without the right one. We had one panel for the whole window, tied to whatever page was there when it opened, and to no tab at all on a new tab.
- An extension with the `sidePanel` permission and no `side_panel` in its manifest now has a panel per tab. It is hidden and shown with its tab, keeps what was in it, closes with the tab, and its tab is not put to sleep. An extension that names a panel in its manifest keeps one for all tabs.
- **Differs from Chrome:** tabs an extension opens while such a panel is on screen share that panel, because here a new tab always comes to the front and the panel would vanish while it works.
- The tab is found by Chromium's own name for the page (`Target.getTargetInfo`, then `chrome.debugger.getTargets` in the panel). Without the `debugger` permission it falls back to the address, then to the tab looked at last.
- Each open panel is a page of its own and costs the memory of one.

## D-049 The Linux packages carry our own build of CEF, with H.264 and AAC. Accepted (24 Dec 2026, by the owner, on the condition that Netflix works)

- The stock CEF has no H.264/AAC, and Netflix asks for nothing else. We build the same CEF branch from unmodified sources with `proprietary_codecs=true ffmpeg_branding=Chrome` (`tools/engine/`).
- The archive is a release of its own (`engine-linux-156.0.35`, a pre-release, so "latest" stays the browser). `tools/installer/linux_runtime.sh` pins its address and SHA-256; the AppImage, the .deb, the Arch package and `install_local.sh` all take the engine from there. A published engine is never replaced, a new one gets a new name.
- The program is still compiled against the stock CEF of the `cef` crate, and development and CI tests run on it. The release job starts both packages and fails if the engine in them does not play H.264 and AAC.
- **Cost:** each security update of Chromium needs a new build by hand (2 h 33 min on the owner's laptop, 146 GB). If that is not kept up, going back to stock is one line in `build_linux.sh`, and Netflix stops working.
- **Windows** keeps the stock engine until somebody builds one on Windows.

## D-050 PDF files are read and written by pdf.js, in a sealed frame. The library was approved by the owner (24 Dec 2026); how it is used is Proposed

- `ui/pdfjs/` holds pdf.js 6.5.438 (Mozilla, Apache-2.0) unchanged from npm, 4.5 MB with its fonts, character maps and picture decoders, each with its licence. Left out: its viewer (the page is ours) and what runs the scripts inside a PDF.
- pdf.js can highlight, write, draw, fill in forms, copy, reorder and join pages. It can't turn them, so one place in its worker is changed while loading; the files on disk stay as Mozilla made them.
- A PDF comes from anywhere, so pdf.js never runs in our interface, which has the bridge. It runs in a frame with `sandbox="allow-scripts"` and a policy without network: a process of its own that hands back pictures, words and numbers. Our page draws the rest itself.
- Saving always writes a new file, opened once more before it is called saved.
- **Cost:** pdf.js has to be kept current by hand. It has had security faults; the sealed frame is there so that one of them does not reach the browser.
- Not used: PDFium (inside Chromium, but CEF gives no way to edit with it) and native libraries (they would read foreign files in our own process).

## D-051 Smooth corners over a page are drawn inside the page's own window. Proposed (25 Dec 2026)

- A page's window lies above ours (D-017) and our Helm, cards and notch show through holes in it. X11 and Windows shape a window in whole pixels, so every curve had steps.
- The pixels a curve runs through now stay with the page, and a small see-through CEF view on each corner (`AddOverlayView`, a button that is only a picture) draws our share of them. Chromium blends it with the page, live: `app/engine-cef/src/corners.rs`, the shape in `shape.rs`. Windows now takes its region from the same `shape.rs` as Linux.
- While something slides there are no such views and the holes are cut as before: two windows never move in exactly the same frame.
- **Costs:** four small views per open card; clicks on the few page pixels right outside a corner go nowhere. A screen reader may find unnamed, switched off buttons there (not tried).
- Not done: shadows of the Helm and cards over a page. They would need views as big as the shadow, which would take the page's clicks.
- Instead of: the Helm in a window of its own with real transparency (D-009). That would also give the shadow, but is a rebuild of how every card works.

## D-052 Where exchange rates come from. Proposed (25 Dec 2026)

- **European Central Bank** first (official, working days, 29 currencies and the euro), then the public list of `fawazahmed0/exchange-api` (CC0, daily, about 340, no key; its README does not say where its rates come from). Compared on 25 Dec: they differ by at most 0.4%. The answer always names the source and the day, and never mixes the two in one conversion.
- Fetched only when a currency is typed, at most every 6 hours, the whole table at once: neither service learns what was typed. In memory only.
- Not used: exchangerate-api.com (asks for a link to it on every page that shows its rates).

## D-053 A phone version: Android first, on Mozilla's GeckoView. Accepted for the trial (25 Dec 2026)

- The owner thinks of a phone version and asked for designs first (`docs/MOBILE.md`). Nothing is built, and this decides nothing for the desktop.
- **Engine:** GeckoView, Mozilla's library for putting Firefox's engine into Android apps; it runs WebExtensions. CEF builds for Windows, Linux and macOS only (`include/base/cef_build.h` in our CEF source stops with an error elsewhere). Android's own WebView has no extensions.
- **A program of its own** with a native interface. It could share `app/shields`, `app/history` and `app/ai`, which hold next to no system-specific code; none has been compiled for Android yet.
- **iPhone later, if at all:** Apple allows engines other than its own only in the EU and Japan, under conditions, and building needs a Mac.
- **Cost:** a third system to build, test and keep secure.
- **As built in M-02 (26 Dec 2026):** a folder `android/` here, Kotlin without a UI library. No Rust is shared yet: a blocker inside the engine's own extension system answers in about 0.03 ms a request on the laptop, without a detour through the app. All blocking is done by that extension, and the engine's tracker list is off, because its exception for a site had no effect when tried, and one switch has to hold for everything. The engine's separation of cookies by site stays on.
- Open: the app's permanent name (`browser.constellations.android`) cannot change later without a new install; settle it before the Play Store.

## D-055 The desktop's private folder: files encrypted one by one, the key in the system's password store. Proposed (28 Dec 2026)

- The owner asked for the phone's private folder on the desktop. A phone gives an app a place no other app can read; a computer does not, so the files are encrypted: AES-256-GCM in pieces of 64 KB (a film can be wound on without unpacking it), a key of its own for each file (HKDF-SHA-256 from the folder's key and a random salt), name and origin encrypted too. All of it with `ring`, which was there already; no format or cipher of our own beyond the order of the bytes (`app/shell/src/private_folder.rs`).
- The folder's key lies where the saved passwords' secrets do (Secret Service, Windows Credential Manager). It opens after Windows Hello or the desktop's password dialog, and closes with the page.
- **Cost:** with the password store gone, the files are gone; they are not in the backup. A program running as you can read the store as well: the folder keeps others out, not malware. A deleted original can be found again on the disk with special tools.
- **Instead of:** a password of its own (one more to forget, and it would have to be typed to put something in), a hidden folder without encryption (keeps nobody out).

## D-056 The browser and the desktop talk over Varlink, on Linux only. Accepted (29 Dec 2026, by the owner)

The owner is planning a Linux desktop of their own (placeholder name "Firmament"), whose programs talk to each other over Varlink on Unix sockets. Its file search, `star-index`, is a project of its own.

**Accepted by the owner (29 Dec 2026):**
- Linux only: hidden on Windows, which must still build and run. An exception to "both systems".
- Other programs of the same user may talk to the browser through one socket. An exception to "only our own UI talks to the native side". Pages and extensions never reach it.
- File results in the Helm begin with a colon: `:invoice`. Such text never goes to a website, a search engine or an AI, also when `star-index` is missing or off.
- Opening a program or script from the file results asks first. Downloads keep refusing them.
- Built on the branch `firmament`.
- `SearchTabs`, `SearchHistory` and `ListDownloads` are off as installed, each with a switch of its own.

**Details, accepted with it:**
- **Varlink, not D-Bus.** One JSON object with a zero byte after it in each direction, over a socket that belongs to the user. Nothing in between that others could listen in on, and systemd's `varlinkctl` can test it. D-Bus and the portals stay for what every desktop expects.
- **Our own small code, not the crate `zlink`**, as in star-index: its limits are fixed (16 MiB for a message) and it is still 0.x.
- **The interface:** `interfaces/io.github.13LA7E.Firmament.Browser1.varlink`.
- **Only the program with normal windows opens the socket.** A private window is a program of its own (`open_private_window`, `--private`), so it can not give anything away by mistake, not even that it is open.
- **Addresses are shortened:** no user name, password, `?…` or `#…`, because links for signing in and for new passwords carry their secret there. A shortened address may open another page, so `Show` opens what was found by a number, without telling the address.
- **A crate of its own** (`app/desktop`) behind a small trait, with a stand-in for tests. The shell only knows the trait.

**Added while building (29 Dec 2026):** a search only looks at what is given out, because otherwise a program could find out letter by letter what was left out of an address. A page without a title has its address as one; that is shortened too. The limits count for each program (by process), so connecting anew does not help. Of two copies of the browser the first has the socket, and the second takes over when the first ends.

**What the switches can and can not do:** they decide what the browser gives to programs that ask. They do not protect from malware: a program that runs as the user can already read the browser's files on the disk. Settings has to say so.

**Limits of the check:** the socket shows which user is calling, not which program. An extension that has its own helper program installed could reach the socket through that helper.

## D-057 "Match my system": the shared look lies over the browser's own. Accepted (30 Dec 2026, owner)

`star-settings` is a service in the owner's other project; its interface is copied to `interfaces/io.github.13LA7E.Firmament.Settings1.varlink`. The browser only listens (`app/desktop/src/star_settings.rs`), it never changes the shared look.

**The owner's choices:** the switch is off as installed. While it is on, the shared accent goes before the accent of a theme; off brings the theme's own back exactly. Private windows always stay Lilac.

**How it is built:**
- **Two layers, never mixed.** `state.settings` are the user's own and the only thing that is saved. The shared values come in a message of their own (`system-look`) and are laid over them for drawing only (`shownSettings` in `ui/systemlook.js`). So there is nothing to restore, also after a crash. Never pass `shownSettings` to `saveSettings`.
- What the browser does not know in the shared look is left out, and its own setting counts there.
- A space with a colour of its own keeps it: it is the closer choice. Low power and the battery saver still calm the sky.
- While following, the four rows show what is in use and can not be clicked.
- The service is started again: the look stays for 2 s. Gone for longer: the browser's own look, and a line that says so. Then it tries again, at last every 10 s. Nothing is asked in between; the thread sleeps until something arrives.
- Off: not connected at all. Private windows are programs of their own that do not start it, and their settings always say off.
- Other than Linux: the message never comes, and without it the UI has no switch. The saved setting does nothing there.

## D-062 Pinned apps are free stars. Proposed (2 Jan 2027; the idea was asked for by the owner, the details wait for the owner's eyes)

- Shortcuts and pinned tabs stand in the sky beside the trail and not on its line. A line joins one only to a tab that was opened from it, or the tab it was opened from.
- Fixed places, six in a row (one or two columns in the narrow trail), each off its place by a few units that never change. Pulled from place to place; two stars change places.
- The tab of a shortcut belongs to the shortcut's star until somebody types another site's address into it.
- **Instead of:** any point of the sky (stars could lie on each other, and the narrow trail has other room than the wide one), and pins at the start of the trail (D-024's board; still what the design's pictures show, and what the fixture mode draws).

## D-061 An AI key belongs to one server. Proposed (1 Jan 2027)

- A key or the Odysseus token is kept with the scheme, host and port it was entered for. To any other address it is not sent; the settings say whose it is and ask for a new one.
- **Why:** before, changing the address (or importing settings that do) sent the key to the new server with the first question.
- **Cost:** moving a server to another address means entering the key again.

## D-060 Glass and springs for what floats. Proposed (1 Jan 2027; the look was asked for by the owner, the numbers wait for the owner's eyes)

Replaces, for the Helm, the pill, cards, menus and popovers only: the solid surface of DESIGN.md §3, "no glow" and the fixed times of D-024. Everything else keeps them.

- **Glass:** what lies behind is blurred, darkened and mixed with the surface and a little of the accent (Light 4 %, Full 7 %); a hair of light around it, brighter at the top; a faint glow in the accent outside. Setting Glass: Full, Light (default), Off.
- **Words stay readable over white:** at least 7 to 1, quiet words 4.5 to 1 (tested on both). Quiet words are a little lighter on glass for that.
- **The PC over a website can't blur it.** A page lies in a window of its own above our interface, and CEF gives no live picture of it in this mode. There the same glass is closed (tinted, with its light and its edge); over our own pages it is real blur. Drawing pages off screen would allow it, at a high cost in speed and battery (D-009).
- **The phone** copies the strip under the glass at a tenth of its size, only when the page has moved, and blurs it beside the main thread. What moves by itself behind a still bar (a film) is not followed.
- **Springs** (`ui/spring.js`, `Motion.kt`): no fixed times; what moves starts from where it is at the speed it has, so it can be turned round half way. A card is one shape with the Helm or pill at first, lets go half way, and swings once.
- **Plain and fading** with reduced motion, less transparency, a saved battery, or a weak device (2 cores or 2 GB on the PC; Android's low-RAM phones).

## D-058 Linux: no location for any site until the user has chosen a source. Proposed (31 Dec 2026)

Found in Chromium's source (156.0.8078.149) and measured: on Linux its location comes from Google. As soon as a site may know the location, Chromium lists the Wi-Fi networks around the computer (from NetworkManager) and sends their hardware addresses, signal strengths and channels (not their names) to `www.googleapis.com/geolocation/v1/geolocate`.

**Two locks, set at the start (`app/engine-cef/src/lib.rs`, Linux only):**
- `LocationProviderManager` with the mode `PlatformOnly`: the Google part is not used, and there is no way back to it when the system has no answer. The source would be the location portal of the desktop.
- Chromium's own kill switch for one permission (`PermissionsKillSwitch`, `Geolocation/blocked`): every site hears "denied" at once, also one that was allowed before, extensions and private windows. Nobody is asked. What was allowed or blocked before stays written down and counts again later.

**Why not the portal at once:** behind it is GeoClue, which can itself ask a service on the internet (which one depends on its settings; unverified). The owner wants to switch that on after an explanation (G-03).

**Cost:** until G-02 and G-03 no site gets a location on Linux. Before, it got one through Google. Windows is unchanged: Chromium uses only the system's own location service there (`PlatformOnly`), but on Windows 10 before version 1903 it still uses Google (read in `device_features.cc`, not tried). CEF is not built anew.

## D-059 Linux: the location comes from the desktop's portal, asked by our own code. Proposed (31 Dec 2026)

Takes the place of the second lock of D-058 once the user has chosen a source; "Off" (the default) keeps it.

**Portal or GeoClue directly?** Compared with the real GeoClue 2.8.2 and a made-up place, on a whole Plasma in a virtual machine (`tools/location_vm.sh`), Fedora 45 and CachyOS:

| | portal | GeoClue directly |
|---|---|---|
| time to a place | 0.0 to 0.2 s (1.4 s once, the first after a start) | 0.0 to 0.1 s |
| place and accuracy | the same | the same |
| no GeoClue agent in the session | refused after 25 s | no word at all (given up after 30 s) |
| works in a sandbox (Flatpak) later | yes | only with an extra permission (read, not tried) |

The portal: as good, it says "no", and it is the way meant for programs. It gives programs outside a sandbox the exact place without a question of its own (read in xdg-desktop-portal 1.22.2), so the browser's question for each site is the only one.

**GeoClue wants an agent in the session** (`geoclue-demo-agent`, started at login). It is part of the package `geoclue` on CachyOS, where it works after logging in again, not before, and of `geoclue2` on Fedora 45, which `xdg-desktop-portal` needs anyway: there it worked with nothing installed.

**Why our own code:** Chromium 156 has a way to the portal, but it ends the whole browser: it uses the D-Bus connection of another thread (`location_provider_linux_portal.cc`, a check that ends the program). Fixed in Chromium's main branch, so a later CEF can make our part unnecessary. Until then:
- Every page view gets a place through DevTools' `Emulation.setGeolocationOverride` from its first moment, "there is none" counts as one, and it is never taken away, so Chromium's own way never starts. Chromium keeps deciding who may have the place.
- `location_page.js` runs before a site's scripts and says through the console only "wanted, exact or not" or "no longer". The browser checks for itself that a site in the tab is allowed. Pages get no bridge.
- `app/desktop/src/location.rs` asks the portal only while a shown page wants it.

**Known limit:** with DevTools open on a page, choosing "No override" under Sensors takes our place away; if the page then asks, the browser ends. An extension with the `debugger` permission could do the same. Goes away with a CEF that has the fix. Closing DevTools is handled.

**Changed 1 Jan 2027 (A5):** "No override" in our DevTools now sets an override that says there is no place, so the browser no longer ends (`location_devtools.js`, tested in `linux_location_edges.py`). Still open: an extension with the `debugger` permission.

**Cities for a fixed place:** Natural Earth's populated places (7,342, public domain, names from Wikidata, CC0), `tools/make_cities.py`, 380 KB, loaded only when something is typed. A city counts as right to 10 km, typed numbers to 100 m.

## D-054 Sync goes directly between devices, without a server. Accepted (26 Dec 2026, by the owner)

- The whole plan is `docs/SYNC.md`. In short: the computer listens, the phone calls; TLS 1.3 with a certificate on each side, exchanged once through a QR code; changes with ids and times, deletions remembered; the phone carries changes between computers that are never on together.
- **Cost:** both have to be on and reachable; a listening port and a firewall rule on the computer; four small libraries (`rustls` itself in the place of `tokio-rustls`).
- **Instead of:** a mailbox on a server, a cloud folder, Firefox Sync (reasons in the plan).
