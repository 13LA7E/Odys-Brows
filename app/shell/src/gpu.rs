//! Linux: which graphics chip draws the pages on a laptop that has two (L-16).
//!
//! Chromium cannot change its graphics chip while it runs, so "depending on the situation" means
//! the choice made at start:
//!
//! - **Default: the integrated chip** (Intel or AMD). It draws everything the browser needs and
//!   uses far less power; the dedicated NVIDIA chip stays asleep.
//! - **`--gpu=dedicated`** (or `CONSTELLATIONS_GPU=dedicated`): the NVIDIA chip, through NVIDIA's
//!   own driver (the system's unforced choice here is Mesa's Zink, Vulkan emulating OpenGL, which
//!   is slower). The app menu has an entry for it.
//! - **`--gpu=integrated`**: the same as the default, spelled out.
//! - A machine with one graphics chip, without the driver files, or whose screen hangs on the
//!   NVIDIA chip (a desktop in dedicated-GPU mode), is left alone.
//!
//! Integrated: GLVND's EGL vendor file of Mesa, `__GLX_VENDOR_LIBRARY_NAME=mesa` and Mesa's
//! `DRI_PRIME=<the chip's PCI name>`. Dedicated: NVIDIA's EGL vendor file and PRIME render offload.
//! Anything the user has set already is kept.
//!
//! The integrated chip also decodes films. On X11 Chromium takes the NVIDIA chip for the one in use,
//! cannot decode with it and never looks at the other, so it has to be named
//! (`media/gpu/vaapi/vaapi_wrapper.cc`, `PreSandboxInitialization`).

use std::path::{Path, PathBuf};

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Want {
    Integrated,
    Dedicated,
}

/// What was asked for: the command line first, then the environment, else the default.
pub fn wanted(args: &[String], env: Option<&str>) -> Want {
    let named = args
        .iter()
        .find_map(|a| a.strip_prefix("--gpu="))
        .or(env)
        .unwrap_or("");
    match named.to_ascii_lowercase().as_str() {
        "dedicated" | "nvidia" | "discrete" | "high-performance" => Want::Dedicated,
        _ => Want::Integrated,
    }
}

/// True when the PCI vendor ids (from `/sys/class/drm/card*/device/vendor`) show an NVIDIA chip
/// next to an Intel or AMD one.
pub fn is_hybrid(vendors: &[String]) -> bool {
    let has = |id: &str| vendors.iter().any(|v| v.trim().eq_ignore_ascii_case(id));
    has("0x10de") && (has("0x8086") || has("0x1002"))
}

/// One graphics card: its PCI vendor id, its PCI name as Mesa's `DRI_PRIME` writes it
/// (`pci-0000_00_02_0`) and whether a screen is connected to it.
struct Card {
    vendor: String,
    pci: String,
    screen: bool,
    /// `/dev/dri/renderD128`, where films are decoded.
    render: Option<PathBuf>,
}

fn cards() -> Vec<Card> {
    let Ok(dir) = std::fs::read_dir("/sys/class/drm") else {
        return Vec::new();
    };
    let entries: Vec<_> = dir.flatten().collect();
    // `card1-eDP-1/status` says "connected" when a screen hangs on that card.
    let has_screen = |card: &str| {
        entries.iter().any(|e| {
            let n = e.file_name();
            let n = n.to_string_lossy();
            n.starts_with(&format!("{card}-"))
                && std::fs::read_to_string(e.path().join("status"))
                    .is_ok_and(|s| s.trim() == "connected")
        })
    };
    let mut out: Vec<Card> = entries
        .iter()
        .filter(|e| {
            let n = e.file_name();
            let n = n.to_string_lossy();
            n.starts_with("card") && !n.contains('-')
        })
        .filter_map(|e| {
            let dev = e.path().join("device");
            let vendor = std::fs::read_to_string(dev.join("vendor")).ok()?;
            let name = std::fs::canonicalize(&dev)
                .ok()?
                .file_name()?
                .to_str()?
                .to_string();
            let card = e.file_name().to_string_lossy().to_string();
            Some(Card {
                vendor,
                pci: pci_name(&name),
                screen: has_screen(&card),
                render: std::fs::read_dir(dev.join("drm")).ok().and_then(|d| {
                    d.flatten()
                        .map(|e| e.file_name())
                        .find(|n| n.to_string_lossy().starts_with("renderD"))
                        .map(|n| Path::new("/dev/dri").join(n))
                }),
            })
        })
        .collect();
    out.sort_by(|a, b| a.pci.cmp(&b.pci));
    out
}

/// `0000:00:02.0` as `pci-0000_00_02_0`.
pub fn pci_name(address: &str) -> String {
    format!("pci-{}", address.replace([':', '.'], "_"))
}

