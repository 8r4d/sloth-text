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
//! A number for a pinpoint is how things stand for someone there, from
//! −5 (as bad as it gets) to +5: `[[Mara|-3]]` (or `|feels -3`). Each
//! one's numbers make a line through the story, their emotional journey,
//! checked for one that never moves, only rises or only falls, ends where
//! it began, or swings a long way in a few words.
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
    /// `[[It|-3]]`: how things stand for it here, −5 to +5.
    Feels(i8),
}

/// The furthest a feeling goes, either way.
pub const FEELING_MAX: i8 = 5;

/// A pinpoint as a feeling: `-3`, `+2`, `0`, `−3` (a real minus), or any
/// of them after `feels`. Beyond ±5 counts as ±5.
pub fn feeling(pin: &str) -> Option<i8> {
    let pin = pin.trim();
    let lower = pin.to_lowercase();
    let rest = ["feeling", "feels", "feel"].iter().find_map(|w| lower.strip_prefix(w)).unwrap_or(&lower).trim();
    let rest = rest.replace('\u{2212}', "-");
    let n: i32 = rest.strip_prefix('+').unwrap_or(&rest).parse().ok()?;
    Some(n.clamp(-i32::from(FEELING_MAX), i32::from(FEELING_MAX)) as i8)
}

/// A feeling at a place: the word, the number, and the tag's bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Feeling {
    pub word: usize,
    pub value: i8,
    pub at: Range<usize>,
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
    /// Feelings marked, all the same number.
    NeverMoves(i8),
    /// Feelings that only rise (true) or only fall, from first to last.
    NoTurn { rising: bool, from: i8, to: i8 },
    /// Back at the number it started with, after moving.
    EndsWhereItBegan(i8),
    /// From one number to another far off, in only a few words, at this word.
    Swing { word: usize, from: i8, to: i8 },
    /// Closed (at this word) while `inner`, a thread opened inside it, was
    /// still open: threads close in the reverse order they opened, like
    /// nested brackets (the MICE Quotient).
    ClosesFirst { word: usize, inner: String },
    /// Furthest from the story shape chosen for it at this word: above the
    /// shape there, or below.
    OffShape { word: usize, shape: Shape, above: bool },
    /// Gone from the story for these parts (by index, from and to, both
    /// included), after turning up before them.
    Away { from: usize, to: usize },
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

    /// Its feelings, in order.
    pub fn feelings(&self) -> Vec<Feeling> {
        self.hits
            .iter()
            .filter_map(|h| match h.mark {
                Mark::Feels(value) => Some(Feeling { word: h.word, value, at: h.at.clone() }),
                _ => None,
            })
            .collect()
    }
}

/// A heading or a scene break, to find your way along the map.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tick {
    pub word: usize,
    /// A heading's words, or empty for a scene break.
    pub label: String,
    /// The byte its line starts at.
    pub at: usize,
    /// A part note (`<!-- part: … -->`), not a heading or a break.
    pub note: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Map {
    pub words: usize,
    pub ticks: Vec<Tick>,
    pub lines: Vec<Line>,
    /// The story in its parts, from part notes, headings and scene breaks
    /// (none if it has none).
    pub parts: Vec<StoryPart>,
    /// Notes about someone, written into the text: `<!-- Mara: lies about
    /// the letter -->`, a plan for them in that part.
    pub notes: Vec<PlanNote>,
}

/// A note about someone in the text (`<!-- Mara: … -->`): which row it's
/// for, where, and what it says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlanNote {
    /// Its row: the profile's id.
    pub id: String,
    pub word: usize,
    pub text: String,
    /// The whole note's bytes.
    pub at: Range<usize>,
}

/// A note's words as a plan for someone: `<!-- Mara: lies -->` →
/// ("Mara", "lies"). Not a part note's, and only a name before the colon
/// (a few words, no full stop).
pub fn plan_note(note: &str) -> Option<(&str, &str)> {
    let inner = note.strip_prefix("<!--")?.strip_suffix("-->").unwrap_or(note.strip_prefix("<!--")?).trim();
    let (name, said) = inner.split_once(':')?;
    let name = name.trim();
    if name.is_empty() || name.eq_ignore_ascii_case("part") || name.contains(['.', '\n']) || name.split_whitespace().count() > 5 {
        return None;
    }
    Some((name, said.trim()))
}

/// The note for someone in a part, written into the text: added at the
/// end of the part (before the next part's mark), changed where it is, or
/// taken out when `said` is empty. Returns the new text.
pub fn set_plan_note(text: &str, part: &StoryPart, existing: Option<&PlanNote>, name: &str, said: &str) -> String {
    let said = said.split_whitespace().collect::<Vec<_>>().join(" ").replace("-->", "\u{2014}>");
    match existing {
        Some(note) if said.is_empty() => {
            // The note's line too, if it's the only thing on it.
            let start = text[..note.at.start].rfind('\n').map_or(0, |i| i + 1);
            let end = text[note.at.end..].find('\n').map_or(text.len(), |i| note.at.end + i + 1);
            if text[start..note.at.start].trim().is_empty() && text[note.at.end..end].trim().is_empty() {
                // One blank line where it was, not two.
                let before = &text[..start];
                let after = if before.ends_with("\n\n") || before.is_empty() { text[end..].trim_start_matches('\n') } else { &text[end..] };
                format!("{before}{after}")
            } else {
                format!("{}{}", &text[..note.at.start], &text[note.at.end..])
            }
        }
        Some(note) => format!("{}<!-- {name}: {said} -->{}", &text[..note.at.start], &text[note.at.end..]),
        None if said.is_empty() => text.to_owned(),
        None => {
            let end = part.at.end.min(text.len());
            let before = text[..end].trim_end_matches('\n');
            let after = &text[end..];
            let gap = if before.is_empty() { "" } else { "\n\n" };
            let tail = if after.is_empty() { "\n".to_owned() } else { format!("\n\n{}", after.trim_start_matches('\n')) };
            format!("{before}{gap}<!-- {name}: {said} -->{tail}")
        }
    }
}

