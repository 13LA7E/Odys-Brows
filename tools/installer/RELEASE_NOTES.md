Constellations 0.1.7, a desktop web browser with tabs drawn as a trail of stars and one floating command bar. This version plays Netflix on Linux and makes Claude's side panel work on the tab you are looking at. It also includes everything from 0.1.6 and earlier, listed below.

## New in 0.1.7

- **Linux: Netflix and other H.264 video plays**, with sound. The Linux version now comes with its own build of the Chromium engine that has H.264 and AAC. Windows does not have it yet.
- **Claude's side panel belongs to a tab**, as in Chrome. It said "panelTabId does not match the sending document" and could not see the page. Each tab now has its own panel, which goes and comes back with the tab.
- **Claude no longer asks you to authorize it at every start.** Its extension was told at each start that it had just been installed, and opens that page then.
- **No more black window at start.** The browser's own interface could stay away when the engine was busy at that moment, above all with Claude's extension.
- **Pages an extension opens** show up as normal tabs.

## New in 0.1.6

- **Translate a page** (right-click its tab). It needs no AI and no account, knows 57 languages, and the page's text never leaves your computer. The first time you use a language, its model is downloaded from Mozilla (22 to 70 MB). A local AI can do it instead: Settings > General.
- **The browser updates itself.** From this version on, new versions are offered in Settings > About. How you get this one is described under "Install".
- **Chromium's sandbox is on in Windows too**, as it already was on Linux: a harmful page has a much harder time reaching the rest of your computer.
- **Bookmarks**, with import from other browsers and from a file. The address bar also finds your open tabs, in every space.
- **Split view:** two pages side by side (right-click another tab > Open beside this page).
- **Many open tabs** no longer turn into a box: the new tab page draws a real constellation, and the trail scrolls instead of running below the buttons. The window buttons at the top come back every time.
- **Shields:** disguised trackers, tracking detours, cookie notices, and lists for your language. Downloads are scanned with Microsoft Defender on Windows, or with ClamAV on Linux if you have it.
- **PDF to Word and back** on the Downloads page (To Word, To PDF, Convert a file). It happens on your computer and needs [LibreOffice](https://www.libreoffice.org/), which is free. Look a Word version over: tables and forms can shift, charts are left out, and scanned pages stay pictures.
- **VPN extensions** stay on after a restart, from the first page on. Before, one could be off without a word. Large downloads go through them as well. A private window runs no extensions, so also no VPN extension.
- **Fingerprint protection** (Settings > Privacy, off until you switch it on): websites get slightly different answers about how this computer draws and sounds, so it is harder to recognise. It does not cover everything a site can measure.
- **Do not track** is now also said to a page's scripts, not only in the request. Websites may ignore it.
- **Forget on close** (right-click a tab): such a site leaves nothing in the history, the closed tabs or its own storage once its last tab is closed.
- **Privacy options:** clean links, secure connections only, no third-party cookies, encrypted look-ups, and a page showing what each site may use.
- **Reading view** with text sizes, a light version and reading aloud. **Picture in picture**, and saving a whole page as a picture.
- **Passwords:** a check for weak, repeated and leaked ones, and signing in on a slow page is noticed too. A **backup file**, locked with a password, for settings, bookmarks and passwords.
- **The address bar** can sit at the bottom, at the top, or in a corner (Settings > Appearance).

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

**Windows 10 and 11, 64-bit:** download `Constellations-Setup-0.1.7.exe` below and run it. Windows may show **"Windows protected your PC"** because the setup program is not code-signed yet. Choose **More info**, then **Run anyway**. It installs for your user only (no administrator rights) and can be removed from **Settings > Apps**.

**Linux, 64-bit (early):**

- `constellations_0.1.7_amd64.deb`: for Ubuntu 24.04 and recent Debian. Install with `sudo apt install ./constellations_0.1.7_amd64.deb`.
- `Constellations-0.1.7-x86_64.AppImage`: make it executable and run it. It needs FUSE 2, or start it with `--appimage-extract-and-run`.
- On Arch, the repository has a `PKGBUILD` (`tools/installer/arch/`) that builds the package from a checkout.

**Coming from an earlier version?** From 0.1.6: Settings > About > Check for updates, then Restart and install. This is the first release that can be tried with; if it does not work for you, install this version over the old one by hand. From 0.1.5 or earlier: install it by hand. A copy installed on Linux from the repository with `install_local.sh` needs `bash tools/installer/install_local.sh --from-github` once, with the browser closed; after that it updates itself.

## Known limits

- Translations come from small models: now and then a word is wrong. Between two languages other than English it is slower and less exact.
- PDF to Word was tried on Linux; with LibreOffice on Windows it has not been tried yet. Commercial VPN extensions were tried up to their sign-in, not with a paid connection.
- Windows: Netflix and other sites that only offer H.264 video do not play yet.
- Linux: one film on Netflix was watched with this engine. Other streaming services were not tried, and they may limit the picture quality on Linux.
- This is an early version. Expect rough edges. The new features passed automated checks; on Windows nobody has looked at them by hand yet.
- Neither the Windows setup program nor the Linux packages are signed.
- Blocking can break a site; the Shields button turns it off for that site. A page opened in the first seconds after starting may load before the filter lists are ready.
- A large file that needs you to be signed in may not download correctly.
- Claude's side panel passed our automated checks; nobody has yet had it do something on a page while signed in.
- Rules that match on a page's text (`:has-text`) are not run, and YouTube changes its page often, so some ads can still show.
- Linux: no hardware video decoding yet, and only X11 or XWayland.