fn glvnd_file(name: &str) -> Option<String> {
    [
        "/usr/share/glvnd/egl_vendor.d/",
        "/etc/glvnd/egl_vendor.d/",
        "/usr/local/share/glvnd/egl_vendor.d/",
    ]
    .into_iter()
    .map(|d| format!("{d}{name}"))
    .find(|p| Path::new(p).exists())
}

fn set(name: &str, value: &str) {
    // SAFETY: called at the top of `main` while the program is still single-threaded.
    unsafe { std::env::set_var(name, value) }
}

/// Called first thing in `main`, before any thread starts and before Chromium's helper programs
/// (which inherit the environment) are launched. Returns a short note for the log.
pub fn apply(args: &[String]) -> &'static str {
    let want = wanted(args, std::env::var("CONSTELLATIONS_GPU").ok().as_deref());
    let cards = cards();
    let vendors: Vec<String> = cards.iter().map(|c| c.vendor.clone()).collect();
    if !is_hybrid(&vendors) {
        return "gpu: one graphics chip, nothing to choose";
    }
    let chip = cards
        .iter()
        .find(|c| !c.vendor.trim().eq_ignore_ascii_case("0x10de"));
    let films = || {
        if let Some(node) = chip.and_then(|c| c.render.clone()) {
            let _ = engine_cef::FILM_CHIP.set(node);
        }
    };
    // Started by ourselves (after an update, say): this is what we set below.
    if chip.is_some_and(|c| std::env::var("DRI_PRIME").is_ok_and(|v| v == c.pci)) {
        films();
    }
    if std::env::var_os("__EGL_VENDOR_LIBRARY_FILENAMES").is_some()
        || std::env::var_os("__GLX_VENDOR_LIBRARY_NAME").is_some()
        || std::env::var_os("DRI_PRIME").is_some()
    {
        return "gpu: the environment already chooses a driver; kept";
    }
    match want {
        Want::Dedicated => {
            let Some(nvidia) = glvnd_file("10_nvidia.json") else {
                return "gpu: no NVIDIA driver files; the system's choice is kept";
            };
            set("__EGL_VENDOR_LIBRARY_FILENAMES", &nvidia);
            set("__NV_PRIME_RENDER_OFFLOAD", "1");
            set("__GLX_VENDOR_LIBRARY_NAME", "nvidia");
            "gpu: dedicated chip (NVIDIA)"
        }
        Want::Integrated => {
            let Some(mesa) = glvnd_file("50_mesa.json") else {
                return "gpu: no Mesa driver files; the system's choice is kept";
            };
            let Some(chip) = chip else {
                return "gpu: no integrated chip found";
            };
            // The desktop draws on the chip the screen hangs on; a page drawn by the other chip
            // cannot be handed to it. With the screen on the NVIDIA chip, keep the system's choice.
            if !chip.screen {
                return "gpu: the screen is on the NVIDIA chip; the system's choice is kept";
            }
            set("__EGL_VENDOR_LIBRARY_FILENAMES", &mesa);
            set("__GLX_VENDOR_LIBRARY_NAME", "mesa");
            set("DRI_PRIME", &chip.pci);
            films();
            "gpu: integrated chip (Mesa)"
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a(s: &[&str]) -> Vec<String> {
        s.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn default_is_integrated() {
        assert_eq!(wanted(&a(&["x"]), None), Want::Integrated);
        assert_eq!(wanted(&a(&["--gpu=integrated"]), None), Want::Integrated);
        assert_eq!(wanted(&a(&["--gpu=nonsense"]), None), Want::Integrated);
    }

    #[test]
    fn dedicated_by_flag_or_environment() {
        assert_eq!(wanted(&a(&["--gpu=dedicated"]), None), Want::Dedicated);
        assert_eq!(wanted(&a(&["--gpu=NVIDIA"]), None), Want::Dedicated);
        assert_eq!(wanted(&[], Some("dedicated")), Want::Dedicated);
        // The command line wins over the environment.
        assert_eq!(
            wanted(&a(&["--gpu=integrated"]), Some("dedicated")),
            Want::Integrated
        );
    }

    #[test]
    fn pci_names_as_mesa_writes_them() {
        assert_eq!(pci_name("0000:00:02.0"), "pci-0000_00_02_0");
        assert_eq!(pci_name("0000:01:00.0"), "pci-0000_01_00_0");
    }

    #[test]
    fn hybrid_needs_both_kinds() {
        assert!(is_hybrid(&a(&["0x8086\n", "0x10de\n"])));
        assert!(is_hybrid(&a(&["0x1002\n", "0x10DE\n"])));
        assert!(!is_hybrid(&a(&["0x10de\n"])));
        assert!(!is_hybrid(&a(&["0x8086\n"])));
        assert!(!is_hybrid(&[]));
    }
}
