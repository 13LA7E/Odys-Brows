Constellations 0.3.1, a desktop web browser with tabs drawn as a trail of stars and one floating command bar. This version fixes faults of 0.3.0: a film that went blank when the command bar came up, its light, the floating trail and the icons of pinned apps. It also includes everything from 0.3.0 and earlier, listed below.

**You have 0.1.8 or later?** It offers this version in Settings > About. Older versions need to be updated by hand, once (see "Install").

## New in 0.3.1

**For Windows and Linux**

- **A film no longer goes blank when the command bar comes up.** On some film websites the player lost its height at that moment.
- **The light on the command bar** follows the pointer smoothly and fades where it is. It no longer jumps or stays behind.
- **The floating trail floats over Settings, the assistant, notes and the browser's other pages too**, not only over websites.
- **No light strip any more** ahead of the trail when it slides out.
- **The icons of pinned apps stand in straight lines.**
- **Settings > About shows the engine's real version.** It said 156, whatever the engine was. Extension updates are now asked for with the real number too.
- **The assistant** still knows the page you attached when you ask your next question, no longer uses tools without end, and no longer shows a raw tool call as its answer.

## New in 0.3.0

**For Windows and Linux**

- **Pinned apps are free stars.** They float beside the trail, each in its own place, which you can change by dragging. You see which are open, asleep, playing or have something new. A line to the trail appears only for tabs opened from them.
- **Notes.** Write, tick off, search, pin and sort them into folders, with Markdown and pictures. They save themselves, and have undo and a trash. Keep a page or a quotation with its link from any website. New note: Ctrl+Alt+N. Nothing is written from private windows without asking you.
- **Settings in groups**, with a search and a live preview of the look.
- **A glass look** for the command bar, cards and menus, which now move like springs. Settings > Appearance > "Glass": Full, Light or Off. Battery saver and reduced motion switch it off.
- **Controls for what plays** in the command bar: previous and next, 10 seconds back or on, how far you have read, translate. A small sign shows over every page while the camera or microphone is in use, with a button that stops it.
- **Save videos** from the card of what plays, from the page's menu or with Ctrl+Shift+Y. "Download privately" puts files straight into the private folder. Not for YouTube or copy-protected videos.
- **The assistant** shows what it sees as chips you can remove, and how full the conversation is. It can search the web and numbers its sources. You can add tool servers (MCP); every use is asked about first, unless you allow a tool that only reads. Answers can be stopped, edited, asked again, branched and exported.
- **Nothing lies under the command bar any more.** What a website fixes to the lower edge, such as cookie questions, input lines and video controls, moves above it.
- **The backup file holds your notes too.** Conversations are not in it.
- **Smooth round corners** at every screen scaling, a slim scrollbar on the browser's own pages, and Settings scroll wherever the pointer is.
- **Translation and the reading view work on busy pages.** A page that was occupied for more than a second got neither.
- **Security:** a review of what websites, downloads, updates, private windows and the assistant can reach, with everything that was found mended. A key for an AI service now belongs to its address and is never sent to another one.

**For Linux only**

- **Films need much less of the processor.** They are decoded by the graphics chip, also on laptops with two of them: on our test computer 45 % of one core instead of 105 %. Their colours are exact.
- **Location works.** It comes from GeoClue, the location service of your system, or from a place you choose yourself (Settings > Privacy). Only websites you allow get it, and a small sign shows while it is used.
- **The engine is Chromium 158**, built by us with H.264 and AAC.

## New in 0.2.1

**For Windows and Linux**

- **Important: typed text no longer ends up in a hidden window.** On the first start, about 20 seconds in, a hidden window could take the keyboard for some seconds. What you were typing disappeared, and if you pressed Enter it was sent to Google as a search, whatever search engine you had chosen. The same could happen with some extensions. Such windows can no longer take the keyboard.
- **If the browser's own screens do not load, you now see a page that says so**, with a button to load them again. Before, the window stayed black.
- **Letters typed right after Ctrl+L are no longer lost.**
- **When an extension opens a tab, you can type in it at once.** On Windows the keyboard stayed with the page before it.
- **Your extensions work on the first page too.** A page that opened together with the browser could load before the extensions were ready, and had to be reloaded.

**For Linux only**

- **Important on Linux: your location and nearby Wi-Fi networks no longer go to Google.** When you had allowed a website to know your location, the browser sent the hardware addresses and signal strengths of the Wi-Fi networks around you to Google, to find out where you are. This also happened in private windows. It no longer does, for any website.
  **Location does not work on Linux yet:** until a later version, no website gets one. Websites are told so at once. What you allowed or blocked is kept. Nothing changes on Windows.
- **Find files from the address bar.** Press Ctrl+L and type a colon and part of a name, such as `:invoice`. Enter opens the file, Ctrl+Enter shows it in its folder. The browser asks before it opens a program or a script. What you type after the colon never leaves your computer. It is off in private windows.
  **Needs the program `star-index`, installed and running.** Without it, the address bar tells you that file search isn't running.
