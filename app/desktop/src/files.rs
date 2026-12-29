use std::path::PathBuf;
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Folder,
    File,
    Link,
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File {
    /// Exactly as on the disk, also if it is not UTF-8.
    pub path: PathBuf,
    pub kind: Kind,
    /// In bytes. 0 for folders.
    pub size: u64,
    /// Microseconds since 1970.
    pub modified: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Found {
    /// Best first.
    pub files: Vec<File>,
    /// There may be more than these.
    pub more: bool,
    /// The service is still looking at the disks for the first time, so files may be missing.
    pub incomplete: bool,
}

/// Why there is no answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    /// Not installed, or not running.
    Missing,
    Slow,
    /// It does not know what we ask.
    OtherVersion,
    /// It hung up, or what it says makes no sense.
    Broken,
    /// Nobody waits for this answer any more.
    GivenUp,
}

impl Failure {
    /// For the user.
    pub fn message(self) -> &'static str {
        match self {
            Self::Missing => "File search isn't running on this computer.",
            Self::Slow => "File search is taking too long. Try again in a moment.",
            Self::OtherVersion => "This version of file search doesn't work with this browser.",
            Self::Broken => "File search had a problem. Try again in a moment.",
            Self::GivenUp => "",
        }
    }
}

pub trait FileSearch: Send + Sync {
    /// Looks for `text` in the names of files. Takes a few seconds at most, whatever happens at
    /// the other end. `give_up` is asked again and again meanwhile.
    fn search(
        &self,
        text: &str,
        limit: usize,
        give_up: &dyn Fn() -> bool,
    ) -> Result<Found, Failure>;
}

/// Takes the place of the service in tests.
#[derive(Clone, Debug, Default)]
pub struct StandIn {
    pub files: Vec<File>,
    pub fails: Option<Failure>,
    pub takes: Duration,
}

impl FileSearch for StandIn {
    fn search(
        &self,
        text: &str,
        limit: usize,
        give_up: &dyn Fn() -> bool,
    ) -> Result<Found, Failure> {
        let start = std::time::Instant::now();
        while start.elapsed() < self.takes {
            if give_up() {
                return Err(Failure::GivenUp);
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        if let Some(failure) = self.fails {
            return Err(failure);
        }
        let text = text.to_lowercase();
        let fits = |file: &&File| {
            let name = file.path.file_name().unwrap_or_default();
            !text.is_empty() && name.to_string_lossy().to_lowercase().contains(&text)
        };
        let mut files: Vec<_> = self.files.iter().filter(fits).cloned().collect();
        let more = files.len() > limit;
        files.truncate(limit);
        Ok(Found {
            files,
            more,
            incomplete: false,
        })
    }
}
