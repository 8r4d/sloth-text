//! Slow Pages: a few unhurried words every day, into a journal project of
//! their own. Until today's words reach the goal (150 to begin with), a
//! tile on the start screen asks for them; writing in its popup adds them
//! to the month's document, under today's date.
//!
//! The project keeps a folder per year in the Manuscript and a document
//! per month in it, each day a `##` heading:
//!
//! ```markdown
//! ## Tuesday, 1 December
//! The river was high this morning.
//! ```
//!
//! This is the project side; slow_pages_ui.rs is the tile and the popup.

use std::io;
use std::path::Path;

use chrono::{Datelike, NaiveDate};

use crate::project::{Kind, Place, Project, Role};
use crate::stats::Stats;

/// The project's title, when Writer makes it.
pub const TITLE: &str = "Slow Pages";

/// The daily goal to begin with.
pub const DEFAULT_GOAL: u32 = 150;

/// The year's folder: "2026".
pub fn year_title(date: NaiveDate) -> String {
    date.year().to_string()
}

/// The month's document: "December".
pub fn month_title(date: NaiveDate) -> String {
    date.format("%B").to_string()
}

/// A day's heading: "## Tuesday, 1 December".
pub fn day_heading(date: NaiveDate) -> String {
    format!("## {}", date.format("%A, %-d %B"))
}

/// Where a day's section is in a month's text: from its heading's line to
/// the next heading (of any level), or the end.
fn day_section(text: &str, date: NaiveDate) -> Option<std::ops::Range<usize>> {
    let heading = day_heading(date);
    let mut start = None;
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        let trimmed = line.trim_end();
        match start {
            None if trimmed == heading => start = Some(at),
            Some(s) if trimmed.starts_with('#') => return Some(s..at),
            _ => {}
        }
        at += line.len();
    }
    start.map(|s| s..text.len())
}

/// The words written under a day's heading (not counting the heading).
pub fn day_words(text: &str, date: NaiveDate) -> usize {
    let Some(range) = day_section(text, date) else { return 0 };
    let section = &text[range];
    let body = section.split_once('\n').map_or("", |(_, rest)| rest);
    crate::app::inspector::count_words(body)
}

/// The month's text with `entry` added to the day: at the end of its
/// section if it has one already, or under a new heading in date order
/// (at the end, unless a later day's already there: an entry written on
/// the web can come in after the days since).
pub fn add_entry(text: &str, date: NaiveDate, entry: &str) -> String {
    let entry = entry.trim();
    if entry.is_empty() {
        return text.to_owned();
    }
    match day_section(text, date) {
        Some(range) => {
            let before = text[..range.end].trim_end();
            let after = text[range.end..].trim_start_matches('\n');
            let rest = if after.is_empty() { String::new() } else { format!("\n{after}") };
            format!("{before}\n\n{entry}\n{rest}")
        }
        None => {
            let later = date.iter_days().skip(1).take_while(|d| d.month() == date.month()).find_map(|d| day_section(text, d));
            if let Some(next) = later {
                let before = text[..next.start].trim_end();
                let gap = if before.is_empty() { "" } else { "\n\n" };
                return format!("{before}{gap}{}\n{entry}\n\n{}", day_heading(date), &text[next.start..]);
            }
            let before = text.trim_end();
            let gap = if before.is_empty() { "" } else { "\n\n" };
            format!("{before}{gap}{}\n{entry}\n", day_heading(date))
        }
    }
}

/// A new Slow Pages project at `root`: a journal, its Manuscript empty
/// until the first day's words.
/// `goal`: the words a day, as the project's daily goal too, so its own
/// tile's streak counts the same days.
pub fn create(root: &Path, goal: u32) -> io::Result<Project> {
    let title = root.file_name().map(|n| n.to_string_lossy().into_owned()).filter(|t| !t.trim().is_empty());
    let mut project = Project::create_empty(root, title.as_deref().unwrap_or(TITLE))?;
    project.manifest.goals.daily = Some(goal);
    project.set_kind(Kind::Journal)?;
    Ok(project)
}

/// Days in a row with the goal met, up to today (today only once it's met).
pub fn streak(root: &Path, today: NaiveDate, goal: u32) -> u32 {
    Stats::load(root).streak(today, Some(goal))
}

