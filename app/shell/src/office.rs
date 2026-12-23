//! Word to PDF and PDF to Word (Q-21, D-047), with the LibreOffice that is installed on this
//! computer. Nothing is sent anywhere. Without LibreOffice the browser says so.
//!
//! Each conversion runs with a profile folder of its own that is deleted afterwards: it doesn't
//! meet a LibreOffice that is open, and leaves no trace of the file's name (private windows).

use crate::{files, pdf_flow};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// A document this large takes a while, one that takes longer is stuck.
const PATIENCE: Duration = Duration::from_secs(180);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum To {
    Word,
    Pdf,
}

/// What a file can be turned into.
pub fn target(path: &Path) -> Option<To> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    match ext.as_str() {
        "pdf" => Some(To::Word),
        "docx" | "doc" | "odt" | "rtf" => Some(To::Pdf),
        _ => None,
    }
}

#[derive(Debug, PartialEq)]
pub enum Trouble {
    /// No LibreOffice on this computer.
    Missing,
    Failed(String),
}

fn failed(text: impl Into<String>) -> Trouble {
    Trouble::Failed(text.into())
}

/// LibreOffice's program for conversions.
fn program() -> Option<PathBuf> {
    let mut found: Vec<PathBuf> = Vec::new();
    if cfg!(windows) {
        for var in ["ProgramFiles", "ProgramW6432", "ProgramFiles(x86)"] {
            if let Some(dir) = std::env::var_os(var) {
                // The one for the console: it waits until the work is done.
                found.push(PathBuf::from(dir).join(r"LibreOffice\program\soffice.com"));
            }
        }
    } else {
        for dir in std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()) {
            found.push(dir.join("soffice"));
            found.push(dir.join("libreoffice"));
        }
        found.push("/usr/lib/libreoffice/program/soffice".into());
        found.push("/opt/libreoffice/program/soffice".into());
    }
    // A relative entry in PATH could be the download folder itself.
    found.into_iter().find(|p| p.is_absolute() && p.is_file())
}

/// A folder for one conversion, gone when it is over.
struct Workshop(PathBuf);

