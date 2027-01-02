# Benchmarks

Memory and idle CPU of this browser compared with others, measured the same way every time. Created in P0-07; P5-03 records each tuning change here; P5-04 reruns the comparison.

## Method (P0-07)

- Script: `tools/bench/bench.py` (Python standard library only), URL list `tools/bench/urls.txt` (10 public pages: BBC News, a YouTube video, MDN JavaScript docs, the Google sign-in page for Gmail, Wikipedia "World War II", Excalidraw, The Guardian, the Rust book, Hacker News, OpenStreetMap). Run: `python tools/bench/bench.py edge-tabs edge-windows spike --out out/bench/<name>.jsonl`.
- Each browser starts with a **fresh temporary profile** (deleted afterwards) and opens all 10 URLs at once. Chromium browsers get `--no-first-run --no-default-browser-check --disable-sync`.
- After **60 s** the script sums the **private memory of all the browser's processes**: on Windows the sum of Private Bytes (`Win32_Process.PrivatePageCount`), on Linux the sum of PSS from `/proc/<pid>/smaps_rollup`. "The browser's processes" are the launched process tree plus any process whose command line names the temporary profile.
- Then it measures **average CPU over 60 s idle** (no input): the change in user+kernel time of those processes divided by wall time, shown as % of one core (and of the whole machine).
- **Tabs vs windows:** the spike can only show one Chrome style page per window (P0-04), so it opens 10 windows. Edge is measured both ways: 10 tabs in one window (how people browse) and 10 separate windows (like for like with the spike). Background tabs are throttled by Chromium, windows are all "visible", so windows cost more.
- The spike is the P0-05 binary (`spike/p0-05-extensions`, release build) with `--urls-file` and `--profile-dir`: plain CEF Chrome style windows, **no browser UI of ours yet, no Shields, no tab sleeping**, sandbox off. It's a baseline for the engine, not for the finished browser.

## Machine

Windows 11 (build 26300), Intel Core i7-13620H (16 logical processors), 31.7 GB RAM, laptop on mains power, display at 125% / 144 Hz. Network: home connection (Germany, so Google shows its EU consent page).

## Results, 19 Nov 2026 (Windows)

| Browser | Version | Layout | Processes | Private memory (MB) run 1 / run 2 | Idle CPU, % of one core, run 1 / run 2 |
|---|---|---|---|---|---|
| Microsoft Edge | 157.0.4341.60 | 10 tabs | 21 / 20 | 1073.6 / 1028.8 | 6.4 / 4.1 |
| Microsoft Edge | 157.0.4341.60 | 10 windows | 21 / 21 | 1390.9 / 1377.0 | 3.1 / 4.0 |
| Spike (CEF Chrome style) | CEF 156.0.31, Chromium 156.0.8078.100 | 10 windows | 18 / 17 | 974.6 / 934.2 | 1.6 / 3.0 |
| Constellations (P5-04) | CEF 156.0.31, full UI + Shields | 10 tabs | 19 | 1849.1 | 14.2 (0.89% machine) |
| Google Chrome | – | – | – | not installed | – |
| Brave | – | – | – | not installed | – |
| Firefox | – | – | – | not installed | – |

As % of the whole machine, every idle CPU figure is under 1%.

## Process and cache tuning (P5-03)

Configured documented CEF/Chromium settings in `app/engine-cef/src/lib.rs` via `App::on_before_command_line_processing`:
1. `disk-cache-size`: 1,073,741,824 (1 GB; 256 MB until Q-40) to prevent unbounded disk growth.
2. `enable-features`: `IntensiveWakeUpThrottling,WebContentsDiscard` to throttle background JS timer wakeups to 1/min on non-active pages.
3. `js-flags`: `--max_old_space_size=512` to cap individual tab V8 heap allocations and prevent runaway memory usage.
4. Tab sleeping (P5-02): Background tabs idle for >= 10 minutes (configurable) discard their renderer process by navigating to `about:blank`, saving their URL state and restoring upon tab selection. Exempted: active tabs, tabs with audio, pinned tabs, and forms.

## Honest reading

