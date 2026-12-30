//! The Guide: Writer's own help, a page for each part of it, written in a
//! little Markdown and built into the app (writer/help/*.md), so it's
//! there without a connection. The Help window shows it (about_ui.rs);
//! a ? beside a builder, view or window opens its page.
//!
//! The Markdown is a small part of the usual: `#` and `##` headings,
//! paragraphs, `- ` bullets, `> ` tips, ```` ``` ```` examples, `**bold**`,
//! `*italic*`, `` `code` ``, and links: `[the Story Map](story-map)` to
//! another page, `[egui](https://…)` out to the web.

/// One page of the Guide.
pub struct Topic {
    /// How links and ? buttons name it: "story-map".
    pub id: &'static str,
    pub title: &'static str,
    /// The heading it's listed under.
    pub group: &'static str,
    pub text: &'static str,
}

macro_rules! topic {
    ($id:literal, $title:literal, $group:literal) => {
        Topic { id: $id, title: $title, group: $group, text: include_str!(concat!("../help/", $id, ".md")) }
    };
}

/// Every page, in the order they're listed.
pub const TOPICS: &[Topic] = &[
    topic!("getting-started", "Getting Started", "Basics"),
    topic!("binder", "The Binder", "Basics"),
    topic!("inspector", "The Inspector", "Basics"),
    topic!("writing", "Writing: Notes, Comments and Links", "Basics"),
    topic!("profiles", "Profiles and References", "Basics"),
    topic!("views", "Slothenings, Corkboard and Outline", "Basics"),
    topic!("find", "Find and Replace", "Basics"),
    topic!("compile", "Compile", "Basics"),
    topic!("backups", "Backups and Restoring", "Basics"),
    topic!("build-a-plot", "Build a Plot", "Builders"),
    topic!("build-a-character", "Build a Character", "Builders"),
    topic!("build-an-essay", "Build an Essay", "Builders"),
    topic!("story-map", "The Story Map", "Story Tools"),
    topic!("threads", "Threads", "Story Tools"),
    topic!("feelings", "Feelings", "Story Tools"),
    topic!("parts", "Parts and Budgets", "Story Tools"),
    topic!("tracker", "The Tracker", "Story Tools"),
    topic!("short-stories", "Short Stories", "Story Tools"),
    topic!("canvas", "The Canvas", "Story Tools"),
    topic!("style", "Style and Grammar", "Story Tools"),
    topic!("teleprompter", "The Teleprompter", "Story Tools"),
    topic!("discovery-notes", "Discovery Notes", "Story Tools"),
    topic!("reckoner", "The Reckoner", "Story Tools"),
    topic!("lore", "The Lore", "Story Tools"),
    topic!("generators", "Generators", "Story Tools"),
    topic!("slow-pages", "Slow Pages", "Every Day"),
    topic!("moss", "Moss", "Every Day"),
    topic!("goals", "Goals, Statistics and Sprints", "Every Day"),
    topic!("deadlines", "Deadlines", "Every Day"),
    topic!("web-helper", "The Web Helper", "Syncing and the Web"),
    topic!("syncing", "One Project, Every Computer", "Syncing and the Web"),
    topic!("mobile-notes", "Mobile Notes", "Syncing and the Web"),
];

/// The page called `id`.
pub fn topic(id: &str) -> Option<&'static Topic> {
    TOPICS.iter().find(|t| t.id == id)
}

/// The groups, in order.
pub fn groups() -> Vec<&'static str> {
    let mut out: Vec<&'static str> = Vec::new();
    for t in TOPICS {
        if !out.contains(&t.group) {
            out.push(t.group);
        }
    }
    out
}

/// A piece of a line: text, styled, or a link.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Inline {
    Text { text: String, bold: bool, italic: bool, code: bool },
    /// `to` is a page's id, or a web address.
    Link { text: String, to: String },
}

/// A block of a page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Block {
    /// `#` (1) or `##` (2).
    Heading(u8, String),
    Paragraph(Vec<Inline>),
    Bullet(Vec<Inline>),
    /// A `> ` line: a tip, set apart.
    Tip(Vec<Inline>),
    /// A ```` ``` ```` block, shown as it is.
    Example(String),
}