/// One part of the story: from a part note (`<!-- part: The ferry -->`),
/// a heading or a scene break to the next.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoryPart {
    /// Its name: the part note's or heading's, or "Part 3".
    pub name: String,
    /// From this word to that (not including it).
    pub from: usize,
    pub to: usize,
    /// Its bytes in the text: from its mark's line to the next part's.
    pub at: Range<usize>,
}

impl StoryPart {
    pub fn words(&self) -> usize {
        self.to - self.from
    }
}

/// A part note's name: `<!-- part: The ferry -->` → "The ferry" (an
/// empty name for `<!-- part -->`). `None` if the line isn't one.
pub fn part_note(line: &str) -> Option<String> {
    let inner = line.trim().strip_prefix("<!--")?.strip_suffix("-->")?.trim();
    let rest = inner.get(..4).filter(|p| p.eq_ignore_ascii_case("part")).map(|_| &inner[4..])?;
    if !(rest.is_empty() || rest.starts_with([':', ' '])) {
        return None;
    }
    Some(rest.trim_start_matches(':').trim().to_owned())
}

/// The parts the ticks make: one from each tick to the next, and one
/// before the first if there are words before it. A part note with no
/// words under it yet is a part still (planned, not written); a part note
/// over a heading or a break is one part with the note's name.
fn parts(ticks: &[Tick], words: usize, len: usize) -> Vec<StoryPart> {
    if ticks.is_empty() {
        return Vec::new();
    }
    // (word, name, byte, from a part note)
    let mut starts: Vec<(usize, String, usize, bool)> = Vec::new();
    if ticks[0].word > 0 {
        starts.push((0, String::new(), 0, false));
    }
    for t in ticks {
        match starts.last_mut() {
            Some(last) if last.0 == t.word && !(last.3 && t.note) => {
                if last.1.is_empty() {
                    last.1 = t.label.clone();
                }
                last.3 |= t.note;
            }
            _ => starts.push((t.word, t.label.clone(), t.at, t.note)),
        }
    }
    let count = starts.len();
    starts
        .iter()
        .enumerate()
        .map(|(i, (from, name, at, note))| {
            let part = StoryPart {
                name: if name.is_empty() { format!("Part {}", i + 1) } else { name.clone() },
                from: *from,
                to: starts.get(i + 1).map_or(words, |n| n.0),
                at: *at..starts.get(i + 1).map_or(len, |n| n.2),
            };
            (part, *note)
        })
        .filter(|(p, note)| p.to > p.from || *note || count == 1)
        .map(|(p, _)| p)
        .collect()
}

/// A profile, as the map needs it.
#[derive(Clone, Debug)]
pub struct Profile {
    pub id: String,
    pub title: String,
    /// Its kind's id, and one of them ("Thread").
    pub kind: String,
    pub item: String,
    /// The names it's mentioned by (none for a thread unless it has an
    /// Also known as: a thread's title is a description, not a name).
    pub names: Vec<String>,
    /// Its away limit (the Tracker's, right-click its name there): parts
    /// gone before it's said. `None`: half the story's parts; 0: never.
    pub away: Option<usize>,
}

/// The words a thread can go without turning up before it's called
/// quiet: a third of the story, but never under this.
const QUIET_AT_LEAST: usize = 250;

/// The map of `text`. `profiles` are in the order their rows should come
/// (by kind, then as the binder has them); `resolve` says which profile a
/// tag's inside (`The debt|opens`) names, if any.
#[cfg(test)]
pub fn map(text: &str, profiles: &[Profile], resolve: impl Fn(&str) -> Option<String>) -> Map {
    map_with(text, profiles, resolve, None)
}

