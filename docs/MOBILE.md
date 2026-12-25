# Constellations on a phone

A design proposal (M-01, 25 Dec 2026). **Nothing is built.** The owner has not approved it yet, and building an app needs a yes of its own.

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

Android's own Back gesture at the screen's edges stays Android's. Every gesture that opens something needs a button too: the trail has the round number; **the page menu has none yet** (open).

## Numbers

Colours, type, radii, shadows and the star come from `DESIGN.md` §3. New for the phone, in points: bar 56 high, 12 from the sides, 28 from the bottom, radius 28; pill 32 high in a 48 touch area; cards 12 above the bar, radius 20; trail rows 48; page and trail rounded 16 and 20 at the top; the top 40 belong to Android's signs. No button is smaller than 48 x 48.

## Files

```
python design/mobile/generator/mobile.py    # draws preview/*.html, and out/mobile/page (the tappable version)
python design/mobile/render.py              # png/, and checks the layout at 424, 412 and 360 points
python design/mobile/check_page.py          # uses the tappable version with touch
```

## Not checked

- On a real phone. The Nord 5's scale (points per screen) and the place of its camera hole are assumed.
- Landscape, tablets, large text, a screen reader, a right-handed or left-handed variant.

## If it is built (each step needs the owner's yes)

1. **A small trial:** a page, the bar, the trail and ad blocking. Engine: Mozilla's GeckoView (D-053). To be proven first: ad blocking that is fast enough.
2. **Sync:** the desktop has none, so it has to be built there too. Proposed: devices pair with a code and talk to each other directly, encrypted end to end. Passwords last, after a security review.
3. AI answers, passwords, spaces and private tabs, downloads.

Open: a repository of its own or a folder here (AGENTS.md says Windows and Linux only); the oldest Android version; whether it goes to the Play Store.