/// A page's blocks. Lines run together into a paragraph until a blank
/// line; each bullet is one line.
pub fn parse(text: &str) -> Vec<Block> {
    let mut out = Vec::new();
    let mut para = String::new();
    let mut example: Option<String> = None;
    let flush = |para: &mut String, out: &mut Vec<Block>| {
        if !para.trim().is_empty() {
            out.push(Block::Paragraph(inlines(para.trim())));
        }
        para.clear();
    };
    for line in text.lines() {
        if let Some(ex) = example.as_mut() {
            if line.trim_start().starts_with("```") {
                out.push(Block::Example(ex.trim_end_matches('\n').to_owned()));
                example = None;
            } else {
                ex.push_str(line);
                ex.push('\n');
            }
            continue;
        }
        let trimmed = line.trim();
        if trimmed.starts_with("```") {
            flush(&mut para, &mut out);
            example = Some(String::new());
        } else if let Some(h) = trimmed.strip_prefix("## ") {
            flush(&mut para, &mut out);
            out.push(Block::Heading(2, h.trim().to_owned()));
        } else if let Some(h) = trimmed.strip_prefix("# ") {
            flush(&mut para, &mut out);
            out.push(Block::Heading(1, h.trim().to_owned()));
        } else if let Some(item) = trimmed.strip_prefix("- ") {
            flush(&mut para, &mut out);
            out.push(Block::Bullet(inlines(item.trim())));
        } else if let Some(tip) = trimmed.strip_prefix("> ") {
            flush(&mut para, &mut out);
            out.push(Block::Tip(inlines(tip.trim())));
        } else if trimmed.is_empty() {
            flush(&mut para, &mut out);
        } else {
            if !para.is_empty() {
                para.push(' ');
            }
            para.push_str(trimmed);
        }
    }
    if let Some(ex) = example {
        out.push(Block::Example(ex.trim_end_matches('\n').to_owned()));
    }
    flush(&mut para, &mut out);
    out
}

/// A line's pieces: `**bold**`, `*italic*`, `` `code` `` and `[links](to)`.
pub fn inlines(text: &str) -> Vec<Inline> {
    let mut out: Vec<Inline> = Vec::new();
    let (mut bold, mut italic) = (false, false);
    let mut plain = String::new();
    let push = |plain: &mut String, out: &mut Vec<Inline>, bold: bool, italic: bool| {
        if !plain.is_empty() {
            out.push(Inline::Text { text: std::mem::take(plain), bold, italic, code: false });
        }
    };
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        if let Some(after) = rest.strip_prefix("**") {
            push(&mut plain, &mut out, bold, italic);
            bold = !bold;
            rest = after;
        } else if c == '*' && !rest[1..].starts_with(' ') || (c == '*' && italic) {
            push(&mut plain, &mut out, bold, italic);
            italic = !italic;
            rest = &rest[1..];
        } else if c == '`'
            && let Some(end) = rest[1..].find('`')
        {
            push(&mut plain, &mut out, bold, italic);
            out.push(Inline::Text { text: rest[1..1 + end].to_owned(), bold: false, italic: false, code: true });
            rest = &rest[end + 2..];
        } else if c == '['
            && let Some(close) = rest.find("](")
            && let Some(end) = rest[close..].find(')')
            && !rest[1..close].contains('[')
        {
            push(&mut plain, &mut out, bold, italic);
            out.push(Inline::Link { text: rest[1..close].to_owned(), to: rest[close + 2..close + end].to_owned() });
            rest = &rest[close + end + 1..];
        } else {
            plain.push(c);
            rest = &rest[c.len_utf8()..];
        }
    }
    push(&mut plain, &mut out, bold, italic);
    out
}

