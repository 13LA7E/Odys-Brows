Constellations 0.1.2, a desktop web browser with tabs drawn as a trail of stars and one floating command bar. This version fixes two privacy bugs in 0.1.1 and adds a first Linux version.

## Update from 0.1.1 (Windows)

Please update if you used **private windows** or **"Clear when Constellations closes"**:

- **Private windows** (0.1.1 left them on disk). They stored visited addresses, pages, cookies and local storage in `%LOCALAPPDATA%\CEF\User Data`. Now a private window keeps nothing on disk, and its folder is removed when you close it. If you used private windows in 0.1.1, delete the folder `%LOCALAPPDATA%\CEF\User Data` yourself; other programs built on the same engine can share it, so look inside first.
- **"Clear when Constellations closes"** could be triggered by the browser's helper processes while it was running, so history could vanish early. Helper processes no longer touch your profile, and clearing happens on a normal close.

## Install

**Windows 10 and 11, 64-bit:** download `Constellations-Setup-0.1.2.exe` below and run it. Windows may show **"Windows protected your PC"** because the setup program is not code-signed yet. Choose **More info**, then **Run anyway**. It installs for your user only (no administrator rights) and can be removed from **Settings > Apps**.

**Linux, 64-bit (new, early):**

- `constellations_0.1.2_amd64.deb`: for Ubuntu 24.04 and recent Debian. Install with `sudo apt install ./constellations_0.1.2_amd64.deb`.
- `Constellations-0.1.2-x86_64.AppImage`: make it executable and run it. It needs FUSE 2, or start it with `--appimage-extract-and-run`.
- On Arch, the repository has a `PKGBUILD` (`tools/installer/arch/`) that builds the package from a checkout.

Both Linux packages were built and started in a test run on Ubuntu 24.04 only, with the Chromium sandbox on. They are not signed. It runs under X11 or XWayland (the window design needs it).

## What changed

- Saved logins and AI keys are read on a background thread, so a slow or locked keyring no longer freezes the window. A failed save shows a card that says why.
- Linux: Reveal and Export of saved passwords are switched off until a system identity check exists (on Windows they still ask Windows Hello or your password first).
- Linux: settings, data and caches live in the usual `~/.config`, `~/.local/share` and `~/.cache` folders; the Intel graphics chip is used by default on two-GPU laptops (`--gpu=dedicated` picks the other); typing with an input method works; the Widevine module downloads by itself after the first start.
- Addresses given on the command line open as tabs in a running copy.
- Clearing "Cookies and site data" also works on Linux.

## Known limits

- This is an early version. Expect rough edges.
- Some extensions that only react to clicking their toolbar button, or that use a side panel, do not open yet.
- Extensions do not update themselves.
- Linux: no hardware video decoding yet, and only X11 or XWayland.
