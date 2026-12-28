//! Looking at a finished download (N-08, Q-15): its SHA-256, and a virus scan by the scanners this
//! computer has: Microsoft Defender on Windows, ClamAV where it is installed. We carry no scanner
//! or signatures of our own.

use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

#[derive(Debug, PartialEq, Eq)]
pub enum Scan {
    Clean,
    /// The name the scanner gives what it found.
    Found(String),
    /// Over the scanner's limits: it did not look at all of it.
    TooLarge,
    /// A scanner is there but could not finish.
    Failed,
}

/// Defender's own command-line tool: the newest version it keeps for itself, else the one that
/// came with Windows (Microsoft's documentation prefers them in this order).
fn defender() -> Option<PathBuf> {
    if !cfg!(windows) {
        return None;
    }
    let folder = |var: &str| std::env::var_os(var).map(PathBuf::from);
    let versions = folder("ProgramData")?.join(r"Microsoft\Windows Defender\Platform");
    // Folders like 4.18.25100.9008-0: compared by their numbers.
    let number = |p: &PathBuf| -> Vec<u32> {
        p.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .split(['.', '-'])
            .filter_map(|n| n.parse().ok())
            .collect()
    };
    let mut found: Vec<PathBuf> = std::fs::read_dir(versions)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .collect();
    found.sort_by_key(number);
    found
        .into_iter()
        .rev()
        .chain(folder("ProgramFiles").map(|p| p.join("Windows Defender")))
        .map(|dir| dir.join("MpCmdRun.exe"))
        .find(|p| p.is_file())
}

/// Defender answers 2 for a find and for an error alike: only a named threat is a find.
fn defender_verdict(code: Option<i32>, report: &str) -> Scan {
    let name = report.lines().find_map(|l| {
        let (key, value) = l.split_once(':')?;
        (key.trim() == "Threat" && !value.trim().is_empty()).then(|| value.trim().to_string())
    });
    match (code, name) {
        (_, Some(name)) => Scan::Found(name),
        (Some(0), None) => Scan::Clean,
        _ => Scan::Failed,
    }
}

/// The names of the scanners that look at downloads here.
pub fn names() -> Vec<&'static str> {
    let mut out = Vec::new();
    if defender().is_some() {
        out.push("Microsoft Defender");
    }
    if !clamav().is_empty() {
        out.push("ClamAV");
    }
    out
}

