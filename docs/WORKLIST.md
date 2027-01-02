# Work list of 1 January 2027

Asked for by the owner on 1 Jan 2027. It replaces earlier requests; finished work stays. The state of each item is kept here, details go in the session log in STATUS.md.

**Rules for all of it.** Phone and PC both, unless an item says otherwise. One branch per letter (`a-bugs`, `b-pill`, `c-look`, `d-security`, `e-speed`, then F to J below), each merged into the test branch `test-0101` when its checks pass. Nothing is published or released. Choices are made without asking and written down here; what is stuck is noted and passed over. Related checks while building, all checks at the end. No feature, animation, design detail, edge case, test or security check on this list may be dropped to save code. Real sites used as test cases are never named in this repository, and A1 stays out of the release notes.

State: `[ ]` open, `[~]` begun, `[x]` done and checked, `[!]` stuck (reason beside it).

## A. Faults (`a-bugs`)

- [x] **A1** A video download ends with the message that the pieces do not fit into the file. Find the cause, mend it, try other sites.
- [x] **A2** Opening the app again turns a search into the search engine's start page. The whole search must come back.
- [x] **A3** The AI entry disappears when a search is long. It stays at any length.
- [x] **A4** What a page fixes to its lower edge (banners, cookie boxes, video controls, chat buttons, input bars) lies under the pill or the Helm. It must be visible and tappable above it: at the end of the page, with the keyboard open, after turning the phone, in full screen; on every site, and the page must not jump.
- [~] **A5** Q-72 (notch after moving the window), Q-73 (checks that fail now and then), the crash with "No override", the update check that misses its message.

## B. Pill and motion (`b-pill`)

- [x] **B6** M-12 in the phone's pill and in the PC's Helm, with the same live activities and the same card: music with next and previous, skipping by 10 s, how far an article is read, camera and microphone in use with "Stop", "Translate". The camera and microphone sign cannot be hidden; for a private tab it shows without naming the site. Stopping works without loading the page again if that is possible, otherwise the app warns first. A hint, shown once, says how the card is opened. Works with TalkBack and with the keyboard. The reading script stores nothing.
- [x] **B7** Video download and private download on both.
- [x] **B8** Glass and jelly look for the pill, the Helm, cards, menus and popovers only; there it replaces the solid surfaces of DESIGN.md.
  - Frosted glass, a soft glowing edge, a light tint of the accent. Black, the stars and our shapes stay. Our own design, no copied icons or assets.
  - Springs instead of fixed times. The pill stretches while held, flows into the card as one shape, is squashed slightly when pressed and settles with one small bounce. It follows the finger or the mouse and can be turned back half way. Light haptics on the phone.
  - Text is readable over every page, bright or dark.
  - The screen's full refresh rate, no lost frames, no work while nothing moves. Only small areas are blurred. Weak devices, battery saver, reduced transparency or reduced motion get solid surfaces and simple fades.
  - Setting "Glass": Full, Light, Off. Light as installed.
  - If live blur over pages is slow or impossible on the PC: a tinted stand-in, and the owner is told.

## C. Look (`c-look`), in the look of B8

- [x] **C9** A richer widget for the home screen (phone).
- **C10** Dropped on 1 Jan 2027: replaced by H9 and by part I.

## D. Security (`d-security`)

- [x] **D11** Rust, CEF, the Android engine and the dependencies to the latest stable versions if all checks pass; otherwise a report. (CEF 158 with our own build, published as `engine-linux-158.0.7`; in 0.3.0.)
- [x] **D12** Test what pages can reach in the app, private tabs, downloads, updates, permissions and stored keys. Mend what is found, the worst first.

## E. Speed (`e-speed`)

- [x] **E13** Start, loading of pages, memory, processor at rest, scrolling and battery against Chrome, Brave and Firefox, with the glass on and off. Mend the biggest costs without weakening security. Numbers before and after.

## F. Fixes (`f-fixes`)

Parts F to J were added by the owner on 1 Jan 2027, to be done after E in one night without waiting for answers. For all of them: a commit and a line in STATUS.md after every item, a branch per letter with full checks at its end, nothing published and nothing merged into `Constellations`. What is stuck or needs the owner's password is noted and passed over. Only our own build files are cleared away, and only when less than 20 GB is free. Each is tested with the keyboard, TalkBack, small screens and reduced motion; processor at rest and memory must not grow.