- **"Match my system"** (Settings > Appearance, at the very top). The browser takes its accent colour, stars and motion from the look you set for all apps. Off by default; switching it off brings your own colours back. Private windows always keep theirs.
  **Needs the program `star-settings`, installed.** Without it, the switch changes nothing.
- **Other programs can ask the browser** for open tabs, history or downloads (Settings > Privacy). All three are off by default.

## New in 0.1.14

- **The browser no longer closes by itself right after the start.** This could happen in 0.1.11 to 0.1.13 (seen on Linux, rarely), when a round corner of the page was drawn before the window had its full size.

## New in 0.1.13

- **Important on Linux with ClamAV: many downloads no longer fill the memory.** Each finished file started a virus scan of its own, about 1 GB each, all at the same time. Now there is one scan at a time, it gives way to everything else, and files that wait are looked at together: ten small files take as long as one.
- **Videos and music play right in Downloads**, with small pictures of the videos. Files from elsewhere can be moved in.
- **A private folder in Downloads.** Files in it are encrypted, one by one; the key lies in your system's password store. They leave no name in the normal list.
- **Passwords: sign-ins are noticed on many more websites**, offered for saving and filled in, also where the name and the password are on two pages.
- **The window opens as large as you left it, and where you left it**, when Settings > General > "Window at start" is "Normal size". A place on a screen that is gone is not used.

## New in 0.1.12

