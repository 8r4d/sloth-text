//! The Story Map: one document from its first word to its last, and where
//! each profile turns up in it. Made for a short story written as one
//! document with no scene breaks, so nothing is split into parts: every
//! place is a word's position in the whole.
//!
//! A profile turns up by a `[[reference]]` to it (a tag), or by its name
//! in the text (a mention, as the Tracker finds them; see presence.rs). A
//! thread is opened and closed by tags with a pinpoint: `[[The debt|opens]]`
//! where the question's raised, `[[The debt|closes]]` where it's answered,
//! and plain `[[The debt]]` where it moves along. What it checks:
//! a thread left open at the end, one closed that was never opened, one
//! that goes quiet for a long stretch while open, and something tracked
//! that turns up only once (set up, never paid off?).
//!
//! Only the working out is here; storymap_ui.rs draws it.

use std::ops::Range;

use crate::presence;
use crate::project::{CHARACTERS, THREADS};

/// How a profile turns up at a place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    /// Its name, in the text.
    Mention,
    /// `[[It]]`.
    Tag,
    /// `[[It|opens]]`.
    Opens,
    /// `[[It|closes]]`.
    Closes,
}

/// One place it turns up.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hit {
    /// The bytes in the text (the whole tag, or the name).
    pub at: Range<usize>,
    /// Which word of the document it's at (from 0).
    pub word: usize,
    pub mark: Mark,
}

/// What might want looking at in a line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Issue {
    /// Opened (at this word) and still open at the end.
    LeftOpen(usize),
    /// Closed (at this word) when it wasn't open.
    NotOpened(usize),
    /// A thread with tags but no `|opens` anywhere.
    NeverOpened,
    /// Open, with nothing of it for this many words from this word.
    Quiet { from: usize, words: usize },
    /// Turns up just the once.
    Once,
}

/// A row of the map: a profile (or a tag that names none) and where it
/// turns up.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    /// The profile's id, or empty for a tag that names no profile.
    pub id: String,
    pub title: String,
    /// Its kind, as one of them ("Thread"), or empty.
    pub item: String,
    /// Whether it opens and closes (a thread, or anything tagged so).
    pub thread: bool,
    pub hits: Vec<Hit>,
    pub issues: Vec<Issue>,
}

impl Line {
    /// The stretches it's open, as words: (from, to, closed). A stretch
    /// still open at the end runs to `end`.
    pub fn open_stretches(&self, end: usize) -> Vec<(usize, usize, bool)> {
        let mut out = Vec::new();
        let mut open = None;
        for h in &self.hits {
            match h.mark {
                Mark::Opens if open.is_none() => open = Some(h.word),
                Mark::Closes => {
                    if let Some(from) = open.take() {
                        out.push((from, h.word, true));
                    }
                }
                _ => {}
            }
        }
        if let Some(from) = open {
            out.push((from, end, false));
        }
        out
    }
}

/// A heading or a scene break, to find your way along the map.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tick {
    pub word: usize,
    /// A heading's words, or empty for a scene break.
    pub label: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Map {
    pub words: usize,
    pub ticks: Vec<Tick>,
    pub lines: Vec<Line>,
}

/// A profile, as the map needs it.
pub struct Profile {
    pub id: String,
    pub title: String,
    /// Its kind's id, and one of them ("Thread").
    pub kind: String,
    pub item: String,
    /// The names it's mentioned by (none for a thread unless it has an
    /// Also known as: a thread's title is a description, not a name).
    pub names: Vec<String>,
}

/// The words a thread can go without turning up before it's called
/// quiet: a third of the story, but never under this.
const QUIET_AT_LEAST: usize = 250;

