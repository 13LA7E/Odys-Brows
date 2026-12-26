# Constellations on a phone

The design (M-01), approved by the owner on 25 Dec 2026 ("looks good, we can polish it later"), and what the trial app in `android/` has of it (M-02).

## In the trial 0.0.1

- **There:** new tab page, bar and pill, trail with branches and Relight, page menu (without "send", reading view and bookmarks), typing with the calculator, questions from pages, link card, find in page, downloads, Shields with a switch for each site.
- **Different from the drawings:** the bar's right button opens the page menu, because there is no AI yet. The trail has no spaces row, and the new tab page has no settings button. The bar says "Search", not "Ask".
- **New, not drawn before, owner OK open:** the link card, the download question and its message, the error page, find in page, About.
- **Not there:** sync, AI, passwords, spaces, private tabs, settings, currencies in the calculator, updates by itself, more filter lists than EasyList and EasyPrivacy. Sites get no camera, microphone, place or notifications.

## How it moves (0.0.2, after the owner's first try: "rough, no transitions")

All times and curves are in `android/.../Motion.kt` and match `ui/tokens.css` (120 and 200 ms). What a finger lets go of runs on at the finger's speed and stops without swinging. "Remove animations" in Android's settings is respected.

| What | How |
|---|---|
| Swiping sideways on the bar | The page goes with the finger, the next one comes behind it: its last picture, or its star and name. Past the last tab lies a new one |
| Another tab, a new page | The old page fades into the new one. Until a page has drawn something, its star and name stand there |
| Trail | Its edge is where the finger is; a flick is enough. A closed tab's row folds away |
| Bar and pill | One shape that draws together. The pill takes the same swipes as the bar |
| Keyboard | The bar and its cards ride on it |
| Cards | Rise 16 points; grow and shrink with their content |
| Pulling a page down at its top | A star lights up behind it, blue when far enough: the page loads again. **New, not drawn before, owner OK open** |

Pictures of pages are kept in memory only, at half size, for ten tabs at most.

**The owner's phone is 363 points wide** (560 dpi, Android 17), not the assumed 424. The bar shows the part after the site's name only when all of it fits. Android keeps 30 points at each side for its Back gesture; at the height of the bar the app asks for them.

## What the owner chose

- The open tabs (the trail) are pulled up from the bar at the bottom.
- The bar shrinks to a small pill while scrolling down, and comes back on scrolling up or a tap.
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

Android's own Back gesture at the screen's edges stays Android's. Every gesture that opens something needs a button too: the trail has the round number; **the page menu has the bar's right button in the trial, and needs a place once the AI comes** (open).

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
2. **Sync:** the desktop has none, so it has to be built there too. Proposed: devices pair with a code and talk to each other directly, encrypted end to end. Passwords last, after a security review.
3. AI answers, passwords, spaces and private tabs, downloads.

Open: whether AGENTS.md ("Windows and Linux only") names Android; the Play Store (the owner will get the account later).