- **Your phone and this computer belong together** (Settings > Devices). Scan a code with [Constellations for Android](https://github.com/13LA7E/Odys-Brows/releases/tag/android-v0.0.5), version 0.0.5 or later, and say yes on the computer. They connect directly in your own network, encrypted, with no account and no server.
- **Open tabs:** see what is open on the other device, and send a tab over from its menu. It waits if the other one is off. Private tabs are never shared.
- **Bookmarks and history are the same on both.** Forgetting a page or deleting a bookmark counts everywhere. When many bookmarks are deleted at once, the other device asks first. Each kind can be switched off.
- **The tab menu stays inside the window** near its bottom edge.
- **Linux: your profile folder can be read by you only.** Before, other users of the same computer could read it if your home folder allowed that.

**To know about syncing:** both devices have to be on, with Constellations open, in the same Wi-Fi or connected through Tailscale. Passwords are not synced. A firewall must let port 47815 in from your own network: Windows asks the first time; on Linux with `ufw` it is `sudo ufw allow from 192.168.0.0/16 to any port 47815` (use your own network's addresses).

## New in 0.1.11

- **The address bar answers sums, units and currencies.** Type `12*4+3`, `5 ft 11 in to cm` or `100 usd to eur`. Enter still searches; click the answer, or press Down and then Enter, to copy it. What you type for this is not sent anywhere. Only currencies need the internet: the browser fetches a list of rates (from the European Central Bank, and a second list for other currencies).
- **Smooth round corners.** The address bar, cards and buttons no longer have stepped edges over a web page.
- **A light runs around the address bar while a page loads**, also when you go back. It stays still if you have reduced motion on.
- **Each space can have its own name, colour and theme** (Settings > Appearance > Spaces). The space buttons are larger and further apart, and switching is animated.
- **Nothing of another space shows any more:** the new tab page's trail, pinned tabs and closing the last tab stay within the space you are in.
- **Closing a pinned tab keeps the pin.** Its page loads again when you choose it. "Unpin and close" removes it for good.
- **The browser opens maximised.** Settings > General > "Window at start" changes it back.
- **Windows a website opens no longer stay blank** and freeze the page that opened them, when an extension with a side panel is in use, such as Claude's.
- **Files that ClamAV cannot scan completely are no longer called clean.** Files up to 2 GB are scanned; for larger ones the browser says so. A clean scan no longer opens the downloads card again.
- **The desktop's window preview shows the web page** instead of black (seen on KDE Plasma).

## New in 0.1.10

- **Windows: an update is now whole.** The update from 0.1.8 to 0.1.9 could leave the old program running under the new screens, while Settings > About already said 0.1.9. The setup now waits until the browser has closed and replaces every file or none. Installing this version repairs such a copy.
- **Windows: the browser opens again after an update**, and no black command window appears. Coming from 0.1.8 or 0.1.9 you still see that window once, because the old version opens it.
- **Settings > About shows the version of the program itself.**

## New in 0.1.9

- **Websites no longer hang when an extension with a side panel is in use**, such as Claude's. YouTube stayed blank for half a minute and more. Versions 0.1.6 to 0.1.8 have this fault.
- **Ads in restored tabs:** a tab from last time loaded its first page without the blocking rules, so YouTube showed ads until it was reloaded.
- **Reload helps a page that is stuck.** After five seconds of loading it takes new connections instead of the bad one. Other tabs may stumble for a moment; downloads are left alone.
- **More website files are kept** (up to 1 GB, before 256 MB), so sites you visit often load less again.
- **Shortcuts work after clicking a tab.** Ctrl+T, Ctrl+W, Ctrl+P and others did nothing then.
- **The buttons at the top right come back reliably**, on Linux also under a desktop panel that lies over the window's edge.
- **The address bar no longer lies over the floating trail** in the bottom left corner.
- **The star lines meet the pointer** at every interface size, not only at 100%.
- **Less work while nothing happens:** the browser no longer looks for the pointer all the time when it rests (Linux) or when the window is minimised.
- **Windows: a finished download could vanish** on a very fast connection. Fixed.

## New in 0.1.8

- **PDF page** (Edit next to a PDF on the Downloads page, or `constellations://pdf`): put files together, split them, move, turn and delete pages, highlight, write, draw, sign, and fill in forms. It cannot change text that is already in a PDF. Your files stay on your computer.
- **Pictures page** (Edit next to a picture, or `constellations://pictures`): crop, turn, mirror, resize, save as JPG, PNG or WebP, keep below a file size, and do several at once. Hidden details, such as where a photo was taken, are left out.
- **WebP and AVIF pictures are saved as JPG**, for example from Google Images. See-through ones become PNG, moving ones stay as they are. Settings > Downloads switches it off.
- **Faster downloads.** Files over 8 MB come over several connections. On a simulated 1 Gbps line a 600 MB file came at 738 instead of 533 Mbps, and at 768 instead of 60 where the server slows each connection down. Your line and the website still set the limit. Files that need you to be signed in now work this way too.
- **Download options** (Settings > Downloads): the folder, ask where to save, sort by kind, a speed limit, and how many at the same time. Downloads can be paused, carried on after a restart, and started from an address.
- **A finished download no longer vanishes** on a very fast connection.
- **The assistant's answer can be closed:** with the cross, with Esc, or with a click beside it.
- **Cloud AI says what is wrong.** Any form of the provider's address works, and when the model's name is wrong you can pick the right one from a list.
- **Updates work again.** The browser refused GitHub's long addresses with "The update address is not allowed."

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

**Windows 10 and 11, 64-bit:** download `Constellations-Setup-0.3.1.exe` below and run it. Windows may show **"Windows protected your PC"** because the setup program is not code-signed yet. Choose **More info**, then **Run anyway**. It installs for your user only (no administrator rights) and can be removed from **Settings > Apps**.

**Linux, 64-bit (early):**

- `constellations_0.3.1_amd64.deb`: for Ubuntu 24.04 and recent Debian. Install with `sudo apt install ./constellations_0.3.1_amd64.deb`.
- `Constellations-0.3.1-x86_64.AppImage`: make it executable and run it. It needs FUSE 2, or start it with `--appimage-extract-and-run`.
- On Arch, the repository has a `PKGBUILD` (`tools/installer/arch/`) that builds the package from a checkout.

**Coming from 0.1.8 or later?** Settings > About offers this version. **Coming from an earlier one? Install this one by hand, once.** Versions 0.1.0 to 0.1.7 cannot update themselves: they stop with "The update address is not allowed." Close the browser and install this version over the old one; your tabs, bookmarks and passwords stay. A copy installed on Linux from the repository with `install_local.sh` needs `bash tools/installer/install_local.sh --from-github` instead. After that, new versions are offered in Settings > About.

## Known limits

- `star-index` and `star-settings` do not come with the browser, and there is no public download for them yet.
- On Windows there is no file search: text that begins with a colon is an ordinary search there, as before.
- Linux: the automatic location needs GeoClue, which is not installed everywhere. Without it, choose a place by hand.
- Over websites the glass is tinted, not blurred.
- With a proxy or a VPN extension on, videos can't be saved: the download would go past it. The browser says so.
- Heavy pages and many open tabs still need more memory than in Brave.
- An extension that needs more than two seconds to start can still be missing in the first page. Reload it then.
- Linux: right after the window was moved and resized, a very fast movement over its top edge does not always bring back the buttons there. Reach for them again.
- Translations come from small models: now and then a word is wrong. Between two languages other than English it is slower and less exact.
- PDF to Word was tried on Linux; with LibreOffice on Windows it has not been tried yet. Commercial VPN extensions were tried up to their sign-in, not with a paid connection.
- Windows: Netflix and other sites that only offer H.264 video do not play yet.
- Windows: for the same reason most MP4 files do not play inside Downloads; the player says so and offers another program. A private MP4 has to be moved out of the private folder first.
- Linux: one film on Netflix was watched with this engine. Other streaming services were not tried, and they may limit the picture quality on Linux.
- Syncing was tried with one real phone (OnePlus, Android 17) and a Linux laptop. With a Windows computer it passed automated checks only.
- This is an early version. Expect rough edges. The new features passed automated checks; on Windows nobody has looked at them by hand yet.
- With two pages side by side, the desktop's window preview is still black.
- Neither the Windows setup program nor the Linux packages are signed.
- Blocking can break a site; the Shields button turns it off for that site. A page opened in the first seconds after starting may load before the filter lists are ready.
- Faster downloads were measured on a simulated line, not on a real 1 Gbps one.
- Claude's side panel passed our automated checks; nobody has yet had it do something on a page while signed in.
- Rules that match on a page's text (`:has-text`) are not run, and YouTube changes its page often, so some ads can still show.
- Linux: only X11 or XWayland. Decoding by the graphics chip was tried on one laptop (Intel and NVIDIA).