/// The map of `text`. `profiles` are in the order their rows should come
/// (by kind, then as the binder has them); `resolve` says which profile a
/// tag's inside (`The debt|opens`) names, if any.
pub fn map(text: &str, profiles: &[Profile], resolve: impl Fn(&str) -> Option<String>) -> Map {
    let notes = sloth_core::markdown::note_ranges(text);
    let in_note = |at: usize| notes.iter().any(|n| n.start <= at && at < n.end);
    let tags = sloth_core::markdown::references(text);
    // The story's words: not the tags' or the notes'.
    let skip: Vec<Range<usize>> = notes.iter().cloned().chain(tags.iter().map(|(r, _)| r.clone())).collect();
    let starts = word_starts(text, &skip);
    let word_at = |byte: usize| starts.partition_point(|&s| s < byte);

    // Tags, by the profile they name (or, naming none, by their name).
    let mut lines: Vec<Line> = Vec::new();
    let line_for = |id: &str, title: &str, item: &str, lines: &mut Vec<Line>| -> usize {
        match lines.iter().position(|l| if id.is_empty() { l.id.is_empty() && l.title.eq_ignore_ascii_case(title) } else { l.id == id }) {
            Some(i) => i,
            None => {
                lines.push(Line { id: id.to_owned(), title: title.to_owned(), item: item.to_owned(), thread: false, hits: Vec::new(), issues: Vec::new() });
                lines.len() - 1
            }
        }
    };
    for (range, inner) in &tags {
        let (name, pin) = crate::references::split(inner);
        let mark = match pin.map(str::to_lowercase).as_deref() {
            Some("opens" | "open") => Mark::Opens,
            Some("closes" | "close" | "closed") => Mark::Closes,
            _ => Mark::Tag,
        };
        let i = match resolve(inner).and_then(|id| profiles.iter().find(|p| p.id == id)) {
            Some(p) => line_for(&p.id, &p.title, &p.item, &mut lines),
            None => line_for("", name, "", &mut lines),
        };
        lines[i].hits.push(Hit { at: range.clone(), word: word_at(range.start), mark });
    }
    // Names in the text (not inside a tag or a note).
    for p in profiles.iter().filter(|p| !p.names.is_empty()) {
        let found: Vec<Range<usize>> = presence::spans(text, &p.names)
            .into_iter()
            .filter(|r| !in_note(r.start) && !tags.iter().any(|(t, _)| t.start <= r.start && r.start < t.end))
            .collect();
        if found.is_empty() {
            continue;
        }
        let i = line_for(&p.id, &p.title, &p.item, &mut lines);
        lines[i].hits.extend(found.into_iter().map(|r| Hit { word: word_at(r.start), at: r, mark: Mark::Mention }));
    }

    let words = starts.len();
    let quiet = (words / 3).max(QUIET_AT_LEAST);
    for line in &mut lines {
        line.hits.sort_by_key(|h| h.at.start);
        let kind = profiles.iter().find(|p| p.id == line.id).map(|p| p.kind.as_str());
        line.thread = kind == Some(THREADS) || line.hits.iter().any(|h| matches!(h.mark, Mark::Opens | Mark::Closes));
        line.issues = issues(line, kind, words, quiet);
    }
    // Rows by kind (in the profiles' order), tags naming nothing last;
    // within a kind, by where each first turns up.
    let kind_rank = |line: &Line| -> usize {
        let kind = profiles.iter().find(|p| p.id == line.id).map(|p| p.kind.as_str());
        kind.and_then(|k| {
            let mut kinds: Vec<&str> = Vec::new();
            for p in profiles {
                if !kinds.contains(&p.kind.as_str()) {
                    kinds.push(&p.kind);
                }
            }
            kinds.iter().position(|x| *x == k)
        })
        .unwrap_or(usize::MAX)
    };
    lines.sort_by_key(|l| (kind_rank(l), l.hits.first().map_or(0, |h| h.word)));
    Map { words, ticks: ticks(text, &word_at), lines }
}