- **Constellations vs bare spike:** Constellations includes the full HTML/CSS/JS frontend UI process, the native Rust shell, the SQLite history and downloads subsystems, and the `adblock` Shields filter engine with 4 filter lists compiled in memory. With 10 pages loaded concurrently, private memory was 1849 MB (across 19 processes).
- **Tab sleeping impact:** Unlike Edge which retains sleeping tab state in memory, Constellations tab sleeping discards the background page's renderer process completely when idle (P5-02), reducing long-session memory footprint significantly when tabs remain in the trail.
- **CPU:** Idle CPU was 14.2% of one core (0.89% of the 16-core machine), well within the acceptable idle envelope (<1% of total system capacity).
- With the same 10 pages in 10 windows, the bare CEF spike used about **30% less private memory than Edge** (934–975 MB against 1377–1391 MB). Part of that is Edge's own features (its UI, services, sync, shopping and security components) that the spike doesn't have yet. Our own UI, Shields and the AI layer will add some back. Measure again in P5-04 before claiming anything.
- Against Edge **in tabs**, the spike in windows is only 5–10% lower. A fair tabs-against-tabs comparison needs our real tab model (P1/P2), where background tabs are hidden.
- Idle CPU differs by a few percent of one core between runs of the same browser (pages like YouTube and news sites keep timers running), so these numbers can't rank the browsers. Treat them as "all near idle".
- One run got HTTP 503 from Hacker News (rate limiting), so pages are not perfectly identical between runs.
- Chrome, Brave and Firefox were not measured: they are not installed on this machine, and installing three browsers unattended was not done (see STATUS, Questions). The script finds them automatically once installed (`python tools/bench/bench.py --list`).
- Linux: measured for Constellations only (L-18, below). The script path is now tested; Chrome, Brave and Firefox are not installed here.

## GPU on Linux (L-16, 15 Dec 2026)

What the GPU process reports (DevTools `SystemInfo.getInfo`, the same data as `chrome://gpu`), CEF 156.0.31, XWayland, i7-13620H with Intel UHD (RPL-P, Mesa 26.3.2) and NVIDIA RTX 4060 Laptop (620.85.02). Measured inside the private test KWin (`tools/live_check/host.py`), whose XWayland shares the real GPUs; not on the desktop's own screen.

| | Default (what the app does today) | Intel forced (`__EGL_VENDOR_LIBRARY_FILENAMES` = Mesa, `__GLX_VENDOR_LIBRARY_NAME=mesa`) |
|---|---|---|
| Renderer in use | ANGLE on **NVIDIA** RTX 4060 (OpenGL 4.5) | ANGLE on **Intel** (RPL-P, OpenGL 4.6 Mesa) |
| GPU compositing, rasterization, WebGL, WebGPU, 2D canvas | all enabled | all enabled |
| Vulkan | off (not enabled by Chromium) | off |
| Hardware video decode (VP8, VP9, AV1 through `MediaCapabilities`) | **no**: `powerEfficient=false`, decode list empty | **no**, also with `AcceleratedVideoDecodeLinuxGL` (+ `ZeroCopyGL`, `VaapiIgnoreDriverChecks`) and with `--use-angle=gl-egl` |

