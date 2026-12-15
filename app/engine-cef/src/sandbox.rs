//! Linux: Chromium's sandbox runs on user namespaces (L-03), with no setuid helper. Where the
//! system forbids them, Chromium aborts at start with a message that only a terminal would show,
//! so a launch from a menu looks like nothing happened. This asks first, in the same way
//! Chromium will, and says why in words.
//!
//! The test is the one that matters, not a guess from settings: a new user namespace is made, and
//! inside it a new mount namespace (which needs the capabilities a namespace is supposed to give;
//! Ubuntu 23.10 and later take them away from programs without an AppArmor profile). It uses
//! `unshare` from util-linux, found on the usual distributions; without it the answer is "don't
//! know", and the program starts as before.

use std::process::{Command, Stdio};

/// Why user namespaces do not work, if they do not.
pub fn blocked() -> Option<String> {
    let works = Command::new("unshare")
        .args(["--user", "--map-root-user", "unshare", "--mount", "true"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .ok()?
        .success();
    if works {
        return None;
    }
    let read = |path: &str| {
        std::fs::read_to_string(path)
            .ok()
            .map(|s| s.trim().to_string())
    };
    Some(explain(
        read("/proc/sys/user/max_user_namespaces").as_deref(),
        read("/proc/sys/kernel/unprivileged_userns_clone").as_deref(),
        read("/proc/sys/kernel/apparmor_restrict_unprivileged_userns").as_deref(),
    ))
}

/// The words for the settings found (each is `None` where the system has no such file).
fn explain(
    max_namespaces: Option<&str>,
    clone_allowed: Option<&str>,
    apparmor: Option<&str>,
) -> String {
    let why = if max_namespaces == Some("0") {
        "The system allows no user namespaces at all (`user.max_user_namespaces` is 0)."
    } else if clone_allowed == Some("0") {
        "The system does not let ordinary users create user namespaces (`kernel.unprivileged_userns_clone` is 0)."
    } else if apparmor == Some("1") {
        "AppArmor takes the rights of user namespaces away from programs that have no profile of their own (`kernel.apparmor_restrict_unprivileged_userns` is 1, as on Ubuntu 23.10 and later), and Constellations has no profile yet."
    } else {
        "Creating a user namespace is refused here, for a reason this program could not read from the system's settings."
    };
    format!(
        "Constellations cannot start: its security sandbox needs user namespaces, and they are not available. {why}\nIt does not run without the sandbox. An administrator can allow user namespaces for it; nothing has been changed on this computer."
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_reason_is_named_and_the_first_one_found_wins() {
        assert!(explain(Some("0"), Some("1"), Some("1")).contains("user.max_user_namespaces"));
        assert!(explain(Some("100"), Some("0"), None).contains("unprivileged_userns_clone"));
        assert!(explain(Some("100"), None, Some("1")).contains("AppArmor"));
        assert!(explain(None, None, None).contains("could not read"));
        assert!(explain(Some("100"), Some("1"), Some("0")).contains("could not read"));
        assert!(explain(None, None, None).contains("does not run without the sandbox"));
    }
}
