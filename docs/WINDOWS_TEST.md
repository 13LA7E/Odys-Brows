# Testing on the owner's Windows PC

Written 24 Dec 2026, after 0.1.9. The Windows checks have only run on GitHub's machines (71 of 71 passed on `dbb6f49`, the released commit). This is what they cannot show: a real PC, a real update, the owner's sign-ins, real system windows. Do the parts in order. Tick a line only when you saw it; write what you saw beside it.

## Rules for this session

- **Close Constellations before running any live check, and ask the owner before that.** On Windows the checks end every `constellations.exe`, also the owner's, and they move the real pointer: hands off while they run.
- Test profiles only (the harness makes them). Never copy, open or change the owner's profile in `%LOCALAPPDATA%\Constellations`; looking at file names, sizes and `chrome_debug.log` is fine.
- Never look for, open or print the signing key (`%USERPROFILE%\.constellations\`).
- Ask before installing anything. No release and no tag without the owner's word.
- A fault: reproduce it, find the cause, add a check that fails without the fix, then fix it. No guesses written down as causes.

## 1. Start

- [ ] Follow "Session protocol" in AGENTS.md. The folder is `C:\Projects\NewBrowser`; it may be far behind. Uncommitted changes or commits that are not on GitHub: stop and ask, throw nothing away.
- [ ] Read the "Windows live checks" run of the newest commit that has one (`gh run list --workflow windows_live.yml --branch Constellations`). It is always green: read `summary.md` in its three artifacts. A failure there comes first.

## 2. The update (before anything else changes the installed copy)

- [x] Which version is installed? (`%LOCALAPPDATA%\Programs\Constellations`, Settings > About.) **0.1.0.**
- [x] **Done 24 Dec from a hand-installed 0.1.8; three faults, see Q-42.** **0.1.8:** the owner presses Settings > Updates > Check for updates, then Restart and install. This has never been tried on a real Windows PC. Watch for: a warning from Windows or Defender, a window left behind, the browser not coming back.
- [ ] **0.1.7 or older** cannot update itself ("The update address is not allowed."). Install `Constellations-Setup-0.1.9.exe` from the v0.1.9 release by hand; compare its SHA-256 with `releases/latest.json` first. The next version will then be the first real update.
- [ ] Afterwards: About says 0.1.9; the program starts from the Start menu; tabs, history, bookmarks, extensions and sign-ins are still there; one entry in Settings > Apps.

## 3. Automatic checks

- [x] `powershell -ExecutionPolicy Bypass -File tools\check.ps1`
- [ ] (24 Dec: all passed except `download_safety`, not run yet) `powershell -ExecutionPolicy Bypass -File tools\windows_sandbox.ps1`, then set `CONSTELLATIONS_EXE` to `target\debug\sandboxed\constellations.exe` (a debug build: some checks need it) and run, one at a time, with `python tools\live_check\<name>.py`: `downloads_race`, `downloads_options`, `downloads_page`, `download_safety`, `webp_to_jpg`, `pdf_page`, `pictures_page`, `passwords`, `private_disk`, `cursor_stars`, `notch_autohide`, `helm_autohide`, `shortcuts`, `site_worker`, `side_panel_worker`, `shields_restored`, `reload_stuck`, `sandbox`, `convert_files`.
- `download_safety` uses the harmless EICAR test file: Defender may show a warning. Tell the owner beforehand.
- A failure here that GitHub's machines don't have may be the check and not the program (screen scaling, a second screen, a slow first scan). Find out which.

## 4. By hand, with the owner, in the installed 0.1.9

Ask for one thing at a time and write down the answer.

- [ ] YouTube opens fast with the Claude extension on, signed in; also in a tab restored after a restart; no ads.
- [ ] Claude's panel does something on the page on screen (Q-24).
- [ ] A question to the owner's own AI provider is answered, and the answer can be closed (Q-34).
- [ ] Settings > Downloads > Change opens the folder window, and the chosen folder is used.
- [ ] "Ask where to save": the window opens; save under a new name; then save a file of more than 8 MB over an existing one. The file is whole. (Known gap: if the download ends in that very moment it could be lost. Never seen.)
- [ ] The PDF page: highlight, sign, move a page, save, open the result in another program, print.
- [ ] The image page: open, change, save.
- [ ] A private window: a site, a popup, a download, a permission question. After closing it `%LOCALAPPDATA%\Constellations-private` is gone.
- [ ] A video in full screen; Esc ends it; the bars come back.
- [ ] Click a tab, then Ctrl+P, Esc, Ctrl+T, Ctrl+W.
- [ ] The pill and the Helm hide and come back at the screen's edge, also with the window maximised. The star lines follow the pointer's tip. Note the scaling (100, 125, 150 %).
- [ ] Minimised: the Start menu entry brings the window back.
- [ ] Windows set to dark: a page without a background colour is white, not grey.
- [ ] Reveal on a saved password shows the Windows prompt first.
- [ ] A local file whose path has a space opens as a tab from the command line.

**Not a fault:** Netflix and other H.264/AAC video do not play on Windows. That needs our own engine built on Windows (Q-26): long, and only with the owner's yes. Part 5 finds out whether it would be enough.

## 5. Would Netflix play with our own engine? (Q-26, find out only)

The owner said yes to this check on 24 Dec, **not** to building the engine. Do it after parts 1 to 4.

The stock engine on Windows has no H.264/AAC, which Netflix needs. A build with them takes a night and about 150 GB. Before that is worth it: on Windows a streaming site may also refuse a browser whose program files don't carry Google's Widevine signature (VMP, "verified media path"). Ours have none. On Linux Netflix plays with our engine and no such signature, which says nothing about Windows. All of this is **unverified** for us.

- [ ] Read up, and note the address of each source: what VMP is and on which systems licence servers can ask for it (Google's Widevine pages, castLabs' notes for their Electron); what Netflix is known to ask for on Windows; reports from other CEF or Electron programs without the signature.
- [ ] How one gets the signature: from whom, for whom, what it costs, and whether it has to be renewed with each version. Don't sign up anywhere, contact anyone or upload our files.
- [ ] Try what works without a new engine: does the Widevine module load in the installed 0.1.9, and does a public Widevine test stream in VP9 or AV1 play (Shaka's demo)? If a public test page shows whether the platform counts as verified, note what it says. A stream that plays there does not prove that Netflix would.
- [ ] Netflix itself only with the owner, who signs in: note the exact error code. With the stock engine the missing codecs can be the cause, so an error alone proves nothing about the signature.
- [ ] Look up what the build needs on Windows (CEF's own build guide) and what is free on the drive. Install and download nothing.
- [ ] Write the answer here and in STATUS: likely yes, likely no, or can't be known without building; with the reasons. The owner decides about the build.

## 6. End

- [ ] Results in STATUS (session log, and "Needs testing on" cleared of what was seen); tick Q-24, Q-34 and others in PHASES only if every "Done when" is true. Commit and push as AGENTS.md says.
- [ ] A plain report for the owner: what was done, what was checked, surprises, what is unverified, what they must do.
