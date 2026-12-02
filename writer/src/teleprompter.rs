//! The Teleprompter: a document (or a folder's documents, in order) as
//! prose to read aloud, scrolling past a reading line at a speed in words
//! per minute. This is the script side: what's read, what's a cue, and
//! how long each part takes. teleprompter_ui.rs shows it.
//!
//! What's kept: the paragraphs, with their italics and bold. Comments and
//! `[[tags]]` go. `<!-- notes -->` become cues ("pause", "slow down"),
//! shown dim, with a switch to hide them. Headings (and, for a folder,
//! each document's title) are section markers, not read. A scene break
//! is a pause.

use sloth_core::markdown;

/// The reading speed to begin with, in words per minute (an unhurried
/// speaking pace).
pub const DEFAULT_WPM: u32 = 140;
/// The slowest and fastest it goes.
pub const WPM_RANGE: std::ops::RangeInclusive<u32> = 60..=300;
/// The text size to begin with, in points.
pub const DEFAULT_SIZE: f32 = 48.0;
/// The smallest and largest text.
pub const SIZE_RANGE: std::ops::RangeInclusive<f32> = 24.0..=120.0;

/// How long a marker, a cue on its own line and a scene break hold the
/// text still, counted in words (so they last longer at a slower pace).
const MARKER_BEATS: f64 = 3.0;
const CUE_BEATS: f64 = 3.0;
const BREAK_BEATS: f64 = 6.0;

/// A run of a paragraph.
#[derive(Debug, Clone, PartialEq)]
pub enum Piece {
    Text { text: String, italic: bool, bold: bool },
    /// A note within the paragraph, as a cue.
    Cue(String),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Block {
    /// A heading, or a document's title: where you are, not read.
    Marker(String),
    Paragraph(Vec<Piece>),
    /// A note on a line of its own.
    Cue(String),
    /// A scene break: a pause.
    Break,
}

/// A block, and where it came from: the document and the character its
/// line starts at, so Esc can put the cursor back there.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub block: Block,
    pub doc: String,
    pub at: usize,
}

impl Block {
    /// The words to read in it.
    pub fn words(&self) -> usize {
        match self {
            Block::Paragraph(pieces) => pieces
                .iter()
                .map(|p| match p {
                    Piece::Text { text, .. } => count_words(text),
                    Piece::Cue(_) => 0,
                })
                .sum(),
            _ => 0,
        }
    }

    /// How long it lasts, in words read (see the *_BEATS above). A cue
    /// takes no time when cues are hidden.
    pub fn beats(&self, cues: bool) -> f64 {
        match self {
            Block::Paragraph(_) => self.words() as f64,
            Block::Marker(_) => MARKER_BEATS,
            Block::Cue(_) if cues => CUE_BEATS,
            Block::Cue(_) => 0.0,
            Block::Break => BREAK_BEATS,
        }
    }

    /// Shown at all (a cue only when cues are).
    pub fn shown(&self, cues: bool) -> bool {
        cues || !matches!(self, Block::Cue(_))
    }
}

fn count_words(text: &str) -> usize {
    text.split_whitespace().filter(|w| w.chars().any(char::is_alphanumeric)).count()
}

