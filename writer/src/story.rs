//! Short stories: what length a story counts as (flash, short story,
//! novelette…), and its bookends, the first and last paragraphs, to read
//! side by side.

use crate::stats::thousands;

/// The lengths as most magazines and awards count them: each one's name
/// and the words it goes up to (not including).
const LENGTHS: [(&str, usize); 5] = [
    ("Flash fiction", 1_000),
    ("Short story", 7_500),
    ("Novelette", 17_500),
    ("Novella", 40_000),
    ("Novel", usize::MAX),
];

/// What a story of this many words counts as.
pub fn length(words: usize) -> &'static str {
    LENGTHS.iter().find(|(_, up_to)| words < *up_to).map_or("Novel", |(name, _)| name)
}

/// How far it is to the next length up, for the hover: "1,240 words
/// before it's a novelette".
pub fn to_next(words: usize) -> Option<String> {
    let i = LENGTHS.iter().position(|(_, up_to)| words < *up_to)?;
    let (next, _) = LENGTHS.get(i + 1)?;
    let left = LENGTHS[i].1 - words;
    let a = if next.starts_with(['A', 'E', 'I', 'O', 'U']) { "an" } else { "a" };
    Some(format!("{} word{} before it's {a} {}", thousands(left as u32), if left == 1 { "" } else { "s" }, next.to_lowercase()))
}

/// The lengths, for the hover.
pub const LENGTHS_HINT: &str = "As most magazines and awards count them: flash fiction under 1,000 words, a short story up to 7,500, a novelette up to 17,500, a novella up to 40,000. Many magazines take stories up to 5,000 words; flash markets often stop at 1,000, some at 500.";

/// The story's paragraphs, as read: no notes, headings or scene breaks.
pub fn paragraphs(text: &str) -> Vec<String> {
    crate::compile::strip_notes(text)
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#') && !crate::compile::is_scene_break(l))
        .map(str::to_owned)
        .collect()
}

/// Its first and last paragraphs (the last only if there are two or more).
pub fn bookends(text: &str) -> Option<(String, Option<String>)> {
    let mut paragraphs = paragraphs(text);
    let last = if paragraphs.len() > 1 { paragraphs.pop() } else { None };
    let first = paragraphs.into_iter().next()?;
    Some((first, last))
}

/// The lengths a new story can aim for, with the target each sets.
pub const STORY_TARGETS: [(&str, u32); 4] = [("Flash fiction", 1_000), ("Short story", 5_000), ("Long short story", 7_500), ("Novelette", 12_000)];

/// What New Short Story asks for.
pub struct NewStory {
    pub title: String,
    /// The target, in words.
    pub target: u32,
    pub deadline: Option<chrono::NaiveDate>,
}

/// A new short story at `root`: a Short Fiction project with its story as
/// one document in the Manuscript (its target, and deadline if it has
/// one), the Manuscript's target the same, and the Characters and
/// Threads folders ready. Returns the project and the story's id.
pub fn make_story(root: &std::path::Path, story: &NewStory) -> std::io::Result<(crate::project::Project, String)> {
    use crate::project::{Kind, Place, Project, Role, THREADS, profile_presets};
    let title = match story.title.trim() {
        "" => "Untitled Story",
        t => t,
    };
    let mut project = Project::create_empty(root, title)?;
    project.manifest.goals.total = Some(story.target);
    // Compiled as magazines ask for a story.
    project.manifest.compile.short_story = true;
    project.set_kind(Kind::ShortFiction)?;
    if project.profile_kind(THREADS).is_none()
        && let Some(threads) = profile_presets().into_iter().map(|(k, _)| k).find(|k| k.id == THREADS)
    {
        project.add_profile_folder(threads)?;
    }
    let id = project.add_document(&Place::Into(Role::Manuscript.folder().to_owned()), title)?;
    let mut meta = project.node(&id).map(|n| n.meta.clone()).unwrap_or_default();
    meta.target_words = Some(story.target);
    meta.deadline = story.deadline.map(crate::stats::key);
    project.set_meta(&id, meta);
    project.save()?;
    Ok((project, id))
}

