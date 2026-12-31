# Release 0.2.0 and location on Linux: what the owner asked for

Received 31 Dec 2026, word for word; the last line was "END". Progress is in PHASES (Phase G) and STATUS.

```
Two jobs, in this order. This replaces my earlier messages about 0.2.0 and location.

=== JOB 1: RELEASE 0.2.0 ===
- The error page and the "Other programs on this computer" settings are approved.
- Merge firmament into Constellations and release 0.2.0. Only tag it if the build, the Windows checks and the installer rehearsal all pass. If anything fails, stop and tell me.
- If the Wi-Fi location leak is already fixed and fully checked, include it. Otherwise don't wait for it.
- Afterwards, check the downloads and the update as you did for 0.1.14.
- Give me the exact steps to update my browser and install star-index and star-settings on this laptop, and how to undo them. Don't install anything yourself.
Then go straight on to job 2, stage 1.

=== JOB 2: FULL LOCATION SUPPORT ON LINUX ===
Work on a new branch made from the released code.

Stage 1: stop the leak
- On Linux, never send Wi-Fi details or location requests to Google, including for sites I've already allowed (such as GitHub) and in private windows. Add a test that proves it.
- Fix Q-71 too, in a separate commit.
- Prepare these as 0.2.1. Stop, report and wait for my "go" before releasing it.

Stage 2: real location
- Get the location from GeoClue and pass it to the page. Compare using it directly with the XDG location portal, and choose what works best on KDE Plasma and Fedora 45.
- Support single requests, live updates, high and low accuracy, timeouts and clear errors.
- Only give a location to sites I've allowed, never to blocked sites or embedded pages without their own permission.
- Report the real accuracy, and stop using location when no page needs it.

Stage 3: settings
- Location source: Automatic, Fixed place or Off. I must turn Automatic on once, after a plain explanation of who receives my data.
- Fixed place: coordinates, or an offline list of cities. Never send my search anywhere.
- List the sites with location access, with a remove button for each, and show a small sign while location is in use.
- Private windows always ask again and never remember.
- Match the existing design and send me screenshots. Stop and wait for my "go".

Stage 4: test
- GeoClue missing, stopped, slow, denied or crashing; no Wi-Fi or internet; several tabs at once; permission removed while in use.
- GitHub's Education form gets a location or a clear error. Never submit the form.
- Windows still uses its own location service. Add a check that a location really arrives.
- Make a trial script with the TEST label, and give me the commands to install and undo GeoClue on CachyOS.
Then stop. Don't merge or release job 2 without my "go".

=== RULES ===
- Save both jobs in the docs first, and confirm the last line you received is "END".
- Check official docs and mark anything unchecked as "unverified".
- Don't change or rebuild the CEF engine without asking me.
- Use fake locations in tests, and never log or upload my real one.
- Ask before sudo, installing or deleting anything on my laptop.
- After each stage, tell me in simple terms what works, what doesn't and what I need to do.
END
```
