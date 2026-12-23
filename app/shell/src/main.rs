//! The ordinary program: Linux, and Windows builds started straight from cargo (those run without
//! Chromium's sandbox; `tools/windows_sandbox.ps1` puts the sandboxed one together).

// No console window in release builds on Windows.
#![cfg_attr(
    all(not(debug_assertions), target_os = "windows"),
    windows_subsystem = "windows"
)]

fn main() {
    constellations_app::main();
}