/// A page's words as plain text, for searching.
fn plain(text: &str) -> String {
    parse(text)
        .iter()
        .map(|b| match b {
            Block::Heading(_, h) => h.clone(),
            Block::Example(e) => e.clone(),
            Block::Paragraph(i) | Block::Bullet(i) | Block::Tip(i) => i
                .iter()
                .map(|x| match x {
                    Inline::Text { text, .. } | Inline::Link { text, .. } => text.as_str(),
                })
                .collect::<String>(),
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The pages that have every word of `query` (ignoring case), those with
/// it in their title first, each with a line where it comes up.
pub fn search(query: &str) -> Vec<(&'static Topic, String)> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    if words.is_empty() {
        return Vec::new();
    }
    let mut found: Vec<(bool, &'static Topic, String)> = TOPICS
        .iter()
        .filter_map(|t| {
            let body = plain(t.text);
            let all = format!("{}\n{body}", t.title).to_lowercase();
            if !words.iter().all(|w| all.contains(w)) {
                return None;
            }
            let in_title = words.iter().all(|w| t.title.to_lowercase().contains(w));
            let line = body.lines().find(|l| l.to_lowercase().contains(&words[0])).unwrap_or_default();
            Some((in_title, t, snippet(line, &words[0])))
        })
        .collect();
    found.sort_by_key(|(in_title, ..)| !*in_title);
    found.into_iter().map(|(_, t, s)| (t, s)).collect()
}

/// Some of a line around `word`.
fn snippet(line: &str, word: &str) -> String {
    let lower = line.to_lowercase();
    let at = lower.find(word).unwrap_or(0);
    let start = line[..at.min(line.len())].char_indices().rev().nth(40).map_or(0, |(i, _)| i);
    let end = line[at.min(line.len())..].char_indices().nth(70).map_or(line.len(), |(i, _)| at + i);
    let mut s = line.get(start..end).unwrap_or(line).trim().to_owned();
    if start > 0 {
        s.insert(0, '\u{2026}');
    }
    if end < line.len() {
        s.push('\u{2026}');
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_page_is_there_once_and_its_links_go_somewhere() {
        for (i, t) in TOPICS.iter().enumerate() {
            assert!(!t.text.trim().is_empty(), "{} is empty", t.id);
            assert!(TOPICS[i + 1..].iter().all(|o| o.id != t.id), "{} twice", t.id);
            for block in parse(t.text) {
                if let Block::Paragraph(i) | Block::Bullet(i) | Block::Tip(i) = block {
                    for x in i {
                        if let Inline::Link { to, text } = x {
                            assert!(to.starts_with("https://") || topic(&to).is_some(), "{}: [{text}]({to}) goes nowhere", t.id);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn reads_the_little_markdown() {
        let blocks = parse("# Title\n\nOne line\nand the next.\n\n- A **bold** point\n> A tip with `code`.\n\n```\n[[Mara|-3]]\n```\nSee [the map](story-map).");
        assert_eq!(blocks[0], Block::Heading(1, "Title".into()));
        assert_eq!(blocks[1], Block::Paragraph(vec![Inline::Text { text: "One line and the next.".into(), bold: false, italic: false, code: false }]));
        assert_eq!(
            blocks[2],
            Block::Bullet(vec![
                Inline::Text { text: "A ".into(), bold: false, italic: false, code: false },
                Inline::Text { text: "bold".into(), bold: true, italic: false, code: false },
                Inline::Text { text: " point".into(), bold: false, italic: false, code: false },
            ])
        );
        assert!(matches!(&blocks[3], Block::Tip(i) if i.iter().any(|x| matches!(x, Inline::Text { code: true, text, .. } if text == "code"))));
        assert_eq!(blocks[4], Block::Example("[[Mara|-3]]".into()));
        assert!(matches!(&blocks[5], Block::Paragraph(i) if i.contains(&Inline::Link { text: "the map".into(), to: "story-map".into() })));
    }

    #[test]
    fn search_finds_pages_with_every_word_titles_first() {
        let found = search("story map");
        assert_eq!(found[0].0.id, "story-map");
        assert!(search("zzzqqq").is_empty());
        assert!(search("  ").is_empty());
    }
}
