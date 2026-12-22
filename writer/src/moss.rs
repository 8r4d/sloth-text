//! Moss: a few words for a project, written from the start screen without
//! opening it. Each lot goes into the project's Moss document (in Notes,
//! made the first time) under a heading with the date and time, as Mobile
//! Notes' New Entry does on the web. The window is in moss_ui.rs.

use std::io;
use std::path::Path;

use chrono::NaiveDateTime;

use crate::project::{Project, read_text};
use crate::stats::Stats;

/// An entry's heading: "## Tue 22 Dec, 9:41 AM".
pub fn heading(at: NaiveDateTime) -> String {
    format!("## {}", at.format("%a %-d %b, %-I:%M %p"))
}

/// `entry` added to the end of `old`, under its heading.
pub fn add_entry(old: &str, at: NaiveDateTime, entry: &str) -> String {
    let body = format!("{}\n\n{}\n", heading(at), entry.trim());
    let old = old.trim_end();
    if old.is_empty() { body } else { format!("{old}\n\n{body}") }
}

/// Add `entry` to the project's Moss, making it if need be, and the
/// `seconds` it took to the project's writing time (for the Writing Log).
/// Returns Moss's id.
pub fn add(root: &Path, at: NaiveDateTime, entry: &str, seconds: u32) -> io::Result<String> {
    let mut project = Project::open(root)?;
    let id = project.make_moss()?;
    let path = project.file_path(&id).ok_or_else(|| io::Error::other("Moss has no file"))?;
    let old = match read_text(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e),
    };
    sloth_core::document::write_atomically(&path, add_entry(&old, at, entry).as_bytes())?;
    if seconds > 0 {
        let mut log = Stats::load(root);
        log.add_seconds(at.date(), seconds);
        log.save(root)?;
    }
    Ok(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(s: &str) -> NaiveDateTime {
        NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M").unwrap()
    }

    #[test]
    fn entries_go_at_the_end_under_the_date_and_time() {
        let first = add_entry("", at("2026-12-22 09:41"), "  The ferry, but at night.\n");
        assert_eq!(first, "## Tue 22 Dec, 9:41 AM\n\nThe ferry, but at night.\n");
        let both = add_entry(&first, at("2026-12-22 21:05"), "Mara lies about the letter.");
        assert_eq!(both, "## Tue 22 Dec, 9:41 AM\n\nThe ferry, but at night.\n\n## Tue 22 Dec, 9:05 PM\n\nMara lies about the letter.\n");
    }

    #[test]
    fn moss_is_made_in_notes_the_first_time_then_found() {
        let dir = std::env::temp_dir().join(format!("sloth-writer-moss-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        Project::create(&dir, "Harbour Lights").unwrap();
        let id = add(&dir, at("2026-12-22 09:41"), "A lighthouse keeper's daughter.", 90).unwrap();
        assert_eq!(add(&dir, at("2026-12-22 10:00"), "She keeps a log too.", 30).unwrap(), id, "the same Moss");
        let project = Project::open(&dir).unwrap();
        assert_eq!(project.role_of(&id), Some(crate::project::Role::Notes));
        assert_eq!(project.node(&id).unwrap().title, "Moss");
        let text = read_text(&project.file_path(&id).unwrap()).unwrap();
        assert!(text.contains("A lighthouse keeper's daughter.") && text.ends_with("She keeps a log too.\n"), "{text}");
        assert_eq!(Stats::load(&dir).minutes(at("2026-12-22 00:00").date()), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
