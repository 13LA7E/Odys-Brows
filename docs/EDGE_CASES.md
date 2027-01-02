# Edge cases

The owner wants edge cases handled while building, not after. For **every task**:

1. Before coding, read §1 (always) and the section(s) for your area. Add any case you can think of that isn't listed.
2. Handle each case, or decide on purpose not to (and say why).
3. Write an automated test for every case that can be tested without a person (unit or integration test). For the rest, do a manual check and write down how.
4. In the session log, list each case for your area as one of: **handled + tested**, **handled + checked by hand**, or **not handled (why)**. Copy every "not handled" into STATUS → Known gaps with the task ID.
5. If you find a new kind of case, add it to this file so the next agent sees it.

A task's "Done when" always includes: *the edge cases for its area are handled or written up as above.*

The rule of thumb: the browser must never lose the user's data, never freeze the UI, never leak private data, and never show a blank or broken screen without saying what happened and what to do.

---

## §1 Every task

- Empty, missing or null data; first run with no settings or database.
- Very long text (titles, URLs, file names): ellipsis, never overflow the design. Unicode, emoji, right-to-left text, very long words without spaces.
- Huge counts: 0, 1, 2, 100+, 1000+ items. The UI stays fast (no full re-render of long lists; update in place, see HANDOVER.md §4).
- Rapid repeated clicks or keys; an action interrupted halfway (window closed, tab closed, app quit).
- Slow, flaky or no network.
- Display scaling 100/125/150/175/200%; two monitors with different scaling; moving the window between them.
- Window sizes: the smallest allowed (set a minimum, suggest 800×600, and test it), maximised, snapped (Windows 11 snap layouts), full screen.
- Keyboard only; visible focus; screen-reader labels; reduced motion turns off drifting stars and comets.
- Both OSes. Linux: **Wayland and X11** behave differently for frameless windows, dragging, always-on-top windows and clipboard. Test both or say which you tested.
- Paths with spaces, non-ASCII user names and long paths (Windows MAX_PATH 260).
- Corrupted or half-written settings or database files: write atomically (write a temp file, then rename), recover with defaults, keep a backup, and tell the user.
- A backup with notes: a note that is there already is never overwritten; pictures first, then the note; names from the file are checked (16 hex digits), so it can't write elsewhere; pictures that don't fit are counted and said; one from before the notes still opens; a file larger than can be opened again is not made.
- Upgrading from an older version's data (schema migrations); downgrade not supported but must not crash.
- Two copies of the app launched: single instance; a second launch opens its URL in the running app.
- Linux keeps settings, data and caches in three folders (D-033): whatever reads or deletes a file names the right one, and clearing covers the cache folder too. A live check that puts the folders inside each other sees Chromium mirror the cache path; give them separate folders.
- Chromium's profile layout differs per OS (Linux has no `Default/Network/`): anything that deletes or reads profile files checks both, and the live check looks at what is really on disk.
- Linux: the desktop animates dialog windows and takes size limits from the window, not from the program's last request. Anything that adds a window of ours checks it with desktop effects on (`tools/live_check/linux_windows.py`).
- CEF helper processes (`--type=...`) run `main` too: anything that touches the profile must skip them. Tests and self-tests never use the real profile.
- A window of Chromium's own, also an invisible one, has Chromium's address bar and can take the keyboard: what is typed there goes to its search engine (Q-69). A page we need for ourselves is a hidden target; a window an extension opens never gets the keyboard. `hidden_helpers.py`, `stray_window.py`.
- Our interface does not load, or its process ends, also while a website is open: the page inside the program says so, over everything, and takes no text (Q-70, `ui_broken.py`). Text with a space in it must not press its button.
- Hiding or showing a window can call back into the engine at once: never while its state is borrowed (the browser ended with "already borrowed").
- Laptop sleep and resume; clock or time-zone change (anything with "today", "12 minutes ago" or 24-hour expiry).
- Errors from the engine or OS: show a calm message in the interface's voice with what to do; log details for debugging; never a silent failure.

## §2 Tabs and the Trail

- Closing the last tab (open a new tab; don't close the window unless the owner decides otherwise), closing the active tab (activate the nearest sibling, then the parent).
- Closing a parent with children: children re-attach to the parent's parent (P2-04). Deep nesting: the design shows one indent level; decide and document how grandchildren look (Owner OK).
- Opener is in another window, or the page used `noopener`/`noreferrer`: then there's no parent.
- 100+ tabs: the rail scrolls, the active tab stays in view, and the new-tab constellation stays readable (collapse or fade older stars; Owner OK).
- Tab crashed or unresponsive: a crash page with Reload; other tabs unaffected.
- Page with no title (show the host), no favicon, duplicate titles, title changing constantly (throttle UI updates).
- Pop-ups and `window.open` storms: block unrequested pop-ups, allow ones from a click.
- A pop-up must stay joined to the page that opened it (`window.opener`), or sign-in and payment windows hang on a white page: let Chromium create it and put that window in the Trail; never reopen its address. Test one that starts blank, `rel=noopener`, and closing itself. A tab waiting for its pop-up does not go to sleep.
- A web page must not open or navigate to our own pages (`odyssey-ui://`, `constellations://`).
- Tabs playing audio: indicator, mute.
- Switching tabs from the keyboard: the new page must get the keys too, or the next shortcut is lost (N-14). Test two presses in a row.
- A tab clicked in the trail, or left over after closing another: its window being in front is not enough, its content needs the keyboard. Not while its window is still coming up, or the print window opens without it (`linux_tab_keys.py`).
- A popover in our UI over a page window: a click on the page never reaches our document, so it must also close when the UI loses focus.
- Closing a pinned tab only lets its page go (`pin_close.py`): it keeps its place, name and icon, is not listed as recently closed, and is not woken because another tab closes. With only such tabs left an empty tab opens. "Unpin and close" removes it. The buttons of the rail (Mail, Files, ...) open ordinary tabs.
- Spaces: the last tab of a space closed while others have tabs (an empty tab of that space opens); a pinned tab of another space shown by a search or the assistant (you go to its space); a space's theme that was deleted (the browser's is used). `spaces.py`, `space_looks.py`.
- Window previews (KDE Overview, task switcher) draw our window only, not the page's own: a still picture lies behind the page. It must never show in the browser, nor be of another page. `window_preview.py`.
- The window opens maximised (a setting): the restore button must still give a normal window, and a private window follows the setting. The live checks run with `--window=normal`; `WINDOW=maximised` runs one maximised. `window_start.py`.
- "Close other tabs" keeps pinned tabs and other spaces' tabs, and is not offered when there is nothing to close.

