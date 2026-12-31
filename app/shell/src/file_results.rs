//! Files of this computer in the Helm (S-02): what is typed after a colon goes to the desktop's
//! file search and nowhere else. The UI gets names to show and a number for each; paths stay here,
//! so a name that is not UTF-8, or that is written to deceive, still opens the right file.

use crate::bridge::{self, ToUi};
use crate::{Shell, files, on_shell, to_ui};
use desktop::{Failure, File, Found, Kind, Latest};
use std::path::{Path, PathBuf};

/// More would not fit above the Helm; typing on finds the rest.
const SHOWN: usize = 8;

#[derive(Debug, Default)]
pub struct FileResults {
    search: Option<Latest>,
    /// The number of the list on screen, and its files.
    list: u64,
    files: Vec<File>,
    /// A program that waits for the user's yes.
    asked: Option<(u64, PathBuf)>,
}

impl FileResults {
    /// The file of a row, unless another list has taken its place meanwhile.
    fn chosen(&self, list: u64, row: usize) -> Option<File> {
        (list == self.list)
            .then(|| self.files.get(row).cloned())
            .flatten()
    }
}

impl Shell {
    pub(crate) fn search_files(&mut self, query: String) {
        if self.is_private {
            return note(query, "File search is off in private windows.");
        }
        if self.found.search.is_none() {
            let answer = |query, found| on_shell(move |s| s.show_files(query, found));
            self.found.search =
                desktop::file_search().and_then(|search| Latest::new(search, answer).ok());
        }
        match &self.found.search {
            Some(search) => search.ask(query, SHOWN),
            None => note(query, Failure::Missing.message()),
        }
    }

    fn show_files(&mut self, query: String, found: Result<Found, Failure>) {
        self.found.list += 1;
        self.found.files.clear();
        let found = match found {
            Ok(found) => found,
            Err(failure) => return note(query, failure.message()),
        };
        let home = std::env::var_os("HOME").map(PathBuf::from);
        let items = found
            .files
            .iter()
            .map(|file| described(file, home.as_deref()));
        to_ui(ToUi::FilesFound {
            query,
            list: self.found.list,
            items: items.collect(),
            note: match (found.incomplete, found.files.is_empty(), found.more) {
                (true, ..) => "Still looking through your disks, so files may be missing.",
                (_, true, _) => "No files found.",
                (.., true) => "There are more. Type on to narrow it down.",
                _ => "",
            }
            .into(),
        });
        self.found.files = found.files;
    }

    /// Opens a row, or shows it in the file manager. Looking at the file can take long (a network
    /// disk), so it happens on a thread of its own.
    pub(crate) fn open_found(&mut self, list: u64, row: usize, folder: bool) {
        let Some(file) = self.found.chosen(list, row) else {
            return;
        };
        if file
            .path
            .to_str()
            .is_some_and(|p| self.downloads.infected(p))
            && !folder
        {
            return problem("Not opened: this file is known to be harmful.".into());
        }
        std::thread::spawn(move || match look(&file.path, folder) {
            Look::Gone => problem(format!("“{}” isn't there any more.", name(&file.path))),
            Look::Show => report(files::reveal(&file.path)),
            Look::Open => report(files::open_with_system(&file.path)),
            Look::Ask => on_shell(move |s| s.ask_to_run(file.path)),
        });
    }

    fn ask_to_run(&mut self, path: PathBuf) {
        self.agent_next += 1;
        let request = self.agent_next;
        to_ui(ToUi::RunFile {
            request,
            name: name(&path),
            folder: shown_folder(
                &path,
                std::env::var_os("HOME").map(PathBuf::from).as_deref(),
            ),
        });
        self.found.asked = Some((request, path));
    }

    pub(crate) fn answer_run_file(&mut self, request: u64, action: &str) {
        let Some((_, path)) = self.found.asked.take_if(|(asked, _)| *asked == request) else {
            return;
        };
        match action {
            "open" => report(files::open_with_system(&path)),
            "folder" => report(files::reveal(&path)),
            _ => {}
        }
    }
}

enum Look {
    Gone,
    Open,
    Ask,
    /// Shown in the file manager.
    Show,
}

fn look(path: &Path, folder: bool) -> Look {
    if path.symlink_metadata().is_err() {
        return Look::Gone;
    }
    // Follows links. One that leads nowhere can only be shown.
    let Ok(meta) = path.metadata() else {
        return Look::Show;
    };
    // Reading from a pipe or a device would wait, or do something.
    if folder || !(meta.is_dir() || meta.is_file()) {
        Look::Show
    } else if meta.is_file() && files::may_run(path) {
        Look::Ask
    } else {
        Look::Open
    }
}

fn note(query: String, note: &str) {
    to_ui(ToUi::FilesFound {
        query,
        list: 0,
        items: Vec::new(),
        note: note.into(),
    });
}

