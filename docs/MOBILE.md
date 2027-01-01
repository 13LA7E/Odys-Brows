# Constellations on a phone

The design (M-01), approved by the owner on 25 Dec 2026, with polish to follow, and what the trial app in `android/` has of it (M-02).

## What the app has (0.0.3, M-04)

The desktop's features, in its words, on whole-screen pages with one column. Everything drawn in M-01 is there except sync and sent tabs.

- **Different from the drawings:** the bar's right button stays the page menu. The AI is asked from the suggestions while typing ("…, Ask") and from the page menu. The trail has the private look and settings at the right of its spaces.
- **New, not drawn before, owner OK open:** the link card, the download question, the error page, find in page, pulling to reload; and all pages opened from Settings: history, bookmarks, downloads, passwords, AI, extensions, backup, pictures, PDF, About.
- **Pictures and PDF** are the desktop's own pages (`ui/pictures.js`, `ui/pdfpage.js`) in one column with buttons of 48 points. They have no entry of their own (owner, 26 Dec): tapping a picture or a PDF in Downloads opens it there.
- **Closing tabs** (owner, 26 Dec): "Close all tabs" under the trail's tabs, with Undo; pinned ones stay. Closed tabs can be forgotten one by one or with "Clear".
- **The check for harmful files** looks up the file's fingerprint (SHA-256) in Team Cymru's Malware Hash Registry over encrypted DNS, and notices programs that pretend to be documents. It knows known files only. Android gives apps no virus scanner; Google Play Protect checks apps when they are installed. The registry is free for non-commercial use; terms for apps were not found (**unverified**).
- **Downloads (M-05):** tiles by kind (videos, music, pictures, documents, other), the latest files with a preview, search. Harmful files and PDFs get no preview.
- **The private folder (M-05):** files moved, or downloaded with "Privately", into the app's own storage, where other apps can't see them. It opens with the fingerprint or the screen lock and closes when the app is left; it can't be captured in a screenshot. Without a screen lock on the phone it is not offered. The files are not encrypted by the app a second time: a key tied to the screen lock is destroyed when the lock is removed, and the files with it. They are in no backup and are gone when the app is removed.
- **The player (M-05):** plays videos and music from Downloads, and the video of a website when it is started there. Tap for the buttons, tap twice at a side for 10 s, swipe sideways to seek, on the left for brightness, on the right for sound; speed, lock, turning, small window, going on as sound only, and the lock screen's buttons. "The site's own buttons" (the globe) leads back. "Stop after" (the moon, M-10) ends it after 15 minutes to 2 hours. Two switches in Settings > Videos. Netflix keeps its own player.
- **Subtitles (M-05):** the video's own, YouTube's, or the text a site writes over its player, shown in ours with a choice of language.
- **The video's own file (M-05):** "Download the video" where a site has one whole file. YouTube and most large sites send pieces or protected video; there is no button then.
  - Since M-09 also films that a site hands over through a script (`get.php?id=…`: name and kind come from the answer, not from the address) and films in pieces (HLS), with a choice of sizes, saved as one MP4 without a loss. Not: YouTube, DASH with separate files, protected films (that is said).
- **New versions (M-06):** looked for once a day in this project's releases on GitHub, fetched on Wi-Fi, checked (size, SHA-256, app, higher version, same key) and installed while the phone lies unused, without a question. Not while something plays or downloads, or a private tab is open. A chat with the AI that is still open is lost, as whenever Android ends the app. If the phone is never left alone long enough, a card offers it a day later. "Not now" leaves that version out. Android has to be told once that Constellations may install apps. Installed by hand, a card shows how far it is, with a thin bar in the accent colour, also for a download that had begun by itself; Android closes the app at the end. Android 17 opens it again if it was in front; otherwise a notification from the new version says that it is there and opens it (0.0.6). The copy for tests can't renew itself: it has another name. Not possible in the Play Store, which updates apps itself and does not allow this.
- **Your devices (M-03a):** Settings > Your devices scans the code from the computer's Settings > Devices and lists the computers it knows, with whether each is there right now. Passwords are not synced; their switch from the drawing is left out. The camera's pictures are looked at on the phone and kept nowhere.
- **Open tabs (M-03b):** below the trail stands "3 open on …" for each computer; a tap lists them, another opens one here. The page menu has "Send to your computer". A tab from the computer comes as a card with Open now and Keep in the trail; on the new tab it hangs on a dashed line until then. Left unanswered it is asked again when the app comes back.
- **Bookmarks and history (M-03c):** the same on the phone and your computers, with a switch each in Your devices. When a computer deleted many bookmarks at once, a card asks first. How it works: [SYNC.md](SYNC.md).
- **Widget (M-07):** on the home screen, from Settings > Appearance > "Put the widget there" or the phone's own list. The bar opens a new tab with the keyboard, the star the app, the moon a private tab; made taller it shows the open tabs of the space last used. Never private tabs or sites that are forgotten, and no names while "Hide in the list of open apps" is on. It wears the theme. Its words are drawn as pictures, because a home screen does not use an app's own letters. On Android 11 the phone's list shows the star instead of a preview. From 1 Jan 2027 (C9) it also shows each tab's site, what plays while the app is away, and ways to Bookmarks, History, Downloads and Ask.
- **Watching films (M-09):** YouTube's quality is chosen in our player ("Quality"; your choice stays for the next video). The page's own player rests while ours is open.
- **Add files (M-09):** in Downloads and in the private folder; from the gallery or any folder. They are moved: Android asks before the original goes. Films in the private folder have a small picture and play there.
- **When you open the app (M-09):** Settings > General: the page you left, or a new tab each time. The old tabs stay in the trail. Coming back within a few minutes is no opening.
- **A website on the home screen (M-09):** page menu > "Add to the home screen". With the site's own icon, or a star and its letter.
- **Passwords (M-09):** also noticed without a form, over two pages (the name from the first), and when a password is changed.
- **Not there:** passwords in sync, an AI that clicks and types in pages, passkeys ([PASSKEYS.md](PASSKEYS.md), a plan), Word files, chats kept after closing, subtitles for downloaded files.