/// The month's document for `date`, if it's there yet.
pub fn find_month(project: &Project, date: NaiveDate) -> Option<String> {
    let manuscript = project.node(Role::Manuscript.folder())?;
    let year = manuscript.children.iter().find(|n| n.title.trim() == year_title(date))?;
    year.children.iter().find(|n| n.title.trim() == month_title(date) && n.is_document()).map(|n| n.id.clone())
}

/// The month's document for `date`, made (with its year's folder) if it
/// isn't there yet.
pub fn month_document(project: &mut Project, date: NaiveDate) -> io::Result<String> {
    if let Some(id) = find_month(project, date) {
        return Ok(id);
    }
    let manuscript = Role::Manuscript.folder().to_owned();
    let existing = project.node(&manuscript).and_then(|m| m.children.iter().find(|n| n.title.trim() == year_title(date))).map(|n| n.id.clone());
    let year = match existing {
        Some(id) => id,
        None => project.add_folder(&Place::Into(manuscript), &year_title(date))?,
    };
    project.add_document(&Place::Into(year), &month_title(date))
}

/// Today's words so far in the project at `root`, read from disk. Zero if
/// there's no month document yet; `None` if it isn't a project.
pub fn words_on(root: &Path, date: NaiveDate) -> Option<usize> {
    let project = Project::open(root).ok()?;
    let Some(id) = find_month(&project, date) else { return Some(0) };
    let text = project.file_path(&id).and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
    Some(day_words(&text, date))
}

/// Add `entry` to the day in the project at `root`, making the month's
/// document if need be, with the `seconds` it took to write (for the
/// Writing Log). Returns the day's words now.
pub fn write_entry(root: &Path, date: NaiveDate, entry: &str, seconds: u32) -> io::Result<usize> {
    let mut project = Project::open(root)?;
    let id = month_document(&mut project, date)?;
    let path = project.file_path(&id).ok_or_else(|| io::Error::other("the month's document has no file"))?;
    let old = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e),
    };
    let text = add_entry(&old, date, entry);
    sloth_core::document::write_atomically(&path, text.as_bytes())?;
    // Into the project's writing log, as words typed in it would be.
    let words = day_words(&text, date);
    let mut log = Stats::load(root);
    log.add(date, words as i64 - day_words(&old, date) as i64);
    log.add_seconds(date, seconds);
    log.save(root)?;
    Ok(words)
}

// ----- on the web ----------------------------------------------------------------
//
// The web helper has a Slow Pages card too (helper/public/app.js). What's
// written there goes to the helper's inbox for this project, named with
// its day ("Slow Pages 2026-12-02"); Writer brings it in as if written in
// the popup, under that day, so the streak counts the day it was written.
// Writer sends the day's figures (words today, the goal, the streak) for
// the card, marked `slowPages` so the web knows the project for what it is.

/// The start of an entry's title, as the web sends it.
pub const WEB_PREFIX: &str = "Slow Pages ";

/// The day an entry from the web was written, from its title.
pub fn web_date(title: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(title.strip_prefix(WEB_PREFIX)?.trim(), "%Y-%m-%d").ok()
}

/// The day's figures, for the web's card.
pub fn web_figures(root: &Path, today: NaiveDate, goal: u32) -> serde_json::Value {
    serde_json::json!({
        "slowPages": true,
        "date": crate::stats::key(today),
        "today": words_on(root, today).unwrap_or(0),
        "goal": goal,
        "streak": streak(root, today, goal),
    })
}

