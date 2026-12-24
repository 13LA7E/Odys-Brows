# Updates (AUDIT-23, EDGE_CASES §13)

How Constellations finds, checks and installs a new version. Built and tested (see PHASES, AUDIT-23).

## What the user sees

Settings > About: **Check for updates**, a switch **Check automatically** (a quiet look about 20 seconds
after start; it says nothing unless there is a newer version) and **Update server** (empty = the
official one). When a version is found: its number and notes, **Download and check**, a progress
percentage, then **Restart and install**. Private windows never check.

## What is sent

One plain `GET` of the manifest and, if you ask, one of the installer. No identifier, no profile data,
no history; the only things the server can see are your IP address and the program name `Constellations-updater`.

## The manifest (`latest.json`)

Default address: `https://raw.githubusercontent.com/13LA7E/Odys-Brows/Constellations/releases/latest.json`

```json
{
  "version": "0.2.0",
  "notes": "What is new.",
  "pub_date": "2026-12-01T10:00:00Z",
  "platforms": {
    "windows-x86_64": { "url": "https://.../Constellations-Setup-0.2.0.exe", "sha256": "<64 hex>", "size": 123456789, "signature": "<base64 Ed25519>" },
    "linux-x86_64":   { "url": "https://.../Constellations-0.2.0-x86_64.AppImage", "sha256": "...", "size": 1, "signature": "..." }
  }
}
```

The signature is made over `constellations-update/v1\n<version>\n<platform>\n<sha256>\n<size>` with the
release key. Because the file's hash and size are in the signed text, a swapped file, a changed size or a
changed version all fail.

## The checks (all in `app/shell/src/updater.rs`, all tested)

1. The manifest must be https (a local test server is allowed in **debug builds only**), at most 256 KB.
2. The version must be newer than ours (`1.0.0` beats `0.99.9`; a release beats its own `-beta`).
3. The platform entry must exist, with a 64-hex hash, a sensible size (at most 700 MB) and an https address.
4. The signature must verify with the **public key built into the program**. If not, nothing is offered.
5. The download must be exactly the signed size and hash; redirects must stay on allowed addresses
   (https, at most 8192 characters: GitHub forwards to one of about 950). A file
   that does not match is **deleted** and the running browser is untouched.
6. Only then **Restart and install** starts the installer (Windows: NSIS setup with `/S /UPDATE`: it
   unpacks the new version, waits up to a minute for the browser to close, replaces every file or none,
   and starts the browser again; Linux: see below). If the file is gone, nothing happens.
   0.1.8 and 0.1.9 waited only 3 seconds and skipped files in use: a copy updated by them could show the new
   version while running the old program (Q-42). Their updater starts the new setup by its file name
   `Constellations-Update-<version>.exe`, which the setup takes as `/UPDATE`; don't rename that file.

## Linux: who updates what

Two kinds of copies update themselves. Both download the release's AppImage, checked as above.

**The copy in `~/.local/opt/constellations`** (`tools/installer/install_local.sh`; self-updating from
0.1.6 on). The AppImage is unpacked beside the folder right after the download; "Restart and install"
swaps the two folders and starts the new program. If anything fails, the old folder stays. The replaced
one (`.constellations-old`) is removed at a later start, once nothing runs from it (a private window may).
`install_local.sh --from-github` puts the newest release there without building anything (it checks the
SHA-256 GitHub lists for the file, over HTTPS; not our own signature). `linux_folder_update.py` 11/11, with a real AppImage.

**An AppImage**: the download (kept in our own cache folder, not
the shared `/tmp`) replaces that AppImage in one step and the new one is started. It counts as one only
when `APPIMAGE` names a file and the program runs from inside `APPDIR`, so variables inherited from another
AppImage are ignored. Every other copy (a package, a build from source) just says that
a new version exists and to update it the way it was installed. Tested with `linux_programs.py` standing in
for an AppImage; **not yet with a real one**.

### Trying it once the key is set

1. Publish a release newer than the installed one (needs the owner's yes) and see that `releases/latest.json` appears.
2. In the older copy: Settings > About > Check for updates > Download and check > Restart and install.

v0.1.5 in `~/.local/opt` cannot do step 2 yet (it only says that a version exists): run
`install_local.sh --from-github` once with the browser closed. The v0.1.5 **AppImage** can.

## Making a release

Pushing a tag publishes the release, and `.github/workflows/update_manifest.yml` then signs its Windows
setup program and AppImage and commits `releases/latest.json` to `Constellations`. From that commit on,
installed copies are offered the new version. For a release that already exists, run the **Update
manifest** workflow by hand with its tag.

It needs one thing from the owner, once: the private key as a repository secret. On the PC that has
the key, in PowerShell:

```
Get-Content -Raw $env:USERPROFILE\.constellations\update-signing-key.pem | gh secret set UPDATE_SIGNING_KEY --repo 13LA7E/Odys-Brows
gh workflow run "Update manifest" --repo 13LA7E/Odys-Brows --ref Constellations -f tag=v0.1.2
```

Without the secret the release is still published; the job warns and nobody is offered it in the app.

**What the secret means:** anyone who can change a workflow in this repository, or takes over the GitHub
account, could then sign updates that every installed copy accepts. Keep two-factor sign-in on. If that
is not acceptable, sign by hand instead, on the PC with the key:

```
python tools/updater/publish.py --tag v0.1.2 --repo 13LA7E/Odys-Brows --dist dist --out releases/latest.json ^
    --key %USERPROFILE%\.constellations\update-signing-key.pem
```

with the release's files in `dist`, then commit `releases/latest.json`.

**The private key** was made on 21 Nov 2026 in `%USERPROFILE%\.constellations`. **Back it up somewhere safe
and never commit it.** Lost: no installed copy can be updated again (you would ship a new build with a new
public key by hand). Leaked: anyone could send updates; make a new key, ship a build with the new public
key, and tell people to reinstall.

## Limits

- The installer is not code-signed yet (Q-02), so Windows SmartScreen may warn on first run. This is separate
  from our own signature, which is what protects the update channel.
- **0.1.0 to 0.1.7 cannot update themselves**: they refuse addresses over 600 characters, so also GitHub's.
  Such a copy needs one install by hand of a version after 0.1.7. After each release run
  `python tools/live_check/update_github.py`: it downloads the offered update from GitHub and checks it.
- Linux: AppImages are built and started in CI (L-22), but updating a real one has **not** been tried.
- Delta updates are not done; every update is the full installer.