## How it moves (0.0.2, after the owner's first try: it was rough and had no transitions)

All times and curves are in `android/.../Motion.kt` and match `ui/tokens.css` (120 and 200 ms). What a finger lets go of runs on at the finger's speed and stops without swinging. "Remove animations" in Android's settings is respected.

| What | How |
|---|---|
| Swiping sideways on the bar | The page goes with the finger, the next one comes behind it: its last picture, or its star and name. Past the last tab lies a new one |
| Another tab, a new page | The old page fades into the new one. A page that slept shows its last picture until it has drawn itself; a new one shows itself at once, without its name in between (M-09) |
| Trail | Its edge is where the finger is; a flick is enough. A closed tab's row folds away |
| Bar and pill | One shape that draws together. The pill takes the same swipes as the bar |
| Keyboard | The bar and its cards ride on it |
| Cards | Rise 16 points; grow and shrink with their content |
| Pulling a page down at its top | A star lights up behind it, blue when far enough: the page loads again. **New, not drawn before, owner OK open** |

Pictures of pages are kept in memory only, at half size, for ten tabs at most.

**The owner's phone is 363 points wide** (560 dpi, Android 17), not the assumed 424. The bar shows the part after the site's name only when all of it fits. Android keeps 30 points at each side for its Back gesture; at the height of the bar the app asks for them.

## What the owner chose

- The open tabs (the trail) are pulled up from the bar at the bottom.
- The bar shrinks to a small pill on any scrolling, and by itself after 4 seconds over a loaded page; only a tap brings it back (owner, 26 Dec; before, scrolling up did too). It stays while a screen reader is on.
- **The page goes down to the edge of the screen (owner, 31 Dec)**; bar and pill float on it, with a hair of light around them for dark pages. The strip of sky below the page (M-09) is gone. What the page keeps at its own bottom is told apart by `foot.js`: a bar or a line to write in stays at the edge and the pill stands above it; a notice with buttons stands above the pill, on ground of its own colour; a long page gets room at its end, so that its last line can be pulled up above the pill.
- **The live pill (owner, 31 Dec):** once the page's video has played, the pill is 48 high and shows play or pause with how far it is around it, the title, and a button to download it. Above the full bar the same stands as a card, with the player's button. Also for what plays in another tab and for downloads under way. What is private is not named there. It stays while the video is paused and goes when it ends.
- **A video of a page that is held** (owner's idea, 31 Dec) offers: download this one, full screen, play or pause, and what its link offers. It works through a player's own buttons that lie on the video.
- The pill shows the site's name ("YouTube"), the bar its address (owner, 26 Dec). The name comes from the address, never from the page; look-alikes, shared hosts and unencrypted sites are written out (`Address.name`).
- Matters most: sync with the computer, asking the AI, passwords, spaces and private tabs.
- The phone: OnePlus Nord 5, 1272 x 2800 pixels.

## The screens (`design/mobile/png/`)

| Screen | Shows |
|---|---|
| `NewTab` | Sky, clock, the open tabs as a constellation |
| `Reading`, `ReadingScrolled` | A page with the full bar, and with the small pill |
| `Trail` | Spaces, open tabs with branches, closed tabs with Relight |
| `Typing` | The answer and suggestions between bar and page, above the keyboard |
| `Answer` | An AI answer with its sources |
| `PageMenu` | Back, forward, reload, share, Shields, send to the computer, find, reading view, bookmark, downloads |
| `Private` | Hollow stars, dashed trail, lilac |
| `SignIn` | Filling a saved login after a fingerprint |
| `Devices` | Pairing by scanning a code from the computer; what is shared |
| `SentTab` | A tab sent from the computer arrives as a new star |

## Gestures on the bar

| Gesture | Does |
|---|---|
| Swipe up, or tap the round number | Opens the trail; pulling it down, or a tap beside it, closes it |
| Swipe sideways | Next or previous tab |
| Hold | Page menu |
| Tap the address | Typing |

Android's own Back gesture at the screen's edges stays Android's. Every gesture that opens something needs a button too: the trail has the round number; **the page menu has the bar's right button**, also with an AI set up (owner OK open).

## Numbers

Colours, type, radii, shadows and the star come from `DESIGN.md` §3. New for the phone, in points: bar 56 high, 12 from the sides, 28 from the bottom, radius 28; pill 32 high in a 48 touch area; cards 12 above the bar, radius 20; trail rows 48; page and trail rounded 16 and 20 at the top; the top 40 belong to Android's signs. No button is smaller than 48 x 48.

## Files

```
python design/mobile/generator/mobile.py    # draws preview/*.html, and out/mobile/page (the tappable version)
python design/mobile/render.py              # png/, and checks the layout at 424, 412 and 360 points
python design/mobile/check_page.py          # uses the tappable version with touch
```

## Not checked

- Landscape, tablets, large text, a screen reader, a right-handed or left-handed variant.

## If it is built (each step needs the owner's yes)

1. **A small trial:** built, see above.
2. **Sync:** [SYNC.md](SYNC.md), approved; pairing, open tabs, bookmarks and history are built (M-03a to M-03c) and reviewed (M-03d).
3. **AI answers, passwords, spaces and private tabs, downloads and the rest:** built (M-04).

Open: whether AGENTS.md ("Windows and Linux only") names Android; the Play Store (the owner will get the account later).
