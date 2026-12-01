//! Editing operations the text widget doesn't do itself: auto-indent,
//! indenting and outdenting lines, bracket matching, smart dashes, and
//! Markdown formatting (bold, italic, headings, quotes, notes, breaks), and
//! changing case.
//!
//! These are pure functions over the text and a selection (character
//! indices, like the text cursor), so they're easy to test. Each returns the
//! new text and the selection to put back.

use std::ops::Range;

use crate::find::{byte_to_char, char_to_byte};

/// The result of an edit.
#[derive(Debug, PartialEq, Eq)]
pub struct Edit {
    pub text: String,
    /// New selection, in characters.
    pub selection: Range<usize>,
}

/// What one level of indentation is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Indent {
    /// Insert spaces instead of a tab character.
    pub spaces: bool,
    /// Width of a tab stop, in columns.
    pub width: usize,
}

/// Byte offset of the start of the line containing `byte`.
fn line_start(text: &str, byte: usize) -> usize {
    text[..byte].rfind('\n').map_or(0, |i| i + 1)
}

/// Replace a character range with `insert`, leaving the cursor after it.
pub fn replace(text: &str, chars: Range<usize>, insert: &str) -> Edit {
    let (start, end) = (char_to_byte(text, chars.start), char_to_byte(text, chars.end));
    let mut out = String::with_capacity(text.len() + insert.len());
    out.push_str(&text[..start]);
    out.push_str(insert);
    out.push_str(&text[end..]);
    let cursor = chars.start + insert.chars().count();
    Edit {
        text: out,
        selection: cursor..cursor,
    }
}

/// Enter with auto-indent: a new line indented like the current one.
pub fn newline(text: &str, selection: Range<usize>) -> Edit {
    let start = char_to_byte(text, selection.start);
    let line = &text[line_start(text, start)..start];
    let indent: String = line.chars().take_while(|c| *c == ' ' || *c == '\t').collect();
    replace(text, selection, &format!("\n{indent}"))
}

/// Tab key. With a selection spanning lines, indent them; otherwise insert
/// one level of indentation (spaces up to the next tab stop, or a tab).
pub fn tab(text: &str, selection: Range<usize>, indent: Indent) -> Edit {
    if spans_lines(text, &selection) {
        return indent_lines(text, selection, indent);
    }
    let insert = if indent.spaces {
        let start = char_to_byte(text, selection.start);
        let column = text[line_start(text, start)..start].chars().count();
        " ".repeat(indent.width - column % indent.width)
    } else {
        "\t".to_owned()
    };
    replace(text, selection, &insert)
}

fn spans_lines(text: &str, selection: &Range<usize>) -> bool {
    let (start, end) = (char_to_byte(text, selection.start), char_to_byte(text, selection.end));
    text[start..end].contains('\n')
}

/// The byte ranges of the lines touched by a selection. A selection that
/// ends at the very start of a line doesn't include that line.
fn selected_lines(text: &str, selection: &Range<usize>) -> Vec<Range<usize>> {
    let start = char_to_byte(text, selection.start);
    let mut end = char_to_byte(text, selection.end);
    if end > start && text[..end].ends_with('\n') {
        end -= 1;
    }
    let mut lines = Vec::new();
    let mut pos = line_start(text, start);
    loop {
        let line_end = text[pos..].find('\n').map_or(text.len(), |i| pos + i);
        lines.push(pos..line_end);
        if line_end >= end || line_end == text.len() {
            break;
        }
        pos = line_end + 1;
    }
    lines
}

/// Indent every line in the selection by one level (blank lines are skipped).
pub fn indent_lines(text: &str, selection: Range<usize>, indent: Indent) -> Edit {
    let unit = if indent.spaces { " ".repeat(indent.width) } else { "\t".to_owned() };
    edit_lines(text, selection, |line| {
        if line.trim().is_empty() { (0, String::new()) } else { (0, unit.clone()) }
    })
}