/// The map, with its parts only where `parts_at` says (the bytes their
/// marks' lines start at), for a folder's documents read as one story:
/// each document a part, whatever headings are inside them.
pub fn map_with(text: &str, profiles: &[Profile], resolve: impl Fn(&str) -> Option<String>, parts_at: Option<&[usize]>) -> Map {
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
            Some(pin) => feeling(pin).map_or(Mark::Tag, Mark::Feels),
            None => Mark::Tag,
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

    // Notes about someone: a row for them, even before they're in the text.
    let mut part_notes = Vec::new();
    for note in &notes {
        let Some((name, said)) = plan_note(&text[note.clone()]) else { continue };
        let Some(p) = resolve(name).and_then(|id| profiles.iter().find(|p| p.id == id)) else { continue };
        line_for(&p.id, &p.title, &p.item, &mut lines);
        part_notes.push(PlanNote { id: p.id.clone(), word: word_at(note.start), text: said.to_owned(), at: note.clone() });
    }

    let words = starts.len();
    let quiet = (words / 3).max(QUIET_AT_LEAST);
    let mut ticks = ticks(text, &word_at);
    if let Some(starts) = parts_at {
        ticks.retain(|t| starts.contains(&t.at));
    }
    let parts = parts(&ticks, words, text.len());
    for line in &mut lines {
        line.hits.sort_by_key(|h| h.at.start);
        let kind = profiles.iter().find(|p| p.id == line.id).map(|p| p.kind.as_str());
        line.thread = kind == Some(THREADS) || line.hits.iter().any(|h| matches!(h.mark, Mark::Opens | Mark::Closes));
        // Only planned so far: nothing to check yet.
        if line.hits.is_empty() {
            continue;
        }
        line.issues = issues(line, kind, words, quiet);
        line.issues.extend(feeling_issues(&line.feelings(), words));
        let limit = profiles.iter().find(|p| p.id == line.id).and_then(|p| p.away);
        let planned: Vec<usize> = part_notes.iter().filter(|n| n.id == line.id).map(|n| n.at.start).collect();
        // Threads have their own check (quiet while open), and an outer
        // one's meant to stay away while the inner ones play out.
        if !line.thread {
            line.issues.extend(away_issues(line, &parts, &planned, limit));
        }
    }
    nesting(&mut lines, words);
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
    Map { words, ticks, lines, parts, notes: part_notes }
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

/// A swing this far (or further)…
const SWING: i8 = 6;
/// …within this share of the story, or this many words if that's more.
const SWING_WITHIN_SHARE: usize = 20;
const SWING_WITHIN_WORDS: usize = 150;

/// What wants looking at in someone's feelings. Two marks aren't a
/// journey yet, so most checks wait for three.
fn feeling_issues(feelings: &[Feeling], words: usize) -> Vec<Issue> {
    let mut out = Vec::new();
    let (Some(first), Some(last)) = (feelings.first(), feelings.last()) else { return out };
    if feelings.len() >= 2 && feelings.iter().all(|f| f.value == first.value) {
        out.push(Issue::NeverMoves(first.value));
        return out;
    }
    if feelings.len() >= 3 {
        let steps: Vec<i8> = feelings.windows(2).map(|w| w[1].value - w[0].value).collect();
        if steps.iter().all(|&d| d >= 0) || steps.iter().all(|&d| d <= 0) {
            out.push(Issue::NoTurn { rising: last.value > first.value, from: first.value, to: last.value });
        } else if first.value == last.value {
            out.push(Issue::EndsWhereItBegan(first.value));
        }
    }
    let within = (words / SWING_WITHIN_SHARE).max(SWING_WITHIN_WORDS);
    for w in feelings.windows(2) {
        if (w[1].value - w[0].value).abs() >= SWING && w[1].word - w[0].word <= within {
            out.push(Issue::Swing { word: w[1].word, from: w[0].value, to: w[1].value });
        }
    }
    out
}

// ----- a folder as one story ------------------------------------------------------

/// One document of a folder read as one story: its id, and where its own
/// text is in the whole (after the part note naming it).
#[derive(Clone, Debug, PartialEq)]
pub struct Segment {
    pub id: String,
    pub at: Range<usize>,
    /// Where its part note's line starts.
    pub mark: usize,
}

/// A folder's documents (id, title, text) as one story: each starts with a
/// part note naming it, so each is a part. Returns the text and where each
/// document is in it.
pub fn joined(docs: &[(String, String, String)]) -> (String, Vec<Segment>) {
    let mut out = String::new();
    let mut segments = Vec::new();
    for (id, title, text) in docs {
        let mark = out.len();
        let name = title.replace("-->", "\u{2014}>").replace('\n', " ");
        out.push_str(&format!("<!-- part: {} -->\n", name.trim()));
        let start = out.len();
        out.push_str(text);
        let end = out.len();
        if !out.ends_with('\n') {
            out.push('\n');
        }
        out.push('\n');
        segments.push(Segment { id: id.clone(), at: start..end, mark });
    }
    (out, segments)
}

/// A place in the joined text as a document and a place in its own text.
pub fn place_in(segments: &[Segment], at: &Range<usize>) -> Option<(String, Range<usize>)> {
    let s = segments.iter().rev().find(|s| s.mark <= at.start)?;
    let local = |b: usize| b.saturating_sub(s.at.start).min(s.at.len());
    Some((s.id.clone(), local(at.start)..local(at.end.max(at.start))))
}

// ----- story shapes ----------------------------------------------------------------

/// The classic shapes a story's fortunes take (Vonnegut's, and the six
/// Reagan and others found in thousands of stories), for a character's
/// Feelings line to be held up against.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    RagsToRiches,
    Tragedy,
    ManInAHole,
    Icarus,
    Cinderella,
    Oedipus,
}

/// Samples a line and a shape are compared at.
const SHAPE_SAMPLES: usize = 60;
/// A line reads like its closest shape only this near (mean distance, on a 0–1 scale).
const READS_LIKE: f32 = 0.22;
/// A line has left its shape where they're this far apart (0–1).
const OFF_SHAPE: f32 = 0.55;

impl Shape {
    pub const ALL: [Shape; 6] = [Shape::RagsToRiches, Shape::Tragedy, Shape::ManInAHole, Shape::Icarus, Shape::Cinderella, Shape::Oedipus];

    pub fn name(self) -> &'static str {
        match self {
            Shape::RagsToRiches => "Rags to Riches",
            Shape::Tragedy => "Tragedy",
            Shape::ManInAHole => "Man in a Hole",
            Shape::Icarus => "Icarus",
            Shape::Cinderella => "Cinderella",
            Shape::Oedipus => "Oedipus",
        }
    }

    /// How it moves, in plain words.
    pub fn movement(self) -> &'static str {
        match self {
            Shape::RagsToRiches => "rises",
            Shape::Tragedy => "falls",
            Shape::ManInAHole => "falls, then rises",
            Shape::Icarus => "rises, then falls",
            Shape::Cinderella => "rises, falls, rises",
            Shape::Oedipus => "falls, rises, falls",
        }
    }

    /// As kept in a document's details.
    pub fn id(self) -> &'static str {
        match self {
            Shape::RagsToRiches => "rags-to-riches",
            Shape::Tragedy => "tragedy",
            Shape::ManInAHole => "man-in-a-hole",
            Shape::Icarus => "icarus",
            Shape::Cinderella => "cinderella",
            Shape::Oedipus => "oedipus",
        }
    }

    pub fn from_id(id: &str) -> Option<Shape> {
        Shape::ALL.into_iter().find(|s| s.id() == id)
    }

    /// Its turning points, evenly spaced from start to end, 0 low to 1 high.
    fn points(self) -> &'static [f32] {
        match self {
            Shape::RagsToRiches => &[0.0, 1.0],
            Shape::Tragedy => &[1.0, 0.0],
            Shape::ManInAHole => &[0.75, 0.0, 1.0],
            Shape::Icarus => &[0.25, 1.0, 0.0],
            Shape::Cinderella => &[0.0, 0.8, 0.2, 1.0],
            Shape::Oedipus => &[1.0, 0.2, 0.8, 0.0],
        }
    }

    /// How high it is `t` of the way along (0 to 1), 0 low to 1 high,
    /// easing smoothly between its turning points.
    pub fn at(self, t: f32) -> f32 {
        let points = self.points();
        let t = t.clamp(0.0, 1.0) * (points.len() - 1) as f32;
        let i = (t.floor() as usize).min(points.len() - 2);
        let f = t - i as f32;
        let ease = (1.0 - (f * std::f32::consts::PI).cos()) / 2.0;
        points[i] + (points[i + 1] - points[i]) * ease
    }
}

