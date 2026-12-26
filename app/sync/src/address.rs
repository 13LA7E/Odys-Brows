//! Where this computer can be reached, and who may knock.

use std::net::Ipv4Addr;

/// Addresses of a home or office network, and those Tailscale gives (100.64.0.0/10).
pub fn near(a: &Ipv4Addr) -> bool {
    let [x, y, ..] = a.octets();
    a.is_private() || a.is_loopback() || (x == 100 && (64..128).contains(&y))
}

/// This computer's own addresses that another device could use, at most six.
pub fn addresses() -> Vec<Ipv4Addr> {
    let mut all = own();
    all.retain(|a| near(a) && !a.is_loopback());
    // The usual home networks first: they are the likeliest to work.
    all.sort_by_key(|a| (a.octets()[0] == 172, a.octets()[0] == 100, a.octets()));
    all.dedup();
    all.truncate(6);
    all
}

/// The kernel's own list; no program and no library is needed for it.
#[cfg(target_os = "linux")]
fn own() -> Vec<Ipv4Addr> {
    std::fs::read_to_string("/proc/net/fib_trie")
        .map(|t| from_trie(&t))
        .unwrap_or_default()
}

/// An address of this computer is a leaf (`|-- 10.0.0.5`) followed by `/32 host LOCAL`.
#[cfg(any(target_os = "linux", test))]
fn from_trie(text: &str) -> Vec<Ipv4Addr> {
    let mut leaf = None;
    let mut found = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if let Some(a) = line.strip_prefix("|-- ") {
            leaf = a.parse().ok();
        } else if line == "/32 host LOCAL"
            && let Some(a) = leaf
            && !found.contains(&a)
        {
            found.push(a);
        }
    }
    found
}

/// Windows answers the question for its own name with the addresses of all its adapters.
#[cfg(not(target_os = "linux"))]
fn own() -> Vec<Ipv4Addr> {
    use std::net::{IpAddr, ToSocketAddrs};
    let Ok(name) = std::env::var("COMPUTERNAME") else {
        return Vec::new();
    };
    (name.as_str(), 0)
        .to_socket_addrs()
        .map(|l| {
            l.filter_map(|a| match a.ip() {
                IpAddr::V4(a) => Some(a),
                IpAddr::V6(_) => None,
            })
            .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_near_addresses() {
        for a in [
            "10.1.2.3",
            "192.168.0.4",
            "172.20.0.1",
            "100.101.102.103",
            "127.0.0.1",
        ] {
            assert!(near(&a.parse().unwrap()), "{a}");
        }
        for a in [
            "8.8.8.8",
            "100.128.0.1",
            "100.63.0.1",
            "172.32.0.1",
            "0.0.0.0",
            "169.254.1.1",
        ] {
            assert!(!near(&a.parse().unwrap()), "{a}");
        }
    }

    #[test]
    fn reads_the_kernels_list() {
        let t = "Main:\n  +-- 0.0.0.0/0 3 0 5\n     |-- 0.0.0.0\n        /0 universe UNICAST\n           |-- 10.0.0.0\n              /24 link UNICAST\n           |-- 10.0.0.5\n              /32 host LOCAL\n           |-- 10.0.0.255\n              /32 link BROADCAST\nLocal:\n           |-- 10.0.0.5\n              /32 host LOCAL\n           |-- 127.0.0.1\n              /32 host LOCAL\n";
        let want: Vec<Ipv4Addr> = vec!["10.0.0.5".parse().unwrap(), "127.0.0.1".parse().unwrap()];
        assert_eq!(from_trie(t), want);
    }

    /// The machine that runs the tests has a network.
    #[test]
    fn finds_something_here() {
        assert!(!own().is_empty());
        assert!(addresses().len() <= 6);
    }
}