/// The threads tagged in `text` (by name, as first written, in order),
/// and of those, which are open at byte `at`: opened before it and not
/// closed since. A thread is anything tagged `|opens` or `|closes`, or
/// named in `threads` (the Threads folder's profiles).
pub fn threads_at(text: &str, at: usize, threads: &[String]) -> (Vec<String>, Vec<String>) {
    let mut seen: Vec<String> = Vec::new();
    let mut open: Vec<String> = Vec::new();
    let same = |a: &str, b: &str| a.eq_ignore_ascii_case(b);
    for (range, inner) in sloth_core::markdown::references(text) {
        let (name, pin) = crate::references::split(inner);
        let pin = pin.map(str::to_lowercase);
        let marked = matches!(pin.as_deref(), Some("opens" | "open" | "closes" | "close" | "closed"));
        if !marked && !threads.iter().any(|t| same(t, name)) {
            continue;
        }
        if !seen.iter().any(|s| same(s, name)) {
            seen.push(name.to_owned());
        }
        if range.start >= at {
            continue;
        }
        match pin.as_deref() {
            Some("opens" | "open") if !open.iter().any(|o| same(o, name)) => open.push(name.to_owned()),
            Some("closes" | "close" | "closed") => open.retain(|o| !same(o, name)),
            _ => {}
        }
    }
    (seen, open)
}

fn issues(line: &Line, kind: Option<&str>, words: usize, quiet: usize) -> Vec<Issue> {
    let mut out = Vec::new();
    if !line.thread {
        if line.hits.len() == 1 && kind != Some(CHARACTERS) {
            out.push(Issue::Once);
        }
        return out;
    }
    if !line.hits.iter().any(|h| h.mark == Mark::Opens) {
        out.push(Issue::NeverOpened);
    }
    let mut open: Option<usize> = None;
    let mut last = 0;
    for h in &line.hits {
        if open.is_some() && h.word - last > quiet {
            out.push(Issue::Quiet { from: last, words: h.word - last });
        }
        match h.mark {
            Mark::Opens => open = open.or(Some(h.word)),
            Mark::Closes if open.is_none() => {
                if line.hits.iter().any(|h| h.mark == Mark::Opens) {
                    out.push(Issue::NotOpened(h.word));
                }
            }
            Mark::Closes => open = None,
            _ => {}
        }
        last = h.word;
    }
    if let Some(from) = open {
        if words - last > quiet {
            out.push(Issue::Quiet { from: last, words: words - last });
        }
        out.push(Issue::LeftOpen(from));
    }
    out
}

/// Where each word starts (a letter or digit after anything else),
/// leaving out any in `skip`.
fn word_starts(text: &str, skip: &[Range<usize>]) -> Vec<usize> {
    let mut out = Vec::new();
    let mut in_word = false;
    for (i, c) in text.char_indices() {
        let part = c.is_alphanumeric() || (in_word && (c == '\'' || c == '\u{2019}'));
        if part && !in_word && !skip.iter().any(|r| r.start <= i && i < r.end) {
            out.push(i);
        }
        in_word = part;
    }
    out
}