/// A line's feelings, sampled from its first to the story's end (joined
/// point to point, as a journey's read, and holding after the last), and
/// scaled 0 (its lowest) to 1 (its highest).
/// `None` when there's no journey to compare: under three feelings, or
/// all the same.
fn sampled(feelings: &[Feeling], words: usize) -> Option<Vec<f32>> {
    let first = feelings.first()?;
    let (lo, hi) = feelings.iter().fold((i8::MAX, i8::MIN), |(lo, hi), f| (lo.min(f.value), hi.max(f.value)));
    if feelings.len() < 3 || lo == hi {
        return None;
    }
    let end = words.max(feelings.last()?.word + 1);
    let span = (end - first.word).max(1) as f32;
    Some(
        (0..SHAPE_SAMPLES)
            .map(|k| {
                let word = first.word as f32 + span * k as f32 / (SHAPE_SAMPLES - 1) as f32;
                let after = feelings.iter().position(|f| f.word as f32 > word);
                let value = match after {
                    None => f32::from(feelings.last().map_or(first.value, |f| f.value)),
                    Some(0) => f32::from(first.value),
                    Some(j) => {
                        let (a, b) = (&feelings[j - 1], &feelings[j]);
                        let t = (word - a.word as f32) / (b.word - a.word).max(1) as f32;
                        f32::from(a.value) + f32::from(b.value - a.value) * t
                    }
                };
                (value - f32::from(lo)) / f32::from(hi - lo)
            })
            .collect(),
    )
}

fn distance(line: &[f32], shape: Shape) -> f32 {
    line.iter().enumerate().map(|(k, v)| (v - shape.at(k as f32 / (SHAPE_SAMPLES - 1) as f32)).abs()).sum::<f32>() / line.len() as f32
}

/// The classic shape a line of feelings is nearest, if it's near one.
pub fn reads_like(feelings: &[Feeling], words: usize) -> Option<Shape> {
    let line = sampled(feelings, words)?;
    Shape::ALL.into_iter().map(|s| (s, distance(&line, s))).filter(|(_, d)| *d <= READS_LIKE).min_by(|a, b| a.1.total_cmp(&b.1)).map(|(s, _)| s)
}

/// Where a line is furthest from the shape chosen for it, if it's far:
/// the word, and whether the line is above the shape there.
pub fn off_shape(feelings: &[Feeling], words: usize, shape: Shape) -> Option<(usize, bool)> {
    let line = sampled(feelings, words)?;
    let (k, gap) = line.iter().enumerate().map(|(k, v)| (k, v - shape.at(k as f32 / (SHAPE_SAMPLES - 1) as f32))).max_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))?;
    if gap.abs() < OFF_SHAPE {
        return None;
    }
    let first = feelings.first()?.word;
    let end = words.max(feelings.last()?.word + 1);
    // The word the sample stands for, moved to the feeling that set it.
    let word = first + (end - first) * k / (SHAPE_SAMPLES - 1);
    let word = feelings.iter().rev().find(|f| f.word <= word).map_or(word, |f| f.word);
    Some((word, gap > 0.0))
}

/// A story shape chosen for a line, by its key in a document's details.
pub fn shape_key(line: &Line) -> String {
    if line.id.is_empty() { line.title.to_lowercase() } else { line.id.clone() }
}

/// The key the whole story's shape is kept under in a document's details.
pub const STORY_KEY: &str = "(the story)";

impl Map {
    /// The whole story's line: at each feeling marked, the average of
    /// where everyone with a feeling so far stands (each holds until their
    /// next), rounded. A point only where it changes. Empty with fewer
    /// than two people with feelings: one person's line is theirs alone.
    pub fn story_line(&self) -> Vec<Feeling> {
        let lines: Vec<Vec<Feeling>> = self.lines.iter().map(Line::feelings).filter(|f| !f.is_empty()).collect();
        if lines.len() < 2 {
            return Vec::new();
        }
        let mut events: Vec<(usize, usize, &Feeling)> = lines.iter().enumerate().flat_map(|(i, l)| l.iter().map(move |f| (f.word, i, f))).collect();
        events.sort_by_key(|(word, i, _)| (*word, *i));
        let mut now: Vec<Option<i8>> = vec![None; lines.len()];
        let mut out: Vec<Feeling> = Vec::new();
        let mut k = 0;
        while k < events.len() {
            let word = events[k].0;
            let at = events[k].2.at.clone();
            while k < events.len() && events[k].0 == word {
                now[events[k].1] = Some(events[k].2.value);
                k += 1;
            }
            let known: Vec<i8> = now.iter().flatten().copied().collect();
            let mean = known.iter().map(|&v| f32::from(v)).sum::<f32>() / known.len() as f32;
            let value = mean.round() as i8;
            if out.last().is_none_or(|f| f.value != value) {
                out.push(Feeling { word, value, at });
            }
        }
        out
    }
}

/// Add the "left its shape" checks for the shapes chosen in `shapes`
/// (a document's details).
pub fn check_shapes(map: &mut Map, shapes: &std::collections::BTreeMap<String, String>) {
    let words = map.words;
    for line in &mut map.lines {
        let Some(shape) = shapes.get(&shape_key(line)).and_then(|id| Shape::from_id(id)) else { continue };
        if let Some((word, above)) = off_shape(&line.feelings(), words, shape) {
            line.issues.push(Issue::OffShape { word, shape, above });
        }
    }
}