fn report(done: Result<(), String>) {
    if let Err(e) = done {
        problem(format!("It could not be opened: {e}"));
    }
}

fn problem(message: String) {
    to_ui(ToUi::VaultError { message });
}

fn described(file: &File, home: Option<&Path>) -> bridge::FoundFile {
    bridge::FoundFile {
        name: name(&file.path),
        folder: shown_folder(&file.path, home),
        kind: match file.kind {
            Kind::Folder => "Folder",
            Kind::File => "",
            Kind::Link => "Link",
            Kind::Other => "Device",
        }
        .into(),
    }
}

fn name(path: &Path) -> String {
    honest(
        &path
            .file_name()
            .unwrap_or(path.as_os_str())
            .to_string_lossy(),
    )
}

fn shown_folder(path: &Path, home: Option<&Path>) -> String {
    let folder = path.parent().unwrap_or(path);
    let shown = match home.and_then(|home| folder.strip_prefix(home).ok()) {
        Some(rest) if rest.as_os_str().is_empty() => "~".into(),
        Some(rest) => format!("~/{}", rest.to_string_lossy()),
        None => folder.to_string_lossy().into_owned(),
    };
    honest(&shown)
}

/// A name as it is, with everything visible: a line break or a change of the writing direction
/// could make "photo.exe" look like something else.
fn honest(text: &str) -> String {
    let hidden = |c: char| {
        c.is_control()
            || matches!(c, '\u{61c}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}')
    };
    text.chars()
        .map(|c| if hidden(c) { '\u{fffd}' } else { c })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_hide_nothing() {
        assert_eq!(honest("Übung 1 – 日本.pdf"), "Übung 1 – 日本.pdf");
        assert_eq!(honest("photo\u{202e}gpj.exe"), "photo\u{fffd}gpj.exe");
        assert_eq!(honest("a\nb\u{200b}c"), "a\u{fffd}b\u{fffd}c");
        let home = Some(Path::new("/home/a"));
        for (path, folder) in [
            ("/home/a/x", "~"),
            ("/home/a/Documents/x", "~/Documents"),
            ("/home/ab/x", "/home/ab"),
            ("/x", "/"),
        ] {
            assert_eq!(shown_folder(Path::new(path), home), folder);
        }
    }

    #[test]
    fn a_row_of_an_older_list_is_not_opened() {
        let file = |path: &str| File {
            path: path.into(),
            kind: Kind::File,
            size: 0,
            modified: 0,
        };
        let results = FileResults {
            list: 7,
            files: vec![file("/a"), file("/b")],
            ..FileResults::default()
        };
        assert_eq!(results.chosen(7, 1), Some(file("/b")));
        assert_eq!(results.chosen(6, 1), None);
        assert_eq!(results.chosen(7, 2), None);
    }

    #[cfg(unix)]
    #[test]
    fn programs_ask_and_pipes_are_only_shown() {
        use std::fs;
        use std::os::unix::fs::symlink;
        let dir = std::env::temp_dir().join(format!("constellations-look-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let file = |name: &str, content: &[u8]| {
            fs::write(dir.join(name), content).unwrap();
            dir.join(name)
        };
        let is = |path: &Path, folder| match look(path, folder) {
            Look::Gone => "gone",
            Look::Open => "open",
            Look::Ask => "ask",
            Look::Show => "show",
        };
        let notes = file("notes.txt", b"hello");
        assert_eq!(is(&notes, false), "open");
        assert_eq!(is(&notes, true), "show");
        assert_eq!(is(&dir, false), "open");
        for (name, content) in [
            ("run.sh", &b"echo"[..]),
            ("tool.PY", b"print()"),
            ("App.desktop", b""),
            // The name says one thing, the content another.
            ("report.pdf", b"\x7fELF..."),
            ("readme.txt", b"#!/bin/sh"),
            ("setup", b"MZ.."),
        ] {
            let path = file(name, content);
            assert_eq!(is(&path, false), "ask", "{name}");
            let link = dir.join(format!("{name} link.txt"));
            symlink(&path, &link).unwrap();
            assert_eq!(is(&link, false), "ask", "a link to {name}");
        }
        let nowhere = dir.join("nowhere");
        symlink("/no/such/file", &nowhere).unwrap();
        assert_eq!(is(&nowhere, false), "show");
        assert_eq!(is(&dir.join("deleted"), false), "gone");
        // Opening a pipe would wait for ever.
        let pipe = dir.join("pipe");
        let made = std::process::Command::new("mkfifo").arg(&pipe).status();
        assert!(made.unwrap().success());
        assert_eq!(is(&pipe, false), "show");
        fs::remove_dir_all(&dir).unwrap();
    }
}