/// The headings and scene breaks, by the word they come before.
fn ticks(text: &str, word_at: &impl Fn(usize) -> usize) -> Vec<Tick> {
    let mut out = Vec::new();
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        let trimmed = line.trim();
        if sloth_core::markdown::heading_level(trimmed).is_some() {
            out.push(Tick { word: word_at(at), label: trimmed.trim_start_matches('#').trim().to_owned() });
        } else if !trimmed.is_empty() && sloth_core::markdown::is_scene_break(trimmed) {
            out.push(Tick { word: word_at(at), label: String::new() });
        }
        at += line.len();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile(id: &str, title: &str, kind: &str, names: &[&str]) -> Profile {
        Profile { id: id.into(), title: title.into(), kind: kind.into(), item: String::new(), names: names.iter().map(|s| s.to_string()).collect() }
    }

    fn resolver(profiles: &[Profile]) -> impl Fn(&str) -> Option<String> + '_ {
        move |inner: &str| {
            let (name, _) = crate::references::split(inner);
            profiles.iter().find(|p| p.title.eq_ignore_ascii_case(name)).map(|p| p.id.clone())
        }
    }

    #[test]
    fn tags_and_names_are_placed_by_word() {
        let ps = [profile("m", "Mara", CHARACTERS, &["Mara"]), profile("d", "The debt", THREADS, &[])];
        let text = "Mara owed money. [[The debt|opens]] She paid it. [[The debt|closes]] Mara slept.";
        let m = map(text, &ps, resolver(&ps));
        assert_eq!(m.words, 8, "the tags' words aren't the story's");
        let mara = &m.lines[0];
        assert_eq!((mara.title.as_str(), mara.hits.len()), ("Mara", 2));
        assert_eq!(mara.hits[0].word, 0);
        let debt = &m.lines[1];
        assert!(debt.thread);
        assert_eq!(debt.hits.iter().map(|h| h.mark).collect::<Vec<_>>(), [Mark::Opens, Mark::Closes]);
        assert!(debt.issues.is_empty(), "{:?}", debt.issues);
        assert_eq!(debt.open_stretches(m.words), [(3, 6, true)]);
    }

    #[test]
    fn a_thread_left_open_or_closed_unopened_is_noticed() {
        let ps = [profile("d", "The debt", THREADS, &[])];
        let m = map("[[The debt|opens]] and then nothing.", &ps, resolver(&ps));
        assert_eq!(m.lines[0].issues, [Issue::LeftOpen(0)]);
        assert_eq!(m.lines[0].open_stretches(m.words), [(0, m.words, false)]);
        let m = map("[[The debt|opens]] paid. [[The debt|closes]] Again? [[The debt|closes]]", &ps, resolver(&ps));
        assert_eq!(m.lines[0].issues, [Issue::NotOpened(2)]);
        let m = map("[[The debt]] moves along, never opened.", &ps, resolver(&ps));
        assert_eq!(m.lines[0].issues, [Issue::NeverOpened]);
    }

    #[test]
    fn a_long_quiet_stretch_while_open() {
        let ps = [profile("d", "The debt", THREADS, &[])];
        let filler = "word ".repeat(600);
        let text = format!("[[The debt|opens]] {filler} [[The debt|closes]]");
        let m = map(&text, &ps, resolver(&ps));
        assert_eq!(m.lines[0].issues, [Issue::Quiet { from: 0, words: 600 }]);
    }

    #[test]
    fn something_tracked_once_but_not_a_character() {
        let ps = [profile("m", "Mara", CHARACTERS, &["Mara"]), profile("l", "The brass lamp", "objects", &["brass lamp"])];
        let m = map("Mara lit the brass lamp.", &ps, resolver(&ps));
        assert!(m.lines[0].issues.is_empty(), "a character once is fine");
        assert_eq!(m.lines[1].issues, [Issue::Once]);
    }

    #[test]
    fn a_tag_naming_no_profile_still_gets_a_row_and_notes_are_left_out() {
        let ps = [profile("m", "Mara", CHARACTERS, &["Mara"])];
        let m = map("[[The tide|opens]] rose. <!-- Mara here? --> [[the tide|closes]]", &ps, resolver(&ps));
        assert_eq!(m.lines.len(), 1, "Mara only in a note");
        assert_eq!((m.lines[0].id.as_str(), m.lines[0].title.as_str(), m.lines[0].hits.len()), ("", "The tide", 2));
    }

    #[test]
    fn which_threads_are_open_at_a_place() {
        let text = "[[The debt|opens]] A. [[The tide|opens]] B. [[the debt|closes]] C. [[The lamp]] [[Mara]]";
        let threads = ["The lamp".to_owned()];
        let at = |s: &str| text.find(s).unwrap();
        let (seen, open) = threads_at(text, at("B."), &threads);
        assert_eq!(seen, ["The debt", "The tide", "The lamp"], "Mara's no thread");
        assert_eq!(open, ["The debt", "The tide"]);
        assert_eq!(threads_at(text, at("C."), &threads).1, ["The tide"]);
        assert!(threads_at(text, 0, &threads).1.is_empty());
    }

    #[test]
    fn headings_and_breaks_are_ticks() {
        let m = map("# One\n\nFirst part.\n\n* * *\n\nSecond part.", &[], |_| None);
        assert_eq!(m.ticks, [Tick { word: 0, label: "One".into() }, Tick { word: 3, label: String::new() }]);
    }
}
