//! The browser and the desktop it runs on (D-056): searching the files of this computer with
//! `star-index`, what other programs of the same user may ask the browser (`Door`), and the look
//! that all apps share (`SharedLook`). Linux only; elsewhere `file_search` gives nothing, and the
//! browser hides everything that has to do with it.
//!
//! What is typed here goes to the local service only, and results go to our own UI only.

#[cfg(target_os = "linux")]
mod browser;
#[cfg(target_os = "linux")]
mod door;
mod files;
mod latest;
#[cfg(target_os = "linux")]
mod location;
#[cfg(target_os = "linux")]
mod star_index;
#[cfg(target_os = "linux")]
mod star_settings;
#[cfg(target_os = "linux")]
mod varlink;

#[cfg(target_os = "linux")]
pub use browser::{Allowed, Browser, Downloaded, OpenTab, Visited};
#[cfg(target_os = "linux")]
pub use door::{Door, socket_path};
pub use files::{Failure, File, FileSearch, Found, Kind, StandIn};
pub use latest::Latest;
#[cfg(target_os = "linux")]
pub use location::{Locator, Position};
#[cfg(target_os = "linux")]
pub use star_index::StarIndex;
#[cfg(target_os = "linux")]
pub use star_settings::{Look, SharedLook, learn, shared_settings};

use std::sync::Arc;

/// The file search of this computer. `None` where there can not be one.
pub fn file_search() -> Option<Arc<dyn FileSearch>> {
    #[cfg(target_os = "linux")]
    return Some(Arc::new(StarIndex::default()));
    #[cfg(not(target_os = "linux"))]
    None
}
