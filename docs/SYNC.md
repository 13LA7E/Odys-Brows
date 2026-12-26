# Sync between your devices (M-03)

The plan, approved by the owner on 26 Dec 2026 with its four libraries. **Built: M-03a** (pairing and the connection)**, M-03b** (open tabs)**, M-03c** (bookmarks and history) **and the review M-03d;** how it works is at the end of this page. Released with desktop 0.1.12 and phone 0.0.5. The phone's screens are drawn: `design/mobile/png/Devices.png` and `SentTab.png`. The desktop's page (Settings > Devices) was not; its owner OK is open.

## In short

- The phone and the computer talk **directly to each other**, encrypted. No server of ours, no account, no cost.
- They are paired once, by scanning a code on the computer's screen with the phone.
- They sync when **both are on, both apps are open, and the phone can reach the computer**: in the same Wi-Fi, or from anywhere if Tailscale is on at both ends. Otherwise changes wait.
- Any number of computers. Windows and Linux on one laptop count as two and are never on together, so **the phone carries changes from one to the other**.

## What is shared

| | How | As installed |
|---|---|---|
| Open tabs | Each device shows the others' tabs in a list; a tap opens one here. Nobody's tabs open or close by themselves. "Send to…" puts one tab on another device. | on |
| Bookmarks | One list everywhere, with folders. Deleting counts everywhere. | on |
| History | The last 90 days at first, then everything new. Forgetting a page, a site or a day counts everywhere. | on |
| Passwords | Last step, only after the security review. On the phone, sending needs the fingerprint. | off |

**Never shared:** private tabs, the private folder, downloads, cookies and sign-ins, AI keys and chats, sites that are set to be forgotten, extensions. Settings, themes and names of spaces are left out of the first version; they can follow.

## When two devices disagree

- Every change has an unchangeable id, the device it comes from and a time. The later change to the same thing wins; two different things are both kept.
- A deletion is remembered for 180 days, so a device that was off does not bring the thing back. A device that was away for longer only adds what is new to it, after asking.
- Before the first merge each device puts a copy of its bookmarks aside. If one sync would delete more than 20 bookmarks and more than a quarter of them, it asks first.
- A clock that is wrong by more than a few minutes is noticed when devices connect; the difference is then taken into account.

## How they find and trust each other

1. The computer shows a QR code: its addresses, the fingerprint of its certificate, and a secret that works once and for five minutes.
2. The phone scans it inside the app, connects, and accepts only that certificate. It proves itself with the secret and hands over its own certificate.
3. The computer asks "Add this phone?". From then on each side accepts only the certificates it knows.

- **Encryption:** TLS 1.3 with certificates on both sides. No encryption of our own making. The phone's key is made in Android's Keystore and can't leave it; the computer's is kept in the system's keyring, as the saved passwords' key is.
- **The computer listens, the phone calls**, since Android stops apps in the background. The computer only listens once a device is paired, on one port, and tells anyone without a known certificate only that it doesn't know them: no name, no version of the browser.
- **Removing a device** ends its access at once. What it already has stays on it, and the page says so. After a lost phone, change the important passwords.
- What arrives from a paired device is treated as untrusted data: only web addresses, limited lengths and numbers, never anything that runs.

## Alternatives, and why not

| | Why not first |
|---|---|
| A mailbox on a server (encrypted) | Works when the other device is off, but needs a server that is always on. Odysseus runs on the same laptop, so it would be off together with it. The format allows adding one later. |
| A cloud folder (Drive, Dropbox) | An account with a third party, and each works differently. |
| Firefox Sync | Mozilla's service and account; the desktop is not Firefox and would have to imitate it. |

## What it needs

- **New libraries** (approved 26 Dec): `rustls` for the listening side (planned as `tokio-rustls`; its async layer turned out not to be needed, and `rustls` was in the build already) and `rcgen` (makes the certificate), both MIT/Apache-2.0 and released in the last months; `qrcodegen` (draws the code; MIT, last release 2022, small and finished); on the phone ZXing `core` 3.6.0 (reads the code; Apache-2.0). The code could be read without a library by the camera app, but then the secret passes through another app.
- **A firewall rule on the computer.** `ufw` is on on the owner's Linux and most likely blocks the phone. The rule needs sudo: one port, only from the local network and Tailscale. Windows asks by itself when a program first listens.
- **To find out first:** whether the laptop's Cloudflare WARP lets connections from the local network in, whether WARP and Tailscale work side by side, and whether the owner's Wi-Fi lets devices reach each other (the laptop reaches the phone; the other way is not tried).
- **Android later:** while the app targets API 35 or 36 it may reach the local network without asking. From API 37 on Android asks the owner once.

## The steps

Each is a task of its own, is tried on a simulated phone, Linux and the Windows runner, and is released only with the owner's yes.