/// Remove one level of indentation from every line in the selection.
pub fn outdent_lines(text: &str, selection: Range<usize>, indent: Indent) -> Edit {
    edit_lines(text, selection, |line| {
        let remove = if line.starts_with('\t') {
            1
        } else {
            line.chars().take(indent.width).take_while(|c| *c == ' ').count()
        };
        (remove, String::new())
    })
}

/// Apply `change` to the start of each selected line: it returns how many
/// bytes to remove there and what to insert. Keeps the selection on the
/// same text where possible.
fn edit_lines(
    text: &str,
    selection: Range<usize>,
    change: impl Fn(&str) -> (usize, String),
) -> Edit {
    let lines = selected_lines(text, &selection);
    let (sel_start, sel_end) = (char_to_byte(text, selection.start), char_to_byte(text, selection.end));

    let mut out = String::with_capacity(text.len() + lines.len() * 4);
    let mut last = 0;
    // Byte deltas, to move the selection ends.
    let (mut start_shift, mut end_shift) = (0isize, 0isize);
    for line in &lines {
        let (remove, insert) = change(&text[line.clone()]);
        out.push_str(&text[last..line.start]);
        out.push_str(&insert);
        last = line.start + remove;
        let delta = insert.len() as isize - remove as isize;
        // A selection end inside removed indentation snaps to the line start.
        let shift_for = |pos: usize| {
            if pos >= line.start + remove { delta } else { line.start as isize - pos as isize }
        };
        if sel_start >= line.start {
            start_shift += if sel_start > line.end { delta } else { shift_for(sel_start) };
        }
        if sel_end >= line.start {
            end_shift += if sel_end > line.end { delta } else { shift_for(sel_end) };
        }
    }
    out.push_str(&text[last..]);

    let new_start = (sel_start as isize + start_shift).max(0) as usize;
    let new_end = (sel_end as isize + end_shift).max(new_start as isize) as usize;
    Edit {
        selection: byte_to_char(&out, new_start)..byte_to_char(&out, new_end),
        text: out,
    }
}

/// If the cursor is next to a bracket, the character indices of it and its
/// partner. Checks the character after the cursor first, then the one before.
pub fn matching_bracket(text: &str, cursor: usize) -> Option<(usize, usize)> {
    const PAIRS: [(char, char); 3] = [('(', ')'), ('[', ']'), ('{', '}')];
    /// Don't scan huge files end to end on every frame.
    const LIMIT: usize = 100_000;

    let at = char_to_byte(text, cursor);
    let after = text[at..].chars().next().map(|c| (cursor, at, c));
    let before = text[..at].chars().next_back().map(|c| (cursor - 1, at - c.len_utf8(), c));

    for (index, byte, c) in [after, before].into_iter().flatten() {
        if let Some(&(open, close)) = PAIRS.iter().find(|(o, _)| *o == c) {
            let mut depth = 0;
            let rest = text[byte..].chars().enumerate().take(LIMIT);
            for (offset, ch) in rest {
                if ch == open {
                    depth += 1;
                } else if ch == close {
                    depth -= 1;
                    if depth == 0 {
                        return Some((index, index + offset));
                    }
                }
            }
            return None;
        }
        if let Some(&(open, close)) = PAIRS.iter().find(|(_, cl)| *cl == c) {
            let mut depth = 0;
            let before = text[..byte + c.len_utf8()].chars().rev().enumerate().take(LIMIT);
            for (offset, ch) in before {
                if ch == close {
                    depth += 1;
                } else if ch == open {
                    depth -= 1;
                    if depth == 0 {
                        return Some((index - offset, index));
                    }
                }
            }
            return None;
        }
    }
    None
}

/// Smart dashes: should a `-` typed right after `tail` (the last few
/// characters before the cursor) turn the `--` into an em dash? Not in the
/// `<!--` that opens an HTML comment, nor anywhere inside one, so its closing
/// `-->` stays as typed too.
pub fn makes_em_dash(tail: &str, in_comment: bool) -> bool {
    !in_comment && tail.ends_with('-') && !tail.ends_with("<!-")
}

