# Constellations for Android (M-02, M-04, M-05, M-06)

Kotlin and plain Android views on Mozilla's GeckoView (D-053). The design is `docs/MOBILE.md`. Android 11 or newer, 64-bit ARM.

| File | Holds |
|---|---|
| `MainActivity.kt` | The screen: what lies where, gestures' results, page menu, other apps, small window for videos |
| `Helm.kt`, `Trail.kt`, `Home.kt`, `Cards.kt`, `Look.kt` | Bar and pill, trail with spaces, new tab page, cards, themes and icons |
| `Motion.kt`, `Stage.kt`, `Web.kt` | Times, curves and the spring; what stands where a page will be; the page view with pull to reload |
| `Sheet.kt`, `Settings.kt`, `Library.kt` | Whole-screen pages of the app; the settings; history and bookmarks |
| `Pages.kt`, `Prompts.kt`, `Engine.kt` | The engine's side: what pages may do, their questions, start, the wire to the blocker |
| `Tabs.kt`, `Book.kt`, `Prefs.kt`, `Address.kt` | Tabs and spaces, history and bookmarks, settings on disk; what a typed text means |
| `Downloads.kt`, `DownloadsPage.kt`, `Files.kt`, `Keep.kt` | Downloads over several connections, their page, the check for harmful files, going on in the background |
| `Stream.kt`, `Pin.kt` | Films that come in pieces, joined into one MP4; websites on the home screen |
| `Play.kt`, `Player.kt`, `Thumbs.kt` | What is playing (a file, or a page's video) with its notification and lock screen buttons; the player's screen; previews of files |
| `Vault.kt`, `Passwords.kt`, `Checks.kt`, `Backup.kt` | Passwords behind the screen lock, their page, weak and leaked ones, the encrypted backup (the desktop's format) |
| `Ai.kt`, `Ask.kt`, `Net.kt` | Your AI: own model, key or Odysseus; the answer card and page; requests of the app itself |
| `Link.kt`, `Scan.kt`, `Devices.kt` | The way to your computers (`docs/SYNC.md`): key, pairing, connection, finding them again; the camera that reads the code; their page |
| `Shared.kt` | What is shared with your computers: open tabs, the card for one that arrived, bookmarks and history |
| `Merge.kt`, `Visits.kt` | The rules by which lists become the same everywhere, and visits in the database |
| `Extensions.kt`, `Updates.kt`, `Tools.kt`, `Work.kt` | Add-ons from Mozilla's store; new versions; translate, reading view, page as PDF or picture, currencies; the picture and PDF pages |
| `assets/shields/` | The blocker: a built-in extension. `match.js` reads filter lists, `compile.js` packs them once so that the next start only has to load them (raise `EDITION` in `background.js` when either changes), `disguised.js` does the same for trackers behind other names, `lists.js` fetches them, `background.js` decides, `page.js` hides and `scriptlets.js` replaces scripts, `links.js` cleans addresses, `video.js` runs a page's video for our player and reads its subtitles, `danger.*` warns |
| `src/work/` | What the desktop's picture and PDF pages need around them here |

Copied from the desktop when building, so change them there: `ui/calc.js`, `app/shell/src/reading.js`, `ui/pictures.js`, `ui/pdfpage.js` and what those two use.

**Rules that keep it safe:** pages never get a way into the app (`"port=undefined"` in `phone.py`). The picture and PDF pages run as plain local pages without rights. A password leaves the vault only after the screen lock, and the engine is handed a placeholder until then. AI tools can't open addresses in the home network. Keys and passwords are never in the settings file.

## Building

JDK 21, Gradle 9.9 and Google's Android SDK (`platforms/android-37.2`, `build-tools/37.0.0`); set `JAVA_HOME` and `ANDROID_HOME`.

```
gradle :app:testX64DebugUnitTest :app:lintArm64Release :app:assembleArm64Release   # for phones
gradle :app:assembleX64Debug                                                       # for a simulated phone
node test/test_match.js [list.txt ...]     # the ad blocker's rules; with lists, also its speed
node test/test_film.js                     # which video a page is about, and which files are its
python test/phone.py [name ...]            # uses the installed app over adb; needs the internet
```

`phone.py` takes long: name a few groups at a time, or use a second simulated phone (`ANDROID_SERIAL` and another `PORT`). `lock` sets and `again` needs things only a simulated phone allows. Reading the screen waits until nothing moves, so nothing in the app may change more often than once a second while it stands still.

A backup of the desktop is opened by a unit test. The other way round is tried by hand: the test leaves `app/build/phone.backup` (password "a long password"), which `unlock` in `app/shell/src/backup.rs` has to open.

`phone.py` starts from an empty trail, so don't run it on the app in daily use. For a real phone there is a second copy with its own tabs, "Constellations test":

```
gradle :app:assembleArm64Beside            # app id browser.constellations.android.beside
APP=browser.constellations.android.beside python test/phone.py move scroll type
python test/smooth.py                      # frames drawn and frames late for each gesture
```

To try an update before a release: `up/old.apk` is built from the last release's tag and `up/new.apk` from the new version, both with `-Preleases=http://127.0.0.1:8765/releases` (without a new version yet, `-Pas=<number>` gives the second one its number; `phone.py` expects 0.0.11), and `up/foreign.apk` is `new.apk` signed with any other key (all `assembleX64Debug`; both switches work in debug builds only). Then `UP=<folder> python test/phone.py renew renew_bar renew_alone`.

## Signing

The owner's key is in `~/constellations-android-key` (or the folder in `CONSTELLATIONS_ANDROID_KEY`), never in this repository. Without it a release build is unsigned. An update installs only over an app signed with the same key: certificate SHA-256 `8bc7db9aa7eb2796e7e2d8e6987bce2079a73d329760837fe19a9217323773e0`. Raise `versionCode` for every published version, or installed copies refuse the update.

## Publishing

**Installed copies (from 0.0.4 on) fetch the newest `android-v…` release by themselves and install it without asking.** So a release reaches phones within about a day: test it first, and never put a trial build there.

As a pre-release with a tag `android-v...`, never as "latest": installed desktop copies look for their update in the latest release, and `v*` tags start the desktop release.

Phone and browser together (Linux, a debug build of the desktop, `CAM=<file.png> python test/link.py`, and `test/link_tabs.py here`, `private`, `away`, `off` one after the other; `test/link_sync.py page`, `off`, `again`, `many SEED` for bookmarks and history): the simulated phone is started with `-camera-back imagefile:<file.png>`, and the test puts a picture of the browser's code there. `bash test/find.sh` tests finding a computer whose address changed, in two closed-off networks; the simulator lets no question to everybody out.