/// How a submission stands, for its row: "out 23 days", or "rejected
/// after 41 days".
pub fn submission_status(sub: &crate::project::Submission, today: chrono::NaiveDate) -> String {
    use crate::project::Response;
    let sent = crate::stats::parse_date(&sub.sent);
    let days = |to: chrono::NaiveDate| sent.map(|s| (to - s).num_days().max(0));
    let plural = |n: i64| if n == 1 { "1 day".to_owned() } else { format!("{n} days") };
    if sub.response.is_open() {
        let out = days(today).map(|n| format!("out {}", plural(n))).unwrap_or_default();
        return if sub.response == Response::Shortlisted { format!("shortlisted, {out}") } else { out };
    }
    let answered = crate::stats::parse_date(&sub.answered).unwrap_or(today);
    let what = sub.response.name().to_lowercase();
    match days(answered) {
        Some(n) => format!("{what} after {}", plural(n)),
        None => what,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lengths_as_magazines_count_them() {
        assert_eq!(length(0), "Flash fiction");
        assert_eq!(length(999), "Flash fiction");
        assert_eq!(length(1_000), "Short story");
        assert_eq!(length(7_499), "Short story");
        assert_eq!(length(7_500), "Novelette");
        assert_eq!(length(39_999), "Novella");
        assert_eq!(length(40_000), "Novel");
        assert_eq!(to_next(6_260).as_deref(), Some("1,240 words before it's a novelette"));
        assert_eq!(to_next(999).as_deref(), Some("1 word before it's a short story"));
        assert_eq!(to_next(50_000), None);
    }

    #[test]
    fn bookends_skip_notes_headings_and_breaks() {
        let text = "# The Ferry\n\n<!-- Mara's story -->\nThe quay was empty.\n\nRain.\n\n* * *\n\nShe laughed, at last.\n<!-- end -->\n";
        assert_eq!(bookends(text), Some(("The quay was empty.".to_owned(), Some("She laughed, at last.".to_owned()))));
        assert_eq!(bookends("Only this.\n"), Some(("Only this.".to_owned(), None)));
        assert_eq!(bookends("# Title\n\n"), None);
    }

    #[test]
    fn a_new_story_is_ready_to_write() {
        let dir = std::env::temp_dir().join(format!("new-story-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let due = chrono::NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
        let story = NewStory { title: "The Ferryman".into(), target: 5_000, deadline: Some(due) };
        let (project, id) = make_story(&dir.join("The Ferryman"), &story).unwrap();
        assert_eq!(project.kind(), crate::project::Kind::ShortFiction);
        assert_eq!(project.manifest.goals.total, Some(5_000));
        assert!(project.manifest.compile.short_story);
        let node = project.node(&id).unwrap();
        assert_eq!(node.title, "The Ferryman");
        assert_eq!(node.meta.target_words, Some(5_000));
        assert_eq!(node.meta.deadline.as_deref(), Some("2026-12-31"));
        assert!(project.profile_kind(crate::project::THREADS).is_some());
        assert!(project.profile_kind(crate::project::CHARACTERS).is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn how_a_submission_stands() {
        use crate::project::{Response, Submission};
        let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 24).unwrap();
        let sub = |response, answered: &str| Submission { market: "Clarkesworld".into(), sent: "2026-12-01".into(), response, answered: answered.into() };
        assert_eq!(submission_status(&sub(Response::Waiting, ""), today), "out 23 days");
        assert_eq!(submission_status(&sub(Response::Shortlisted, ""), today), "shortlisted, out 23 days");
        assert_eq!(submission_status(&sub(Response::Rejected, "2026-12-02"), today), "rejected after 1 day");
        assert_eq!(submission_status(&sub(Response::Accepted, "2026-12-20"), today), "accepted after 19 days");
    }
}
