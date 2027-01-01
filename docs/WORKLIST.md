# Work list of 1 January 2027

Asked for by the owner on 1 Jan 2027. It replaces earlier requests; finished work stays. The state of each item is kept here, details go in the session log in STATUS.md.

**Rules for all of it.** Phone and PC both, unless an item says otherwise. One branch per letter (`a-bugs`, `b-pill`, `c-look`, `d-security`, `e-speed`), each merged into the test branch `test-0101` when its checks pass. Nothing is published or released. Choices are made without asking and written down here; what is stuck is noted and passed over. Related checks while building, all checks at the end. No feature, animation, design detail, edge case, test or security check on this list may be dropped to save code. Real sites used as test cases are never named in this repository, and A1 stays out of the release notes.

State: `[ ]` open, `[~]` begun, `[x]` done and checked, `[!]` stuck (reason beside it).

## A. Faults (`a-bugs`)

- [ ] **A1** A video download ends with the message that the pieces do not fit into the file. Find the cause, mend it, try other sites.
- [ ] **A2** Opening the app again turns a search into the search engine's start page. The whole search must come back.
- [ ] **A3** The AI entry disappears when a search is long. It stays at any length.
- [ ] **A4** What a page fixes to its lower edge (banners, cookie boxes, video controls, chat buttons, input bars) lies under the pill or the Helm. It must be visible and tappable above it: at the end of the page, with the keyboard open, after turning the phone, in full screen; on every site, and the page must not jump.
- [ ] **A5** Q-72 (notch after moving the window), Q-73 (checks that fail now and then), the crash with "No override", the update check that misses its message.

## B. Pill and motion (`b-pill`)

- [ ] **B6** M-12 in the phone's pill and in the PC's Helm, with the same live activities and the same card: music with next and previous, skipping by 10 s, how far an article is read, camera and microphone in use with "Stop", "Translate". The camera and microphone sign cannot be hidden; for a private tab it shows without naming the site. Stopping works without loading the page again if that is possible, otherwise the app warns first. A hint, shown once, says how the card is opened. Works with TalkBack and with the keyboard. The reading script stores nothing.
- [ ] **B7** Video download and private download on both.
- [ ] **B8** Glass and jelly look for the pill, the Helm, cards, menus and popovers only; there it replaces the solid surfaces of DESIGN.md.
  - Frosted glass, a soft glowing edge, a light tint of the accent. Black, the stars and our shapes stay. Our own design, no copied icons or assets.
  - Springs instead of fixed times. The pill stretches while held, flows into the card as one shape, is squashed slightly when pressed and settles with one small bounce. It follows the finger or the mouse and can be turned back half way. Light haptics on the phone.
  - Text is readable over every page, bright or dark.
  - The screen's full refresh rate, no lost frames, no work while nothing moves. Only small areas are blurred. Weak devices, battery saver, reduced transparency or reduced motion get solid surfaces and simple fades.
  - Setting "Glass": Full, Light, Off. Light as installed.
  - If live blur over pages is slow or impossible on the PC: a tinted stand-in, and the owner is told.

## C. Look (`c-look`), in the look of B8

- [ ] **C9** A richer widget for the home screen (phone).
- [ ] **C10** A richer AI page: suggested prompts, recent chats, attaching a page or a picture, choosing the model.

## D. Security (`d-security`)

- [ ] **D11** Rust, CEF, the Android engine and the dependencies to the latest stable versions if all checks pass; otherwise a report.
- [ ] **D12** Test what pages can reach in the app, private tabs, downloads, updates, permissions and stored keys. Mend what is found, the worst first.

## E. Speed (`e-speed`)

- [ ] **E13** Start, loading of pages, memory, processor at rest, scrolling and battery against Chrome, Brave and Firefox, with the glass on and off. Mend the biggest costs without weakening security. Numbers before and after.

## At the end

What works and what does not on phone and PC, pictures, a short film of each animation, and a labelled test version for both.

## Choices made

| Item | Choice | Why |
|---|---|---|