/// ClamAV's programs, the quicker one (with its background service) first.
fn clamav() -> Vec<PathBuf> {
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

/// ClamAV leaves out what is over its limits (100 MB a file) and still answers "OK". These are close
/// to the most it can do, and it says so when even they are not enough.
const CLAMSCAN_LIMITS: [&str; 4] = [
    "--alert-exceeds-max=yes",
    "--max-filesize=2000M",
    "--max-scansize=2000M",
    "--max-scantime=600000",
];
const OVER_THE_LIMITS: &str = "Heuristics.Limits.Exceeded";

/// Up to this size ClamAV's service is asked. Its limits are its own (100 MB unless changed), and it
/// does not tell when a file is over them.
const SERVICE_MAX: u64 = 95 * 1024 * 1024;

/// ClamAV's exit code and report, turned into an answer.
fn verdict(code: Option<i32>, report: &str) -> Scan {
    let mut names = report.lines().filter_map(|l| {
        let name = l.strip_suffix(" FOUND")?;
        name.rsplit_once(": ").map(|(_, n)| n)
    });
    let over = |n: &&str| n.starts_with(OVER_THE_LIMITS);
    match (code, names.clone().find(|n| !over(n))) {
        (Some(0), _) => Scan::Clean,
        // Its exit code for "over the limits" is 1 or 2.
        (_, None) if names.any(|n| over(&n)) => Scan::TooLarge,
        (Some(1), name) => Scan::Found(name.unwrap_or("something harmful").to_string()),
        _ => Scan::Failed,
    }
}

/// Files whose turn has not come, and what a shared `clamscan` said about some of them already.
static WAITING: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
static KNOWN: Mutex<Vec<(PathBuf, Scan)>> = Mutex::new(Vec::new());
/// The most files for one `clamscan`.
const TOGETHER: usize = 100;

fn hold<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// What every scanner here says, by its name. Slow: call off the UI thread. One scan at a time: each
/// `clamscan` takes about 1 GB of memory, and forty downloads at once filled a computer with 32. Those
/// that wait meanwhile are then looked at together.
pub fn scan(file: &Path) -> Vec<(&'static str, Scan)> {
    static ONE: Mutex<()> = Mutex::new(());
    hold(&WAITING).push(file.to_path_buf());
    let _turn = hold(&ONE);
    {
        let mut waiting = hold(&WAITING);
        if let Some(i) = waiting.iter().position(|f| f == file) {
            waiting.swap_remove(i);
        }
    }
    let known = {
        let mut known = hold(&KNOWN);
        let i = known.iter().position(|(f, _)| f == file);
        i.map(|i| known.swap_remove(i).1)
    };
    let mut out = Vec::new();
    // Deleted or moved while it waited: nothing to say about it.
    if !file.is_file() {
        return out;
    }
    if let Some(program) = defender() {
        let mut command = crate::files::system_command(&program);
        quiet(&mut command);
        // It only looks: what happens to the file is up to the person (and to Windows' own guard).
        command
            .args(["-Scan", "-ScanType", "3", "-DisableRemediation", "-File"])
            .arg(file);
        out.push((
            "Microsoft Defender",
            match command.output() {
                Ok(o) => defender_verdict(o.status.code(), &String::from_utf8_lossy(&o.stdout)),
                Err(_) => Scan::Failed,
            },
        ));
    }
    out.extend(
        known
            .or_else(|| scan_with_clamav(file))
            .map(|s| ("ClamAV", s)),
    );
    out
}

/// No black window flashes up for a console program.
pub(crate) fn quiet(command: &mut std::process::Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    let _ = command;
}

/// One line about a finished download, and whether it is harmful.
pub fn summary(results: &[(&'static str, Scan)], runs_code: bool) -> Option<(String, bool)> {
    const CAUTION: &str = "It can run programs: open it only if you trust where it came from.";
    let by = |wanted: &dyn Fn(&Scan) -> bool| {
        results
            .iter()
            .filter(|(_, s)| wanted(s))
            .map(|(n, _)| *n)
            .collect::<Vec<_>>()
            .join(" and ")
    };
    if let Some((who, Scan::Found(name))) =
        results.iter().find(|(_, s)| matches!(s, Scan::Found(_)))
    {
        return Some((format!("{who} found {name}. Don't open this file."), true));
    }
    let clean = by(&|s| *s == Scan::Clean);
    let text = match (clean.is_empty(), runs_code) {
        (false, true) => format!("Done. {clean} found nothing. {CAUTION}"),
        (false, false) => format!("Done. {clean} found nothing harmful."),
        (true, _) if !results.is_empty() => {
            let failed = by(&|s| *s == Scan::Failed);
            let caution = if runs_code { CAUTION } else { "" };
            if failed.is_empty() {
                let who = by(&|s| *s == Scan::TooLarge);
                format!("Done. Too large for {who} to scan fully. {caution}")
            } else {
                format!("Done. {failed} could not scan this file. {caution}")
            }
        }
        (true, true) => format!("Done. {CAUTION}"),
        (true, false) => return None,
    };
    Some((text.trim_end().to_string(), false))
}

/// The waiting files that can share this file's scan: their lines in the report can't be mistaken.
fn companions(file: &Path) -> Vec<PathBuf> {
    let plain = |f: &Path| {
        f.to_str()
            .is_some_and(|s| !s.contains(|c: char| c.is_control()))
    };
    if !plain(file) {
        return Vec::new();
    }
    let mut waiting = hold(&WAITING);
    let known = hold(&KNOWN);
    let mut out: Vec<PathBuf> = waiting
        .iter()
        .filter(|f| *f != file && plain(f) && f.is_file() && !known.iter().any(|(k, _)| k == *f))
        .take(TOGETHER)
        .cloned()
        .collect();
    out.sort();
    out.dedup();
    waiting.retain(|f| !out.contains(f));
    out
}

/// What a report about several files says of one; `None` when it says nothing clear.
fn one_of_many(file: &Path, report: &str) -> Option<Scan> {
    let start = format!("{}: ", file.to_str()?);
    let its: Vec<&str> = report
        .lines()
        .filter(|l| l.starts_with(&start) && (l.ends_with(" FOUND") || l[start.len()..] == *"OK"))
        .collect();
    let found = its.iter().any(|l| l.ends_with(" FOUND"));
    match (its.is_empty(), found) {
        (true, _) => None,
        (_, true) => Some(verdict(Some(1), &its.join("\n"))),
        _ => Some(Scan::Clean),
    }
}

/// Runs it to its end, behind everything else that wants the processor.
fn in_the_background(mut command: std::process::Command) -> std::io::Result<std::process::Output> {
    command
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW, as in `quiet`, and BELOW_NORMAL_PRIORITY_CLASS.
        command.creation_flags(0x0800_0000 | 0x0000_4000);
    }
    let child = command.spawn()?;
    #[cfg(unix)]
    // SAFETY: a plain call with a number; for a process that has ended it only returns an error.
    unsafe {
        libc::setpriority(libc::PRIO_PROCESS, child.id(), 10);
    }
    child.wait_with_output()
}

fn scan_with_clamav(file: &Path) -> Option<Scan> {
    let mut answer = None;
    let small = std::fs::metadata(file).is_ok_and(|m| m.len() <= SERVICE_MAX);
    for program in clamav() {
        let service = program.file_stem().is_some_and(|n| n == "clamdscan");
        if service && !small {
            continue;
        }
        let mut command = crate::files::system_command(&program);
        // The service runs as another user: it gets the file handed over.
        if service && cfg!(unix) {
            command.arg("--fdpass");
        }
        if !service {
            command.args(CLAMSCAN_LIMITS);
        }
        quiet(&mut command);
        let others = if service {
            Vec::new()
        } else {
            companions(file)
        };
        // As arguments, never through a shell; `--` ends the options.
        command
            .arg("--no-summary")
            .arg("--")
            .arg(file)
            .args(&others);
        let found = match in_the_background(command) {
            Ok(o) if others.is_empty() => {
                verdict(o.status.code(), &String::from_utf8_lossy(&o.stdout))
            }
            Ok(o) => {
                let report = String::from_utf8_lossy(&o.stdout);
                // One without a clear answer is not in the list: it is looked at alone when its turn comes.
                hold(&KNOWN).extend(
                    others
                        .into_iter()
                        .filter_map(|f| one_of_many(&f, &report).map(|s| (f, s))),
                );
                match one_of_many(file, &report) {
                    Some(s) => s,
                    None => return scan_with_clamav(file),
                }
            }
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
        // As clamscan 1.5.5 writes it for a file over its limits.
        let over = "a.zip: Heuristics.Limits.Exceeded.MaxFileSize FOUND\na.zip: Virus(es) detected ERROR\n";
        assert_eq!(verdict(Some(2), over), Scan::TooLarge);
        assert_eq!(verdict(Some(1), over), Scan::TooLarge);
        assert_eq!(
            verdict(Some(1), &format!("{over}a.zip: Eicar FOUND\n")),
            Scan::Found("Eicar".into())
        );
        assert_eq!(verdict(None, ""), Scan::Failed);
    }

    #[test]
    fn reads_a_report_about_several_files() {
        let report = "/d/a.zip: OK\n/d/b.exe: Win.Test.EICAR_HDB-1 FOUND\n/d/big.iso: Heuristics.Limits.Exceeded.MaxFileSize FOUND\n/d/c.txt: Can't open file ERROR\n/d/a.zip: OK: OK\n";
        let of = |f: &str| one_of_many(Path::new(f), report);
        assert_eq!(of("/d/a.zip"), Some(Scan::Clean));
        assert_eq!(
            of("/d/b.exe"),
            Some(Scan::Found("Win.Test.EICAR_HDB-1".into()))
        );
        assert_eq!(of("/d/big.iso"), Some(Scan::TooLarge));
        // Not clean, and not another file's answer: looked at alone.
        assert_eq!(of("/d/c.txt"), None);
        assert_eq!(of("/d/a"), None);
        assert_eq!(of("/d/none"), None);
    }

    #[test]
    fn reads_defender_reports() {
        let found = "Scan starting...\r\nScan finished.\r\nScanning C:\\a found 1 threats.\r\n\r\nThreat                  : Virus:DOS/EICAR_Test_File\r\nResources               : 1 total\r\n";
        assert_eq!(
            defender_verdict(Some(2), found),
            Scan::Found("Virus:DOS/EICAR_Test_File".into())
        );
        assert_eq!(
            defender_verdict(Some(0), "Scanning C:\\a found no threats.\r\n"),
            Scan::Clean
        );
        // The same code for "could not scan": never called a find, never called clean.
        assert_eq!(
            defender_verdict(Some(2), "CmdTool: Failed with hr = 0x80508023."),
            Scan::Failed
        );
    }

    #[test]
    fn says_what_was_found_and_by_whom() {
        let both = [
            ("Microsoft Defender", Scan::Clean),
            ("ClamAV", Scan::Found("X".into())),
        ];
        assert_eq!(
            summary(&both, true),
            Some(("ClamAV found X. Don't open this file.".into(), true))
        );
        let half = [
            ("Microsoft Defender", Scan::Failed),
            ("ClamAV", Scan::Clean),
        ];
        assert_eq!(
            summary(&half, false),
            Some(("Done. ClamAV found nothing harmful.".into(), false))
        );
        let (text, bad) = summary(&half[..1], false).unwrap();
        assert!(text.ends_with("Microsoft Defender could not scan this file.") && !bad);
        assert_eq!(summary(&[], false), None);
        let large = [("ClamAV", Scan::TooLarge)];
        assert_eq!(
            summary(&large, false),
            Some(("Done. Too large for ClamAV to scan fully.".into(), false))
        );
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
