//! Handing a downloaded file to the system: open it, or show it in the file manager. Paths are
//! passed as arguments, never through a shell, so `&`, `;` or `$` in a file name starts nothing
//! else (AUDIT-12).

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;

/// File types that run code, or install it, when opened. These are never opened from the
/// Downloads list (EDGE_CASES §4 external programs): the user can use Show in folder instead.
pub fn is_executable_name(path: &Path) -> bool {
    const RISKY: &[&str] = &[
        "exe",
        "com",
        "bat",
        "cmd",
        "msi",
        "scr",
        "pif",
        "lnk",
        "vbs",
        "vbe",
        "js",
        "jse",
        "wsf",
        "wsh",
        "ps1",
        "psm1",
        "reg",
        "hta",
        "cpl",
        "jar",
        "sh",
        "desktop",
        "appimage",
        "run",
        "dll",
        "msc",
        "gadget",
        "deb",
        "rpm",
        "flatpak",
        "flatpakref",
        "flatpakrepo",
        "snap",
    ];
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| RISKY.contains(&e.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

/// Linux goes by content when a name has no extension, so a script or a program can hide there.
fn is_program_without_extension(path: &Path) -> bool {
    use std::io::Read;
    if cfg!(windows) || path.extension().is_some() || !path.is_file() {
        return false;
    }
    let mut start = [0u8; 4];
    let n = std::fs::File::open(path)
        .and_then(|mut f| f.read(&mut start))
        .unwrap_or(0);
    start[..n].starts_with(b"#!") || start[..n].starts_with(b"\x7fELF")
}

/// A file that runs or installs something when opened.
pub fn runs_code(path: &Path) -> bool {
    is_executable_name(path) || is_program_without_extension(path)
}

/// Scripts that `is_executable_name` lets through, because Downloads opens them in an editor.
const SCRIPTS: &[&str] = &[
    "py", "pyw", "pyc", "pl", "rb", "php", "lua", "tcl", "awk", "bash", "zsh", "fish", "ksh", "csh",
];

/// Whether opening this might run something: by its name, by the name of what a link leads to, or
/// by what is in it. Only for ordinary files, since it reads the first bytes.
pub fn may_run(path: &Path) -> bool {
    use std::io::Read;
    let by_name = |path: &Path| {
        let ending = path.extension().and_then(|e| e.to_str());
        is_executable_name(path)
            || ending.is_some_and(|e| SCRIPTS.contains(&e.to_ascii_lowercase().as_str()))
    };
    let mut start = Vec::new();
    // What can not be read can not be opened either; the system says so then.
    if let Ok(file) = std::fs::File::open(path) {
        let _ = file.take(4).read_to_end(&mut start);
    }
    by_name(path)
        || path.canonicalize().is_ok_and(|real| by_name(&real))
        || [&b"#!"[..], b"\x7fELF", b"MZ"]
            .iter()
            .any(|s| start.starts_with(s))
}

/// The program and argument used to open a file.
pub fn open_command(path: &Path) -> (&'static str, OsString) {
    if cfg!(windows) {
        ("explorer.exe", path.as_os_str().to_owned())
    } else {
        ("xdg-open", path.as_os_str().to_owned())
    }
}

/// A program of the system. From an AppImage, our own library and program folders are taken out of
/// its search paths: the program started must use the system's.
pub fn system_command(program: impl AsRef<std::ffi::OsStr>) -> Command {
    let mut command = Command::new(program);
    if cfg!(target_os = "linux")
        && let Some(app_dir) = std::env::var_os("APPDIR").map(PathBuf::from)
        && std::env::current_exe().is_ok_and(|exe| exe.starts_with(&app_dir))
    {
        for name in ["PATH", "LD_LIBRARY_PATH"] {
            let Some(value) = std::env::var_os(name) else {
                continue;
            };
            match std::env::join_paths(outside_of(&value, &app_dir)) {
                Ok(rest) if !rest.is_empty() => command.env(name, rest),
                _ => command.env_remove(name),
            };
        }
    }
    command
}

fn outside_of(list: &std::ffi::OsStr, dir: &Path) -> Vec<PathBuf> {
    std::env::split_paths(list)
        .filter(|p| !p.as_os_str().is_empty() && !p.starts_with(dir))
        .collect()
}

/// Starts `command` and collects its exit status later, so no dead process is left behind.
fn start(mut command: Command) -> Result<(), String> {
    let mut child = command.spawn().map_err(|e| e.to_string())?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

/// Open a downloaded file with the default associated application (EDGE_CASES §5).
pub fn open_file(path: &Path) -> Result<(), String> {
    if !path.exists() {
        return Err("File does not exist".into());
    }
    if runs_code(path) {
        return Err("Programs aren't opened from Downloads. Use Show in folder instead.".into());
    }
    open_with_system(path)
}

/// Whatever it is: the caller has asked the user where that is needed.
pub fn open_with_system(path: &Path) -> Result<(), String> {
    let (program, arg) = open_command(path);
    let mut command = system_command(program);
    command.arg(arg);
    start(command)
}

/// Reveal a downloaded file in the system file manager (EDGE_CASES §5).
pub fn show_in_folder(path: &Path) -> Result<(), String> {
    if !path.exists() {
        return Err("File does not exist".into());
    }
    reveal(path)
}

/// The same, also for a link that leads nowhere.
pub fn reveal(path: &Path) -> Result<(), String> {
    if cfg!(windows) {
        let mut command = Command::new("explorer");
        command.arg(format!("/select,{}", path.display()));
        return start(command);
    }
    // Ask the file manager to open the folder with the file selected. Where none answers, the
    // folder alone is opened. Off this thread: starting a file manager takes a moment.
    let path = path.to_owned();
    std::thread::spawn(move || {
        let selected = system_command("dbus-send")
            .args([
                "--session",
                "--print-reply",
                "--dest=org.freedesktop.FileManager1",
                "/org/freedesktop/FileManager1",
                "org.freedesktop.FileManager1.ShowItems",
            ])
            .arg(format!("array:string:{}", file_uri(&path)))
            .arg("string:")
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|s| s.success());
        if !selected {
            let parent = path.parent().unwrap_or(&path);
            if let Err(e) = system_command("xdg-open").arg(parent).status() {
                eprintln!("Couldn't open {}: {e}", parent.display());
            }
        }
    });
    Ok(())
}

/// `file://` address of an absolute path. Everything unusual is percent-encoded, commas included:
/// `dbus-send` splits its list at them.
fn file_uri(path: &Path) -> String {
    let mut uri = String::from("file://");
    for &b in path.as_os_str().as_encoded_bytes() {
        if b.is_ascii_alphanumeric() || b"-._~/".contains(&b) {
            uri.push(char::from(b));
        } else {
            uri.push_str(&format!("%{b:02X}"));
        }
    }
    uri
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filename_with_ampersand_is_one_argument_and_programs_are_refused() {
        let p = Path::new("C:\\Downloads\\a&calc.exe&.txt");
        let (program, arg) = open_command(p);
        assert!(program == "explorer.exe" || program == "xdg-open");
        assert_eq!(arg, p.as_os_str());
        assert!(!is_executable_name(p));
        assert!(is_executable_name(Path::new("setup.EXE")));
        assert!(is_executable_name(Path::new("run.bat")));
        assert!(is_executable_name(Path::new("tool.deb")));
    }

    #[test]
    fn file_addresses_encode_what_would_change_their_meaning() {
        assert_eq!(
            file_uri(Path::new("/home/u/a, b#1?é.txt")),
            "file:///home/u/a%2C%20b%231%3F%C3%A9.txt"
        );
    }

    #[test]
    #[cfg(unix)]
    fn a_script_without_an_extension_counts_as_a_program() {
        let dir = std::env::temp_dir().join(format!("files-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for (name, text, program) in [
            ("script", "#!/bin/sh\necho hi\n", true),
            ("binary", "\x7fELF\x02\x01", true),
            ("notes", "just text", false),
            ("empty", "", false),
            ("script.txt", "#!/bin/sh\n", false),
        ] {
            let path = dir.join(name);
            std::fs::write(&path, text).unwrap();
            assert_eq!(is_program_without_extension(&path), program, "{name}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    #[cfg(unix)]
    fn appimage_folders_are_left_out_of_search_paths() {
        let list = OsString::from("/tmp/.mount_x/usr/lib:/usr/lib::/opt/lib");
        assert_eq!(
            outside_of(&list, Path::new("/tmp/.mount_x")),
            [PathBuf::from("/usr/lib"), PathBuf::from("/opt/lib")]
        );
    }
}
