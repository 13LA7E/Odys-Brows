# Live checks

Drive the real debug build over Chromium's remote debugging port (no screen capture) and assert
on the UI state (`window.__uiState`) and the page targets. Each run uses an isolated profile
(`LOCALAPPDATA` override on Windows, `XDG_DATA_HOME` on Linux) and a local test site. The
OS-specific half is `host.py`.

    cargo build --bin constellations
    python tools/live_check/popups_history.py   # new tabs, popup blocking, history, settings tab reuse
    python tools/live_check/ui_downloads.py      # typing survives events, sky loops, downloads
    python tools/live_check/sleep_session.py     # sleep/wake, session.json write rate
    python tools/live_check/private_ai.py        # private window, local AI against a fake server
    python tools/live_check/restore.py           # settings and tab restore (lazy)
    python tools/live_check/data_pages.py        # history ops, closed tabs, vault, internal pages
    python tools/live_check/sleep_guards.py      # audio / typed text keep tabs awake, scroll restore
    python tools/live_check/extensions.py        # unpacked extension loads after restart
    python tools/live_check/prompts_overlays.py  # permission + certificate cards, holes in page windows
    python tools/live_check/sky_idle.py          # sky stops when idle

Ports 9333 and 8765 must be free. `private_ai.py` writes and deletes a Credential Manager entry
named `ai-api-key.constellations-browser` (Windows).
`host.py` has windows, focus, real keys and the pointer for both systems.

## Linux

    cargo build --bin constellations
    python3 tools/live_check/linux_harness.py   # checks the harness itself
    python3 tools/live_check/linux_windows.py   # page windows: move, resize, tabs, stacking, no animation (L-05)
    python3 tools/live_check/linux_holes.py     # notch, Helm and cards over pages, clicked and typed into (L-06)
    python3 tools/live_check/linux_frame.py     # drag, maximise, resize edges, window buttons, class and icon (L-07)
    python3 tools/live_check/linux_edges.py     # hidden bars brought back by pointer position (L-08)
    python3 tools/live_check/linux_keys.py      # F6, Ctrl+L, the Super key, closing from the window manager (L-09)
    python3 tools/live_check/linux_tab_keys.py  # Ctrl+T, P and W after a tab was clicked, closed or reopened (Q-35)
    UI_SCALE=110% python3 tools/live_check/tab_menu.py  # any check at another interface size
    python3 tools/live_check/linux_altf4.py     # KWin's own Alt+F4 (L-09)
    python3 tools/live_check/linux_page_colours.py  # what shows behind a page (L-14)
    python3 tools/visual_check.py --live        # every board in the real app, scored against design/png (L-15)
    python3 tools/live_check/linux_page_basics.py   # menu, file dialog, print, full screen, permissions, mic (L-14)
    python3 tools/live_check/linux_relaunch.py  # starting the app again: window forward, addresses opened (L-19)
    python3 tools/live_check/linux_installed.py # the installed copy starts with no LD_LIBRARY_PATH (L-20)
    python3 tools/live_check/linux_nosandbox.py # no user namespaces: a readable message (L-21, needs bubblewrap)
    python3 tools/live_check/linux_drm.py       # Widevine and H.264, real network, by hand (L-17)
    python3 tools/live_check/linux_keyring.py   # passwords and AI keys: no, locked and slow keyring (L-10)

Needs KDE's `kwin_wayland`, `spectacle`, `xdotool`, `xprop`, `dbus-run-session` and Python Pillow. Every
script re-runs itself in a private headless KWin (virtual 1920x1080 screen with XWayland), so it
never moves your pointer, takes your focus or photographs your screen. Inside it the app has no
session bus, so it cannot reach the system keyring. A check that saves passwords or AI keys calls
`host.fake_keyring()` to get `fake_secrets.py`, a test-only Secret Service on the private session's
bus (needs `python-gobject` and `openssl`). No desktop shortcuts or panels exist in that session.

Sound goes to a second PipeWire that each script starts for itself, with a virtual speaker, a virtual
silent microphone and no hardware (`pipewire`, `wireplumber` and `pipewire-pulse`; without them there is
no sound). On both systems the browser gets Chromium's fake microphone and camera, never the real ones.

Not ported: `prompts_overlays.py` and `ext_flash.py`, which call `user32` directly, `evidence_motion.py` and `cpu_idle.py` (PowerShell; L-18), and the window count
in `ext_live.py`. `update_flow.py` waits for L-12, because Linux starts installers differently.