/// Is the end of `before` inside an HTML comment (`<!--` not yet closed)?
pub fn in_html_comment(before: &str) -> bool {
    before.rfind("<!--").is_some_and(|open| !before[open + 4..].contains("-->"))
}

// ----- Markdown formatting --------------------------------------------------------

/// Bold (`**`), italic (`*`) or a note (`<!-- `, ` -->`): wrap the selection
/// in markers, or unwrap it if it's already wrapped (markers inside the
/// selection or just around it). With nothing selected, the markers go in
/// with the cursor between them. Spaces at the selection's edges stay
/// outside the markers, since emphasis has to touch its words.
pub fn toggle_wrap(text: &str, selection: Range<usize>, open: &str, close: &str) -> Edit {
    let (start, end) = (char_to_byte(text, selection.start), char_to_byte(text, selection.end));
    let chars = |s: &str| s.chars().count();
    // Is `open` in this run of marker characters? With asterisks, `***` is
    // bold and italic, `**` only bold: a lone `*` of a `**` isn't italic.
    let has = |before: &str, after: &str| {
        if open != close || open.is_empty() || !open.chars().all(|c| c == '*') {
            return before.ends_with(open) && after.starts_with(close);
        }
        let run = before.len() - before.trim_end_matches('*').len();
        let run = run.min(after.len() - after.trim_start_matches('*').len());
        if open.len() == 1 { run % 2 == 1 } else { run >= 2 }
    };
    // Already wrapped: the markers are just outside the selection…
    if start < end && has(&text[..start], &text[end..]) {
        let mut out = String::with_capacity(text.len());
        out.push_str(&text[..start - open.len()]);
        out.push_str(&text[start..end]);
        out.push_str(&text[end + close.len()..]);
        let s = selection.start - chars(open);
        return Edit { text: out, selection: s..s + (selection.end - selection.start) };
    }
    let picked = &text[start..end];
    // …or inside it.
    let star_run = |s: &str| s.len() - s.trim_start_matches('*').len();
    let inside = picked.len() >= open.len() + close.len()
        && picked.starts_with(open)
        && picked.ends_with(close)
        && (open != "*" || star_run(picked) % 2 == 1)
        && (open != "**" || star_run(picked) >= 2);
    if inside {
        let inner = &picked[open.len()..picked.len() - close.len()];
        let mut out = String::with_capacity(text.len());
        out.push_str(&text[..start]);
        out.push_str(inner);
        out.push_str(&text[end..]);
        return Edit { text: out, selection: selection.start..selection.start + chars(inner) };
    }
    if picked.is_empty() {
        let mut edit = replace(text, selection.clone(), &format!("{open}{close}"));
        let cursor = selection.start + chars(open);
        edit.selection = cursor..cursor;
        return edit;
    }
    // Wrap the words, leaving edge spaces outside.
    let lead = picked.len() - picked.trim_start().len();
    let trail = picked.len() - picked.trim_end().len();
    let words = picked.trim();
    let wrapped = format!("{}{open}{words}{close}{}", &picked[..lead], &picked[picked.len() - trail..]);
    let mut edit = replace(text, selection.clone(), &wrapped);
    let inner_start = selection.start + chars(&picked[..lead]) + chars(open);
    edit.selection = inner_start..inner_start + chars(words);
    edit
}

