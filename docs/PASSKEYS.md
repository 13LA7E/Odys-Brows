# Passkeys (M-08): plan

**Not approved, nothing built.** The owner's wish (27 Dec 2026): passkeys in the browser on phone and computer; one saved on the phone works on the computer; confirmed by fingerprint on the phone and by KDE's keychain or the like on the laptop.

## How it is today (tried 27 Dec 2026)

| | What happens |
|---|---|
| **Phone, Android 17** (simulated, 0.0.6 and this work) | Making one: refused at once ("AbortError"). Signing in: **the site gets no answer at all** (75 s waited, 60 s asked for). Google Play services 26.11.36 says why: "Rejecting browser request … the hash of the certificate … is not recognised". |
| **Phone, Android 11** (simulated, old Play services) | Both fail: "No delegate attached". `Engine.kt` never gives GeckoView the activity delegate it needs to open Android's passkey window. Needed whatever is chosen under "A". |
| **Linux** | Chromium's own window offers a code for the phone to scan, or a security key. No store on the computer itself. A whole sign-in with a real phone is **not tried** (Bluetooth on both). |
| **Windows** | Not tried. Chromium normally uses Windows Hello there (**unverified** for this browser). |

The laptop has KWallet, but no fingerprint service is installed and no known reader was found. Confirming there would mean a password.

## A. Google's list (passkeys that are already on the phone)

Google Password Manager gives passkeys only to browsers Google has approved ([its page](https://developer.android.com/identity/sign-in/privileged-apps)). The owner sends the form linked there; what it asks and how long it takes is not known (it was not read). It needs the app's id and the fingerprint of its signing certificate, both public.

- Then: attach the delegate, answer the site when a request fails, test on a real phone.
- **Gives:** the fingerprint on the phone, with the passkeys that are there already. The computer uses the same ones by scanning the code.
- **Does not give:** anything stored on the laptop. The phone has to be near.
- **Risk:** Google may say no. The app id must be final first, because the approval is for that id.

## B. A store of our own, synced

A script of ours answers `navigator.credentials` in pages; the browser signs. Phone: key in Android's Keystore, fingerprint each time. Computer: `app/vault` with KWallet or Windows' DPAPI, confirmed with the system password. Sync over the M-03 connection.

- **Gives:** the wish in full for passkeys **made in Constellations**, without Google and without the phone near.
- **Does not give:** the ones already in Google's store. They can't be copied out by us.
- **Risk, the biggest of any feature so far:** a mistake can lock the owner out of accounts or hand a sign-in to a wrong site. A key that syncs can't be bound to one device's chip, so it is protected like the saved passwords, not better. The site's address must come from the browser, never from the page. Needs a security review as M-03d, and the answer to Q-57.

## Proposal

1. The owner tries the code on the laptop (webauthn.io, Bluetooth on both). It costs nothing and settles whether the computer needs work at all for the passkeys on the phone.
2. **A**, since it is little code and covers the passkeys that exist.
3. **B** after that, if passkeys on the laptop without the phone are wanted.

Until one is there, a failed request on the phone should at least be answered, so a site can offer the password.