- **M-03a The way there.** The checks above; pairing, the connection, Settings > Devices on both. Done when: a phone pairs, is refused after being removed, a stranger learns nothing, and it reconnects after both restart and after the computer's address changes.
- **M-03b Tabs.** The others' open tabs, and sending one. Done when: both directions work, a private tab never shows up, and a tab sent while the other is off arrives later.
- **M-03c Bookmarks and history.** Done when: random changes on three devices, in any order and with breaks, end with the same lists on all three; nothing deleted comes back; the program in Rust and the one in Kotlin agree on the same set of examples.
- **M-03d Security review** of all of it, written down, with every finding fixed. The owner decides on passwords afterwards.
- **M-03e Passwords.**

## Weak points to know

- Laptop asleep or its browser closed: nothing syncs until both are open. A tab sent to the phone shows when Constellations is opened there; there is no notification.
- History is a full picture of what someone reads. Whoever unlocks one of the devices sees that of all of them.
- Sync is no backup: a deletion travels too.

## How the connection works (M-03a, built)

The computer's half is `app/sync` (tests: `cargo test -p sync`) and `app/shell/src/devices.rs`; the phone's is `Link.kt`, `Scan.kt` and `Devices.kt`. Both must change together.

- **Port 47815**, TCP for the connection and UDP for finding the computer. The computer listens only while a device is paired or a code is on the screen.
- **The code:** `CNST1|<fingerprint>|<secret>|<port>|<address,address>`. Fingerprint: SHA-256 of the certificate, base64url, 43 characters. Secret: 16 random bytes, 22 characters. The phone takes only addresses of home networks and Tailscale (10/8, 172.16/12, 192.168/16, 100.64/10).
- **The line:** TLS 1.3 only, protocol name `cnst-sync/1`, no resumed sessions. Each side compares the other's fingerprint and asks no authority. A message is its length (4 bytes, big-endian) and JSON.
- **Hello:** the phone says `{"hello":1,"kind":"phone","name":…}`, with `"secret"` when it pairs. Then `{"wait":true}` while the computer asks its owner, and `{"ok":true,"name","kind","find","at"}` or `{"no":"code"|"refused"|"unknown"|"full"|"error"}`.
- **After it:** `{"do":"ping"}`, `{"do":"leave"}`, `{"do":"tabs"}` and `{"do":"sync"}` (below). Anything else is answered with `{"no":"later"}`.
- **Finding it again:** the phone tries the addresses it knows, then asks everyone in its network: time (8 bytes), 16 random bytes and an HMAC-SHA256 over both with the `find` key from pairing. Only the right computer can answer, and to others it stays silent. The key opens nothing. Examples both halves are tested with: `app/sync/tests/ask.txt`, `answer.txt`.

## How tabs work (M-03b, built)

The computer's half is `app/sync/src/tabs.rs` (tests beside it) and `app/shell/src/devices.rs`; the phone's is `Shared.kt`. Both must change together.

- **When:** the phone asks, every 5 seconds while the app is in front and once more when it is left. A computer that can't be reached is tried again after a minute, one that refuses after ten; coming back to the app starts anew. Nothing runs in the background.
- **The phone says** `{"do":"tabs","tabs":[{"title","url"}],"others":[{"name","at","tabs"}],"send":[{"id","at","title","url"}],"got":[id],"have":stamp}`. `tabs` and `others` only when they changed. `others` is what is open on its other computers: computers don't talk to each other, the phone carries it.
- **The computer answers** `{"ok":true,"v":stamp,"tabs":[…],"send":[…],"got":[id]}`, `tabs` only when `have` is not its stamp, or `{"no":"off"}` when tabs are switched off there.
- **A sent tab** waits at the sender (`device-tabs.json`, `shared.json`) until the other side says `got`, which it says only after writing it down. It then stays there until somebody answered the card. The last 300 ids are remembered, so nothing arrives twice.
- **Never told:** private tabs, sites on the list "forget when closed", anything but `http` and `https`, and addresses with a name and password in them. The receiver checks all of it again.
- **Limits:** 500 tabs, 100 waiting, 10 other computers, 8192 characters for an address, 200 for a title.
- **Switched off** (Settings > Devices, Your devices > "Open tabs"): what is known of the others is deleted at once, and the others are told to forget this one; a phone that can't reach a computer just then tells it later.

## How bookmarks and history work (M-03c, built)

The computer's half is `app/sync/src/parts.rs` (how changes travel), `app/sync/src/marks.rs` (bookmarks), `app/history/src/shared.rs` (visits) and `app/shell/src/devices.rs`; the phone's is `Merge.kt`, `Visits.kt`, `Book.kt` and `Shared.kt`. Both must change together. `app/sync/tests/marks.txt` has examples that the tests of both halves read.

