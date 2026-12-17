Constellations 0.1.5, a desktop web browser with tabs drawn as a trail of stars and one floating command bar. This version fixes Claude's side panel (it said it was not available on any page) and ad hiding that failed at random, YouTube's feed ads among them. It also includes everything from 0.1.4 and 0.1.3, listed below.

## New in 0.1.5

- **Claude's side panel starts.** It refused to run on every page, because the panel was reported to the extension as a tab. It is not one, as in Chrome.
- **Ad hiding no longer fails at random.** Hiding rules were grouped, and one rule a page cannot read made it drop its whole group, so which ads stayed hidden changed from page to page. Each rule now stands alone. YouTube's ad elements are also in the built-in rules.

## New in 0.1.4

- **Sign-in and payment pop-ups work.** "Sign in with Google" and the like hung on a white page: a window a page opens now stays connected to it, and shows up as a tab.
- **Extension signatures are checked** before anything is unpacked, both when installing and when updating. A file that was changed, signed by someone else or not signed is refused, and an extension from the Chrome Web Store must carry the store's own signature. Extensions you already have are not checked again.

## Please update: two fixes that matter

- **Shields did not block anything over the network** in 0.1.2 and earlier, and the switch for it in Settings did nothing. Both work now.
- **A web page could install an extension without asking you**, by sending the browser to an extension file. Now only the Chrome Web Store's own button installs straight away; anything else waits for you to choose **Install**. If you used an earlier version, look through your extensions.

## Since 0.1.2

- **Shields:** more filter lists (including malware addresses), and page scripts that remove ads which blocking alone cannot, such as YouTube's. Sites change often, so some ads will still get through.
- **Safety:** a warning page for known malware and phishing addresses, a caution for risky downloads, a SHA-256 check, and a scan with ClamAV if you have it.
- **Downloads page** (Ctrl+Shift+J): search, retry, show in folder, time left. Pause and large downloads now report properly.
- **Extensions:** they update themselves, side panels open (Claude's extension shows its sign-in), and on KDE Plasma the Plasma Integration extension comes installed.
- **Tabs:** pin them, show site icons instead of stars, duplicate, mute, copy the address, close the others, and Ctrl+1 to Ctrl+9 to jump between them.
- **Trail:** your own shortcuts (including an AI assistant and your mail), and an option to let it float and slide away.
- **Performance:** a battery saver, memory and processor limits, and sleeping tabs that now really free their memory.
- **Window buttons** in a choice of looks, readable switches in every theme, and the name "Constellations" everywhere.
- Web connections use post-quantum key exchange with sites that support it (built into the Chromium engine).

## Install

**Windows 10 and 11, 64-bit:** download `Constellations-Setup-0.1.5.exe` below and run it. Windows may show **"Windows protected your PC"** because the setup program is not code-signed yet. Choose **More info**, then **Run anyway**. It installs for your user only (no administrator rights) and can be removed from **Settings > Apps**.

**Linux, 64-bit (early):**

- `constellations_0.1.5_amd64.deb`: for Ubuntu 24.04 and recent Debian. Install with `sudo apt install ./constellations_0.1.5_amd64.deb`.
- `Constellations-0.1.5-x86_64.AppImage`: make it executable and run it. It needs FUSE 2, or start it with `--appimage-extract-and-run`.
- On Arch, the repository has a `PKGBUILD` (`tools/installer/arch/`) that builds the package from a checkout.

Coming from an earlier version? Install this one over it by hand: the in-app update check does not offer it yet.

## Known limits

- This is an early version. Expect rough edges. The new features passed automated checks; on Windows nobody has looked at them by hand yet.
- Neither the Windows setup program nor the Linux packages are signed.
- Blocking can break a site; the Shields button turns it off for that site. A page opened in the first seconds after starting may load before the filter lists are ready.
- A large file that needs you to be signed in may not download correctly.
- The Claude extension has not been tried beyond its sign-in screen; its panel now starts, but nobody has used it signed in.
- Rules that match on a page's text (`:has-text`) are not run, and YouTube changes its page often, so some ads can still show.
- Linux: no hardware video decoding yet, and only X11 or XWayland.