/// Sync the Slow Pages project at `root` with the helper: the day's figures
/// out, then entries written on the web in (in that order, as a whole sync
/// does, so the web never counts an entry twice). Returns how many came in.
pub fn sync_web(remote: &mut impl crate::sync::Remote, root: &Path, today: NaiveDate, goal: u32) -> Result<usize, String> {
    let mut project = Project::open(root).map_err(|e| e.to_string())?;
    let had_id = project.manifest.sync_id.is_some();
    let id = project.sync_id();
    if !had_id {
        project.save().map_err(|e| e.to_string())?;
    }
    let title = project.title().to_owned();
    remote.put_index(&id, &title, &[], &web_figures(root, today, goal)).map_err(|e| e.to_string())?;
    let mut done = Vec::new();
    for item in remote.inbox(&id).map_err(|e| e.to_string())? {
        // Not one of ours (a document sent from the web's New Document, say): today's.
        let day = web_date(&item.title).unwrap_or(today);
        write_entry(root, day, &item.text, 0).map_err(|e| e.to_string())?;
        done.push(item.id);
    }
    if !done.is_empty() {
        remote.collect(&id, &done).map_err(|e| e.to_string())?;
    }
    Ok(done.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, d).unwrap()
    }

    #[test]
    fn names_for_the_year_month_and_day() {
        assert_eq!(year_title(day(1)), "2026");
        assert_eq!(month_title(day(1)), "December");
        assert_eq!(day_heading(day(1)), "## Tuesday, 1 December");
    }

    #[test]
    fn entries_go_under_the_day_and_more_that_day_joins_it() {
        let text = add_entry("", day(1), "The river was high.");
        assert_eq!(text, "## Tuesday, 1 December\nThe river was high.\n");
        let text = add_entry(&text, day(2), "  Fog.  ");
        assert_eq!(text, "## Tuesday, 1 December\nThe river was high.\n\n## Wednesday, 2 December\nFog.\n");
        // Later the same day: with the day, not a second heading.
        let text = add_entry(&text, day(2), "Then sun.");
        assert_eq!(text, "## Tuesday, 1 December\nThe river was high.\n\n## Wednesday, 2 December\nFog.\n\nThen sun.\n");
        assert_eq!(add_entry(&text, day(2), "   "), text, "nothing to add");
    }

    #[test]
    fn an_earlier_day_written_to_again_keeps_its_place() {
        let text = "## Tuesday, 1 December\nOne.\n\n## Wednesday, 2 December\nTwo.\n";
        assert_eq!(add_entry(text, day(1), "More."), "## Tuesday, 1 December\nOne.\n\nMore.\n\n## Wednesday, 2 December\nTwo.\n");
    }

    #[test]
    fn a_days_words_are_its_own() {
        let text = "## Tuesday, 1 December\nOne two three.\n\n## Wednesday, 2 December\nFour five <!-- not this -->\n";
        assert_eq!(day_words(text, day(1)), 3);
        assert_eq!(day_words(text, day(2)), 2);
        assert_eq!(day_words(text, day(3)), 0);
    }

    #[test]
    fn a_day_that_comes_in_late_goes_in_its_place() {
        let text = "## Tuesday, 1 December\nOne.\n\n## Thursday, 3 December\nThree.\n";
        assert_eq!(add_entry(text, day(2), "Two."), "## Tuesday, 1 December\nOne.\n\n## Wednesday, 2 December\nTwo.\n\n## Thursday, 3 December\nThree.\n");
    }

    /// The helper, standing in: an inbox, and what was sent.
    #[derive(Default)]
    struct Helper {
        inbox: Vec<crate::sync::InboxItem>,
        collected: Vec<i64>,
        figures: Vec<serde_json::Value>,
    }

    impl crate::sync::Remote for Helper {
        fn put_index(&mut self, _: &str, _: &str, _: &[serde_json::Value], stats: &serde_json::Value) -> Result<(), crate::sync::SyncError> {
            self.figures.push(stats.clone());
            Ok(())
        }
        fn changes(&mut self, _: &str, _: i64) -> Result<(Vec<crate::sync::Change>, i64), crate::sync::SyncError> {
            Ok((Vec::new(), 0))
        }
        fn put_scene(&mut self, _: &str, _: &str, _: &str, _: u32) -> Result<crate::sync::Put, crate::sync::SyncError> {
            unreachable!("Slow Pages sends no documents")
        }
        fn inbox(&mut self, _: &str) -> Result<Vec<crate::sync::InboxItem>, crate::sync::SyncError> {
            Ok(self.inbox.iter().filter(|i| !self.collected.contains(&i.id)).cloned().collect())
        }
        fn collect(&mut self, _: &str, ids: &[i64]) -> Result<(), crate::sync::SyncError> {
            self.collected.extend(ids);
            Ok(())
        }
    }

    #[test]
    fn entries_from_the_web_come_in_under_their_own_days() {
        let dir = std::env::temp_dir().join(format!("slow-pages-web-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let root = dir.join("Slow Pages");
        create(&root, 3).unwrap();
        write_entry(&root, day(3), "Home again today.", 0).unwrap();
        let item = |id, title: &str, text: &str| crate::sync::InboxItem { id, title: title.into(), text: text.into() };
        let mut helper = Helper { inbox: vec![item(1, "Slow Pages 2026-12-01", "Rain on the ferry."), item(2, "Slow Pages 2026-12-02", "Fog, all day long.")], ..Default::default() };

        assert_eq!(sync_web(&mut helper, &root, day(3), 3).unwrap(), 2);
        assert_eq!(helper.collected, [1, 2]);
        // Figures first (before what came in), marked as Slow Pages.
        assert_eq!(helper.figures[0]["slowPages"], true);
        assert_eq!(helper.figures[0]["streak"], 1);
        assert_eq!(words_on(&root, day(1)), Some(4));
        // In date order, and three days in a row now.
        let project = Project::open(&root).unwrap();
        let id = find_month(&project, day(1)).unwrap();
        let text = std::fs::read_to_string(project.file_path(&id).unwrap()).unwrap();
        assert!(text.find("1 December").unwrap() < text.find("2 December").unwrap() && text.find("2 December").unwrap() < text.find("3 December").unwrap(), "{text}");
        assert_eq!(streak(&root, day(3), 3), 3);
        // The next sync sends that, and brings nothing in twice; the project keeps its id.
        assert_eq!(sync_web(&mut helper, &root, day(3), 3).unwrap(), 0);
        assert_eq!(helper.figures[1]["streak"], 3);
        assert!(Project::open(&root).unwrap().manifest.sync_id.is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Written on the web and brought in, through the real helper
    /// (helper/tests/run.sh runs this, with HELPER_URL and a token).
    #[test]
    #[ignore]
    fn slow_pages_through_the_real_helper() {
        let url = std::env::var("HELPER_URL").expect("HELPER_URL");
        let token = std::env::var("HELPER_TOKEN").expect("HELPER_TOKEN");
        let dir = std::env::temp_dir().join(format!("slow-pages-real-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let root = dir.join("Slow Pages");
        create(&root, 3).unwrap();
        let mut helper = crate::sync::Http::new(&url, &token);
        // The first sync gives it an id on the helper, marked as Slow Pages.
        assert_eq!(sync_web(&mut helper, &root, day(2), 3).unwrap(), 0);
        let id = Project::open(&root).unwrap().manifest.sync_id.clone().unwrap();
        assert!(helper.projects().unwrap().iter().all(|p| p.id != id), "not a project to fetch");

        // Written on the web (as the page sends it).
        let base = if url.ends_with('/') { url.clone() } else { format!("{url}/") };
        let agent: ureq::Agent = ureq::Agent::config_builder().http_status_as_error(false).build().into();
        let sent = agent
            .post(&format!("{base}api.php?action=inbox_add&p={id}"))
            .header("Authorization", &format!("Bearer {token}"))
            .send_json(serde_json::json!({ "title": "Slow Pages 2026-12-01", "text": "Rain on the ferry, all the way." }))
            .unwrap();
        assert_eq!(sent.status().as_u16(), 200);

        assert_eq!(sync_web(&mut helper, &root, day(2), 3).unwrap(), 1);
        assert_eq!(words_on(&root, day(1)), Some(7));
        assert_eq!(sync_web(&mut helper, &root, day(2), 3).unwrap(), 0, "once only");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn writing_makes_the_year_and_month_then_finds_them() {
        let dir = std::env::temp_dir().join(format!("slow-pages-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let root = dir.join("Slow Pages");
        let project = create(&root, 5).unwrap();
        assert_eq!(project.kind(), Kind::Journal);
        assert_eq!(project.manifest.goals.daily, Some(5));
        assert_eq!(words_on(&root, day(1)), Some(0));

        assert_eq!(write_entry(&root, day(1), "A slow start.", 0).unwrap(), 3);
        assert_eq!(write_entry(&root, day(1), "And more.", 0).unwrap(), 5);
        assert_eq!(words_on(&root, day(1)), Some(5));
        // In the writing log too: a day at the goal, and a streak.
        assert_eq!(Stats::load(&root).written(day(1)), 5);
        assert_eq!(streak(&root, day(1), 5), 1);
        assert_eq!(streak(&root, day(2), 5), 1, "tomorrow, the run so far");
        let project = Project::open(&root).unwrap();
        let years = &project.node(Role::Manuscript.folder()).unwrap().children;
        assert_eq!(years.len(), 1);
        assert_eq!(years[0].title, "2026");
        assert_eq!(years[0].children.len(), 1, "one month document");
        assert_eq!(years[0].children[0].title, "December");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