- **Numbered changes.** Every list numbers its changes and has a random name for that numbering (`epoch`). Each side keeps how far it has read the other, together with what it read, so a break loses nothing and repeats at most one part. A list that was lost begins anew with another name and is told everything again.
- **The phone says** `{"do":"sync","now":ms,"marks":part,"visits":part}`, and again until neither side has anything new. A part is `{"epoch","have":[epoch,number],"from","upto","items"}`, at most 400 items; the first of a connection has no items, since the phone doesn't know yet how far the computer has read. **The computer answers** `{"ok":true,"now","marks","visits"}` in the same form; `null` for what is switched off there. A part that skips something isn't taken, and what came from the other side isn't sent back to it.
- **Clocks** more than a day apart: `{"no":"clock"}`, nothing is synced, and both pages say why. "The later change wins" would mean nothing.
- **A bookmark** is known by its address. The later change wins; at the same time a deletion, then the larger text, so that all devices decide alike. A change is always dated later than what it replaces, even if that came from a clock that is ahead. Of a deleted one only a hash of its address stays (the last 20,000).
- **More than 20 deletions at once, and more than a quarter of all bookmarks:** the other device asks first, "Delete them" or "Keep them everywhere". Before the first sync the computer puts a copy aside (`bookmarks-before-sync.json`, for 30 days).
- **A visit** has a random number. The last 90 days are sent, then everything new. Forgetting always wins, and only that number stays, for a year. The same address in the same second is the same visit even with two numbers: this happens when devices are removed and paired again.
- **Who has the history cleared on closing** doesn't share it, and nothing is noted: clearing it would clear it everywhere. Sites that are forgotten when closed are neither told nor taken.
- **Without a device** nothing is noted. When the last one is removed, what was noted goes; bookmarks and history stay as they are.

Different from the plan: deletions are remembered by number and time, not for 180 days; a bookmark that was moved to another address counts as deleted and added.

## Security review (M-03d, 26 Dec 2026)

By the agent that built it, reading all of the code above again with these questions: what can a stranger in the same network do, what can a device do that was let in and is not itself any more, what stays behind, and does the owner know what is shared. It is no replacement for a review by someone else.

**Found and fixed**

| | What | Now |
|---|---|---|
| 1 | Anyone in the network could hold all 16 connections open and so keep the phone out | At most 6 from one address, 32 in all |
| 2 | A mistake in the program that ended a connection would have used up its place until a restart | The place is free however a connection ends; tested |
| 3 | Neither page said before pairing what would be shared | Both say it: open tabs, bookmarks, 90 days of history |
| 4 | The copy of the bookmarks from before the first sync stayed for good, with what was deleted later | Removed after 30 days |
| 5 | A device that was let in could send visits without end and fill the disk | At most 200,000 are noted; bookmarks were limited to 20,000 already |
| 6 | "Clear history now" didn't say that it clears the other devices as well | It says so on both |
| 7 | A computer that clears its history on closing kept note of that, and would have told it when the setting was switched off later: the phone's history would have been emptied | Nothing is noted while the setting is on |
| 8 | Devices that were removed and paired again would have had every visit twice | Recognised as the same visit |
| 9 | On Linux the profile folder (history, chats, what is known of the devices) could be read by other users of the computer, where the home folder allows it. Older than sync | The folder is for this user only |
| 10 | An answer nested without end left the phone's connection in a bad state | Any error closes it |

**Looked at and found in order**

- A stranger is turned away in the handshake and gets nothing but a certificate that names nothing. An unknown certificate comes one step further only while a code is on the screen, needs its 128-bit secret, has five tries, and then the owner has to say yes. The code works once and for five minutes.
- Each side checks that the other holds the key of its certificate, on every connection; there are no resumed sessions. A removed device is refused with its next message.
- The phone's key can't leave Android's Keystore. The computer's is in the system's keyring; without one there is no sync. The files with what is known of the devices can be read by this user only (on Windows through the rights of the user's folder), and the phone's are not part of Android's backup.
- What arrives is checked again on both sides: only `http` and `https`, no names and passwords in addresses, limited lengths, plain ids. Texts are drawn as text. Database values are passed as values. Nothing that arrives is run or opened by itself.
- Private windows and private tabs never reach any of this code.
- A website can't use the port: it has no certificate that is known.

**What remains, and is accepted**

- Someone who sees the code on the screen before the phone does, in the same network, could pair instead. The computer shows the name and asks; the owner's phone then says that the code no longer works. Say no, or remove the device.
- A device that was let in and is taken over can read everything that is shared, delete history, add rubbish, and delete bookmarks after the question. Removing it ends that, but doesn't bring anything back.
- Someone in the same network can see that a computer listens on this port, and recognise the same computer again by its certificate.
- The connection holds for the devices, not for the people: whoever can unlock one sees the history of all.

**For passwords (M-03e)** the same connection would do. They need more besides: the phone's lock before anything is shown or sent, deletions that are always asked about, and no copy on disk outside the keyring's key. The owner decides whether they are synced at all.