/// The part a byte of the text is in.
pub fn part_at(parts: &[StoryPart], byte: usize) -> Option<usize> {
    parts.iter().position(|p| p.at.contains(&byte)).or_else(|| parts.last().filter(|p| byte >= p.at.end).map(|_| parts.len() - 1))
}

/// Stretches of parts someone's gone from, after first turning up: as
/// many as `limit` parts or more (by default, half the story's parts, two
/// at least). A part not written yet doesn't count either way; a note
/// planning them into a part (`planned`, its bytes) counts as there.
fn away_issues(line: &Line, parts: &[StoryPart], planned: &[usize], limit: Option<usize>) -> Vec<Issue> {
    let limit = match limit {
        Some(0) => return Vec::new(),
        Some(n) => n,
        None => parts.len().div_ceil(2).max(2),
    };
    if parts.len() < 2 {
        return Vec::new();
    }
    let mut here = vec![false; parts.len()];
    for at in line.hits.iter().map(|h| h.at.start).chain(planned.iter().copied()) {
        if let Some(j) = part_at(parts, at) {
            here[j] = true;
        }
    }
    let Some(first) = here.iter().position(|&h| h) else { return Vec::new() };
    let mut out = Vec::new();
    let mut run: Option<(usize, usize, usize)> = None; // (from, to, parts counted)
    for j in first + 1..parts.len() {
        if here[j] {
            if let Some((from, to, n)) = run.take()
                && n >= limit
            {
                out.push(Issue::Away { from, to });
            }
        } else if parts[j].words() > 0 {
            run = Some(match run {
                Some((from, _, n)) => (from, j, n + 1),
                None => (j, j, 1),
            });
        }
    }
    if let Some((from, to, n)) = run
        && n >= limit
    {
        out.push(Issue::Away { from, to });
    }
    out
}

// ----- a plot's beats ----------------------------------------------------------------

/// A beat of a plot structure, and where it falls: a share of the way in.
/// `paced`: the structure says where; otherwise its beats are spread evenly.
#[derive(Clone, Debug, PartialEq)]
pub struct Beat {
    pub name: &'static str,
    pub about: &'static str,
    pub share: f32,
    pub paced: bool,
}

/// The Build a Plot structures the Story Map can hold a story up against
/// (not the Snowflake Method: its steps are a way of working, not beats).
pub fn structures() -> impl Iterator<Item = &'static crate::guide::Guide> {
    crate::plot::GUIDES.iter().filter(|g| !g.name.starts_with("The Snowflake"))
}

/// A structure's beats, by its name.
pub fn beats(structure: &str) -> Vec<Beat> {
    let Some(guide) = structures().find(|g| g.name == structure) else { return Vec::new() };
    let steps = guide.steps();
    let paced = steps.iter().any(|(_, s)| s.share.is_some());
    let n = steps.len().max(1);
    steps
        .iter()
        .enumerate()
        .filter_map(|(i, (_, s))| {
            let share = if paced { s.share? } else { i as f32 / n as f32 };
            Some(Beat { name: s.name, about: s.about, share, paced })
        })
        .collect()
}

/// The classic shape a structure's story takes, where it has a clear one.
pub fn structure_shape(structure: &str) -> Option<Shape> {
    match structure {
        "Story Circle" | "The Hero's Journey" => Some(Shape::ManInAHole),
        "Freytag's Pyramid" => Some(Shape::Icarus),
        "Save the Cat!" | "Romancing the Beat" => Some(Shape::Cinderella),
        "Seven Points" => Some(Shape::RagsToRiches),
        _ => None,
    }
}

/// A part named for a beat that starts far from where the beat falls.
#[derive(Clone, Debug, PartialEq)]
pub struct Pacing {
    pub part: usize,
    pub beat: &'static str,
    /// Where the beat's meant to fall, and where the part starts, as shares.
    pub meant: f32,
    pub at: f32,
}

/// How far from its beat a part can start before it's said: a tenth of the story.
const PACING_SLACK: f32 = 0.10;

/// The parts named for beats (as Build a Plot's headings name them) that
/// start more than a tenth of the story away from where the beat falls.
pub fn pacing(map: &Map, beats: &[Beat]) -> Vec<Pacing> {
    if map.words == 0 || !beats.iter().any(|b| b.paced) {
        return Vec::new();
    }
    map.parts
        .iter()
        .enumerate()
        .filter(|(_, p)| p.words() > 0 || p.from > 0)
        .filter_map(|(i, p)| {
            let beat = beats.iter().find(|b| b.name.eq_ignore_ascii_case(p.name.trim()))?;
            let at = p.from as f32 / map.words as f32;
            ((at - beat.share).abs() > PACING_SLACK).then_some(Pacing { part: i, beat: beat.name, meant: beat.share, at })
        })
        .collect()
}

// ----- threads as brackets -------------------------------------------------------------

/// A thread's open stretch, laid out as a bracket: which row of the map
/// it's from, its words, whether it closes, how deep it's nested, the
/// row it's drawn on, and the stretches it crosses (by index: they
/// overlap without one holding the other, so they close out of order).
#[derive(Clone, Debug, PartialEq)]
pub struct Bracket {
    pub line: usize,
    pub from: usize,
    pub to: usize,
    pub closed: bool,
    pub depth: usize,
    pub row: usize,
    pub crosses: Vec<usize>,
}