impl Workshop {
    fn new(base: &Path) -> std::io::Result<Self> {
        use std::sync::atomic::{AtomicU32, Ordering};
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = base.join(format!("office-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&dir)?;
        Ok(Self(dir))
    }
}

/// What a browser that ended in the middle of a conversion left behind.
fn clear_old(base: &Path) {
    const DAY: Duration = Duration::from_secs(24 * 3600);
    for e in std::fs::read_dir(base).into_iter().flatten().flatten() {
        let old = e
            .metadata()
            .and_then(|m| m.modified())
            .is_ok_and(|t| t.elapsed().is_ok_and(|t| t > DAY));
        if old && e.file_name().to_string_lossy().starts_with("office-") {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
}

impl Drop for Workshop {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// One run of LibreOffice: `input` becomes `<name>.<ext of filter>` in the workshop's `out`.
fn convert(
    program: &Path,
    shop: &Workshop,
    input: &Path,
    import: Option<&str>,
    to: &str,
) -> Result<PathBuf, Trouble> {
    let profile = reqwest::Url::from_file_path(shop.0.join("profile"))
        .map_err(|()| failed("The folder for the work can't be used."))?;
    let out = shop.0.join("out");
    std::fs::create_dir_all(&out).map_err(|e| failed(e.to_string()))?;
    let mut command = files::system_command(program);
    crate::scan::quiet(&mut command);
    command
        .arg(format!("-env:UserInstallation={profile}"))
        .args(["--headless", "--norestore", "--nolockcheck"]);
    if let Some(filter) = import {
        command.arg(format!("--infilter={filter}"));
    }
    // As arguments, never through a shell. `input` is absolute, so it can't look like an option.
    command
        .args(["--convert-to", to, "--outdir"])
        .arg(&out)
        .arg(input)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    let mut child = command
        .spawn()
        .map_err(|e| failed(format!("LibreOffice did not start: {e}")))?;
    let end = Instant::now() + PATIENCE;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if Instant::now() < end => std::thread::sleep(Duration::from_millis(50)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(failed("This took too long and was stopped."));
            }
        }
    }
    let ext = to.split(':').next().unwrap_or(to);
    let made = out
        .join(input.file_stem().unwrap_or_default())
        .with_extension(ext);
    // LibreOffice says "0" for some failures too: the file is what counts.
    match std::fs::metadata(&made) {
        Ok(m) if m.len() > 0 => Ok(made),
        _ => Err(failed(
            "LibreOffice could not read this file. It may be damaged or need a password.",
        )),
    }
}

/// The new file and what to say about it. Slow: call off the UI thread. `scratch` is a folder of
/// ours, `fallback` where the new file goes when the old one's folder can't be written.
pub fn turn(path: &Path, scratch: &Path, fallback: &Path) -> Result<(PathBuf, String), Trouble> {
    let to = target(path).ok_or_else(|| failed("Only PDF and Word files can be converted."))?;
    let path = std::path::absolute(path).map_err(|e| failed(e.to_string()))?;
    if !path.is_file() {
        return Err(failed("The file is not there any more."));
    }
    let program = program().ok_or(Trouble::Missing)?;
    let shop = Workshop::new(scratch).map_err(|e| failed(e.to_string()))?;
    // A copy with a plain name: the name in the workshop can't trip anything up, and a file that
    // is open in another program is not locked.
    let ext = path.extension().unwrap_or_default().to_ascii_lowercase();
    let copy = shop.0.join("file").with_extension(ext);
    std::fs::copy(&path, &copy).map_err(|e| failed(e.to_string()))?;
    let mut note = "";
    clear_old(scratch);
    let made = match to {
        To::Pdf => convert(&program, &shop, &copy, None, "pdf")?,
        To::Word => {
            let drawing = convert(&program, &shop, &copy, Some("draw_pdf_import"), "fodg")?;
            let drawing = std::fs::read(&drawing).map_err(|e| failed(e.to_string()))?;
            let flow = pdf_flow::flow(&String::from_utf8_lossy(&drawing));
            if flow.words == 0 && flow.scanned == 0 && !flow.document.contains("<draw:image>") {
                return Err(failed("There is no text or picture in this PDF."));
            }
            note = " Look it over: tables and forms can shift.";
            if flow.left_out {
                note = " Charts, and text up the side of a page, were left out.";
            }
            if flow.scanned > 0 {
                note = " Its scanned pages are pictures: their text can't be edited.";
            }
            let text = shop.0.join("file.fodt");
            std::fs::write(&text, flow.document).map_err(|e| failed(e.to_string()))?;
            convert(&program, &shop, &text, None, "docx")?
        }
    };
    let name = path
        .with_extension(made.extension().unwrap_or_default())
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let beside = path.parent().unwrap_or(fallback);
    for dir in [beside, fallback] {
        let new = segdl::unique_path(dir, &name);
        if std::fs::copy(&made, &new).is_ok() {
            let name = new.file_name().unwrap_or_default().to_string_lossy();
            return Ok((new.clone(), format!("Saved as {name}.{note}")));
        }
    }
    Err(failed("The new file could not be saved."))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_what_becomes_what() {
        assert_eq!(target(Path::new("/a/b.PDF")), Some(To::Word));
        assert_eq!(target(Path::new("/a/b.docx")), Some(To::Pdf));
        assert_eq!(target(Path::new("/a/b.txt")), None);
        assert_eq!(target(Path::new("/a/pdf")), None);
    }

    /// Needs LibreOffice, which the build machines don't have: there it only says so.
    #[test]
    fn there_and_back() {
        let dir = std::env::temp_dir().join(format!("office-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let rtf = dir.join("a letter & more.rtf");
        std::fs::write(
            &rtf,
            r"{\rtf1\ansi Dear reader, this is a short letter.\par}",
        )
        .unwrap();
        let pdf = turn(&rtf, &dir, &dir);
        if program().is_none() {
            assert_eq!(pdf, Err(Trouble::Missing));
        } else {
            let (pdf, _) = pdf.unwrap();
            assert_eq!(pdf, dir.join("a letter & more.pdf"));
            let (word, said) = turn(&pdf, &dir, &dir).unwrap();
            assert_eq!(
                said,
                "Saved as a letter & more.docx. Look it over: tables and forms can shift."
            );
            let text = crate::attachments::extract("a.docx", &std::fs::read(word).unwrap())
                .unwrap()
                .text;
            assert!(text.contains("this is a short letter"), "{text}");
            // An existing file is never written over.
            let (again, _) = turn(&pdf, &dir, &dir).unwrap();
            assert_ne!(again, dir.join("a letter & more.docx"));
            std::fs::write(&rtf, "").unwrap();
            // Nothing is left behind.
            assert!(
                !std::fs::read_dir(&dir)
                    .unwrap()
                    .flatten()
                    .any(|e| e.path().is_dir())
            );
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    /// By hand, to look at the result: `CONVERT="a.pdf:b.docx" cargo test -p shell -- --ignored by_hand`.
    #[test]
    #[ignore]
    fn by_hand() {
        for file in std::env::split_paths(&std::env::var_os("CONVERT").unwrap_or_default()) {
            let start = Instant::now();
            let dir = std::env::temp_dir();
            println!(
                "{} {:?} {:?}",
                file.display(),
                turn(&file, &dir, &dir),
                start.elapsed()
            );
        }
    }
}
