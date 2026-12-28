# Passkeys (M-08): plan

**The owner chose A on 27 Dec 2026; B is not decided.** The app's side of A is built, the form is not sent. The owner's wish (27 Dec 2026): passkeys in the browser on phone and computer; one saved on the phone works on the computer; confirmed by fingerprint on the phone and by KDE's keychain or the like on the laptop.

## How it was before (tried 27 Dec 2026)

| | What happens |
|---|---|
| **Phone, Android 17** (simulated, 0.0.6 and this work) | Making one: refused at once ("AbortError"). Signing in: **the site gets no answer at all** (75 s waited, 60 s asked for). Google Play services 26.11.36 says why: "Rejecting browser request … the hash of the certificate … is not recognised". |
| **Phone, Android 11** (simulated, old Play services) | Both fail: "No delegate attached". `Engine.kt` never gives GeckoView the activity delegate it needs to open Android's passkey window. Needed whatever is chosen under "A". |
| **Linux** | Chromium's own window offers a code for the phone to scan, or a security key. No store on the computer itself. A whole sign-in with a real phone is **not tried** (Bluetooth on both). |
| **Windows** | Not tried. Chromium normally uses Windows Hello there (**unverified** for this browser). |

The laptop has KWallet, but no fingerprint service is installed and no known reader was found. Confirming there would mean a password.

## A. Google's list (passkeys that are already on the phone)

Google Password Manager gives passkeys only to browsers Google has approved ([its page](https://developer.android.com/identity/sign-in/privileged-apps)). The owner sends the form linked there; it asks for the app, its package and key, name and contact of the organisation and of the person, **links to a privacy policy and terms**, the use, and how privacy and security are handled (read 28 Dec); Google says it usually answers in under 10 business days. It needs the app's id and the fingerprint of its signing certificate, both public.

- **Gives:** the fingerprint on the phone, with the passkeys that are there already. The computer uses the same ones by scanning the code.
- **Does not give:** anything stored on the laptop. The phone has to be near.
- **Risk:** Google may say no. The app id must be final first, because the approval is for that id.

**Built (27 Dec):** the two permissions Android wants from a browser (`CREDENTIAL_MANAGER_SET_ORIGIN`, `CREDENTIAL_MANAGER_QUERY_CANDIDATE_CREDENTIALS`; without them Android refused before Google was even asked) and the hook that opens Google's window (`openPasskeys` in `MainActivity`). On Android 17 the request now reaches the phone's password managers; on Android 11 Google's window opens and its answer comes back (a refusal, by Play services of 2020). **No passkey was made or used yet.** `phone.py passkey` checks that far.

**The sign-in without an answer** is a fault in GeckoView 162: `WebAuthnTokenManager.getAssertion` has no failure listener on `getSignPendingIntent`, `makeCredential` has one. It shows only when Google refuses the browser. Not reported to Mozilla.

**For the form:**

| | |
|---|---|
| Form | the link "request form" on [Google's page](https://developer.android.com/identity/sign-in/privileged-apps) |
| App | Constellations, a web browser for Android 11 and newer, on GeckoView |
| Package name | `browser.constellations.android` |
| SHA-256 of the signing certificate | `8B:C7:DB:9A:A7:EB:27:96:E7:E2:D8:E6:98:7B:CE:20:79:A7:3D:32:97:60:83:7F:E1:9A:92:17:32:37:73:E0` |
| Source and downloads | https://github.com/13LA7E/Odys-Brows |
| Why | Websites opened in the browser ask for passkeys; the browser passes the request to Credential Manager with `setOrigin()`. |

After that neither the package name nor the signing key may change. When Google has agreed: try it on a real phone.

## B. A store of our own, synced

A script of ours answers `navigator.credentials` in pages; the browser signs. Phone: key in Android's Keystore, fingerprint each time. Computer: `app/vault` with KWallet or Windows' DPAPI, confirmed with the system password. Sync over the M-03 connection.

- **Gives:** the wish in full for passkeys **made in Constellations**, without Google and without the phone near.
- **Does not give:** the ones already in Google's store. They can't be copied out by us.
- **Risk, the biggest of any feature so far:** a mistake can lock the owner out of accounts or hand a sign-in to a wrong site. A key that syncs can't be bound to one device's chip, so it is protected like the saved passwords, not better. The site's address must come from the browser, never from the page. Needs a security review as M-03d, and the answer to Q-57.

## Proposal

1. The owner tries the code on the laptop (webauthn.io, Bluetooth on both). It costs nothing and settles whether the computer needs work at all for the passkeys on the phone.
2. **A**, since it is little code and covers the passkeys that exist.
3. **B** after that, if passkeys on the laptop without the phone are wanted.