/// The threads' open stretches as nested brackets: an outer one on a row
/// above those opened inside it, side by side where they don't overlap.
pub fn brackets(map: &Map) -> Vec<Bracket> {
    let mut out: Vec<Bracket> = map
        .lines
        .iter()
        .enumerate()
        .filter(|(_, l)| l.thread)
        .flat_map(|(i, l)| l.open_stretches(map.words).into_iter().map(move |(from, to, closed)| Bracket { line: i, from, to, closed, depth: 0, row: 0, crosses: Vec::new() }))
        .collect();
    // Outer first: by where they open, the longer first.
    out.sort_by_key(|b| (b.from, std::cmp::Reverse(b.to)));
    let holds = |a: &Bracket, b: &Bracket| a.from <= b.from && b.to <= a.to && (a.from, a.to) != (b.from, b.to);
    for i in 0..out.len() {
        let (depth, crosses): (usize, Vec<usize>) = {
            let b = &out[i];
            let depth = out.iter().filter(|a| holds(a, b)).count();
            let crosses = out.iter().enumerate().filter(|(j, a)| *j != i && a.from < b.to && b.from < a.to && !holds(a, b) && !holds(b, a)).map(|(j, _)| j).collect();
            (depth, crosses)
        };
        // Below whatever holds it, on the first row free over its stretch.
        let below = out[..i].iter().filter(|a| holds(a, &out[i])).map(|a| a.row + 1).max().unwrap_or(0);
        let mut row = below;
        while out[..i].iter().any(|a| a.row == row && a.from < out[i].to && out[i].from < a.to) {
            row += 1;
        }
        let b = &mut out[i];
        b.depth = depth;
        b.crosses = crosses;
        b.row = row;
    }
    out
}