/// Headings (`# `) and quotes (`> `): put `prefix` at the start of every line
/// the selection touches, or take it off if they all have it already.
pub fn toggle_line_prefix(text: &str, selection: Range<usize>, prefix: &str) -> Edit {
    let (start, end) = (char_to_byte(text, selection.start), char_to_byte(text, selection.end));
    let first = line_start(text, start);
    let last_end = text[end..].find('\n').map_or(text.len(), |i| end + i);
    let block = &text[first..last_end];
    let lines: Vec<&str> = block.split('\n').collect();
    let all = lines.iter().all(|l| l.starts_with(prefix));
    let changed: Vec<String> = lines
        .iter()
        .map(|l| if all { l[prefix.len()..].to_owned() } else if l.starts_with(prefix) { l.to_string() } else { format!("{prefix}{l}") })
        .collect();
    let new_block = changed.join("\n");
    let mut out = String::with_capacity(text.len() + new_block.len());
    out.push_str(&text[..first]);
    out.push_str(&new_block);
    out.push_str(&text[last_end..]);
    // Select the lines as they now are.
    let s = byte_to_char(text, first);
    Edit { selection: s..s + new_block.chars().count(), text: out }
}

/// A tag (`[[The debt|opens]]`) after the selected words, or at the
/// cursor, set off by a space on each side where there isn't one already
/// (none before closing punctuation). The cursor goes after it.
pub fn insert_tag(text: &str, selection: Range<usize>, tag: &str) -> Edit {
    let at = char_to_byte(text, selection.end);
    let (before, after) = (text[..at].chars().next_back(), text[at..].chars().next());
    let space_before = before.is_some_and(|c| !c.is_whitespace());
    let space_after = after.is_some_and(|c| !c.is_whitespace() && !".,;:!?)\u{201d}\u{2019}\"'".contains(c));
    let insert = format!("{}{tag}{}", if space_before { " " } else { "" }, if space_after { " " } else { "" });
    let mut edit = replace(text, selection.end..selection.end, &insert);
    let cursor = selection.end + insert.chars().count() - usize::from(space_after);
    edit.selection = cursor..cursor;
    edit
}

/// A part note (`<!-- part:  -->`) on a line of its own at the start of
/// the cursor's paragraph, the cursor in it for the part's name.
pub fn part_note(text: &str, selection: Range<usize>) -> Edit {
    let at = char_to_byte(text, selection.start);
    let line_start = text[..at].rfind('\n').map_or(0, |i| i + 1);
    let start = text[..line_start].chars().count();
    let mut edit = replace(text, start..start, "<!-- part:  -->\n");
    let cursor = start + "<!-- part: ".chars().count();
    edit.selection = cursor..cursor;
    edit
}

/// A scene break on a line of its own, at the cursor: `#`, or the
/// project's own (see `markdown::set_scene_break`).
pub fn scene_break(text: &str, selection: Range<usize>) -> Edit {
    let (start, end) = (char_to_byte(text, selection.start), char_to_byte(text, selection.end));
    let before = if start == 0 || text[..start].ends_with('\n') { "" } else { "\n" };
    let after = if text[end..].starts_with('\n') { "" } else { "\n" };
    let mark = crate::markdown::scene_break_mark();
    replace(text, selection, &format!("{before}{mark}{after}"))
}

// ----- changing case ---------------------------------------------------------------

/// What Change Case does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Case {
    Upper,
    Lower,
    /// Each Word Capitalized, but Not Small Words Like "of" in the Middle.
    Title,
    /// The first letter of each sentence, and "I".
    Sentence,
}

impl Case {
    pub const ALL: [Case; 4] = [Case::Upper, Case::Lower, Case::Title, Case::Sentence];

    pub fn label(self) -> &'static str {
        match self {
            Case::Upper => "UPPERCASE",
            Case::Lower => "lowercase",
            Case::Title => "Title Case",
            Case::Sentence => "Sentence case",
        }
    }
}

/// Words kept lowercase in Title Case, unless first or last.
const SMALL_WORDS: &[&str] = &[
    "a", "an", "and", "as", "at", "but", "by", "for", "from", "in", "into", "nor", "of", "on", "or", "over", "the",
    "to", "up", "with", "yet",
];

