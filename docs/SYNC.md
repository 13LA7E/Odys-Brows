# Sync between your devices (M-03)

The plan, approved by the owner on 26 Dec 2026 with its four libraries. **Built so far: M-03a** (pairing and the connection) **and M-03b** (open tabs); how both work is at the end of this page. Nothing is released yet. The phone's screens are drawn: `design/mobile/png/Devices.png` and `SentTab.png`. The desktop's page (Settings > Devices) was not; its owner OK is open.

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
- **After it:** `{"do":"ping"}`, `{"do":"leave"}`, `{"do":"tabs"}` (below). Anything else is answered with `{"no":"later"}`.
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
