# Sync between your devices (M-03): the plan

Written 26 Dec 2026 for the owner's approval. **Nothing of this is built.** The screens are drawn: `design/mobile/png/Devices.png` and `SentTab.png`. The desktop's page (Settings > Devices) is not drawn yet and needs an OK with a picture.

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
- **The computer listens, the phone calls**, since Android stops apps in the background. The computer only listens once a device is paired, on one port, and says nothing to anyone without a known certificate: no name, no version.
- **Removing a device** ends its access at once. What it already has stays on it, and the page says so. After a lost phone, change the important passwords.
- What arrives from a paired device is treated as untrusted data: only web addresses, limited lengths and numbers, never anything that runs.

## Alternatives, and why not

| | Why not first |
|---|---|
| A mailbox on a server (encrypted) | Works when the other device is off, but needs a server that is always on. Odysseus runs on the same laptop, so it would be off together with it. The format allows adding one later. |
| A cloud folder (Drive, Dropbox) | An account with a third party, and each works differently. |
| Firefox Sync | Mozilla's service and account; the desktop is not Firefox and would have to imitate it. |

## What it needs

- **New libraries** (each needs the owner's yes): `tokio-rustls` (TLS for the listening side) and `rcgen` (makes the certificate), both MIT/Apache-2.0 and released in the last months; `qrcodegen` (draws the code; MIT, last release 2022, small and finished); on the phone ZXing `core` 3.6.0 (reads the code; Apache-2.0). The code could be read without a library by the camera app, but then the secret passes through another app.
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