/// Change the case of the selection, or of the word at the cursor. The
/// changed text stays selected.
pub fn change_case(text: &str, selection: Range<usize>, case: Case) -> Edit {
    let selection = if selection.is_empty() { word_around(text, selection.start) } else { selection };
    let (start, end) = (char_to_byte(text, selection.start), char_to_byte(text, selection.end));
    let changed = recase(&text[start..end], case);
    let mut edit = replace(text, selection.clone(), &changed);
    edit.selection = selection.start..selection.start + changed.chars().count();
    edit
}

/// Remove the blank (empty or whitespace-only) lines among the lines the
/// selection touches. What's left stays selected; if every line was blank,
/// they go entirely, leaving the cursor where they were.
pub fn remove_blank_lines(text: &str, selection: Range<usize>) -> Edit {
    let lines = selected_lines(text, &selection);
    let (mut start, mut end) = (lines[0].start, lines[lines.len() - 1].end);
    let kept: Vec<&str> = lines.iter().map(|l| &text[l.clone()]).filter(|l| !l.trim().is_empty()).collect();
    let insert = kept.join("\n");
    if kept.is_empty() {
        // Take a line break with them, so no empty line is left behind.
        if end < text.len() {
            end += 1;
        } else {
            start = start.saturating_sub(1);
        }
    }
    let chars = text[..start].chars().count()..text[..end].chars().count();
    let mut edit = replace(text, chars.clone(), &insert);
    edit.selection = chars.start..chars.start + insert.chars().count();
    edit
}

/// The word (letters, digits, apostrophes) touching a character index.
fn word_around(text: &str, at: usize) -> Range<usize> {
    let chars: Vec<char> = text.chars().collect();
    let is_word = |c: char| c.is_alphanumeric() || c == '\'' || c == '\u{2019}';
    let mut start = at.min(chars.len());
    while start > 0 && is_word(chars[start - 1]) {
        start -= 1;
    }
    let mut end = at.min(chars.len());
    while end < chars.len() && is_word(chars[end]) {
        end += 1;
    }
    start..end
}

fn recase(text: &str, case: Case) -> String {
    match case {
        Case::Upper => text.to_uppercase(),
        Case::Lower => text.to_lowercase(),
        Case::Title => title_case(text),
        Case::Sentence => sentence_case(text),
    }
}

fn capitalize(word: &str) -> String {
    let mut chars = word.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars.flat_map(char::to_lowercase)).collect(),
        None => String::new(),
    }
}

fn title_case(text: &str) -> String {
    // Words and the gaps between them, in order.
    let pieces: Vec<(bool, &str)> = split_words(text);
    let words: Vec<usize> = pieces.iter().enumerate().filter(|(_, (w, _))| *w).map(|(i, _)| i).collect();
    let (first, last) = (words.first().copied(), words.last().copied());
    pieces
        .iter()
        .enumerate()
        .map(|(i, (is_word, piece))| {
            if !is_word {
                return piece.to_string();
            }
            let lower = piece.to_lowercase();
            // After a colon or dash a new phrase starts: capitalize it.
            let after_break = i > 0 && pieces[i - 1].1.trim_end().ends_with([':', '\u{2014}', '\u{2013}']);
            if Some(i) != first && Some(i) != last && !after_break && SMALL_WORDS.contains(&lower.as_str()) {
                lower
            } else {
                capitalize(piece)
            }
        })
        .collect()
}

fn sentence_case(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut start_of_sentence = true;
    for (is_word, piece) in split_words(text) {
        if !is_word {
            if piece.contains(['.', '!', '?', '\n']) {
                start_of_sentence = true;
            }
            out.push_str(piece);
            continue;
        }
        let lower = piece.to_lowercase();
        let is_i = lower == "i" || lower.starts_with("i'") || lower.starts_with("i\u{2019}");
        if start_of_sentence || is_i {
            out.push_str(&capitalize(piece));
        } else {
            out.push_str(&lower);
        }
        start_of_sentence = false;
    }
    out
}