/// Threads that close out of order: one closing while a thread opened
/// inside it is still open (and closes later).
fn nesting(lines: &mut [Line], words: usize) {
    let stretches: Vec<Vec<(usize, usize, bool)>> = lines.iter().map(|l| if l.thread { l.open_stretches(words) } else { Vec::new() }).collect();
    for (i, outer) in stretches.iter().enumerate() {
        for &(opened, closed, done) in outer {
            if !done {
                continue;
            }
            let inner = stretches.iter().enumerate().filter(|(j, _)| *j != i).find_map(|(j, other)| {
                other.iter().any(|&(o, c, d)| d && opened < o && o < closed && closed < c).then(|| lines[j].title.clone())
            });
            if let Some(inner) = inner {
                lines[i].issues.push(Issue::ClosesFirst { word: closed, inner });
            }
        }
    }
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
        if let Some(name) = part_note(trimmed) {
            out.push(Tick { word: word_at(at), label: name, at, note: true });
        } else if sloth_core::markdown::heading_level(trimmed).is_some() {
            out.push(Tick { word: word_at(at), label: trimmed.trim_start_matches('#').trim().to_owned(), at, note: false });
        } else if !trimmed.is_empty() && sloth_core::markdown::is_scene_break(trimmed) {
            out.push(Tick { word: word_at(at), label: String::new(), at, note: false });
        }
        at += line.len();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile(id: &str, title: &str, kind: &str, names: &[&str]) -> Profile {
        Profile { id: id.into(), title: title.into(), kind: kind.into(), item: String::new(), names: names.iter().map(|s| s.to_string()).collect(), away: None }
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
    fn part_notes_headings_and_breaks_make_the_parts() {
        assert_eq!(part_note("<!-- part: The ferry -->"), Some("The ferry".into()));
        assert_eq!(part_note("  <!-- Part -->"), Some(String::new()));
        assert_eq!(part_note("<!-- partly cloudy -->"), None);
        assert_eq!(part_note("<!-- a note -->"), None);
        let text = "One two three.\n<!-- part: The ferry -->\nFour five.\n#\nSix seven eight nine.";
        let m = map(text, &[], |_| None);
        assert_eq!(m.words, 9);
        assert_eq!(
            m.parts,
            [
                StoryPart { name: "Part 1".into(), from: 0, to: 3, at: 0..15 },
                StoryPart { name: "The ferry".into(), from: 3, to: 5, at: 15..51 },
                StoryPart { name: "Part 3".into(), from: 5, to: 9, at: 51..74 },
            ]
        );
        assert!(map("No parts here.", &[], |_| None).parts.is_empty());
    }

    #[test]
    fn notes_about_someone_are_plans_in_their_part() {
        assert_eq!(plan_note("<!-- Mara: lies about the letter -->"), Some(("Mara", "lies about the letter")));
        assert_eq!(plan_note("<!-- part: The ferry -->"), None);
        assert_eq!(plan_note("<!-- Fix this. Then: that -->"), None, "a sentence, not a name");
        let text = "<!-- part: Setup -->\nMara woke.\n\n<!-- Tom: arrives late -->\n\n<!-- part: The storm -->\n\n<!-- part: After -->\nShe slept.\n";
        let profiles = [profile("m", "Mara", CHARACTERS, &["Mara"]), profile("t", "Tom", CHARACTERS, &["Tom"])];
        let m = map(text, &profiles, |inner| profiles.iter().find(|p| p.title.eq_ignore_ascii_case(inner)).map(|p| p.id.clone()));
        // The storm is planned but not written: a part still.
        assert_eq!(m.parts.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["Setup", "The storm", "After"]);
        // Tom's only in a note: a row, with nothing to warn about.
        let tom = m.lines.iter().find(|l| l.title == "Tom").expect("a row for Tom");
        assert!(tom.hits.is_empty() && tom.issues.is_empty());
        assert_eq!(m.notes.len(), 1);
        assert_eq!((m.notes[0].id.as_str(), m.notes[0].text.as_str()), ("t", "arrives late"));

        // Write one into the storm, change it, take it out.
        let storm = &m.parts[1];
        let planned = set_plan_note(text, storm, None, "Mara", "nearly  drowns");
        assert!(planned.contains("<!-- part: The storm -->\n\n<!-- Mara: nearly drowns -->\n\n<!-- part: After -->"), "{planned}");
        let m2 = map(&planned, &profiles, |inner| profiles.iter().find(|p| p.title.eq_ignore_ascii_case(inner)).map(|p| p.id.clone()));
        let note = m2.notes.iter().find(|n| n.id == "m").unwrap();
        let changed = set_plan_note(&planned, &m2.parts[1], Some(note), "Mara", "drowns");
        assert!(changed.contains("<!-- Mara: drowns -->") && !changed.contains("nearly"));
        let m3 = map(&changed, &profiles, |inner| profiles.iter().find(|p| p.title.eq_ignore_ascii_case(inner)).map(|p| p.id.clone()));
        let gone = set_plan_note(&changed, &m3.parts[1], m3.notes.iter().find(|n| n.id == "m"), "Mara", "  ");
        assert_eq!(gone, text, "back as it was");
    }

    #[test]
    fn someone_gone_for_parts_is_noticed() {
        let text = "<!-- part: One -->\nMara woke.\n<!-- part: Two -->\nRain fell.\n<!-- part: Three -->\nWind blew.\n<!-- part: Four -->\nFog came.\n<!-- part: Five -->\nMara slept.\n";
        let profiles = [profile("m", "Mara", CHARACTERS, &["Mara"])];
        let m = map(text, &profiles, |_| None);
        let mara = &m.lines[0];
        assert_eq!(mara.issues, [Issue::Away { from: 1, to: 3 }], "gone for three of five");
        // Her own limit: four or more, so not this time; 0 never.
        let mut strict = profiles.clone();
        strict[0].away = Some(4);
        assert!(map(text, &strict, |_| None).lines[0].issues.is_empty());
        // Planned into a part: there.
        let planned = text.replace("Wind blew.", "Wind blew.\n<!-- Mara: dreams of the sea -->");
        let m = map(&planned, &profiles, |inner| (inner == "Mara").then(|| "m".to_owned()));
        assert!(m.lines[0].issues.is_empty(), "{:?}", m.lines[0].issues);
    }

    #[test]
    fn a_plots_beats_and_where_parts_named_for_them_fall() {
        let cat = beats("Save the Cat!");
        assert!(cat.len() > 10 && cat.iter().all(|b| b.paced));
        let midpoint = cat.iter().find(|b| b.name == "Midpoint").expect("a midpoint");
        assert!((midpoint.share - 0.5).abs() < 0.01);
        // Not paced: spread evenly.
        let spine = beats("Story Spine");
        assert!(!spine.is_empty() && spine.iter().all(|b| !b.paced));
        assert_eq!(spine[0].share, 0.0);
        assert!(beats("The Snowflake Method").is_empty());
        assert_eq!(structure_shape("Story Circle"), Some(Shape::ManInAHole));

        // A part named Midpoint, starting at 80%: far from where it falls.
        let text = format!("<!-- part: Opening Image -->\n{}\n<!-- part: Midpoint -->\n{}\n", "word ".repeat(80), "word ".repeat(20));
        let m = map(&text, &[], |_| None);
        let off = pacing(&m, &cat);
        assert_eq!(off.len(), 1);
        assert_eq!((off[0].part, off[0].beat), (1, "Midpoint"));
        assert!((off[0].at - 0.8).abs() < 0.01);
    }

    #[test]
    fn threads_as_nested_brackets() {
        let text = "[[Outer|opens]] a b [[Inner|opens]] c [[Inner|closes]] d [[Other|opens]] e [[Outer|closes]] f [[Other|closes]] g";
        let m = map(text, &[], |_| None);
        let b = brackets(&m);
        let by = |name: &str| b.iter().find(|x| m.lines[x.line].title == name).unwrap();
        assert_eq!((by("Outer").depth, by("Outer").row), (0, 0));
        assert_eq!((by("Inner").depth, by("Inner").row), (1, 1));
        // Other opens inside Outer and closes after it: they cross.
        assert_eq!(by("Other").crosses.len(), 1);
        assert!(by("Other").row >= 1);
        assert!(by("Outer").crosses.len() == 1 && by("Inner").crosses.is_empty());
    }

    #[test]
    fn a_folder_read_as_one_story_has_a_part_per_document() {
        let docs = vec![
            ("a".to_owned(), "The Quay".to_owned(), "# A heading inside\nMara woke.".to_owned()),
            ("b".to_owned(), "The Storm".to_owned(), "Rain. [[Mara|-2]]\n".to_owned()),
        ];
        let (text, segments) = joined(&docs);
        let starts: Vec<usize> = segments.iter().map(|s| s.mark).collect();
        let m = map_with(&text, &[], |_| None, Some(&starts));
        assert_eq!(m.parts.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["The Quay", "The Storm"], "not the heading inside");
        // The feeling's place, back in its own document.
        let feel = m.lines[0].hits[0].at.clone();
        let (doc, local) = place_in(&segments, &feel).unwrap();
        assert_eq!(doc, "b");
        assert_eq!(&docs[1].2[local], "[[Mara|-2]]");
    }

    #[test]
    fn threads_close_in_the_reverse_order_they_opened() {
        let none = |_: &str| None;
        // The boat opens inside the debt, but the debt closes first.
        let text = "[[The debt|opens]] one [[The boat|opens]] two [[The debt|closes]] three [[The boat|closes]] four";
        let m = map(text, &[], none);
        let debt = m.lines.iter().find(|l| l.title == "The debt").unwrap();
        assert_eq!(debt.issues, [Issue::ClosesFirst { word: 2, inner: "The boat".into() }]);
        assert!(m.lines.iter().find(|l| l.title == "The boat").unwrap().issues.is_empty());
        // Nested properly: nothing to say.
        let text = "[[The debt|opens]] one [[The boat|opens]] two [[The boat|closes]] three [[The debt|closes]] four";
        assert!(map(text, &[], none).lines.iter().all(|l| l.issues.is_empty()));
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

    fn journey(values: &[(usize, i8)]) -> Vec<Feeling> {
        values.iter().map(|&(word, value)| Feeling { word, value, at: 0..0 }).collect()
    }

    #[test]
    fn shapes_ease_between_their_turns() {
        assert_eq!(Shape::ManInAHole.at(0.5), 0.0);
        assert_eq!(Shape::RagsToRiches.at(0.0), 0.0);
        assert_eq!(Shape::RagsToRiches.at(1.0), 1.0);
        assert!((Shape::Tragedy.at(0.5) - 0.5).abs() < 1e-6);
        for s in Shape::ALL {
            assert_eq!(Shape::from_id(s.id()), Some(s));
        }
    }

    #[test]
    fn a_line_reads_like_its_nearest_shape() {
        let hole = journey(&[(0, 2), (300, -1), (500, -4), (700, 0), (900, 4)]);
        assert_eq!(reads_like(&hole, 1000), Some(Shape::ManInAHole));
        let icarus = journey(&[(0, -2), (300, 2), (500, 5), (700, 0), (900, -5)]);
        assert_eq!(reads_like(&icarus, 1000), Some(Shape::Icarus));
        let rise = journey(&[(0, -4), (400, -1), (800, 3)]);
        assert_eq!(reads_like(&rise, 1000), Some(Shape::RagsToRiches));
        // Not a journey: too few, or never moving.
        assert_eq!(reads_like(&journey(&[(0, -4), (500, 4)]), 1000), None);
        assert_eq!(reads_like(&journey(&[(0, 1), (500, 1), (900, 1)]), 1000), None);
    }

    #[test]
    fn a_line_off_its_shape_says_where() {
        // Meant as Man in a Hole, but up again at the bottom of it.
        let bump = journey(&[(0, 4), (200, 1), (350, 0), (450, 5), (550, 0), (700, 2), (850, 4), (950, 5)]);
        let (word, above) = off_shape(&bump, 1000, Shape::ManInAHole).expect("off its shape");
        assert!(above, "higher than the hole");
        assert_eq!(word, 450, "at the feeling that rose");
        let hole = journey(&[(0, 2), (300, -1), (500, -4), (700, 0), (900, 4)]);
        assert_eq!(off_shape(&hole, 1000, Shape::ManInAHole), None);
    }

    #[test]
    fn the_story_line_averages_everyone_so_far() {
        let line = |title: &str, feels: &[(usize, i8)]| Line {
            id: String::new(),
            title: title.into(),
            item: String::new(),
            thread: false,
            hits: feels.iter().map(|&(word, v)| Hit { at: word..word + 1, word, mark: Mark::Feels(v) }).collect(),
            issues: Vec::new(),
        };
        let mut map = Map { words: 1000, ticks: Vec::new(), lines: vec![line("Mara", &[(0, 2), (500, -4)]), line("Tom", &[(100, 4), (800, 4)])], parts: Vec::new(), notes: Vec::new() };
        let story: Vec<(usize, i8)> = map.story_line().iter().map(|f| (f.word, f.value)).collect();
        // Mara alone at first; then both (3); Mara falls ((−4+4)/2 = 0); Tom's same again: no new point.
        assert_eq!(story, [(0, 2), (100, 3), (500, 0)]);
        map.lines.pop();
        assert!(map.story_line().is_empty(), "one person isn't the whole story");
    }

    #[test]
    fn numbers_are_feelings() {
        assert_eq!(feeling("-3"), Some(-3));
        assert_eq!(feeling("+2"), Some(2));
        assert_eq!(feeling("0"), Some(0));
        assert_eq!(feeling(" feels \u{2212}4 "), Some(-4));
        assert_eq!(feeling("Feeling +1"), Some(1));
        assert_eq!(feeling("9"), Some(5), "held to the scale");
        assert_eq!(feeling("p. 47"), None);
        assert_eq!(feeling("opens"), None);

        let ps = [profile("m", "Mara", CHARACTERS, &["Mara"])];
        let m = map("Mara woke. [[Mara|+2]] The letter. [[Mara|-3]] Mara slept.", &ps, resolver(&ps));
        let mara = &m.lines[0];
        assert_eq!(mara.hits.iter().map(|h| h.mark).collect::<Vec<_>>(), [Mark::Mention, Mark::Feels(2), Mark::Feels(-3), Mark::Mention]);
        let f = mara.feelings();
        assert_eq!(f.iter().map(|f| (f.word, f.value)).collect::<Vec<_>>(), [(2, 2), (4, -3)]);
        assert!(!mara.thread, "a feeling doesn't make a thread");
    }

    #[test]
    fn a_journey_that_never_moves_never_turns_or_comes_back() {
        let ps = [profile("m", "Mara", CHARACTERS, &[])];
        let issues = |text: &str| map(text, &ps, resolver(&ps)).lines[0].issues.clone();
        let filler = "word ".repeat(200);
        let at = |values: &[&str]| values.iter().map(|v| format!("[[Mara|{v}]] {filler}")).collect::<String>();
        assert_eq!(issues(&at(&["-1", "-1"])), [Issue::NeverMoves(-1)]);
        assert_eq!(issues(&at(&["-2", "0", "3"])), [Issue::NoTurn { rising: true, from: -2, to: 3 }]);
        assert_eq!(issues(&at(&["1", "-4", "1"])), [Issue::EndsWhereItBegan(1)]);
        assert!(issues(&at(&["1", "-4", "3"])).is_empty(), "a real journey");
        assert!(issues(&at(&["2"])).is_empty(), "one mark isn't a journey");
        // Down six in a few words.
        assert_eq!(
            issues("[[Mara|3]] word word [[Mara|-3]] word word [[Mara|0]]"),
            [Issue::Swing { word: 2, from: 3, to: -3 }]
        );
    }

    #[test]
    fn headings_and_breaks_are_ticks() {
        let m = map("# One\n\nFirst part.\n\n* * *\n\nSecond part.", &[], |_| None);
        assert_eq!(m.ticks.iter().map(|t| (t.word, t.label.as_str())).collect::<Vec<_>>(), [(0, "One"), (3, "")]);
    }
}