/// A note's words as a cue: without its marks, on one line.
fn cue_text(note: &str) -> String {
    let inner = note.strip_prefix("<!--").unwrap_or(note);
    let inner = inner.strip_suffix("-->").unwrap_or(inner);
    inner.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The script of some documents, in order: each is (id, title, text).
/// With `titles`, each document starts with its title as a marker.
pub fn script(docs: &[(String, String, String)], titles: bool) -> Vec<Line> {
    let mut out = Vec::new();
    for (id, title, text) in docs {
        if titles && !title.trim().is_empty() {
            out.push(Line { block: Block::Marker(title.trim().to_owned()), doc: id.clone(), at: 0 });
        }
        for (block, at) in document(text) {
            // One pause is enough: no break right after another, or first.
            if block == Block::Break && out.last().is_none_or(|l: &Line| matches!(l.block, Block::Break | Block::Marker(_))) {
                continue;
            }
            out.push(Line { block, doc: id.clone(), at });
        }
    }
    while out.last().is_some_and(|l| l.block == Block::Break) {
        out.pop();
    }
    out
}

/// One document's blocks, each with the character its line starts at.
fn document(text: &str) -> Vec<(Block, usize)> {
    let notes = markdown::note_ranges(text);
    let mut out = Vec::new();
    let mut start = 0;
    let mut chars = 0;
    for raw in text.split_inclusive('\n') {
        let line_start = start;
        let line_chars = chars;
        start += raw.len();
        chars += raw.chars().count();
        let line = raw.strip_suffix('\n').unwrap_or(raw);
        let line_end = line_start + line.len();
        // The line split at its notes: prose between, cues for the notes
        // that start on it (one carried on from above is already a cue).
        let mut segments: Vec<Result<&str, String>> = Vec::new();
        let mut at = line_start;
        for note in notes.iter().filter(|n| n.start < line_end && n.end > line_start) {
            if note.start > at {
                segments.push(Ok(&text[at..note.start]));
            }
            if note.start >= line_start {
                let cue = cue_text(&text[note.clone()]);
                if !cue.is_empty() {
                    segments.push(Err(cue));
                }
            }
            at = note.end.max(at);
        }
        if at < line_end {
            segments.push(Ok(&text[at..line_end]));
        }
        let prose: String = segments.iter().filter_map(|s| s.as_ref().ok().copied()).collect();
        let prose = markdown::strip_references(&markdown::strip_comments(&prose));
        let prose = prose.trim();
        if prose.is_empty() {
            out.extend(segments.into_iter().filter_map(Result::err).map(|cue| (Block::Cue(cue), line_chars)));
            continue;
        }
        if markdown::is_scene_break(prose) {
            out.push((Block::Break, line_chars));
        } else if markdown::heading_level(prose).is_some() {
            let heading = prose.trim_start_matches('#').trim();
            let words = crate::compile::spans(heading).into_iter().map(|s| s.text).collect::<String>();
            out.push((Block::Marker(words), line_chars));
        } else {
            let mut pieces = Vec::new();
            for segment in segments {
                match segment {
                    Ok(prose) => {
                        let prose = markdown::strip_references(&markdown::strip_comments(prose));
                        let prose = prose.trim();
                        let prose = prose.strip_prefix('>').map(str::trim_start).unwrap_or(prose);
                        if prose.is_empty() {
                            continue;
                        }
                        pieces.extend(crate::compile::spans(prose).into_iter().map(|s| Piece::Text { text: s.text, italic: s.italic, bold: s.bold }));
                    }
                    Err(cue) => pieces.push(Piece::Cue(cue)),
                }
            }
            out.push((Block::Paragraph(pieces), line_chars));
        }
    }
    out
}

/// Words per minute as minutes and seconds: "4 min 20 s", "40 s".
pub fn time_left(beats: f64, wpm: u32) -> String {
    let seconds = (beats.max(0.0) / wpm.max(1) as f64 * 60.0).round() as u64;
    match (seconds / 60, seconds % 60) {
        (0, s) => format!("{s} s"),
        (m, 0) => format!("{m} min"),
        (m, s) => format!("{m} min {s} s"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(text: &str) -> Vec<Block> {
        script(&[("a".into(), "Title".into(), text.into())], false).into_iter().map(|l| l.block).collect()
    }

    fn plain(text: &str) -> Piece {
        Piece::Text { text: text.into(), italic: false, bold: false }
    }

    #[test]
    fn prose_without_tags_or_comments() {
        let blocks = one("Mara woke [[Mara]] early.\n\nThe {==river==}{>>check<<} was high.\n");
        assert_eq!(blocks, vec![Block::Paragraph(vec![plain("Mara woke early.")]), Block::Paragraph(vec![plain("The river was high.")])]);
    }

    #[test]
    fn notes_become_cues_on_their_own_or_within() {
        let blocks = one("<!-- slow down -->\nShe waited. <!-- pause --> Then she ran.\n");
        assert_eq!(blocks, vec![Block::Cue("slow down".into()), Block::Paragraph(vec![plain("She waited."), Piece::Cue("pause".into()), plain("Then she ran.")])]);
    }

    #[test]
    fn a_note_over_several_lines_is_one_cue() {
        let blocks = one("<!-- a long\nnote -->\nWords.\n");
        assert_eq!(blocks, vec![Block::Cue("a long note".into()), Block::Paragraph(vec![plain("Words.")])]);
    }

    #[test]
    fn headings_are_markers_and_breaks_pauses() {
        let blocks = one("# Part One\n\nOne.\n\n***\n\n***\n\nTwo.\n\n***\n");
        assert_eq!(blocks, vec![Block::Marker("Part One".into()), Block::Paragraph(vec![plain("One.")]), Block::Break, Block::Paragraph(vec![plain("Two.")])]);
    }

    #[test]
    fn emphasis_is_kept() {
        let blocks = one("It was *never* hers.\n");
        let Block::Paragraph(pieces) = &blocks[0] else { panic!() };
        assert!(pieces.iter().any(|p| matches!(p, Piece::Text { text, italic: true, .. } if text == "never")));
    }

    #[test]
    fn a_folder_has_its_titles_and_where_each_line_starts() {
        let docs = vec![("a".to_owned(), "One".to_owned(), "Été.\n\nNext.\n".to_owned()), ("b".to_owned(), "Two".to_owned(), "More.\n".to_owned())];
        let lines = script(&docs, true);
        let found: Vec<_> = lines.iter().map(|l| (l.doc.as_str(), l.at)).collect();
        assert_eq!(found, vec![("a", 0), ("a", 0), ("a", 6), ("b", 0), ("b", 0)]);
        assert_eq!(lines[0].block, Block::Marker("One".into()));
    }

    #[test]
    fn timing() {
        assert_eq!(Block::Paragraph(vec![plain("one two three"), Piece::Cue("pause now".into())]).words(), 3);
        assert_eq!(Block::Cue("x".into()).beats(false), 0.0);
        assert_eq!(time_left(140.0, 140), "1 min");
        assert_eq!(time_left(70.0, 140), "30 s");
        assert_eq!(time_left(350.0, 140), "2 min 30 s");
    }
}