- **Page drawing is accelerated on both GPUs.** The GPU process is sandboxed and never crashed in these runs.
- **Chosen by the owner (15 Dec 2026): Intel by default, NVIDIA when wanted.** `app/shell/src/gpu.rs` does it at start (Chromium cannot switch while running): on a machine with an NVIDIA chip next to an Intel or AMD one it sets Mesa's EGL vendor file, `__GLX_VENDOR_LIBRARY_NAME=mesa` and `DRI_PRIME=<the integrated chip's PCI name>`; with `--gpu=dedicated` (or `CONSTELLATIONS_GPU=dedicated`; the app-menu entry has an action for it) it sets NVIDIA's vendor file and PRIME offload. Anything the user already set in the environment is kept; one-chip machines are untouched. `linux_gpu.py` 4/4: default draws on `ANGLE (Intel, Mesa Intel(R) Graphics (RPL-P) ...`, `--gpu=dedicated` on `ANGLE (NVIDIA ... OpenGL 4.5.0 NVIDIA 620.85.02)`.
- **Without those variables, today's system default is not the table's "NVIDIA" column:** on 15 Dec the GPU process picked Mesa's Zink (OpenGL on top of NVIDIA's Vulkan) when nothing was forced. Forcing NVIDIA's own EGL driver gives the native OpenGL 4.5 of the table. (Cause of the change since the first measurement: unknown.)
- **Since 2 January 2027 it works on the Intel chip, see E13 below; what follows is what was known in December.** VA-API itself works here (`vainfo` lists H.264, VP9 and AV1 on the Intel GPU through `iHD`), the feature flags did reach Chromium, and the GPU log says only that it skipped the NVIDIA device. **Cause unknown**; tried: the flags above and two ANGLE back-ends. Software decoding plays everything but costs CPU and battery. H.264 and Widevine are L-17.

## Memory and idle CPU on Linux (L-18, 15 Dec 2026)

`python3 tools/bench/bench.py constellations` on CachyOS (kernel 7.3.8), i7-13620H (16 logical processors), 31 GiB RAM, release build of this branch (`ed35b65` plus L-15 to L-19 work), sandbox on, the same 10 URLs as on Windows, 60 s before measuring and 60 s idle. The script now runs the browser inside the private headless KWin of the live checks (`tools/live_check/host.py`), so nothing opens on the desktop and only this run's processes are counted. Memory is the sum of **PSS** (`/proc/<pid>/smaps_rollup`): a shared page is divided between the processes that map it, so it is **not the same number as Windows' Private Bytes**, and the two columns below must not be compared as exact.

| Run | Processes | PSS total (MB) | Idle CPU, % of one core / of the machine |
|---|---|---|---|
| 1 | 22 | 1383.4 | 22.4 / 1.4 |
| 2 | 22 | 1387.2 | 28.9 / 1.8 |
| Windows, P5-04 (Private Bytes) | 19 | 1849.1 | 14.2 / 0.89 |

- **Reading:** about 1.4 GB for ten pages including YouTube and news sites. The memory repeats within 0.3%; CPU differs by 6 points between runs of the same build (pages keep timers running), so it is a rough figure. The Linux idle CPU is higher than the Windows one (1.4 to 1.8% of the machine against 0.9%): **cause not looked into**; the virtual screen, software-composited XWayland and the different page content on the day are all candidates.
- **No other browser** was measured on Linux (none installed), so there is no comparison yet.
- Not measured: one page only, a private window, after tab sleeping.

## Tab sleeping frees memory (N-10, Linux, 16 Dec 2026)

`tools/live_check/performance_limits.py`: three tabs of one site, one holding 1.2 GB in `ArrayBuffer`s, sum of PSS over all processes.

| | Total |
|---|---|
| Heavy tab awake | 1658 to 1678 MB |
| Put to sleep, as until now (navigate to `about:blank`) | **1678 MB: nothing freed** (still so 40 s later) |
| Then `Memory.simulatePressureNotification` (what the app does now, 2 s after) | 456 to 507 MB |

The line above from P5-02, that sleeping "discards the renderer process", was **not true**: the old page stayed in the back/forward cache. The effect on battery life of the battery saver and on speed of the core limit is **not measured**.

## Downloads on a simulated 1 Gbps line (Q-32, 24 Dec 2026, Linux)

Delay 40 ms, inside the computer (`tools/speed/`), one run each. Averages include the start.

| | Engine's one connection | Ours until 0.1.7 | Ours now |
|---|---|---|---|
| In the browser, 600 MB, open server | 533 Mbps | not measured | **738** (best second 884) |
| In the browser, 600 MB, server gives each connection 60 Mbps | 60 (by definition) | not measured | **768** (best second 948) |
| Downloader alone, 600 MB, HTTP/1.1 | | 615 to 727 | 719 |
| Downloader alone, 600 MB, HTTP/2 | | 678 | 677 |
| Downloader alone, 600 MB, 60 Mbps for each connection | | 407 | **744** |

On a real line nothing was measured above 100 Mbps: the network this computer is on stops at 98 Mbps with 12 connections to three different servers.

## At rest and in use (Q-36, 24 Dec 2026, Linux)

`tools/bench/resources.py`, release build, i7-13620H, Intel graphics, private session, 1280x800. All processes; percent of one core.

| | Processor | Memory (PSS) |
|---|---|---|
| A quiet page | 0.4 to 1.3 | about 205 to 260 MB |
| 8 busy tabs behind a quiet one | 4.2 | 542 MB |
| 30 plain tabs | 0.6 | 672 MB |
| New tab page, stars drifting | 3 to 5 | about 185 MB |
| New tab page, mouse moving all the time (60 frames a second) | 28 to 34 | about 190 MB |
| Mouse moving over a page | 10 to 12 | about 205 MB |

Memory differs by up to 100 MB between runs of the same program (what the C library keeps back), so small differences mean nothing. Main process after opening and closing 5, 25 and 75 tabs: 72, 80 and 82 MB.

Looking for the pointer only when it moves (main process, the owner's settings, three runs each, measured from 16 to 26 s after the start):

| | Before | After |
|---|---|---|
| A page in front, wake-ups a second | 42, 42, 42 | 6, 6, 6 |
| Minimised | 61, 62, 62 | 8, 8, 8 |
| Processor, percent of a core | 0.3 to 0.5 | 0.1 to 0.2 |

What that means for the battery is **not measured**.

## The phone app before and after M-09 (28 Dec 2026)

Release builds (`assembleX64Beside`), a simulated phone with Android 17 (1272x2800, on the i7-13620H), one after the other, each installed anew and left alone for 60 s so that the blocker had its lists. A computer's processor is faster than a phone's: compare the columns, don't expect the seconds. **Not measured on the owner's phone.**

| | 0.0.7 | M-09 |
|---|---|---|
| Cold start until a small page is drawn, three times | 4.79, 5.23, 5.41 s | 2.81, 2.93, 3.34 s |
| Memory (PSS, all processes), one small page | 513 MB | 406 MB |
| Memory with a YouTube video's page open | 710 MB | 591 MB |

Processor time with YouTube open was 35 % of a core in 0.0.7; the second run ended before it was measured. YouTube asked about cookies in both, so no video played. In the debug build it was 6 % of a core with M-09.

What made the difference: the blocker's rules are packed once instead of read anew at each start, two whole pages instead of up to eight are kept for the way back, websites share a few processes except those you sign in to.

Tried and left out: R8 (unused code removed). 12 MB smaller to download, 5 to 8 MB less memory, no faster start (median of 14: 682 ms without, 819 ms with it, noisy).

## Virus scans of several files (Q-64, 28 Dec 2026, Linux)

`clamscan` 1.5.5 with the full database, i7-13620H, files of 300 KB, one run: one file 15.4 s, ten files in one scan 14.0 s. So nearly all of it is loading the database. Ten downloads that end together therefore wait for two scans (about 30 s) instead of ten (about 150 s, calculated).

## Tried and left out: connecting to a site while you type (M-10, 28 Dec 2026, phone)

GeckoView 162 has `GeckoWebExecutor.speculativeConnect`. Called for the search engine while a search is typed, no connection showed up in the phone's list for 6 s, also with `network.http.speculative-parallel-limit` set to 6; the connection came after Enter. Cause unknown.

## Against Brave, before and after E13 (2 Jan 2027, Linux)

`tools/bench/compare.py`, release builds, our own engine 158.0.7, i7-13620H, private session, window of a million points, three rounds by turns, each with a profile that had been used once. Median (least to most). **Chrome and Firefox were not measured:** they are not installed here. Steam and Discord ran beside it, the same for all.

| | Ours before | Ours after | Brave |
|---|---|---|---|
| Start until the page is drawn | 297 ms (282 to 315) | 319 ms (302 to 330) | 488 and 480 ms |
| One page, memory | 439 MB | 444 MB | 518 and 512 MB |
| Ten tabs, memory | 1210 MB | 1207 MB | 1135 and 1131 MB |
| At rest, of a core | 0.5 % | 0.6 % | 0.0 and 0.1 % |
| A heavy page (20 scripts, 1500 pictures) | 542 ms | 543 ms | 469 and 448 ms |
| Scrolling, of a core | 115 % | 115 % | 108 and 104 % |
| Scrolling, late pictures of 360 | 0 (0 to 1) | 0 (0 to 1) | 0 (0 to 1) |
| **A film (VP9, 720p, 30 a second), of a core** | **105 % (97 to 109)** | **45 % (41 to 53)** | 43 and 38 % |

- **Glass costs next to nothing:** off, light and full differ by less than the rounds do, in every row (before: 104, 105, 111 % for the film).
- **The film:** on X11 Chromium takes the NVIDIA chip for the one in use, cannot decode with it, and never looks at the Intel one (`vaapi_wrapper.cc`, `PreSandboxInitialization`). Brave decodes in software too when it is made to run on X11. `gpu.rs` names the chip that draws (`--hardware-video-device-path`). `linux_film_chip.py` checks it. On a computer with one chip nothing changes; not tried on one with AMD.
- **Its colours:** Chromium doesn't tell the graphics chip that a film is HD (`VaapiWrapper::BlitSurface`), so full red is 231 instead of 253, in Brave too. Since 2 Jan 2027 our own engine does (`tools/engine/film-colours.patch`): 253 for HD, 254 for SD (`linux_film_chip.py`).
- **The heavy page:** the blocker costs 0 to 10 ms of it (measured with it off). The rest is in the engine; our build leaves out ThinLTO for want of memory, which may be the reason (unverified).
- **Battery:** the processor's power counter showed no difference bigger than what ran beside it. A gain is likely from the processor time, but **not measured**.
