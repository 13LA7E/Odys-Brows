# The Linux engine (D-049)

The Linux packages do not carry the stock CEF that cargo downloads. They carry the same Chromium, built by us with H.264 and AAC, because sites such as Netflix offer their video in nothing else. The program itself is still compiled against the stock CEF 158 of the `cef` crate; only the engine's files are swapped, which works within one CEF branch (the interface is the same).

- **What it is:** CEF `158.0.7+g8900448` (commit `89004482e7003e635a6178275ac8c294c1512103`), Chromium `158.0.8127.108`, unmodified sources, built with `is_official_build=true proprietary_codecs=true ffmpeg_branding=Chrome`.
- **Where it is:** the release `engine-linux-158.0.7` of this repository, one archive. **Not published yet** (it waits for the owner); until then packages can only be built where `out/engine/cef-linux64-158.0.7-h264.tar.xz` lies. Name, address and SHA-256 are pinned in `tools/installer/linux_runtime.sh`; the packaging scripts download and check it.
- **Not in it:** the Widevine module. The browser gets that from Google itself (D-015).
- **Windows** still uses the stock engine. It needs a build on a Windows machine; nobody has made one.
- **Development and CI tests** use the stock engine. To run a live check with ours: `CONSTELLATIONS_CEF_DIR=<unpacked folder> python3 tools/live_check/<name>.py`. `linux_codecs.py` plays a film in H.264 with AAC.

## Build it again

Needed for every security update of Chromium, as nobody else builds this for us.

1. `bash tools/engine/build.sh`: downloads the sources (hours, about 100 GB) and builds. On a 16-thread laptop with 32 GB the build alone took 2 h 33 min and the folder grew to 146 GB.
   Linking needs so much memory that on 1 January 2027 the system stopped a terminal beside it. Give the build a limit of its own and do nothing else heavy meanwhile: `systemd-run --user --unit=engine -p MemoryHigh=<most> bash tools/engine/build.sh`.
2. `bash tools/engine/pack.sh <the folder it names> <CEF version>`: strips and packs it into `out/engine/`, and prints the name and SHA-256.
3. Try it: the live checks as above, a film with sound on a streaming site, then `bash tools/installer/build_linux.sh`.
4. Ask the owner. Then publish it as a **new** release, never over an old one:
   `gh release create engine-linux-<version> out/engine/<name>.tar.xz --prerelease --latest=false`
   (`--latest=false` matters: `install_local.sh --from-github` asks GitHub for the latest release, and that must stay the browser.)
5. Put name, SHA-256 and address into `linux_runtime.sh`.

Unverified: `build.sh` in one go from an empty folder. Our download broke off twice and was finished by hand (`gclient sync --nohooks --with_branch_heads -j4 --reset --force` in `chromium_git/chromium`, after checking out the tag `156.0.8078.149` in `src`), then the script went on from there.

**Our own change** (`film-colours.patch`, 2 Jan 2027, applied by `build.sh`): when the graphics chip decodes a film, its image processor turns every frame into RGB, and Chromium never says by which standard. Drivers then take HD films (BT.709) for old television (BT.601): full red was 231 instead of 253, in Chrome and Brave too. Now the chip is told. Checked by `tools/live_check/linux_film_chip.py`.
