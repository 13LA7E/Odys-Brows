//! Your devices (M-03, `docs/SYNC.md`): what Settings > Devices shows and does. The connection itself is in `app/sync`.

use crate::bridge::{AskedDevice, DeviceRow, ToUi};
use crate::{Shell, dirs, on_shell, to_ui};
use serde_json::{Value, json};
use sync::{Device, Handler, Identity, PORT, Sync};

/// The name of this computer's certificate and key in the system's keyring.
const KEY_NAME: &str = "sync-identity";

#[derive(Default)]
pub struct Devices {
    link: Option<Sync>,
    /// The code on the screen, as rows of 0 and 1, and until when it works.
    code: Option<(Vec<String>, std::time::Instant)>,
    asked: Option<AskedDevice>,
    error: Option<String>,
}

/// Without the code: it must not end up in a log.
impl std::fmt::Debug for Devices {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Devices")
    }
}

fn file() -> std::path::PathBuf {
    dirs::data().join("devices.json")
}

/// What this computer calls itself.
fn name() -> String {
    #[cfg(windows)]
    let name = std::env::var("COMPUTERNAME").ok();
    #[cfg(not(windows))]
    let name = std::fs::read_to_string("/proc/sys/kernel/hostname").ok();
    name.map(|n| n.trim().to_string())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| "Computer".into())
}

/// The code as a picture. The page gets the squares only.
fn picture(text: &str) -> Result<Vec<String>, String> {
    let q = qrcodegen::QrCode::encode_text(text, qrcodegen::QrCodeEcc::Medium)
        .map_err(|_| "The code could not be drawn.".to_string())?;
    Ok((0..q.size())
        .map(|y| {
            (0..q.size())
                .map(|x| if q.get_module(x, y) { '1' } else { '0' })
                .collect()
        })
        .collect())
}

/// The certificate from the keyring. `make`: a new one if there is none.
fn identity(make: bool) -> Result<Option<Identity>, String> {
    if let Some(text) = vault::secrets::get(KEY_NAME)? {
        return Identity::from_text(&text)
            .map(Some)
            .ok_or_else(|| "This computer's key in the keyring is damaged.".into());
    }
    if !make {
        return Ok(None);
    }
    let new = Identity::new()?;
    vault::secrets::set(KEY_NAME, &new.to_text())?;
    Ok(Some(new))
}

struct Wire;

impl Handler for Wire {
    fn asked(&self, number: u64, name: &str, kind: &str) {
        let asked = AskedDevice {
            number,
            name: name.into(),
            kind: kind.into(),
        };
        on_shell(move |s| {
            s.devices.code = None;
            s.devices.asked = Some(asked);
            s.send_devices();
        });
    }
    fn changed(&self) {
        on_shell(|s| s.send_devices());
    }
    fn answer(&self, _: &Device, _: &Value) -> Value {
        json!({ "no": "later" }) // tabs, bookmarks and history: M-03b and M-03c
    }
}

impl Shell {
    /// At the start: listens again if there is a device to listen to.
    pub(crate) fn start_sync(&mut self) {
        if !self.is_private && file().exists() {
            self.open_sync(false);
        }
    }

    /// `show`: with a code on the screen afterwards.
    fn open_sync(&mut self, show: bool) {
        self.vault.run(move |_| {
            let got = identity(show);
            on_shell(move |s| {
                match got {
                    Ok(Some(me)) if s.devices.link.is_none() => {
                        s.devices.link =
                            Some(Sync::new(me, &file(), &name(), port(), Box::new(Wire)));
                    }
                    Ok(_) => {}
                    Err(e) => s.devices.error = Some(e),
                }
                if show && s.devices.link.is_some() {
                    s.show_device_code(true);
                } else {
                    s.send_devices();
                }
            });
        });
    }

    pub(crate) fn show_device_code(&mut self, on: bool) {
        if self.is_private {
            return;
        }
        self.devices.error = None;
        self.devices.code = None;
        let Some(link) = self.devices.link.clone() else {
            if on {
                self.open_sync(true);
            }
            return;
        };
        if on {
            let code = link.offer();
            // The live check plays the phone and can't read a picture.
            #[cfg(debug_assertions)]
            if let (Ok(text), Ok(file)) = (&code, std::env::var("CONSTELLATIONS_TEST_CODE")) {
                let _ = std::fs::write(file, text);
            }
            match code.and_then(|text| picture(&text)) {
                Ok(rows) => {
                    self.devices.code = Some((rows, std::time::Instant::now() + sync::CODE_LASTS));
                }
                Err(e) => self.devices.error = Some(e),
            }
        } else {
            link.withdraw();
        }
        self.send_devices();
    }

    pub(crate) fn decide_device(&mut self, number: u64, yes: bool) {
        self.devices.asked = None;
        if let Some(l) = &self.devices.link {
            l.decide(number, yes);
        }
        self.send_devices();
    }

    pub(crate) fn remove_device(&mut self, id: &str) {
        if let Some(l) = self.devices.link.clone()
            && let Err(e) = l.remove(id)
        {
            self.devices.error = Some(e);
        }
        self.send_devices();
    }

    pub(crate) fn send_devices(&self) {
        let d = &self.devices;
        let left = d.code.as_ref().map(|(_, until)| {
            until
                .saturating_duration_since(std::time::Instant::now())
                .as_secs()
        });
        to_ui(ToUi::Devices {
            items: d
                .link
                .iter()
                .flat_map(|l| l.devices())
                .map(|d| DeviceRow {
                    id: d.id,
                    name: d.name,
                    kind: d.kind,
                    seen: d.seen,
                })
                .collect(),
            code: d
                .code
                .as_ref()
                .map(|(rows, _)| rows.clone())
                .unwrap_or_default(),
            left: left.unwrap_or(0),
            asked: d.asked.clone(),
            error: d.error.clone(),
            port: port(),
        });
    }
}

/// Tests may use another port, so that they never meet the owner's own browser.
fn port() -> u16 {
    std::env::var("CONSTELLATIONS_SYNC_PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(PORT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_code_is_a_square_picture() {
        let text = "CNST1|".to_string() + &"x".repeat(130);
        let p = picture(&text).unwrap();
        assert!(p.len() >= 21 && p.iter().all(|r| r.len() == p.len()));
        assert!(p[0].starts_with("1111111"), "the corner of a QR code");
        assert!(picture(&"x".repeat(5000)).is_err());
    }

    #[test]
    fn this_computer_has_a_name() {
        assert!(!name().is_empty() && !name().contains('\n'));
    }
}