- More tabs than fit the window's height: 44 px steps as designed, then closer (28 narrow, 36 wide), then the tabs scroll and New tab stays put. Nothing may run under the space dots or Settings; the active tab is always in view. A low window counts too. (`tools/test_trail.py`)
- The new-tab constellation: no crossing lines, no overlapping names, a new tab must not move the other stars (it does at 6, 10, 16, 26, 40… tabs, where the scale changes). (`tools/test_trail.py`)
- Split view: closing or replacing one half; one half goes to a page of ours; another tab in between; full screen from one half; a page that takes the keyboard just by being shown is not a click; neither half may sleep; both stay usable in a narrow window.
- Free stars (G5, G6): a pinned tab closed, asleep, moved to another space, unpinned while tabs hang on it; the tab it came from closed; a tab between closed (its own tabs are not joined to the star); two stars that want one place; pins from a version without places; 1, 5 and 20 pins in the narrow and the wide trail and on a small phone; a star pulled while the trail is drawn anew; the tab of a shortcut taken to another site by typing (leaves the star) or by a link, as when signing in (stays). `free_stars.py`, `phone.py pin`, `PlacesTest`.

## §3 Helm and addresses

- Telling a URL from a search: `localhost:3000`, `127.0.0.1`, `[::1]`, intranet names (`router.local`, `nas`), `file:///` paths, Windows paths (`C:\...`), plain words, URLs with spaces pasted.
- Pasted text with newlines or leading and trailing whitespace; very long URLs.
- Look-alike domains (IDN/punycode with mixed scripts): show punycode.
- Typed `javascript:` URLs: don't run them. `data:` top-level navigation: block. `chrome://` and `devtools://` internals: block or map to our own pages. Unknown `odyssey://` page: a clear "page not found".
- Enter pressed while a page is loading; Esc while typing; IME input (Chinese, Japanese, Korean) must not submit early.
- No network when searching.
- Sums, units and currencies (Q-53): dates, telephone numbers, versions, addresses and ordinary searches ("made in china", "windows 11") get no answer; "in" is an inch as well as a word; pounds are money or weight depending on the other side; no internet; rates of two sources are never mixed; Enter still searches unless the answer was chosen.
- Opened again, a search whose conversation the search engine has forgotten comes back as its bare start page: the search is made again without it, once, and only when the page did it by itself right after it was opened again.
- "Ask" among the suggestions: at any length, with a full list, large letters, a small window, right after a start; on a phone on its side with its keyboard there is no room for a list, so it stands in the bar. Not for an address, not without an AI.

## §4 Pages and the engine

- Certificate errors, expired certificates, HTTP-only sites, mixed content.
- HTTP basic auth prompts; `beforeunload` "leave page?" dialogs; `alert`/`confirm`/`prompt`.
- Full-screen video and the Fullscreen API: rail, Helm and notch hide, and Esc restores them.
- Anything of ours asked for while a page is full screen (find bar, address bar, permission card) ends full screen first; so do switching and closing the tab. A maximised window comes back maximised.
- Full screen on a desktop with a panel (Linux): the window manager keeps an ordinary window out from under it, so test with one (`linux_panel.py`; a desktop with no panel hides the bug).
- A tab switched to while it is being screenshotted in the background must show normally.
- PDFs, print, file upload, dragging files onto the window, drag and drop between pages.
- Permission prompts: allow once, allow always, deny, and remembering per site; camera and mic in use indicator.
- External protocols (`mailto:`, app links): ask before launching another program.
- Pages that never finish loading; infinite redirects; very heavy pages.
- The Helm and popovers must never block page content the user needs: the bottom of pages should remain reachable (scrolling, cookie banners stuck to the bottom). Verify on real sites.
- Reading view: buttons only take real clicks (a page could press them); the page keeps its scroll place and its own `overflow` afterwards; no voice installed; only online voices; you scroll away while it reads; code blocks are not read; closing or stopping while a voice still loads.
- "Forget on close" is for the whole site: cookies know no port and mostly belong to the domain, storage belongs to the exact address.

**Translating a page (Q-09, Q-09b)**
- Chosen while the page is still arriving: the rest is translated too, and with all workers, not only the first.
- The page stands still for longer than we wait for an answer: what was lost is asked for again.
- A worker breaks down, a model file is damaged, there is no network: a new worker, a new download, or a message and an untouched page.
- The page names the wrong language, or none; it is already in your language.
- Links that change places, are cut in two or lost by the translator; code, footnotes, numbers and signs inside a sentence; `<br>`; web components; `translate=no`.
- Sentence ends: "30. Januar", initials, short forms, a year at the start of a sentence, Chinese and Japanese without spaces.
- Text that comes later or that the page changes itself; back to the original leaves the page exactly as it was.

- A page stuck on a bad connection stays stuck however often it is reloaded, because the connection is kept. Reloading one that has loaded for 5 s closes them all first (`reload_stuck.py`). That reaches other tabs too, so not while Chromium itself downloads something; a page that sends itself on while loading must not start the 5 s anew.

## §5 Downloads

