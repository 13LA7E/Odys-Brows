//! Looking at a finished download (N-08): its SHA-256, and a virus scan by ClamAV when the person
//! has it installed. We carry no scanner or signatures of our own.

use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Debug, PartialEq, Eq)]
pub enum Scan {
    Clean,
    /// The name ClamAV gives what it found.
    Found(String),
    /// A scanner is there but could not finish.
    Failed,
}

/// The scanners installed, the quicker one (with its background service) first.
fn scanners() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    if cfg!(windows)
        && let Some(programs) = std::env::var_os("ProgramFiles")
    {
        dirs.push(PathBuf::from(programs).join("ClamAV"));
    }
    ["clamdscan", "clamscan"]
        .iter()
        .filter_map(|name| {
            let name = format!("{name}{}", std::env::consts::EXE_SUFFIX);
            dirs.iter()
                .map(|d| d.join(&name))
                // A relative entry in PATH could be the download folder itself.
                .find(|p| p.is_absolute() && p.is_file())
        })
        .collect()
}

/// ClamAV's exit code and report, turned into an answer.
fn verdict(code: Option<i32>, report: &str) -> Scan {
    match code {
        Some(0) => Scan::Clean,
        Some(1) => Scan::Found(
            report
                .lines()
                .find_map(|l| {
                    let name = l.strip_suffix(" FOUND")?;
                    name.rsplit_once(": ").map(|(_, n)| n.to_string())
                })
                .unwrap_or_else(|| "something harmful".to_string()),
        ),
        _ => Scan::Failed,
    }
}

/// None when no scanner is installed. Slow: call off the UI thread.
pub fn scan(file: &Path) -> Option<Scan> {
    let mut answer = None;
    for program in scanners() {
        let mut command = crate::files::system_command(&program);
        // The service runs as another user: it gets the file handed over.
        if program.file_stem().is_some_and(|n| n == "clamdscan") && cfg!(unix) {
            command.arg("--fdpass");
        }
        // As arguments, never through a shell; `--` ends the options.
        let out = command.arg("--no-summary").arg("--").arg(file).output();
        let found = match out {
            Ok(o) => verdict(o.status.code(), &String::from_utf8_lossy(&o.stdout)),
            Err(_) => Scan::Failed,
        };
        let done = found != Scan::Failed;
        answer = Some(found);
        if done {
            break;
        }
    }
    answer
}

pub fn sha256(file: &Path) -> std::io::Result<String> {
    let mut reader = std::fs::File::open(file)?;
    let mut hash = Sha256::new();
    let mut buffer = vec![0u8; 256 * 1024];
    loop {
        let n = reader.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        hash.update(&buffer[..n]);
    }
    Ok(hash.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// A finished download can be renamed into place a moment after it is reported.
pub fn wait_for(file: &Path) -> bool {
    for _ in 0..20 {
        if file.is_file() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_clamav_reports() {
        assert_eq!(verdict(Some(0), ""), Scan::Clean);
        assert_eq!(
            verdict(Some(1), "/tmp/a: b.exe: Win.Test.EICAR_HDB-1 FOUND\n"),
            Scan::Found("Win.Test.EICAR_HDB-1".into())
        );
        assert_eq!(verdict(Some(2), "ERROR"), Scan::Failed);
        assert_eq!(verdict(None, ""), Scan::Failed);
    }

    #[test]
    fn hashes_a_file() {
        let file = std::env::temp_dir().join(format!("hash-test-{}", std::process::id()));
        std::fs::write(&file, "abc").unwrap();
        assert_eq!(
            sha256(&file).unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        let _ = std::fs::remove_file(file);
    }
}