/// The text as words (letters, digits, apostrophes) and what's between them.
fn split_words(text: &str) -> Vec<(bool, &str)> {
    let is_word = |c: char| c.is_alphanumeric() || c == '\'' || c == '\u{2019}';
    let mut out = Vec::new();
    let mut start = 0;
    let mut in_word = None;
    for (i, c) in text.char_indices() {
        let w = is_word(c);
        match in_word {
            Some(prev) if prev != w => {
                out.push((prev, &text[start..i]));
                start = i;
            }
            _ => {}
        }
        in_word = Some(w);
    }
    if let Some(w) = in_word {
        out.push((w, &text[start..]));
    }
    out
}

/// Words and characters, for the status bar.
pub fn counts(text: &str) -> (usize, usize) {
    (text.split_whitespace().count(), text.chars().count())
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABS: Indent = Indent { spaces: false, width: 4 };
    const SPACES: Indent = Indent { spaces: true, width: 4 };

    /// Write text with `|` marking the cursor or `[...]` a selection.
    fn parse(marked: &str) -> (String, Range<usize>) {
        let text: String = marked.chars().filter(|c| !"|[]".contains(*c)).collect();
        let find = |m| marked.chars().position(|c| c == m);
        let sel = match find('|') {
            Some(i) => i..i,
            None => find('[').unwrap()..find(']').unwrap() - 1,
        };
        (text, sel)
    }

    fn show(edit: &Edit) -> String {
        let chars: Vec<char> = edit.text.chars().collect();
        let mut out = String::new();
        for (i, c) in chars.iter().enumerate() {
            if edit.selection.is_empty() && i == edit.selection.start {
                out.push('|');
            } else if !edit.selection.is_empty() && i == edit.selection.start {
                out.push('[');
            }
            if !edit.selection.is_empty() && i == edit.selection.end {
                out.push(']');
            }
            out.push(*c);
        }
        if edit.selection.start == chars.len() && edit.selection.is_empty() {
            out.push('|');
        } else if edit.selection.end == chars.len() && !edit.selection.is_empty() {
            out.push(']');
        }
        out
    }

    fn run(marked: &str, f: impl Fn(&str, Range<usize>) -> Edit) -> String {
        let (text, sel) = parse(marked);
        show(&f(&text, sel))
    }

    #[test]
    fn newline_keeps_indentation() {
        assert_eq!(run("    foo|", newline), "    foo\n    |");
        assert_eq!(run("\tfoo|bar", newline), "\tfoo\n\t|bar");
        assert_eq!(run("  [foo]", newline), "  \n  |");
        // Cursor inside the indentation only copies what's before it.
        assert_eq!(run("  |  foo", newline), "  \n  |  foo");
    }

    #[test]
    fn tab_inserts_to_next_stop() {
        assert_eq!(run("ab|", |t, s| tab(t, s, SPACES)), "ab  |");
        assert_eq!(run("abcd|", |t, s| tab(t, s, SPACES)), "abcd    |");
        assert_eq!(run("ab|", |t, s| tab(t, s, TABS)), "ab\t|");
    }

    #[test]
    fn tab_with_multi_line_selection_indents() {
        assert_eq!(run("[a\nb]", |t, s| tab(t, s, SPACES)), "    [a\n    b]");
    }

    #[test]
    fn indent_skips_blank_lines_and_keeps_selection() {
        assert_eq!(run("a\n[b\n\nc]\nd", |t, s| indent_lines(t, s, TABS)), "a\n\t[b\n\n\tc]\nd");
        // Cursor stays on its text.
        assert_eq!(run("ab|c", |t, s| indent_lines(t, s, TABS)), "\tab|c");
    }

    #[test]
    fn selection_ending_at_line_start_excludes_that_line() {
        assert_eq!(run("[a\n]b", |t, s| indent_lines(t, s, TABS)), "\t[a\n]b");
    }

    #[test]
    fn outdent_removes_one_level() {
        assert_eq!(run("[\ta\n      b\n  c]", |t, s| outdent_lines(t, s, SPACES)), "[a\n  b\nc]");
        assert_eq!(run("  |  x", |t, s| outdent_lines(t, s, SPACES)), "|x");
        assert_eq!(run("nothing|", |t, s| outdent_lines(t, s, SPACES)), "nothing|");
    }

    #[test]
    fn finds_matching_brackets() {
        let text = "f(a[1], {b})";
        assert_eq!(matching_bracket(text, 1), Some((1, 11))); // before "("
        assert_eq!(matching_bracket(text, 12), Some((1, 11))); // after ")"
        assert_eq!(matching_bracket(text, 3), Some((3, 5))); // "[" at cursor
        assert_eq!(matching_bracket(text, 9), Some((8, 10))); // just after "{"
        assert_eq!(matching_bracket(text, 0), None);
        assert_eq!(matching_bracket("(()", 0), None); // unbalanced
        assert_eq!(matching_bracket("é(x)", 1), Some((1, 3))); // multibyte before
    }

    #[test]
    fn counts_words_and_characters() {
        assert_eq!(counts("héllo  big\nworld"), (3, 16));
        assert_eq!(counts(""), (0, 0));
    }

    #[test]
    fn a_second_dash_makes_an_em_dash() {
        assert!(makes_em_dash("Wait-", false));
        assert!(makes_em_dash("-", false));
        assert!(!makes_em_dash("Wait", false));
        assert!(!makes_em_dash("", false));
        assert!(!makes_em_dash("a\u{2014}", false), "after an em dash, a dash is just a dash");
        assert!(!makes_em_dash("<!-", false), "an HTML comment's opener");
        assert!(!makes_em_dash("e -", true), "inside a comment");
    }

    #[test]
    fn knows_when_inside_an_html_comment() {
        assert!(in_html_comment("text <!-- a note"));
        assert!(!in_html_comment("text <!-- a note --> more"));
        assert!(in_html_comment("<!-- one --> <!-- two"));
        assert!(!in_html_comment("no comment"));
    }

    #[test]
    fn bold_and_italic_wrap_and_unwrap() {
        let bold = |m: &str| show(&{ let (t, s) = parse(m); toggle_wrap(&t, s, "**", "**") });
        assert_eq!(bold("a [word] here"), "a **[word]** here");
        assert_eq!(bold("a **[word]** here"), "a [word] here", "markers around the selection");
        assert_eq!(bold("a [**word**] here"), "a [word] here", "markers inside it");
        assert_eq!(bold("a| here"), "a**|** here", "nothing selected: markers, cursor between");
        assert_eq!(bold("a[ word ]here"), "a **[word]** here", "edge spaces stay outside");
        let italic = |m: &str| show(&{ let (t, s) = parse(m); toggle_wrap(&t, s, "*", "*") });
        assert_eq!(italic("[café] noir"), "*[café]* noir");
        assert_eq!(italic("a **[word]** here"), "a ***[word]*** here", "bold isn't italic");
        assert_eq!(italic("a [**word**] here"), "a *[**word**]* here");
        assert_eq!(italic("a ***[word]*** here"), "a **[word]** here");
        assert_eq!(bold("a ***[word]*** here"), "a *[word]* here");
        let note = |m: &str| show(&{ let (t, s) = parse(m); toggle_wrap(&t, s, "<!-- ", " -->") });
        assert_eq!(note("x [check this] y"), "x <!-- [check this] --> y");
        assert_eq!(note("x <!-- [check this] --> y"), "x [check this] y");
    }

    #[test]
    fn headings_and_quotes_toggle_on_whole_lines() {
        let quote = |m: &str| show(&{ let (t, s) = parse(m); toggle_line_prefix(&t, s, "> ") });
        assert_eq!(quote("one\ntw|o\nthree"), "one\n[> two]\nthree");
        assert_eq!(quote("[one\ntwo]\nthree"), "[> one\n> two]\nthree");
        assert_eq!(quote("[> one\n> two]"), "[one\ntwo]", "all quoted: unquote");
        let heading = |m: &str| show(&{ let (t, s) = parse(m); toggle_line_prefix(&t, s, "# ") });
        assert_eq!(heading("Part |Two"), "[# Part Two]");
    }

    #[test]
    fn a_tag_goes_in_with_space_around_it() {
        let tag = |m: &str| show(&{ let (t, s) = parse(m); insert_tag(&t, s, "[[The debt]]") });
        assert_eq!(tag("She paid.| Then"), "She paid. [[The debt]]| Then");
        assert_eq!(tag("She |paid."), "She [[The debt]]| paid.");
        assert_eq!(tag("She paid|."), "She paid [[The debt]]|.");
        assert_eq!(tag("She [paid] it."), "She paid [[The debt]]| it.", "after the selected words");
        assert_eq!(tag("|"), "[[The debt]]|");
    }

    #[test]
    fn a_scene_break_gets_its_own_line() {
        let brk = |m: &str| show(&{ let (t, s) = parse(m); scene_break(&t, s) });
        assert_eq!(brk("end.|"), "end.\n#\n|");
        assert_eq!(brk("end.\n|next"), "end.\n#\n|next");
        assert_eq!(brk("|"), "#\n|");
        // The project's own.
        crate::markdown::set_scene_break(Some(" +++ "));
        assert_eq!(brk("end.|"), "end.\n+++\n|");
        crate::markdown::set_scene_break(None);
        assert_eq!(brk("end.|"), "end.\n#\n|");
    }

    #[test]
    fn case_changes() {
        let case = |m: &str, c| show(&{ let (t, s) = parse(m); change_case(&t, s, c) });
        assert_eq!(case("a [quiet] word", Case::Upper), "a [QUIET] word");
        assert_eq!(case("[ÉTÉ Café]", Case::Lower), "[été café]");
        assert_eq!(case("[the lord of the rings]", Case::Title), "[The Lord of the Rings]");
        assert_eq!(case("[a tale: of two cities]", Case::Title), "[A Tale: Of Two Cities]");
        assert_eq!(case("[what it's for]", Case::Title), "[What It's For]");
        assert_eq!(case("[SHE RAN. i'm SURE i SAW IT!\nyes]", Case::Sentence), "[She ran. I'm sure I saw it!\nYes]");
        assert_eq!(case("one tw|o three", Case::Upper), "one [TWO] three", "no selection: the word at the cursor");
    }

    #[test]
    fn blank_lines_are_removed_from_the_selection() {
        let strip = |m: &str| show(&{ let (t, s) = parse(m); remove_blank_lines(&t, s) });
        assert_eq!(strip("[one\n\ntwo\n  \n\tthree]"), "[one\ntwo\n\tthree]");
        assert_eq!(strip("on[e\n\ntw]o\n\nthree"), "[one\ntwo]\n\nthree", "whole lines, and only those touched");
        assert_eq!(strip("[one\n\n]two"), "[one]\ntwo", "ending at a line's start leaves that line alone");
        assert_eq!(strip("one\n[\n\n]two"), "one\n|two", "all blank: gone, line breaks and all");
        assert_eq!(strip("one\n[  ]"), "one|", "at the end: the break before them goes");
        assert_eq!(strip("one\n|\ntwo"), "one\n|two", "no selection: the cursor's line");
    }

    #[test]
    fn a_part_note_goes_above_the_paragraph_with_the_cursor_in_it() {
        let text = "One.\nTwo starts here.";
        let edit = part_note(text, 8..8);
        assert_eq!(edit.text, "One.\n<!-- part:  -->\nTwo starts here.");
        assert_eq!(edit.selection, 16..16);
    }
}
