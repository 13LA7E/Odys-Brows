# Constellations for Android (trial, M-02)

Kotlin and plain Android views on Mozilla's GeckoView (D-053). The design is `docs/MOBILE.md`. Android 11 or newer, 64-bit ARM.

| File | Holds |
|---|---|
| `MainActivity.kt` | The screen: what lies where, gestures' results, page menu, downloads, other apps |
| `Helm.kt`, `Trail.kt`, `Home.kt`, `Cards.kt`, `Look.kt` | Bar and pill, trail, new tab page, cards, colours and icons |
| `Motion.kt`, `Stage.kt`, `Web.kt` | Times, curves and the spring; what stands where a page will be; the page view with pull to reload |
| `Pages.kt`, `Prompts.kt`, `Downloads.kt`, `Engine.kt` | The engine's side: what pages may do, their questions, files, start |
| `Tabs.kt`, `Address.kt` | Tabs and history on disk; what a typed text means |
| `assets/shields/` | The ad blocker: a built-in extension. `match.js` reads EasyList and EasyPrivacy, `background.js` decides, `page.js` hides empty places. `calc.js` is copied from `ui/` when building |

## Building

JDK 21, Gradle 9.9 and Google's Android SDK (`platforms/android-37.2`, `build-tools/37.0.0`); set `JAVA_HOME` and `ANDROID_HOME`.

```
gradle :app:testX64DebugUnitTest :app:lintArm64Release :app:assembleArm64Release   # for phones
gradle :app:assembleX64Debug                                                       # for a simulated phone
node test/test_match.js [list.txt ...]     # the ad blocker's rules; with lists, also its speed
python test/phone.py [name ...]            # uses the installed app over adb; needs the internet
```

`phone.py` starts from an empty trail, so don't run it on the app in daily use. For a real phone there is a second copy with its own tabs, "Constellations test":

```
gradle :app:assembleArm64Beside            # app id browser.constellations.android.beside
APP=browser.constellations.android.beside python test/phone.py move scroll type
python test/smooth.py                      # frames drawn and frames late for each gesture
```

## Signing

The owner's key is in `~/constellations-android-key` (or the folder in `CONSTELLATIONS_ANDROID_KEY`), never in this repository. Without it a release build is unsigned. An update installs only over an app signed with the same key: certificate SHA-256 `8bc7db9aa7eb2796e7e2d8e6987bce2079a73d329760837fe19a9217323773e0`. Raise `versionCode` for every published version.

## Publishing

As a pre-release with a tag `android-v...`, never as "latest": installed desktop copies look for their update in the latest release, and `v*` tags start the desktop release.
