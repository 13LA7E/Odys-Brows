<!-- Draft for 0.2.0 (31 Dec 2026), not released. On release, "New in 0.2.0" and the first paragraph go to the top of
     tools/installer/RELEASE_NOTES.md, and "To know" into its "Known limits". -->

Constellations 0.2.0, a desktop web browser with tabs drawn as a trail of stars and one floating command bar. New: find files on your computer from the address bar, and let the browser match your system's look. **Both are for Linux only, and each needs a separate program** (see below). For everyone, this version fixes a fault that could send typed text to Google.

## New in 0.2.0

**For Windows and Linux**

- **Important: typed text no longer ends up in a hidden window.** On the first start, about 20 seconds in, a hidden window could take the keyboard for some seconds. What you were typing disappeared, and if you pressed Enter it was sent to Google as a search, whatever search engine you had chosen. The same could happen with some extensions. Such windows can no longer take the keyboard.
- **If the browser's own screens do not load, you now see a page that says so**, with a button to load them again. Before, the window stayed black.
- **Letters typed right after Ctrl+L are no longer lost.**
- **When an extension opens a tab, you can type in it at once.** On Windows the keyboard stayed with the page before it.

**For Linux only**

- **Find files from the address bar.** Press Ctrl+L and type a colon and part of a name, such as `:invoice`. Enter opens the file, Ctrl+Enter shows it in its folder. The browser asks before it opens a program or a script. What you type after the colon never leaves your computer. It is off in private windows.
  **Needs the program `star-index`, installed and running.** Without it, the address bar tells you that file search isn't running.
- **"Match my system"** (Settings > Appearance, at the very top). The browser takes its accent colour, stars and motion from the look you set for all apps. Off by default; switching it off brings your own colours back. Private windows always keep theirs.
  **Needs the program `star-settings`, installed.** Without it, the switch changes nothing.
- **Other programs can ask the browser** for open tabs, history or downloads (Settings > Privacy). All three are off by default.

## To know

- `star-index` and `star-settings` do not come with the browser, and there is no public download for them yet.
- On Windows there is no file search: text that begins with a colon is an ordinary search there, as before.
- A website opened in the very first moment of a start can load before your extensions are ready. Reload it if an extension seems to be missing.