- [x] **F1** Jagged curves at the top and bottom of the floating rail, at the notch in the top right corner and at the page corners. Find the cause; every rounded part smooth at 100 to 200 % scaling, on light and on dark pages.
- [x] **F2** PC: Settings scrolls only with the pointer near the middle. The whole area beside the rail must scroll.
- [x] **F3** A slim scrollbar of our own at the far right of our own pages: blends in, brightens under the pointer, can be dragged, hides when idle. Websites keep theirs.
- [x] **F4** Settings, Notes and the AI page stand around the rail in every mode (floating, attached, narrow, wide, hidden). Nothing lies under the rail, the notch or the Helm, such as the button that clears all history on the AI page.
- [x] **F5** (added 2 Jan) Downloads opened straight from the video player: the player's invisible layer stays on top and takes the taps. Reproduce first, find the cause, don't only hide or reorder the layer. When another page opens, the player gets no taps, clicks, swipes or keys at once, also during the animation; the video goes on or pauses as now. Going back brings player and controls back, working, at the same point. The same everywhere the player can lead: Downloads, the pill's card, Settings, AI, Notes, tabs, menus, full screen, picture-in-picture, rotation, back. Other layers too: closed cards, menus and popovers never block what is under them. A test that taps every button on the Downloads page after coming from the player.

## G. Pinned apps as free stars (`g-stars`)

- [x] **G5** A pinned app floats in the sky with no line to the trail, also when it is open and after a restart. It joins only through a real link: a tab opened from it, or it was itself opened from a tab of the trail. Only that line is drawn, and it fades when the last linked tab closes. Unpinning returns it to the trail. Closing tabs never loses a pin.
- [x] **G6** Each app keeps its icon and a fixed, slightly scattered place. Draggable. Shows open, asleep, playing and new. No overlaps with 1, 5 or 20 pins. Private windows have their own. Pins from before survive.

(These are not G-01 to G-04 in PHASES.md, which are about location.)

## H. Pages (`h-pages`), in our black, stars, font, shapes, glass and springs; calm, spacious, one focal point, never crowded

- [x] **H7** Settings: search, clear groups, live previews, soft icons; the empty right side is used.
- [x] **H8** Notes (the page is blank now): quick notes, search, pin, folders, checklists, Markdown, pictures, saving by itself, undo, trash, export. A quotation or a page is saved with its link. Kept on this device; nothing from private windows without asking.
- [x] **H9** The AI page: a warmer start, with the extra tools tucked away.

## I. What the AI can do (`i-ai`)

- [x] **I10** Show what the AI can see as chips that can be removed, and how full its context is.
- [x] **I11** Searching the web with sources, and a list of the tools used.
- [x] **I12** MCP servers: add, test, switch off, remove. Ask before anything that sends, buys, deletes or changes something. Pages, files and the results of tools are not trusted. Keys stay in the secure store.
- [x] **I13** Only what the chosen model supports is shown. Nemotron 3 Nano Omni reads pictures, video and sound but answers in text only. Tabs for pictures and video appear only with a model that can make them.
- [x] **I14** Stop, edit, retry, branch and export chats. Never saved in private windows.

## J. Location

- [x] **J** Stage 4 of the location work (G-04 in PHASES.md), if it is not done. Nothing is installed.

## At the end

What works and what does not on phone and PC, pictures, a short film of each animation, and a labelled test version for both.

## Choices made

