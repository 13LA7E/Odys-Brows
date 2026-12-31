//! VPN and proxy extensions that stay on after a restart (Q-20, D-046).
//!
//! Extensions are loaded with `Extensions.loadUnpacked`. Chromium marks those as temporary
//! (`INSTALLED_VIA_CDP`) and deletes its record of them at every start
//! (`ExtensionPrefs::CleanUpCdpInstalledExtensions`), with it the proxy the extension had set. The
//! browser would come back without the VPN, and the first pages open before we load anything.
//! When Chromium reloads an extension itself the mark is gone: from then on it keeps the record and
//! starts the extension before any page. So extensions that may set a proxy are reloaded once,
//! the way the button on `chrome://extensions` does it.

use crate::extensions::ExtensionInfo;
use crate::widevine::ask;
use serde_json::{Value, json};
use std::time::Duration;

/// Extensions that must be there before the first page.
pub fn wanted(info: &ExtensionInfo) -> bool {
    // Side panels need our help at their worker's first start, which only our own loading gives.
    info.side_panel.is_none() && info.permissions.iter().any(|p| p == "proxy")
}

/// What Chromium has running of the extensions we gave it.
fn running() -> Result<Vec<Value>, String> {
    let all = ask(None, "Extensions.getExtensions", json!({}))?;
    Ok(all["extensions"].as_array().cloned().unwrap_or_default())
}

/// Paths as Chromium and we write them differ on Windows in slashes and case.
fn same_path(a: &str, b: &str) -> bool {
    let plain = |p: &str| {
        let p = p.trim_start_matches(r"\\?\").replace('\\', "/");
        if cfg!(windows) { p.to_lowercase() } else { p }
    };
    plain(a) == plain(b)
}

/// True when this one runs already, in this version and from this folder.
fn is_same(e: &Value, chrome_id: &str, version: &str, path: &str) -> bool {
    e["id"] == chrome_id
        && e["version"] == version
        && same_path(e["path"].as_str().unwrap_or_default(), path)
        && e["enabled"] == true
}

/// Loads the extension so that it lasts. On a helper thread only; the answer is that of
/// `Extensions.loadUnpacked`.
pub fn load(info: &ExtensionInfo) -> Result<Value, String> {
    let path = info.path.clone().unwrap_or_default();
    let here = running()?;
    if here
        .iter()
        .any(|e| is_same(e, &info.chrome_id, &info.version, &path))
    {
        return Ok(json!({ "id": info.chrome_id }));
    }
    let loaded = ask(None, "Extensions.loadUnpacked", json!({ "path": path }))?;
    if let Some(id) = loaded["id"].as_str()
        && let Err(e) = make_last(id)
    {
        // It works now, but is off after the next start: said in the log, nothing else to do.
        eprintln!("Extension {}: it will not stay on: {e}", info.name);
    }
    Ok(loaded)
}

fn make_last(id: &str) -> Result<(), String> {
    let target = ask(
        None,
        "Target.createTarget",
        json!({ "url": "chrome://extensions", "hidden": true }),
    )?;
    let target = target["targetId"].as_str().unwrap_or_default().to_string();
    let done = reload_from(&target, id);
    let _ = ask(None, "Target.closeTarget", json!({ "targetId": target }));
    done
}

fn reload_from(target: &str, id: &str) -> Result<(), String> {
    let session = ask(
        None,
        "Target.attachToTarget",
        json!({ "targetId": target, "flatten": true }),
    )?;
    let session = session["sessionId"].as_str().unwrap_or_default();
    // Developer mode: without it Chromium starts no extension from a folder.
    let script = format!(
        "(async () => {{ const d = globalThis.chrome && chrome.developerPrivate; \
         if (!d) return 'not yet'; \
         await d.updateProfileConfiguration({{ inDeveloperMode: true }}); \
         await d.reload({}, {{ failQuietly: true }}); return 'done'; }})()",
        json!(id)
    );
    let mut said = String::new();
    // The page needs a moment before it can take the command.
    for _ in 0..40 {
        let r = ask(
            Some(session),
            "Runtime.evaluate",
            json!({ "expression": script, "returnByValue": true, "awaitPromise": true }),
        )?;
        if r["result"]["value"] == "done" {
            return Ok(());
        }
        said = r["exceptionDetails"]["exception"]["description"]
            .as_str()
            .unwrap_or("the extensions page did not answer")
            .to_string();
        std::thread::sleep(Duration::from_millis(250));
    }
    Err(said)
}

/// Chromium starts the lasting ones by itself: take out what our list no longer has or has turned
/// off (the browser ended before it could be told). `enabled` are the folders that should run; one
/// that is being loaded right now is among them.
pub fn remove_others(enabled: &[String]) {
    let Ok(here) = running() else { return };
    for e in &here {
        let (Some(id), Some(path)) = (e["id"].as_str(), e["path"].as_str()) else {
            continue;
        };
        if !enabled.iter().any(|p| same_path(p, path))
            && let Err(e) = ask(None, "Extensions.uninstall", json!({ "id": id }))
        {
            eprintln!("Extension {id}: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(permissions: &[&str], side_panel: Option<&str>) -> ExtensionInfo {
        serde_json::from_value(json!({
            "id": "x", "name": "X", "version": "1", "description": "", "enabled": true,
            "permissions": permissions, "icon": null, "memory_mb": 0.0, "cpu_pct": 0.0,
            "path": "/x", "side_panel": side_panel,
        }))
        .unwrap()
    }

    #[test]
    fn only_extensions_that_may_set_a_proxy_are_made_to_last() {
        assert!(wanted(&info(&["storage", "proxy"], None)));
        assert!(!wanted(&info(&["storage", "tabs"], None)));
        assert!(!wanted(&info(&["proxy"], Some("panel.html"))));
    }

    #[test]
    fn another_version_or_folder_is_loaded_anew() {
        let e = json!({ "id": "abc", "version": "2", "path": "/p", "enabled": true });
        assert!(is_same(&e, "abc", "2", "/p"));
        assert!(!is_same(&e, "abc", "3", "/p"));
        assert!(!is_same(&e, "abc", "2", "/q"));
        let off = json!({ "id": "abc", "version": "2", "path": "/p", "enabled": false });
        assert!(!is_same(&off, "abc", "2", "/p"));
    }
}