- Server without Range support, or Range answered with 200: fall back to one connection.
- Unknown size; files under 8 MiB (not segmented); files over 4 GB.
- File name: already exists (`name (1).ext`), Windows-reserved names (`CON`, `NUL`, ...), invalid characters, Unicode from `Content-Disposition`, missing name.
- Disk full, no write permission, the download folder deleted.
- Network drop mid-download: retry and resume; ETag/Last-Modified changed: restart cleanly, never mix parts.
- Quit or crash during a download over several connections: it is listed as paused and goes on with Resume, if the server gives the file a version (ETag or date) and still has the same one; otherwise "Did not finish". Cancel, Clear history and a private window that closes delete the parts. The note about what is missing is at most 5 s old and never claims more than the disk has.
- Resume and retries through a VPN extension: our downloader would show the real address, so it says so instead.
- The chosen folder is gone (a stick pulled out): the system's folder. A file where the folder for a kind should be: beside it. Asked where to save and closed: no download, no entry. Saving over a file the system's window asked about is allowed.
- An address typed in tells its site nothing about the page that is open (no referrer).
- Cancel during the Range probe; the same file downloaded twice at once.
- Downloads that need the page's cookies or auth headers, signed URLs that expire, redirects: the segmented downloader must send the same credentials as the engine would, or fall back to the engine's download.
- The engine's download runs until ours has the file: it must be cancelled then, or both share the line. The engine's identity, cookies and referrer go along; a server that answers ours differently (other size, no parts) keeps the engine's download.
- The engine can finish its file at the very moment it is stopped, and then deletes what has the final name: ours waits until the engine says how it ended, and until its file is gone (`downloads_race.py`; before, 10 of 30 files from a very fast server were lost).
- Timers on Windows wake up to 16 ms late: a speed limit in small steps has to catch up, or it is far too slow.
- One slow connection at the end, or a server that limits or refuses connections: others take over its rest; the number goes down, the download goes on.
- Pictures turned into JPG: the content decides, not the name (sites call WebP pictures `.jpg`); a moving, damaged or very large one stays as it was; see-through ones become PNG; what a page made itself (`blob:`) stays; another file with the new name is never replaced. The picture is untrusted: it is only decoded in the sealed frame.
- Private-window downloads: the file is kept, nothing is written to history.
- No leftover `.odypart` files after cancel, failure or crash cleanup.
- Opening: the path is one argument, never through a shell (names with `&`, `;`, `$( )`, `#`, `%`, spaces); programs and scripts are refused, on Linux also without an extension (content decides there).
- The downloads list: the engine's first report can come before the file name is known; what the engine itself was fetching at quit is "Did not finish" after a restart and starts from zero with "Download again"; a moved or deleted file has no Open button; removing an entry keeps the file; a private window writes no list; "Delete browsing history" also deletes the list.
- "Download again" repeats a plain request (with the profile's cookies): a download that came from sending a form cannot be repeated that way.
- Events from the multi-connection downloader come from its own threads: they must be posted to the UI thread or they vanish. Check large files (8 MB and up), not only small ones.
- Linux Show in folder: ask `org.freedesktop.FileManager1`, fall back to opening the folder; neither may block the window or leave dead processes.

- A scanner that fails is not "clean", and an error is not a find. A clean scan doesn't take back the warning about the address.

- A scanner that skips a file over its limits may still answer "clean": ask it to say so, and never pass that on as clean (`download_safety.py`).
- Many downloads that end together: one scan at a time (`clamscan` loads its whole database, about 1 GB, for each), behind everything else that wants the processor. Files that wait share the next scan, each with its own answer; one whose answer is not clear is scanned alone. A file that is gone when its turn comes gets no message (`download_safety.py`, `downloads_race.py`).
- While workers are caught through the DevTools pipe, every window a page opens starts held: let it go (`popup_with_panel.py`).
- The engine, stopped while it is still giving its file the final name, does that all the same and then deletes it, with whatever has the name by now. On Windows nothing is to be seen under that name until then (Linux has an empty file there): stop it only once its file is there, and put ours there only once that is gone (`downloads_race.py`, segdl `the_engine_is_stopped_only_once_its_file_has_the_name`).

- A film is wound on, or the page is drawn again while it plays (a download ends): it goes on from there. It is read in parts, never whole (`films.py`).
- The engine can't play a kind of film (H.264 in the stock one: Windows and development), or only its sound: it is said, with "Open with another program".
- A website can neither read nor play what our Downloads page plays, not even with the right address.
- A file moved in from elsewhere: on another disk it is copied, compared and only then deleted; nothing of the same name is replaced; what could not be deleted there, or not moved, is said.
- A link is chosen in the place of a file: the file itself is moved. One of Downloads that goes into the private folder leaves no name in the list.
- The private folder: the original goes only after the encrypted copy was read back and is the same; a damaged byte, a missing or swapped piece is noticed; a lost key is said and never replaced by a new one; not verified means nothing goes in either; leaving the page closes it, a film that plays from it too. **The key is only in the system's password store: with that lost, the files are lost.** That is written on the page.
- A file kept privately leaves no name or address in Chromium's own records, also after a crash (`private_file.py`).

## §5b Files our own pages work on (Pictures, PDF)

- Anyone can have made the file: it is read in a sealed frame (own process, no bridge, no network, none of our files), and what comes back is checked. One that takes for ever is given up with the frame.
- PDF, tested (`pdf_page.py`): damaged; not a PDF at all; locked (wrong password, right one, saved with the same one); 500 pages (only those near the window are drawn); turned pages and what is written on them; letters the plain font lacks (they go in as a picture); a form field that stands in two places; a taken name; undo.
- PDF, handled, not tested: more than 500 MB; carries a digital signature, sums a form works out itself, forms only Adobe's program can show (each is said above the pages); a locked file put together with others (saved without a password, said); pages with a unit of their own; text up the side of a page.
- PDF, not handled: highlighting by keyboard only; marks another program made can't be changed; a file's wish not to be changed is not obeyed (Firefox and Chrome don't either: unverified for Chrome); outline and links between files that are put together are pdf.js's work and not checked.
- pdf.js copies pages but can't turn them: one place in its worker is changed while loading (`ui/pdfengine.js`). When pdf.js is updated and that place looks different, turning says so instead of saving wrong pages; `pdf_page.py` notices.

## §6 History, closed tabs and sessions

- Private windows never write history, closed tabs or session data.
- Day grouping across midnight and time-zone changes; "Clear this day" on today while browsing.
- The same URL visited many times ("came back" brighter star, no duplicates flooding the list).
- Closed tab exactly at 24 h; relighting a page that now fails; never resubmit a POST form when relighting or restoring.
- Session restore after a crash with 100+ tabs: restore lazily (sleeping) so start-up stays fast.
- Search with special characters (`%`, `_`, quotes) in SQL: use parameters, never string-built SQL.

- A fresh start is on an empty tab (D-035): an empty one saved last time is reused, restored pages load only when shown, and a start with an address shows the address (`start_tab.py`).

## §7 Private windows

- Separate in-memory profile: no cookies, cache or storage written to disk. An engine setting saying so is not proof (AUDIT-45): visit a page with marker text, then search **every** file, also outside our profile folder, while open and after closing (`private_disk.py`).
- Several private windows at once: decide whether they share one session (document it).
- Extensions off in private windows unless the user allows each one.
- AI in a private window: never store the conversation; make it clear what is sent to the provider.
- Crash while private: nothing restored.
- A second start while the browser is open must not take it for a crash: it hands over at once and touches no data (`relaunch_open.py`, unit test in `privacy.rs`).

## §8 Shields

- Filter lists fail to download: use the bundled or last cached lists, and never block browsing.
- Sites that break: a per-site off switch that works immediately.
- Never block our own local protocols, `localhost` or `127.0.0.1` (HANDOVER.md §4).
- The counter in the notch resets per page and never shows nonsense (negative, huge).
- CEF calls the request filter on its **network (IO) thread**: nothing per-thread may be used there (this had silently switched network blocking off).
- The first visit to a site in a tab, from another site (new renderer process): scripts must already apply (`shields_blocking.py`).
- A tab restored from last time has no page process when the rules are registered, so its first page can come without them; and rules registered once run on every later page until each is taken back by its name (`Page.disable` leaves them): old and new lists then run side by side (`shields_restored.py`, `shields_blocking.py`).
- Registering a script for a navigation is a race, and Windows loses it for a restored tab even with `runImmediately`: a script that was registered only for this navigation is also run on the document itself, once (`shields_restored.py`).
- A script the renderer still holds in its memory cache is not requested again, so no rule can stop it until the page is loaded anew.
- Allowed site, the master switch off, private window: nothing injected, hidden or blocked where it shouldn't be.
- The lists folder holds code that runs in pages: it must never be in a folder another user can write (the shared temp folder on Linux).
- Lists not downloaded yet (first start, offline): the built-in rules and the person's own `my-filters.rules` work.
- Danger warning: another page must not be able to use its "continue" link; "Go back" with nothing behind it; a subdomain of a listed host; a single listed address on a good host; warnings off; our own computer is never listed.
- Hiding rules: a selector Chromium can't read (uBlock's `:has-text()`, `:xpath()`, `:upward()` ...) is left out and never shares a rule with others, because a CSS rule with one unreadable selector is thrown away whole (it killed YouTube's in-feed ad rules at random). `shields_blocking.py` counts rules the page threw away: 0.
- Lists must never answer a question for the person (cookie rules that press "Accept all").
- A disguised tracker's name can be the site you are visiting: then nothing of it is stopped.
- A link past a tracker leads only to another website: never to a program, a file, this computer or back to the tracker.
- A browser left open for weeks still gets fresh danger lists.

## §9 Tab sleeping and efficiency

- A slept tab must really give its memory back: navigating away is not enough (the old page stays in the back/forward cache). Measure the processes, not the tab's flag.
- Waking keeps the tab's history: Back never lands on the blank page.
- Battery: a mouse or headset battery is not the computer's; no battery means never "on battery"; "Never sleep" stays never, also on battery.
- Memory limit: it can be exceeded when every tab is exempt; one tab per check, never the one on screen.
- Never sleep: the active tab, tabs playing audio or in a call, tabs with unsaved form input, tabs with active downloads, pinned tabs (default), tabs with devtools open.
- Waking restores the URL and scroll position; pages that can't be restored safely (POST) show a "reload?" state instead of resubmitting.
- Low-memory pressure from the OS: sleep more aggressively, but never lose a tab.

## §10 Extensions

- Installing an MV2 extension: a clear message that it's not supported, not a crash.
- An extension crashing or hanging; one asking for broad permissions (show them before install).
- Extension popups must appear above pages (the same z-order issue as the Helm).
- Extension updates failing; removing an extension clears its data.
- Extensions that open tabs or windows (`chrome.tabs.create`, an install "welcome" page): they must land in our Trail, never in a native Chrome window (found in P0-05).
- Extensions other programs register for Google Chrome (Windows registry, Linux external extension folders): never pick them up or download them (found in P0-05). Test on a computer that has one (KDE registers Plasma Browser Integration in `/usr/share/chromium/extensions`).
- One copy of each: the Web Store's button must not leave Chromium's install beside ours (both would run, and Settings manages only ours).
- A downloaded extension never waits in a folder other users can write to.
- A web page must not get an extension installed: only the Web Store's own "Add to Chrome" installs without a further question; every other .crx gets an "Install" button.
- A package changed after signing, signed by someone else than its id says, unsigned, or in the old CRX2 format is refused before anything is written, and the version already installed stays. Test packages must be really signed (`tools/live_check/crx.py`).
- A store package keeps the store's id only if the key in its header hashes to that id; installs made before keep the id they have (a new one would lose their data).
- An update never replaces a running extension, a wrong or half download changes nothing, and switched-off stays switched off.
- An extension that comes with the browser and is removed stays removed.
- Side panel: pages give it room and take it back on close, on turning the extension off or removing it; hidden while a page is full screen; "the current tab" is the tab on screen, not the panel; the panel is never a tab, never sleeps one, never counts as the page the assistant works on. `chrome.tabs.getCurrent()` gives `undefined` in a panel (as in Chrome); otherwise Claude's panel says "isn't available on this page" everywhere. The extension's worker sees a panel as one of its own pages (no `sender.tab`) and can group tabs (our tabs are separate windows, so Chromium's own tab groups fail); this stand-in is given only to extensions with a side panel and the worker is let go after start so it can sleep. claude.ai inside the panel's frame gets `chrome.runtime.sendMessage` (answers `ping` only; see `frame_shim.js`), because the engine leaves it out there.
- Bookmarks: an imported file is only taken apart (`DOMParser`), never shown; Firefox's file is locked while it runs, so it is read with `immutable=1`; a list that cannot be read is renamed, never overwritten. `bookmarks.py`.
- DevTools message numbers for a page must only go up, for every caller: take each from `shields_page::next_id()`. CEF quietly replaces a lower one and the answer is then taken for another. `tab_more.py` saves two pictures in a row.
- Password check-up: say what is sent before sending; with no connection the local part still shows. `password_check.py`.
- Forgetting a site: cookies shared with its parent domain go too; the page is loaded anew only after its data is gone, else it writes it back. `tab_more.py`.
- Clean links: only a page opened by another site loses tracking parts, only by exact name, only GET; order, encoding and fragment stay. A site's own links keep theirs (unsubscribe links need them). `privacy_options.py`.
- Chromium keeps one page process ready before a website is opened. It started with the old options: tell it the new ones at the first page, and open that page again if they make a difference (`page_guard`). `fingerprint.py`.
- Noise in what a page reads back must be the same each time it asks (a canvas read twice), and leave plain colours alone, or it gives itself away and spoils pictures. `fingerprint.py`.
- A private window never protects less than the normal one: protection options are read from the saved settings there.
- Everything inside a side panel is "not a tab" to the extension, also a website in a frame there (`sender.tab`, `tabs.query`, `getContexts`, the current tab); a tab an extension opens must be the one `tabs.create` returned. `side_panel_worker.py`.
- A side panel that belongs to a tab: opened on an empty tab (several are open and look alike to the extension), another tab chosen while it is open, its tab closed, the extension opening tabs of its own, an empty one too (`side_panel_tabs.py`).
- Converting a file: no LibreOffice, a damaged or locked file, one that never ends, names with spaces and `&`, an existing file of the new name, a folder that can't be written, a LibreOffice that is open already. `convert_files.py`, `office.rs`.
- Chromium forgets everything it noted about an extension loaded over DevTools at the next start, also a proxy it set. A VPN must be on before the first page, or be seen to be off. `vpn_extension.py`.
- Whatever connects without Chromium goes around a VPN extension. Anything of ours that talks to a **website** must ask `proxy_in_use()` first. `vpn_extension.py`.
- An extension page as the very first URL at start-up fails until extensions have registered (`ERR_BLOCKED_BY_CLIENT`, found in P0-05): restore such tabs after extensions are ready.
- An extension's sign-in step (a page with `redirect_uri=chrome-extension://...`, also inside a login page's `returnTo`) is never restored with the session or kept in "recently closed": the extension forgets that attempt when it restarts and refuses it ("no longer in progress"). `restore_sign_in.py`. The Claude extension keeps its login only in memory (`chrome.storage.session`), so it signs in again at every start; that part is the extension's, not ours.

- We hold every service worker at its start to help an extension's side panel. A website has workers too, and its pages wait for them: tell them to go on, and let go of the session only a moment later (`site_worker.py`). A test with a clean profile, or without such an extension, never sees this.

- The first pages of a start: several addresses at once, restored tabs, an extension whose folder is gone, one that never answers (2 s at most), another address typed meanwhile (Q-71, `ext_first_page.py`).

## §11 AI

- No provider set: the Assistant button explains how to set one up. The browser is fully usable.
- Provider offline, timeouts, wrong key (401), rate limited (429), model missing, server error: clear message with what to do; never a spinner forever.
- The provider's address in any form: the host alone, `/v1`, or the whole address of the chat as in its examples (`ai_cloud.py`).
- The model's name as people see it ("Nemotron 3 Nano") is not the one the provider wants (`nvidia/nemotron-3-nano-...`): say so and offer the nearest ones. A list of models that is open to everybody says nothing about the key: ask one small question.
- An answer can always be closed: a cross, Esc wherever the keyboard is, a click beside it, the word Ask.
- Streaming cut off midway; the user cancels (Esc); a new question while one is streaming.
- Very large pages: truncate to the model's context in a sensible way and say so.
- Non-English pages and questions.
- Never send passwords, cookies, form contents or private-window data unless the user explicitly asks; never put keys or the Odysseus token in the UI or logs.
- Page text is untrusted: content on a page must never trigger browser actions through the AI (prompt injection).
- A key or token goes only to the server it was entered for; after a change of address it is not sent, and the message says whose it is (`an_ai_key_is_only_for_the_server_it_was_entered_for`, phone test `token`).
- A name, a redirect or an odd spelling of an address that leads into the home network or this computer is refused for the AI's web reading (unit tests in `agent.rs`, `AddressTest`).
- A page that writes our own console marks is not believed (`page_reach.py`).
- The assistant follows a link, a form or "back" to a page in the home network: it is not read, shown or touched, unless the person was on that server when they asked (`a_page_at_home_is_not_read_unless_the_person_was_on_it`). A proxy that itself stands at home still works.
- An old key whose server is not known goes to none (`an_old_key_of_an_unknown_server_goes_to_none`).

## §11b Saved passwords and keys (the system keyring on Linux)

- No keyring service, a locked one, a dialog the user closes: say which, save nothing, keep what was there (`linux_keyring.py`).
- A keyring that waits for its password: the window keeps working; a late answer fills nothing if the tab has moved on; a page that reports one submission twice, or a second click, asks once.
- Sign-in forms (`passwords_forms.py`; the phone: `phone.py forms`): no form at all, name and password on two pages, a wrong password (nothing is offered while the form is still there or comes back), a changed password (the new one is kept), a password made visible, a frame of another site, a newsletter field that is no sign-in, two accounts.
- A page may say what it likes: which site a password belongs to is the address the engine itself loaded, for a frame its own. Another host of the same site is offered by name only, and a neighbour on a shared host (`a.github.io`, `b.github.io`) never (public suffix list).
- Quitting right after Save still saves (up to 3 s for the keyring).
- Nothing is decrypted before the user is verified; with no way to verify (Linux today), nothing is shown or exported.

## §11c Location (Phase G)

- Linux, nothing to Google (`linux_location_leak.py`, made-up networks and a stand-in for Google): at the start, a site that is allowed already, one that asks now, a page inside another, an extension with the permission, a private window.
- Chromium keeps a Wi-Fi scan and its answer in memory: a second case in the same browser looks clean without being so. Every case needs a browser of its own.
- The page has to hear something at once (error 1, "denied"), not wait for ever.
- What was allowed before is not forgotten by being switched off for a time.
- Chromium 156's own way to the portal ends the whole browser: no page, frame, pop-up, extension or closing of DevTools may lead there (`linux_location_edges.py`).
- A page in the background gets no place, and gets one when it is shown again. A page that asks once and is answered at once must still show the sign (`linux_location_settings.py`).
- A site that is removed while its page is open, and allowed again there: the page must get places again.
- "Fixed place" before a place is chosen (`locationPlace` is `{}`): the page is told no, never "then ask the system".
- A window a page opens while a side-panel extension is in use is held by Chromium until we let it go. DevTools words of ours before that hold it for good: say them in `let_popup_go` (`popup_with_panel.py`).
- The desktop refuses, is silent, ends, comes back. GeoClue without its agent says nothing for 25 seconds (D-059).
- In a test machine with a fresh Plasma the browser can wait for the password store's first-start questions: that is not a fault of the location.

## §12 Window, notch and system

- Frameless window: dragging, double-click to maximise, snap layouts on Windows 11, resize edges; on Linux Wayland, moving the window must go through the compositor (no manual positioning).
- Restoring the window position when that monitor is gone.
- The window manager closes the window in front, which may be a page window: that quits the app and keeps the session; a tab closing itself or being closed does not (`linux_keys.py`, `linux_altf4.py`). The Super/Windows key is never treated as Ctrl.
- Hidden notch and Helm: a pointer resting where a bar slides past must not bring it back and start a loop; a pointer that leaves a guide line straight onto a page must still be noticed; a window of another program on top of ours must not count (`linux_edges.py`).
- Page windows lie on top of the frameless window's resize border: every edge and corner must still resize, and a maximised window must leave no border (Linux: the page's X input shape; `linux_frame.py`).
- A page that paints no background is white; one with a dark `color-scheme` (style or meta tag) is dark, from the start of loading (`linux_page_colours.py`).
- Starting the app while it is running (its menu entry clicked again) brings the window forward, also when minimised, and opens nothing else (`linux_relaunch.py`).
- Default-browser registration and opening links from other apps (later phase, but don't block it in the design).
- The interface's own start-up (`ui/startup.js`): the first load of `live.js` can fail right at start on a busy machine (seen: window black, only a restart fixed it). It is tried again with a new address (a failed module is remembered by the page), up to six times, then a plain message says to press Ctrl+R. `ui_start_retry.py`; reproduced by starting the app with every core busy.

- Hidden bars come back by pointer position. A fast pointer is never *seen* on the 8 px edge, and one that leaves the window over the edge is gone: `edges.rs` works from its speed. Under XWayland a pointer that left for the desktop or a Wayland program **still counts as over our window, frozen where it was last seen**. (`pill_returns.py`)
- The Helm can be at five places (Q-08): anything placed next to it uses `--helm-x`/`--answer-x`, and opens downwards when it is on top.

- An interface size other than 100 %: `clientX`, `innerWidth` and `getBoundingClientRect()` are in screen pixels, CSS lengths are not. Divide by `interfaceScale()` (`ui/interface.js`). Run the check with `UI_SCALE=110%`.
- A panel of the desktop above or beside the window: the pointer goes on into it and is never seen on our edge (`pill_returns.py`).
- A panel's window can reach further down than the room it reserves (KDE, "Floating": 16 pixels), so the top of a maximised window never sees the pointer. Panels that cover only a part of the width, or whose window comes and goes, differ (`linux_panel_above.py`).
- Nothing may ask again and again while nobody does anything: a pointer at rest, a minimised window. Wait for the event; where there is none, look seldom. The first movement after a rest must still count (`pill_returns.py`).
- Bars that can share a corner (Helm at the left, floating trail) must not lie over each other at any interface size (`bars_apart.py`).
- A player over the whole window inside wrappers without a height of their own: what stands at its lower edge may be moved for the Helm, never something that holds the film. Moved, a wrapper becomes what the film measures itself by, and it is gone (`page_bottom.py`, `film`, `film2`).
- A film's own page (the film fills the window and nothing scrolls): its player's buttons stay where they are when the Helm comes, also when the film is paused or muted. A silent endless film is a background: there a notice is lifted as anywhere.
- The floating trail over our own pages too, opened first or after others, in small windows, at every interface size; it must leave them free once it has slid away (`floating_rail.py`, `own_pages.py`).
- While a bar slides out over a page, its opening in the page's window is a frame ahead of the drawing: what lies there must have the bar's own colour (`linux_rail_slide.py`).
- The light under the pointer on the Helm: entering at one edge, leaving at the other, coming back while it fades (`glass.py`).
- A version shown to people or sent to others comes from the program, never from a number written into a page (`engine_cef::version`).
- Round corners over a page (Q-52): a screen scale with half pixels, a window whose size is not whole pixels, a page that changes colour, something sliding, full screen, a split view, a card that sticks out of the page.
- A window tells its new size only a while after it was asked to change, and until then it can say something much smaller, also zero (Q-67). Whatever is worked out from it must stand sizes that are zero, negative, old or huge, and be done again when the new size arrives. A panic inside a CEF callback ends the whole browser.
- The window's last place: its screen is gone or smaller now, junk in `window.json`, closed while maximised (the place before that is kept), private windows (not kept): unit test in `engine-cef`, `window_start.py`.
- Every curve over a page (trail, notch, page) at each size of the interface times each scale of the screen: what the engine cuts and what we draw must be the same shape, or an old picture of the page shows through (`corners_sizes.py`).
- Our own pages in a small window, with the wide trail, a scaled interface and the Helm at any place: nothing under trail, notch or Helm, nothing cut off (`own_pages.py`).

## §13 Install and update

- Linux: only an AppImage replaces itself; a package or source install is updated the way it was installed. `APPIMAGE`/`APPDIR` are inherited from whatever started us, so check we really run from inside. Programs we start must not get the AppImage's library folders.
- A downloaded update never sits in a folder other users can write to.
- Linux, a copy in `~/.local/opt`: the whole folder is swapped. A download that does not unpack changes nothing; a private window may still run from the old folder, so it is removed at a later start; a crash between download and restart leaves only `.constellations-update` (cleared by the next update).
- Windows: `constellations.exe` is CEF's starter and `constellations.dll` is the program (D-043). They must come from the same build and CEF version, carry the same signature or none, and `chrome_elf.dll` must be beside them. An update replaces both.
- Installing without admin rights; upgrading keeps the profile; uninstall asks whether to remove the profile (ask the owner what the default should be).
- Windows, the browser is still closing (or a private window is open) when the setup starts: the setup waits, then replaces every file or none, never some (Q-42; `tools/installer/test_installer.ps1`). The version shown in About comes from the program, not from the interface's files.
- An update interrupted halfway; no network when checking for updates; a failed update must leave the old version working.
- AppImage on a system without FUSE: document the workaround.

## The phone app (M-04)

- A message above the bar must not lie on a card's buttons: it goes when a card opens and waits while one is open.
- A page opens a new tab with an empty address (`window.open('')`, a PDF sent as a download): allowed as a new tab, shown once the engine has opened it.
- A second web view over the first needs the texture backend, or it stays black.
- A value the blocker leaves out arrives as JSON null: ask with `isNull`, not `has`.
- The app is ended while a download runs, Wi-Fi goes, the server knows no ranges or has a new file: it goes on, waits, starts anew.
- A file with a harmless name is a program; the list of harmful files can't be reached: both are said, the second never as "safe".
- The screen lock is missing, changed or not answered: nothing is filled in, and passwords are never kept without a lock.
- A page of ours in a view of its own (pictures, PDF, an extension's window) draws nothing while it stands still. Count frames on a real phone: a simulated one hid it.
- What such a page saves is really in Downloads, also a PDF, and also while other downloads wait.
- The screen lock was turned off and set again: Android has ended the key, so the old passwords are lost. The same sign-in is offered to be kept again, a backup or a CSV file brings the lost ones back, and an export leaves them out instead of failing.
- An address handed to the AI's tools points into the home network, also through a name that resolves there: refused.

- Memory (M-09): the page in front goes last; the blocker's lists are packed once and read as they are at the next start.
- A page that is opened shows itself as soon as it draws. Nothing stands in its place for longer than 0.7 s.
- The app is opened with a new tab each time (a setting): not after a moment in another app, not while something plays, not over a link that was tapped, and not a second empty one.
- A website on the home screen: goes to its open tab when there is one; an address of a private tab is not offered.

### Downloads page, player, subtitles, private folder (M-05)

- A site hands a film over through a script (`get.php?id=…`): name and kind come from the answer and the first bytes, not from the address. A page in the place of the film is said to be one. Sites that look at who asks (a cookie and the full address of the page, or "in parts" only) get the question as the page itself would ask it (`phone.py handed`).
- An address that was copied in the last ten minutes is offered when the address bar is opened. It is read only when it is tapped (Android says so then), offered once, never when it is marked as secret, and not below Android 12 (`phone.py copied`).
- The player's "Stop after": goes on counting when the next one plays, ends when the player is closed (`phone.py nap`).
- A film in pieces (HLS): joined without making it anew, sizes to choose from, encrypted pieces (AES-128), pieces that fail are asked for again, sound cut into single frames, protected films refused in words. **DASH with separate files and YouTube: not offered.**
- Files moved into the private folder from the gallery: Android asks before the original goes; refused, both stay and it is said.

- A film ends, is closed or left half way: it goes on there next time, but not in the last five seconds. Headphones pulled out, a call, another app's sound: it pauses, and goes on only after a short interruption.
- After a film that lay across the screen the phone stands upright again, also when Android's sensor says nothing.
- The app is left: a film goes into the small window or stops, music goes on, a film from the private folder closes with its folder.
- A page's video: put back exactly as it was (style, attributes, subtitles); replaced by the site while it plays; inside another page; muted; live without an end; a page that is left while the player is open.
- Sites whose player breaks when something else moves the video (Netflix) keep their own player.
- What a page says about its video is data: numbers are bounded, texts are cut, only web addresses are fetched, and a page can't open the player by itself.
- Subtitles: the video's own in any language, those a site writes into the page, none, switched off; a page that rewrites them all the time.
- No file to download: the site sends pieces, or the film is protected. The button is not there, and the menu says why.
- The private folder: no screen lock on the phone; the phone switched off while a file is moved (the old one goes only when the new one is whole and noted); a damaged list (the files are found again); the folder in the list of open apps, in screenshots, on the lock screen, in "Clear the list" and in search; the app removed (said on the page: its files are gone).
- A harmful file gets no preview.

### The live pill, the film of a page, viewing modes (M-11)

- A page with one film, a banner that plays by itself and previews: the film is offered, the others behind one more tap (`test_film.js`, `phone.py which`). A film fed by a script (blob:) has no address: what a `<video>` asked for itself is then another one. Several streams: the one as long as the film.
- A video is held whose player has buttons or a poster on it: found; a video that a notice covers: not. A video in a link offers both. While our player is open nothing is taken over.
- The lower edge of a page: a bar of its own, a chat, a cookie notice, a page as high as the screen, a long page's last line, Android's three buttons, the keyboard (`phone.py scroll bottom`).
- Nothing in the pill may change its text while it stands still, or the tests can't read the screen: how far it is is only drawn.
- YouTube, live and protected films: shown in the pill, without a download button. Private downloads: "A private download".
- A preview of a held file: without sound, ends when the card goes, none for harmful files; hundreds of files: 60 at a time.
- A phone on its side has its camera at one end, so the page's middle is not the screen's: the pill's shape and its name both stand in the middle of the page (2 Jan 2027: the name did not).
- A pinned tab that is the open one is closed from the trail: the trail stays up, as with any other tab (2 Jan 2027: it went).
- What a page keeps at its bottom (notices, two on top of each other, a chat's line, sticky rows, late ones, its own shift, a sheet over all) stands above the bar, the pill and the PC's Helm, can be tapped, and goes back exactly. Full screen, a Helm at the top, the phone on its side, the end of the page. The phone turns only with `cmd window user-rotation lock 1`; a test that merely sets the system setting proves nothing.
- Streams in MP4 pieces: a picture Android cannot write itself (VP9, AV1), sound in a list beside it, a new head in the middle, a clock that begins again, protected or damaged pieces.

### The app renews itself (M-06)

- A damaged file, one with another key, one that is not newer or is another app: refused before Android sees it, and deleted.
- Mobile data, no network, GitHub not reachable, the phone picked up half way: nothing is shown, tried again the next day.
- Android has not allowed it yet, or takes it back: a card says so once a version is there, and Settings has a link.
- The app is in front, plays, downloads, or has a private tab: it waits. A version the owner said "Not now" to is not installed by itself.
- The app closes while it is replaced: tabs are saved before, and it says at its next start that it was updated.
- Installed by hand while the same version is being fetched by itself: it waits for that one and shows how far it is. Up to 0.0.5 it said "could not be fetched".
- The card with the bar is put away: it goes on, and a failure is still told. Notifications not allowed: the card says to open the app again.
- Android lets an app renew itself silently only once in 30 seconds (`SilentUpdatePolicy`); sooner it wants to ask. Tests have to wait.
- The widget: Home can lead to the first page of the home screen, not the one with the widget; the app is not running; the last tab is closed; one bar high or many rows; a long name is cut with "…"; names must stay for a screen reader, since the words are pictures.
- A page of the app opened from the trail closes the trail; Back then leads to the web page.
- Android 11 also names what is scrolled out of sight, at 0,0: tests must leave that out.

### Pairing and the connection (M-03a)

- The code: used twice, older than five minutes, guessed (five wrong tries end it), of something else, pointing outside the home network.
- The computer's owner says no, or nothing; another phone was quicker with the code; the phone is closed while it waits.
- The computer is off, has another address, or only its first address is wrong; two computers in the same network.
- A device is removed while it is connected; the last device is removed (the computer stops listening, so the phone can only say "not reachable"); it is removed on the phone while the computer is off.
- A damaged list of devices lets nobody in. Without a keyring there is no key and so no sync; nothing falls back to a file.
- A name with line breaks, signs that turn the writing direction, or markup is one short line of text.
- No camera, camera refused or taken by another app; the phone held sideways.
- The firewall or the Wi-Fi keeps the phone out: both pages say what to look at.

### Open tabs between devices (M-03b)

- A private tab, a site to be forgotten, an address with a password in it, a page of the app or a file: never told, can't be sent.
- Sent while the other side is closed; the sender closes too before it arrived; the connection breaks between sending and "got" (nothing lost, nothing twice).
- The other side sends rubbish: other kinds of addresses, thousands of tabs, titles with line breaks or signs that turn the writing direction.
- Several arrive at once; one arrives while a page, the keyboard, a film or a card is in the way; it is closed without an answer.
- It never lands among private tabs. A private window has no devices.
- Switched off on one side only; switched off while the other is away; a device is removed: what was known of it goes.
- The computer is off: the phone says so after 6 seconds at most, not when every address was tried.
- A page opened from the trail must lie on top of it: names alone in a test don't show that, a tap does.

### Bookmarks and history between devices (M-03c)

- The connection, the app or the browser ends in the middle; a change is made while the other side is away; two computers that never meet and a phone in between.
- The same bookmark is changed on two devices, or changed on one and deleted on the other; clocks that differ, one that is put back, clocks more than a day apart.
- A deleted bookmark or a forgotten visit never comes back from a device that still had it; of what is gone no address stays behind.
- Many bookmarks are deleted at once, on purpose or by mistake: asked once, both answers, the same number a second time.
- A damaged or missing list on one side must not look as if everything was deleted.
- Removed and paired again: nothing twice. The last device is removed: nothing is noted any more, the lists stay.
- History cleared on closing, on either side, now or later: never clears the other's. Sites to be forgotten, private tabs, addresses with a password: neither told nor taken.
- Switched off on one side only, one kind without the others.
- The first time with a long history and hundreds of bookmarks; other kinds of addresses, endless texts, thousands of visits from a device that is not itself any more.

## §13b What goes on: the pill, the Helm and their card (B6)
- Nothing plays; one thing; several in different tabs; what stands still; a silent banner; a call's own picture (it is no film); a sound of less than 6 seconds.
- Music without "next", without a length (live), with its player outside the page (`new Audio()`), paused and gone on with from the card.
- The camera and the microphone: only one of them; in another tab; in full screen; while the trail, a menu or the Helm is away; a private tab (not named); the page stops by itself, makes copies, or holds on to it; the sign can't be put away.
- **Known limit (PC):** CEF does not tell of the camera when Chromium itself asks for the permission, so our script in the page says it. A page that was allowed the camera and goes out of its way to change the browser's own functions first could hide it. The phone hears it from the engine.
- A page writes into the console what our script would: nonsense, too much, HTML in a title.
- An article that grows, a short page, one without paragraphs; the page is left and come back to.
- Another language: the page is scrolled on (the offer goes), translated, back to the original.
- By keyboard and screen reader: the card opens, its buttons have names, the keyboard stays on the same button when "Pause" becomes "Play", Escape goes back to where it was.

## §13c Keeping a page's video, and private downloads (B7)
- The page has no video, only a banner or a preview, several films, one in a frame of another site; the film has not been played yet; the page is busy and answers late; it is left while it is asked.
- Pieces: locked (AES-128), with a picture before them, in parts of one file, with their own sound, an insertion whose clock begins again, H.265 or other kinds (kept as they came), one missing, a damaged one, more than 2 GB.
- Live broadcasts, copy protection, YouTube, a VPN extension (our downloader goes past it): each says why.
- A list on the web that points at this computer or its network: refused.
- Paused before the last piece (it must not finish by itself), cancelled while it is put together, the line is gone for long (it waits, paused), the browser is closed (nothing is left), the link has run out (open the page again).
- Private: never in Downloads, in the list on the disk or under its name anywhere; the password store is locked or the question who it is was cancelled; harmful (deleted); a crash in between (cleared at the next start); a private window.
- Private and large: no note of it while it loads; a second start, a helper program or a start while the last one still closes leaves it alone; a link that works once; a site that wants a name and password; a proxy in the system's settings (`private_large.py`).

The player and what opens over it (F5):

- From the moment something else comes to the front the player gets no finger, swipe, key or focus: also while it fades, for a finger that lay on it already, with animations slowed down or off, and for a screen reader.
- What plays goes on under the phone's pages and under the computer's cards; another page on the computer ends it, as before. Back: the same point, speed and sound; buttons, subtitles, full picture and the turned screen with it.
- Several pages over it, closed one by one; opened from Downloads and covered by Downloads again; another film opened from the page that lies over it; its tab closed; a link from another app or from History; the site leaves full screen meanwhile; the phone turned; the app left (no small window of a player nobody sees); the private folder (nothing kept).
- A layer on its way out lets a new finger through at once. On the computer a card that is going keeps its hole in the page for the 0.15 s it needs: a click there goes nowhere. Not handled: the system gives the hole's place to our window.

## §13d Glass and springs (B8)

- Behind it: white, black, one strong colour, words, a page that changes without scrolling, another tab (nothing of the page before may stay in the glass), a private tab, no page at all, the keyboard open.
- Opened, closed and opened again within a moment; closed while it is still opening; its content changes on the way; the window is hidden on the way; the Helm is drawn anew on the way; a card with a shape of its own gets it back.
- Reduced motion, less transparency, battery saver (switched on while the app is open), a weak device: plain, and everything still opens and closes.
- Nothing is drawn or computed once all rests. The hole in the page follows the card in every frame (PC).

## §13e The widget on the home screen (C9)

- Every size, from the bar alone (48 dp high, 110 dp wide) to the full height; fewer rows before smaller ones. Turned sideways.
- Over a white and a black wallpaper the words stay readable: Android lets no widget blur what is behind it, so the glass is darker than in the app. An outline must not be tinted: Android fills the whole shape then.
- What plays shows its title only while the app is away, never from a private tab, and never when the app is hidden in the list of open apps. It goes when the sound ends or the app is stopped.
- The app not running: every button still does its work.
- Glass off, each theme, the accent of a space.

## §13f Settings (H7)

- Search: nothing typed, only spaces, a word nothing has, several words, a word that is only inside another ("star" in "restart": the real one comes first), a very long text (cut at 80). Changing something found keeps the search and the keyboard in it; Escape and opening a section end it; opened anew there is none.
- A section drawn only for the search asks the system for nothing.
- Live preview: it belongs to the page on the screen only (a change draws the window anew while the old page still runs). Reduced motion and low power: there at once. No room: gone. Wallpaper, no clock, no greeting, light themes.
- Groups: fewer than two, none beside the page. The last one is lit at the very end even when it can't reach the top.
- Phone: the card stays at the top only above 560 dp; what gets the focus is never under it.

## §13g Notes (H8)

- Files: one that can't be read stays and takes only itself away, and then no picture is deleted; ids and picture names from the interface never leave the folder; a private and a normal window at the same time; too long (400 KB) is said and the words stay on the page.
- Pictures go with the last note that shows them, trash included; one just added is safe for a day.
- Writing: input methods, emoji, whole words, lists (Enter on an empty entry ends it, Backspace takes the sign first), code stays as it is, pasted markup stays words, a link pasted over words; the window drawn anew meanwhile; undo to the very start and back.
- Empty notes are never kept. A note open while another window changes it: what is being written here wins.
- Private windows: nothing written before a yes, and the shell checks it itself.

## §13h The AI page (H9)

- A low window: the beginnings go first, the field stays and is clear of the Helm. A narrow one: the chat list lies over the page and can't be reached by Tab while it is away.
- Menus at the field open upwards where there is no room below, and scroll when neither side has enough; arrows, Esc, a click beside them.
- The first message while the field is still moving; New chat again straight after; reduced motion; nothing to summarise because no page is open.

## §13i What the assistant sees, uses and keeps (I)

- A page that is busy for longer than we wait (long tasks, a big page still loading): what only reads arrives afterwards, what acts on the page doesn't (`tab_more`, `translate_offline`).
- **Seen**: a piece that was taken out is never sent again, also after a restart, and can come back; a picture of an earlier version of an answer stays as long as that version. Unknown size of the model: no share is shown, only about how many tokens. Too long: the oldest messages go and the answer says so; the last question always stays.
- **Model**: another one chosen while the answer about the first is on its way; a server that doesn't say what it can do; an old server that answers 404; a tab for pictures goes when the model can't make them; sound or film for a model that takes none is refused before it is read.
- **Sources**: a number without a source stays plain text; numbers inside code are left alone; the same address twice has one number; more than eight.
- **Tool servers**: no or a wrong key; an address on the internet without https; a name that looks like home but leads out; a redirect (the key never goes along); old and new versions of the protocol; no server at that address; an answer that never ends or is too large; a broken connection (never sent a second time); tools with the same name, with names that could not stand in a header, with words that give orders or invisible signs; a tool that calls itself harmless; "no"; Stop while the question is open; the server switched off or removed meanwhile; tools switched off as a whole; changes refused in private windows (PC).
- **Private things carried away**: a page, a file or a tool's answer tells the assistant to open an address with what it has read in it: asked about, with the whole address. Enter in a field of a messenger, a form without a telling word: asked about.
- **Conversations**: deleted while an answer comes (it does not come back); an older answer that arrives late never ends up in the next one; stopped half way (what came is kept); the connection broke; the app was closed before the answer (phone: "Ask again"); "Ask again" that fails (the old answer comes back); changing a question removes what came after it; a branch shares pictures, and deleting one leaves those of the other; a private one is never written down and goes with the last private tab; a file that can't be read is left where it is.
- **Pictures and films**: nothing comes back, or something else than announced; stopped after it was ordered (it may cost all the same, and it says so); films not in private windows.
- **A second question about the same page**: the page stays with the conversation as an untrusted piece that can be taken out; an address that stands only in it is asked about; the same page is not sent twice (2 Jan 2027: the PC had forgotten it, and a real model searched the web instead).
- **A model that is not clever**: clicks a menu instead of choosing in it (it is told how, and what there is), asks for one tool more than it may (stopped in words, never with the tool's JSON), thinks for half a minute before the first word (Stop works in that time too).
- The service's own check of pictures is down (503): said in words.

## §14 The desktop: file search and other programs (Phase S, Linux)

- `star-index` missing, stopped, starting, slow, restarted during a search, of another version, or something else at its socket that answers nonsense, very much, or never.
- Results that are gone, moved or no longer allowed by the time they are opened; names with line breaks, control characters, right-to-left text or bytes that are not UTF-8; folders; links that lead nowhere or to a program.
- `:` alone, `: text`, `::`, a pasted text or address that begins with a colon, an address like `:8080`; the colon is deleted while results are arriving; Enter before any result is there.
- Text that begins with a colon never leaves the computer: not by Enter, by the ask mode of the AI, by suggestions, or by being kept in history and synced.
- Fast typing: only the answer to the newest text is shown, older ones are given up.
- Private windows: no file search and no socket, also with a normal window beside them. A private window that is open is not mentioned.
- The socket: left behind by a crash; `XDG_RUNTIME_DIR` missing, not ours or not writable; a second start; the browser closes while a call is being answered; another user, root, a page, an extension.
- The socket's place can already belong to another copy when the browser closes (Q-68): only the file that this copy made may be removed, and before the lock is given up. In tests: a socket or lock that was closed is still open for an instant in programs that other threads start at that moment, so a crash is played by a program that is killed.
- Messages that are too long, never end, come too often, or in pieces; a caller that does not read the answers; many connections.
- `OpenUrl`: `file:`, `javascript:`, `data:`, our own pages, extension pages, user name and password in the address, line breaks, letters that look like others; while the browser is starting or closing, or a dialog is open.
- A switch is turned off while a program is connected: it takes effect at the next call.
- The shared look (S-06): the service is missing, silent, answers nonsense, keeps crashing, is started again, or knows values that we do not; the browser crashes or another setting is saved while it is on; the switch is flipped quickly; a theme with a dark accent, the theme editor, a space with its own colour; a private window beside it. The user's own settings in the file must be the same before, during and after.
- **A laptop with two graphics chips** (E13): the chip that draws also decodes films; sent to the NVIDIA chip by hand, films still play; started again by itself, the choice stays; the picture has its colours.