| Item | Choice | Why |
|---|---|---|
| A1 | Pieces that are MP4 already are joined by our own code (`Fragments.kt`), not by a new library | Android's own writer refuses some pictures; only headers are rewritten, so any picture and sound goes in |
| A2 | When the search engine drops a search because its conversation has run out, the same search is made again without the conversation | The words are what was meant to come back. Only when the page does it by itself, right after it was opened again |
| A3 | The PC gets the same "Ask" entry in its suggestions as the phone | It had none at all there |
| A4 | Phone: the engine lifts what is fixed to the bottom; a page's own bar stands above the pill. PC: a script in the page shifts those parts up while the Helm is there, and gives them back exactly | The page is not laid out anew, so it does not jump. A part that is shifted by its own page already is left alone |
| A5 | `location-2` is merged into `a-bugs`; `one-window` (Q-74) is not | The crash with "No override" is in the code of `location-2`; the flicker check of `one-window` still fails |
| C10 | Left out | H9 and part I replace it (owner) |
| B8 | Over websites the PC's glass is tinted, not blurred | The page's window lies above our interface; live blur would need pages drawn off screen, slower and hungrier (D-060) |
| B8 | Glass off keeps the springs; battery saver, low power and weak devices turn off both | The setting is about the look, the others about cost |
| B8 | The trail, the notch and the phone's player stay as they are | The list names the pill, the Helm, cards, menus and popovers only |
| D11 | CEF 158 comes only with our own build of it | The ready-made engine has no H.264 and AAC; most sites' films would stop playing on Linux |
| D12 | A key typed in before stays with the address set at the time of the update | It was working with that server; no one has to type it again |
| D12 | The AI may not read addresses of the home network, whoever names them | A page could otherwise send it to a router |
| D12 | The page you were on when you asked may be read even if it is in your own network | You ask about it on purpose; only leading the AI there is the danger |
| D12 | With a proxy in the system's settings videos can't be saved on the PC, and it says so | As with a VPN extension: our downloader would go past it |
| F3 | On the phone the bar shows but is not dragged | One scrolls with the finger there, and a slim bar at the edge is too small to catch |
| F4 | While our own pages are open the floating trail is docked | They have room beside it; it floats over websites only, as before |
| F4 | **Changed 2 Jan 2027 (owner):** the floating trail floats over our own pages too; only on a new tab it stands in the sky | The setting was expected to hold everywhere |
| G6 | **Changed 2 Jan 2027 (owner):** the free stars stand straight in lines, no longer a little off their places | It looked like a fault |
| G5 | The shortcuts (Mail, Calendar, Notes, ...) are free stars too: their open tab is on their star and not in the trail | They are the pinned apps of the design; only pinned tabs as free stars would have left half of them on the line |
| G5 | Typing another site's address into such a tab makes it an ordinary tab; following a link does not | Signing in goes through other sites and must not tear the tab off |
| G6 | A star is pulled to one of many fixed places (six in a row), not to any point | So nothing can lie on anything, and the same places work in the narrow trail, the wide one and on the phone |
| G6 | "New" means: the number in the title grew while you were elsewhere, as in "Inbox (3)" | The one sign nearly all mail and chat sites give; anything more would need to watch pages |
| G6 | On the phone, closing all private tabs also closes the pinned private ones | Otherwise something private would stay open after it |
| H7 | The live preview shows the look settings (Appearance, New tab); other sections get their groups there | The others have nothing to see |
| H8 | A saved page is its name and link (and the words you selected), not a copy of the page | A copy goes out of date and is large; the reading view and PDF are there for that |
| H8 | New note: Ctrl+Alt+N | Ctrl+N and its neighbours are taken |
| H8 | Private windows can read the notes | As with bookmarks; they write nothing without a yes |
| H9 | The model's name moved from the header into the question field | It belongs to the question, and the start has one thing to look at |
| H9 | The chat list is closed at first in narrow windows | There it lies over the conversation |
| H7 | On the phone, Passwords, Sites, Extensions and Devices are found by name, not searched inside | They ask for a fingerprint or other programs |
| C9 | The widget's glass is a dark tint, without blur | Android gives a widget no picture of the wallpaper behind it |
| C9 | What plays is on the widget, but not from private tabs, nor when the app hides itself in the list of open apps | The home screen is seen by others |
| B6 | Holding the phone's pill opens the card with all its buttons; the page menu, which was there before, is its last row | One more tap for the page menu, but one place for everything |
| B6 | On the PC the Helm gets a small piece at its right: the button and the name; the name opens the card | The Helm is there by pointing anyway, so nothing has to be held |
| B6 | On the PC a small sign at the top in the middle says that the camera or the microphone is in use, over every page and in full screen; on the phone it shows wherever neither pill nor bar can be seen | The Helm hides by itself on the PC, and the sign must not |
| B6 | "Stop" ends the page's own recording without loading it again; only if it goes on all the same is loading again offered, with a warning | Nothing typed is lost |
| B7 | The PC fetches a film in pieces with our own downloader and makes one MP4 of them; the phone had this already. It is in the card for what plays, in the page's menu and on Ctrl+Shift+Y | Chromium itself can't do it; no outside program is needed |
| B7 | "Download privately" on the PC: for videos, links, pictures and typed addresses, straight into the private folder; nothing of it is in Downloads or in the list on the disk | As on the phone |
| B7 | With a VPN extension on, videos can't be saved on the PC, and it says so | Our downloader connects by itself, so the site would see the real address |
| I10 | Chips over the field for what the assistant sees, each with a cross; a ring (PC) or a chip (phone) for how full the conversation is, which opens a card with everything and its switches. Tokens are an estimate | No service tells the exact number before it is sent |
| I12 | Only servers with a web address (streamable HTTP). No servers that are programs on your computer, and no signing in through a web page | Starting programs from a browser's settings is a way in for others; a key covers most servers |
| I12 | Every use of a tool is asked about, with all it is given. Only for a tool that says it just reads can the question be switched off, by hand | What a server says about its tools can't be trusted |
| I13 | Nobody says what a model can do: pictures are offered, sound and film are not. Films are made only through OpenRouter; picture and film tabs only with a model that makes them | The only interface for films that is documented and still running |
| I14 | The phone keeps conversations now, on the phone only; before they were gone with the app. "Ask again" replaces the answer there; the PC keeps the versions. At most 100, the oldest that isn't pinned goes | The phone has little room for versions |
| I | An address the assistant made up itself is asked about once it has seen a page, a file or the answer of a tool server; one that stands there word for word, or leads to the same site, is not | Otherwise a page or a mail could make it carry something private away |
| I | Sending any form is asked about, except searches and plain forms that only fetch a page | "Asks before anything that sends" now holds for every form, not only those with a telling word |
| E13 | Films are decoded by the graphics chip; our own engine has one small change so that HD reds are exact (`tools/engine/film-colours.patch`) | Less than half the processor time; Chrome and Brave show HD reds a little too dark |
| E13 | Compared with Brave only | Chrome and Firefox are not installed, and nothing is to be installed |
