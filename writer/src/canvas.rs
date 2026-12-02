//! The canvas: every document on one surface, for thinking rather than
//! ordering. Cards sit wherever they're put, with no bearing on the binder's
//! order. They're strung to the profiles they refer to (`[[references]]` and
//! links made in the inspector), and to each other by strings tied by hand.
//! Free notes sit among them, ideas that aren't documents yet.
//!
//! All of it is kept in `.sloth/canvas.ron`, beside the writing statistics:
//! it's a thinking space, so moving cards about doesn't touch the project
//! file. Notes and strings are kept in backups with the rest of `.sloth`.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::project::{Node, Project, random_id};
use crate::references;

const CANVAS_FILE: &str = ".sloth/canvas.ron";

/// Where new cards go: a grid of cells this size (whole steps of the dots
/// behind them), this many to a row.
pub const CELL: [f32; 2] = [240.0, 120.0];
const COLUMNS: usize = 4;
/// Space between one folder's block of cards and the next.
const GROUP_GAP: f32 = 80.0;
/// Folders' blocks go side by side until a row is this wide.
const ROW_WIDTH: f32 = 1400.0;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Canvas {
    /// Each card's top-left corner, by binder id or note id.
    pub places: BTreeMap<String, [f32; 2]>,
    pub notes: Vec<Note>,
    /// Strings tied by hand.
    pub strings: Vec<Tie>,
    /// Top-level folders (by id) whose documents are left off.
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub hidden: BTreeSet<String>,
    /// How deep into each top-level folder cards go: 1 is what's straight
    /// inside it (chapters, say), each standing for everything in it.
    /// `None` is all the way down.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub depth: Option<usize>,
    /// Don't outline each folder's cards with its title.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub hide_folders: bool,
    /// Cards made smaller or larger than usual, to show what matters more.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub sizes: BTreeMap<String, Size>,
    /// What the strings the project draws mean, by the two cards they join
    /// as drawn (document, then profile): "fears", "owes money to".
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub edge_labels: BTreeMap<(String, String), String>,
}

/// How big a card is drawn: the usual size, or smaller or larger, to say
/// how much it matters. Everything on it scales with it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Size {
    Small,
    #[default]
    Normal,
    Large,
}

impl Size {
    pub const ALL: [Size; 3] = [Size::Small, Size::Normal, Size::Large];

    pub fn name(self) -> &'static str {
        match self {
            Size::Small => "Small",
            Size::Normal => "Normal",
            Size::Large => "Large",
        }
    }

    /// How much bigger than the usual card.
    pub fn scale(self) -> f32 {
        match self {
            Size::Small => 0.8,
            Size::Normal => 1.0,
            Size::Large => 1.4,
        }
    }
}

/// A top-level folder's items in blocks for placing new cards: the
/// documents straight inside each item (the folder itself, a chapter…)
/// together, in binder order, after the item itself if it's a document.
pub fn blocks(top: &Node) -> Vec<Vec<String>> {
    fn walk(node: &Node, out: &mut Vec<Vec<String>>) {
        let mut block: Vec<String> = Vec::new();
        for child in &node.children {
            if child.is_document() {
                block.push(child.id.clone());
            }
        }
        out.push(block);
        for child in node.children.iter().filter(|c| !c.children.is_empty()) {
            walk(child, out);
        }
    }
    let mut out = Vec::new();
    walk(top, &mut out);
    out.retain(|b| !b.is_empty());
    out
}

/// What the canvas shows of one top-level folder, at a depth.
#[derive(Debug, Default, PartialEq)]
pub struct Shown<'a> {
    /// The cards, in binder order: every document above the depth, and
    /// whatever's at the depth with things inside (standing for them all).
    pub cards: Vec<&'a Node>,
    /// Each item's card: its own, or the one standing for it.
    pub stand_in: HashMap<String, String>,
    /// Folders above the depth, each with the cards inside it (at any
    /// level) and how many levels of folders are inside it, for outlines.
    pub folders: Vec<(&'a Node, Vec<String>, usize)>,
}

/// What of `top` (a top-level folder) is on the canvas, `depth` levels in.
pub fn shown(top: &Node, depth: Option<usize>) -> Shown<'_> {
    /// Returns the cards under `node`'s children, and its folder nesting.
    fn walk<'a>(nodes: &'a [Node], level: usize, depth: Option<usize>, out: &mut Shown<'a>) -> (Vec<String>, usize) {
        let mut cards = Vec::new();
        let mut nesting = 0;
        for node in nodes {
            if depth.is_some_and(|d| level >= d) && !node.children.is_empty() {
                // At the depth: one card for all of it.
                out.cards.push(node);
                for inner in node.subtree() {
                    out.stand_in.insert(inner.id.clone(), node.id.clone());
                }
                cards.push(node.id.clone());
                continue;
            }
            if node.is_document() {
                out.cards.push(node);
                out.stand_in.insert(node.id.clone(), node.id.clone());
                cards.push(node.id.clone());
            }
            if !node.children.is_empty() {
                let at = out.folders.len();
                if node.is_folder() {
                    out.folders.push((node, Vec::new(), 0));
                }
                let (inside, inner_nesting) = walk(&node.children, level + 1, depth, out);
                if node.is_folder() {
                    out.folders[at].1 = inside.clone();
                    out.folders[at].2 = inner_nesting;
                    nesting = nesting.max(inner_nesting + 1);
                } else {
                    nesting = nesting.max(inner_nesting);
                }
                cards.extend(inside);
            }
        }
        (cards, nesting)
    }
    let mut out = Shown::default();
    walk(&top.children, 1, depth, &mut out);
    // A folder with nothing on the canvas has nothing to outline.
    out.folders.retain(|(_, cards, _)| !cards.is_empty());
    out
}

/// The project's strings as the canvas draws them: each end moved to the
/// card standing for it (dropped if it has none), strings that would join
/// a card to itself left out, and strings between the same two cards made
/// one (their references added up).
pub fn roll_up(edges: &[Edge], stand_in: &HashMap<String, String>) -> Vec<Edge> {
    let mut found: BTreeMap<(String, String), (usize, bool)> = BTreeMap::new();
    for edge in edges {
        let (Some(from), Some(to)) = (stand_in.get(&edge.from), stand_in.get(&edge.to)) else { continue };
        if from == to {
            continue;
        }
        let entry = found.entry((from.clone(), to.clone())).or_default();
        entry.0 += edge.references;
        entry.1 |= edge.linked;
    }
    found.into_iter().map(|((from, to), (references, linked))| Edge { from, to, references, linked }).collect()
}

/// A free note: an idea on the canvas that isn't a document (yet).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Note {
    pub id: String,
    pub text: String,
}

/// A string between two cards, tied by hand. It has no direction.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Tie {
    pub a: String,
    pub b: String,
    /// What the connection is ("sets up", "echoes").
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
}

impl Tie {
    pub fn touches(&self, id: &str) -> bool {
        self.a == id || self.b == id
    }

    fn joins(&self, x: &str, y: &str) -> bool {
        (self.a == x && self.b == y) || (self.a == y && self.b == x)
    }
}

/// A string the project draws itself: a document's references to a
/// profile, and whether it's linked to it in the inspector.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edge {
    /// The document, and the profile it points at.
    pub from: String,
    pub to: String,
    /// `[[references]]` to it in the text.
    pub references: usize,
    /// Linked by hand, in the inspector's In This Scene.
    pub linked: bool,
}

impl Canvas {
    pub fn load(root: &Path) -> Self {
        std::fs::read_to_string(root.join(CANVAS_FILE)).ok().and_then(|text| ron::from_str(&text).ok()).unwrap_or_default()
    }

    pub fn save(&self, root: &Path) -> io::Result<()> {
        let path = root.join(CANVAS_FILE);
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let text = ron::ser::to_string_pretty(self, ron::ser::PrettyConfig::default()).map_err(io::Error::other)?;
        sloth_core::document::write_atomically(&path, text.as_bytes())
    }

    pub fn size(&self, id: &str) -> Size {
        self.sizes.get(id).copied().unwrap_or_default()
    }

    /// Make a card smaller or larger (or the usual size again).
    pub fn set_size(&mut self, id: &str, size: Size) {
        if size == Size::Normal {
            self.sizes.remove(id);
        } else {
            self.sizes.insert(id.to_owned(), size);
        }
    }

    /// What a string the project draws means ("" if nothing's said).
    pub fn edge_label(&self, from: &str, to: &str) -> &str {
        self.edge_labels.get(&(from.to_owned(), to.to_owned())).map_or("", String::as_str)
    }

    /// Say what a string the project draws means; empty forgets it.
    pub fn set_edge_label(&mut self, from: &str, to: &str, label: &str) {
        let key = (from.to_owned(), to.to_owned());
        if label.trim().is_empty() {
            self.edge_labels.remove(&key);
        } else {
            self.edge_labels.insert(key, label.to_owned());
        }
    }

    pub fn note(&self, id: &str) -> Option<&Note> {
        self.notes.iter().find(|n| n.id == id)
    }

    /// A new, empty note with its corner at `at`. Returns its id.
    pub fn add_note(&mut self, at: [f32; 2], text: &str) -> String {
        let used: HashSet<&str> = self.notes.iter().map(|n| n.id.as_str()).collect();
        // Binder ids are six characters, so these never clash with them.
        let id = loop {
            let id = format!("note-{}", random_id(6));
            if !used.contains(id.as_str()) {
                break id;
            }
        };
        self.notes.push(Note { id: id.clone(), text: text.to_owned() });
        self.places.insert(id.clone(), at);
        id
    }

    /// Take a card off: a note goes for good, and any strings tied to it.
    pub fn remove(&mut self, id: &str) {
        self.notes.retain(|n| n.id != id);
        self.places.remove(id);
        self.sizes.remove(id);
        self.strings.retain(|t| !t.touches(id));
        self.edge_labels.retain(|(a, b), _| a != id && b != id);
    }

    /// Tie a string between two cards, or untie it if there is one.
    /// Returns whether it's now tied.
    pub fn toggle_tie(&mut self, a: &str, b: &str) -> bool {
        if a == b {
            return false;
        }
        if let Some(i) = self.strings.iter().position(|t| t.joins(a, b)) {
            self.strings.remove(i);
            false
        } else {
            self.strings.push(Tie { a: a.to_owned(), b: b.to_owned(), label: String::new() });
            true
        }
    }

    /// A card now stands for something else (a note made into a
    /// document): it keeps its place and its strings.
    pub fn rename(&mut self, old: &str, new: &str) {
        if let Some(at) = self.places.remove(old) {
            self.places.insert(new.to_owned(), at);
        }
        if let Some(size) = self.sizes.remove(old) {
            self.sizes.insert(new.to_owned(), size);
        }
        for tie in &mut self.strings {
            for end in [&mut tie.a, &mut tie.b] {
                if end == old {
                    *end = new.to_owned();
                }
            }
        }
    }

    /// Forget places and strings of items that are gone from the project
    /// (emptied from the Trash). What's in the Trash is kept, in case it
    /// comes back. Returns whether anything changed.
    pub fn prune(&mut self, exists: impl Fn(&str) -> bool) -> bool {
        let notes: HashSet<String> = self.notes.iter().map(|n| n.id.clone()).collect();
        let keep = |id: &str| notes.contains(id) || exists(id);
        let before = (self.places.len(), self.strings.len(), self.sizes.len(), self.edge_labels.len());
        self.places.retain(|id, _| keep(id));
        self.strings.retain(|t| keep(&t.a) && keep(&t.b));
        self.sizes.retain(|id, _| keep(id));
        self.edge_labels.retain(|(a, b), _| keep(a) && keep(b));
        before != (self.places.len(), self.strings.len(), self.sizes.len(), self.edge_labels.len())
    }

    /// A card standing for what's inside it (shown at a depth) goes where
    /// the first of those already is, if it has no place of its own.
    /// Returns whether any were placed.
    pub fn place_with_contents(&mut self, cards: &[&Node]) -> bool {
        let mut placed = false;
        for card in cards.iter().filter(|c| !c.children.is_empty()) {
            if self.places.contains_key(&card.id) {
                continue;
            }
            if let Some(at) = card.subtree().iter().skip(1).find_map(|n| self.places.get(&n.id).copied()) {
                self.places.insert(card.id.clone(), at);
                placed = true;
            }
        }
        placed
    }

    /// Give a place to cards that have none, a group (a top-level folder's
    /// documents, in binder order) at a time. On an empty canvas the groups
    /// sit side by side; later arrivals go in rows below everything else, so
    /// nothing already placed moves. Returns whether any were placed.
    pub fn place_missing(&mut self, groups: &[Vec<String>]) -> bool {
        let fresh = self.places.is_empty();
        let missing: Vec<Vec<&String>> =
            groups.iter().map(|g| g.iter().filter(|id| !self.places.contains_key(*id)).collect()).collect();
        if missing.iter().all(Vec::is_empty) {
            return false;
        }
        if fresh {
            let (mut left, mut top, mut row_height) = (0.0, 0.0, 0.0_f32);
            for group in missing.iter().filter(|g| !g.is_empty()) {
                let width = group.len().min(COLUMNS) as f32 * CELL[0];
                let height = group.len().div_ceil(COLUMNS) as f32 * CELL[1];
                // A wide canvas fits on screen only when zoomed too far out
                // to read, so the blocks wrap into rows.
                if left > 0.0 && left + width > ROW_WIDTH {
                    (left, top, row_height) = (0.0, top + row_height + GROUP_GAP, 0.0);
                }
                for (i, id) in group.iter().enumerate() {
                    let (col, row) = (i % COLUMNS, i / COLUMNS);
                    self.places.insert((*id).clone(), [left + col as f32 * CELL[0], top + row as f32 * CELL[1]]);
                }
                left += width + GROUP_GAP;
                row_height = row_height.max(height);
            }
        } else {
            // Below everything, each group on rows of its own.
            let left = self.places.values().map(|p| p[0]).fold(f32::INFINITY, f32::min);
            let mut top = self.places.values().map(|p| p[1]).fold(f32::NEG_INFINITY, f32::max) + CELL[1];
            const ROW: usize = COLUMNS * 2;
            for group in missing.into_iter().filter(|g| !g.is_empty()) {
                for (i, id) in group.iter().enumerate() {
                    let (col, row) = (i % ROW, i / ROW);
                    self.places.insert((*id).clone(), [left + col as f32 * CELL[0], top + row as f32 * CELL[1]]);
                }
                top += group.len().div_ceil(ROW) as f32 * CELL[1];
            }
        }
        true
    }
}

/// The strings the project draws itself, from each document (outside the
/// Trash) to the profiles it refers to or is linked to. `text` gives a
/// document's text (as open, or as saved).
pub fn edges(project: &Project, text: impl Fn(&Node) -> Option<String>) -> Vec<Edge> {
    let mut found: BTreeMap<(String, String), (usize, bool)> = BTreeMap::new();
    for node in project.documents() {
        if let Some(text) = text(node) {
            for (_, inner) in sloth_core::markdown::references(&text) {
                if let Some(target) = references::resolve(project, inner)
                    && target.id != node.id
                {
                    found.entry((node.id.clone(), target.id)).or_default().0 += 1;
                }
            }
        }
        for id in node.meta.links.values().flatten() {
            if *id != node.id {
                found.entry((node.id.clone(), id.clone())).or_default().1 = true;
            }
        }
    }
    found.into_iter().map(|((from, to), (references, linked))| Edge { from, to, references, linked }).collect()
}

// ----- the lines a string stands for ---------------------------------------------

/// How much of a paragraph is shown either side of a reference, in characters.
const LINE_REACH: usize = 90;

/// Where `text` refers to `target` (a profile or document id): each
/// paragraph with a reference to it, as read (no notes or tags), cut down
/// to the part around the reference. A tag on a line of its own stands for
/// the paragraph before it.
pub fn reference_lines(project: &Project, text: &str, target: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut prose_before: Option<String> = None;
    for line in text.lines() {
        let hits: Vec<std::ops::Range<usize>> = sloth_core::markdown::references(line)
            .into_iter()
            .filter(|(_, inner)| references::resolve(project, inner).is_some_and(|t| t.id == target))
            .map(|(r, _)| r)
            .collect();
        let (read, at) = as_read(line, hits.first().map(|r| r.start));
        if read.trim().is_empty() {
            if !hits.is_empty()
                && let Some(before) = prose_before.take()
            {
                let snippet = around(&before, before.len());
                if out.last() != Some(&snippet) {
                    out.push(snippet);
                }
            }
            continue;
        }
        if hits.is_empty() {
            prose_before = Some(read);
            continue;
        }
        let snippet = around(&read, at);
        if out.last() != Some(&snippet) {
            out.push(snippet);
        }
        prose_before = None;
    }
    out
}

/// A line as read: without its notes, tags and comments, and a heading's or
/// quote's marks. With where byte `at` of the line ends up in it.
fn as_read(line: &str, at: Option<usize>) -> (String, usize) {
    let hide = sloth_core::markdown::aside_ranges(line);
    let mut out = String::with_capacity(line.len());
    let mut from = 0;
    let mut moved = None;
    for r in &hide {
        if let Some(at) = at
            && moved.is_none()
            && at < r.end
        {
            moved = Some(out.len() + at.saturating_sub(from).min(r.start.saturating_sub(from)));
        }
        out.push_str(&line[from..r.start.max(from)]);
        from = r.end.max(from);
    }
    let at = moved.unwrap_or(out.len() + at.map_or(0, |a| a.saturating_sub(from)));
    out.push_str(&line[from..]);
    let read = sloth_core::markdown::strip_comments(&out);
    let at = at.min(read.len());
    let trimmed = read.trim_start_matches(['#', '>', ' ']);
    let cut = read.len() - trimmed.len();
    (trimmed.trim_end().to_owned(), at.saturating_sub(cut))
}

/// The part of `text` around byte `at`, with an ellipsis where it's cut.
fn around(text: &str, at: usize) -> String {
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let centre = chars.iter().position(|(i, _)| *i >= at).unwrap_or(chars.len());
    let mut start = centre.saturating_sub(LINE_REACH);
    let mut end = (centre + LINE_REACH).min(chars.len());
    // Whole words at the cuts.
    while start > 0 && !chars[start - 1].1.is_whitespace() {
        start -= 1;
    }
    while end < chars.len() && !chars[end].1.is_whitespace() {
        end += 1;
    }
    let piece: String = chars[start..end].iter().map(|(_, c)| c).collect();
    let mut piece = piece.trim().to_owned();
    if start > 0 {
        piece.insert(0, '\u{2026}');
    }
    if end < chars.len() {
        piece.push('\u{2026}');
    }
    piece
}

// ----- Settle --------------------------------------------------------------------

/// A card, for Settle: its rectangle (left, top, width, height), whether
/// it stays where it is, and which folder it's in (cards in the same
/// folder keep loosely together).
#[derive(Clone, Debug)]
pub struct Body {
    pub rect: [f32; 4],
    pub fixed: bool,
    pub group: usize,
}

/// The string length Settle aims for, centre to centre.
const SETTLE_LENGTH: f32 = 220.0;
/// Space kept between cards once it's settled.
const SETTLE_GAP: f32 = 24.0;
const SETTLE_ROUNDS: usize = 400;

/// Settle: cards drawn towards what they're strung to and pushed apart
/// from the rest, from where they are now, until it's quiet; then nudged
/// so none overlap. `links` are strings, by index into `bodies`. Returns
/// each card's new top-left corner (fixed ones where they were). The same
/// cards always settle the same way.
pub fn settle(bodies: &[Body], links: &[(usize, usize)]) -> Vec<[f32; 2]> {
    let n = bodies.len();
    let half: Vec<[f32; 2]> = bodies.iter().map(|b| [b.rect[2] / 2.0, b.rect[3] / 2.0]).collect();
    let mut centre: Vec<[f32; 2]> = bodies.iter().map(|b| [b.rect[0] + b.rect[2] / 2.0, b.rect[1] + b.rect[3] / 2.0]).collect();
    if n == 0 {
        return Vec::new();
    }
    let middle = {
        let sum = centre.iter().fold([0.0, 0.0], |a, c| [a[0] + c[0], a[1] + c[1]]);
        [sum[0] / n as f32, sum[1] / n as f32]
    };
    let groups = bodies.iter().map(|b| b.group).max().unwrap_or(0) + 1;
    let k = SETTLE_LENGTH;
    for round in 0..SETTLE_ROUNDS {
        // Cooling: big moves at first, small at the end.
        let heat = 120.0 * (1.0 - round as f32 / SETTLE_ROUNDS as f32).powi(2) + 1.0;
        let mut push = vec![[0.0f32; 2]; n];
        // Apart: every pair, more strongly once their edges are close.
        for i in 0..n {
            for j in i + 1..n {
                let mut d = [centre[i][0] - centre[j][0], centre[i][1] - centre[j][1]];
                if d[0].abs() < 0.01 && d[1].abs() < 0.01 {
                    // On top of each other: apart by their order.
                    d = [(i as f32 - j as f32) * 0.5, 0.3];
                }
                let length = (d[0] * d[0] + d[1] * d[1]).sqrt();
                let reach = (half[i][0] + half[j][0]).hypot(half[i][1] + half[j][1]) * 0.6;
                let gap = (length - reach).max(8.0);
                let f = k * k / gap / length * 0.25;
                for (a, s) in [(i, 1.0), (j, -1.0)] {
                    push[a][0] += d[0] * f * s;
                    push[a][1] += d[1] * f * s;
                }
            }
        }
        // Together: along each string.
        for &(a, b) in links {
            if a >= n || b >= n || a == b {
                continue;
            }
            let d = [centre[b][0] - centre[a][0], centre[b][1] - centre[a][1]];
            let length = (d[0] * d[0] + d[1] * d[1]).sqrt().max(0.01);
            let f = length / k;
            for (x, s) in [(a, 1.0), (b, -1.0)] {
                push[x][0] += d[0] * f * s;
                push[x][1] += d[1] * f * s;
            }
        }
        // Each folder's cards loosely together, and everything near the middle.
        let mut sums = vec![[0.0f32, 0.0, 0.0]; groups];
        for (i, b) in bodies.iter().enumerate() {
            sums[b.group][0] += centre[i][0];
            sums[b.group][1] += centre[i][1];
            sums[b.group][2] += 1.0;
        }
        for (i, b) in bodies.iter().enumerate() {
            let g = sums[b.group];
            push[i][0] += (g[0] / g[2] - centre[i][0]) * 0.03 + (middle[0] - centre[i][0]) * 0.02;
            push[i][1] += (g[1] / g[2] - centre[i][1]) * 0.03 + (middle[1] - centre[i][1]) * 0.02;
        }
        for i in 0..n {
            if bodies[i].fixed {
                continue;
            }
            let length = push[i][0].hypot(push[i][1]);
            if length > 0.0 {
                let step = length.min(heat) / length;
                centre[i][0] += push[i][0] * step;
                centre[i][1] += push[i][1] * step;
            }
        }
    }
    // No overlaps: nudge each overlapping pair apart along the shorter way.
    for _ in 0..200 {
        let mut moved = false;
        for i in 0..n {
            for j in i + 1..n {
                if bodies[i].fixed && bodies[j].fixed {
                    continue;
                }
                let over_x = half[i][0] + half[j][0] + SETTLE_GAP - (centre[i][0] - centre[j][0]).abs();
                let over_y = half[i][1] + half[j][1] + SETTLE_GAP - (centre[i][1] - centre[j][1]).abs();
                if over_x <= 0.0 || over_y <= 0.0 {
                    continue;
                }
                moved = true;
                let (axis, over) = if over_x < over_y { (0, over_x) } else { (1, over_y) };
                let sign = if centre[i][axis] < centre[j][axis] || (centre[i][axis] == centre[j][axis] && i < j) { -1.0 } else { 1.0 };
                let (share_i, share_j) = match (bodies[i].fixed, bodies[j].fixed) {
                    (true, _) => (0.0, 1.0),
                    (_, true) => (1.0, 0.0),
                    _ => (0.5, 0.5),
                };
                centre[i][axis] += sign * over * share_i;
                centre[j][axis] -= sign * over * share_j;
            }
        }
        if !moved {
            break;
        }
    }
    bodies
        .iter()
        .enumerate()
        .map(|(i, b)| if b.fixed { [b.rect[0], b.rect[1]] } else { [centre[i][0] - half[i][0], centre[i][1] - half[i][1]] })
        .collect()
}

/// Merge two computers' canvases from what they last agreed (`base`), for
/// a project synced whole (see sync.rs). Each card's place, each note and
/// each string merge on their own: what only one side changed comes
/// through; a card moved on both stays where `ours` has it; a note edited
/// on both keeps both texts; additions on either side are kept, and
/// something removed on one side goes unless the other changed it. How
/// the canvas is viewed (hidden folders, depth, outlines) stays `ours`:
/// that's each computer's own.
pub fn merge(base: &Canvas, ours: &Canvas, theirs: &Canvas) -> Canvas {
    let mut out = ours.clone();
    // Places.
    let keys: BTreeSet<&String> = ours.places.keys().chain(theirs.places.keys()).chain(base.places.keys()).collect();
    out.places.clear();
    for key in keys {
        let (b, o, t) = (base.places.get(key), ours.places.get(key), theirs.places.get(key));
        let place = match (o, t) {
            (Some(o), Some(t)) => Some(if b == Some(o) { *t } else { *o }),
            (Some(o), None) => (b.is_none() || b != Some(o)).then_some(*o),
            (None, Some(t)) => (b.is_none() || b != Some(t)).then_some(*t),
            (None, None) => None,
        };
        if let Some(place) = place {
            out.places.insert(key.clone(), place);
        }
    }
    // Notes, by id.
    let note = |c: &Canvas, id: &str| c.notes.iter().find(|n| n.id == id).map(|n| n.text.clone());
    let mut ids: Vec<String> = ours.notes.iter().map(|n| n.id.clone()).collect();
    let new_there: Vec<String> = theirs.notes.iter().map(|n| n.id.clone()).filter(|id| !ids.contains(id)).collect();
    ids.extend(new_there);
    out.notes = ids
        .into_iter()
        .filter_map(|id| {
            let (b, o, t) = (note(base, &id), note(ours, &id), note(theirs, &id));
            let text = match (o, t) {
                (Some(o), Some(t)) if o == t || b.as_ref() == Some(&t) => o,
                (Some(o), Some(t)) if b.as_ref() == Some(&o) => t,
                (Some(o), Some(t)) => format!("{o}\n\n{t}"),
                (Some(o), None) => (b.is_none() || b.as_ref() != Some(&o)).then_some(o)?,
                (None, Some(t)) => (b.is_none() || b.as_ref() != Some(&t)).then_some(t)?,
                (None, None) => return None,
            };
            Some(Note { id, text })
        })
        .collect();
    // Strings, by the two cards they join.
    let tie = |c: &Canvas, x: &Tie| c.strings.iter().find(|s| s.joins(&x.a, &x.b)).map(|s| s.label.clone());
    let mut all: Vec<Tie> = ours.strings.clone();
    all.extend(theirs.strings.iter().filter(|t| !ours.strings.iter().any(|o| o.joins(&t.a, &t.b))).cloned());
    out.strings = all
        .into_iter()
        .filter_map(|s| {
            let (b, o, t) = (tie(base, &s), tie(ours, &s), tie(theirs, &s));
            let label = match (o, t) {
                (Some(o), Some(t)) if o == t || b.as_ref() == Some(&t) => o,
                (Some(o), Some(t)) if b.as_ref() == Some(&o) => t,
                (Some(o), Some(t)) => format!("{o} / {t}"),
                (Some(o), None) => (b.is_none() || b.as_ref() != Some(&o)).then_some(o)?,
                (None, Some(t)) => (b.is_none() || b.as_ref() != Some(&t)).then_some(t)?,
                (None, None) => return None,
            };
            Some(Tie { label, ..s })
        })
        .collect();
    out.sizes = merge_map(&base.sizes, &ours.sizes, &theirs.sizes, |o, _| *o);
    out.edge_labels = merge_map(&base.edge_labels, &ours.edge_labels, &theirs.edge_labels, |o, t| format!("{o} / {t}"));
    out
}

/// Merge a map entry by entry, as `merge` does: what only one side changed
/// comes through, something removed on one side goes unless the other
/// changed it, and what both changed differently is `both(ours, theirs)`.
fn merge_map<K: Ord + Clone, V: Clone + PartialEq>(
    base: &BTreeMap<K, V>,
    ours: &BTreeMap<K, V>,
    theirs: &BTreeMap<K, V>,
    both: impl Fn(&V, &V) -> V,
) -> BTreeMap<K, V> {
    let keys: BTreeSet<&K> = base.keys().chain(ours.keys()).chain(theirs.keys()).collect();
    keys.into_iter()
        .filter_map(|key| {
            let (b, o, t) = (base.get(key), ours.get(key), theirs.get(key));
            let value = match (o, t) {
                (Some(o), Some(t)) if o == t || b == Some(t) => o.clone(),
                (Some(o), Some(t)) if b == Some(o) => t.clone(),
                (Some(o), Some(t)) => both(o, t),
                (Some(o), None) => (b != Some(o)).then(|| o.clone())?,
                (None, Some(t)) => (b != Some(t)).then(|| t.clone())?,
                (None, None) => return None,
            };
            Some((key.clone(), value))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::Place;
    use std::fs;
    use std::path::PathBuf;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("sloth-writer-canvas-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            Self(dir)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn strings_tie_and_untie_either_way_round() {
        let mut c = Canvas::default();
        assert!(c.toggle_tie("a", "b"));
        assert!(!c.toggle_tie("a", "a"), "not to itself");
        assert!(!c.toggle_tie("b", "a"), "the same string, untied");
        assert!(c.strings.is_empty());
    }

    #[test]
    fn a_note_made_into_a_document_keeps_its_place_and_strings() {
        let mut c = Canvas::default();
        let note = c.add_note([10.0, 20.0], "An idea");
        c.toggle_tie(&note, "scene1");
        c.rename(&note, "doc123");
        c.notes.retain(|n| n.id != note);
        assert_eq!(c.places.get("doc123"), Some(&[10.0, 20.0]));
        assert_eq!((c.strings[0].a.as_str(), c.strings[0].b.as_str()), ("doc123", "scene1"));

        c.remove("doc123");
        assert!(c.strings.is_empty() && c.places.is_empty());
    }

    #[test]
    fn pruning_forgets_what_is_gone_but_keeps_notes() {
        let mut c = Canvas::default();
        let note = c.add_note([0.0, 0.0], "");
        c.places.insert("kept".into(), [1.0, 1.0]);
        c.places.insert("gone".into(), [2.0, 2.0]);
        c.toggle_tie(&note, "kept");
        c.toggle_tie(&note, "gone");
        assert!(c.prune(|id| id == "kept"));
        assert_eq!(c.places.keys().cloned().collect::<Vec<_>>(), ["kept".to_owned(), note.clone()]);
        assert_eq!(c.strings.len(), 1);
        assert!(!c.prune(|id| id == "kept"), "nothing more to do");
    }

    #[test]
    fn new_cards_get_places_without_moving_old_ones() {
        let mut c = Canvas::default();
        let ids = |r: std::ops::Range<usize>| r.map(|i| format!("d{i}")).collect::<Vec<_>>();
        // An empty canvas: folders side by side, wrapping when it's wide.
        assert!(c.place_missing(&[ids(0..6), ids(6..7), ids(7..9)]));
        assert_eq!(c.places["d0"], [0.0, 0.0]);
        assert_eq!(c.places["d4"], [0.0, CELL[1]], "four to a row, then the next");
        assert_eq!(c.places["d6"], [4.0 * CELL[0] + GROUP_GAP, 0.0], "the next folder beside the first");
        assert_eq!(c.places["d7"], [0.0, 2.0 * CELL[1] + GROUP_GAP], "too wide: below");
        assert!(!c.place_missing(&[ids(0..9)]), "all placed");

        // Newcomers go below the lot, each group on a row of its own.
        c.places.insert("d0".into(), [-50.0, 0.0]);
        assert!(c.place_missing(&[ids(0..10), ids(10..12)]));
        assert_eq!(c.places["d9"], [-50.0, 3.0 * CELL[1] + GROUP_GAP]);
        assert_eq!(c.places["d10"], [-50.0, 4.0 * CELL[1] + GROUP_GAP]);
        assert_eq!(c.places.len(), 12);
    }

    #[test]
    fn edges_come_from_references_and_links() {
        let dir = TempDir::new("edges");
        let mut p = Project::create(&dir.0, "Book").unwrap();
        let alice = p.add_document(&Place::Into("characters".into()), "Alice").unwrap();
        let scene = p.add_document(&Place::Into("manuscript".into()), "Scene").unwrap();
        let other = p.add_document(&Place::Into("manuscript".into()), "Other").unwrap();
        let mut meta = p.node(&other).unwrap().meta.clone();
        meta.links.insert("characters".into(), vec![alice.clone()]);
        p.set_meta(&other, meta);
        let text = |n: &Node| Some(if n.id == scene { "[[Alice]] met [[alice|p. 2]] and [[Nobody]]".to_owned() } else { String::new() });

        let mut edges = edges(&p, text);
        edges.sort_by(|a, b| a.from.cmp(&b.from));
        let mut want = vec![
            Edge { from: scene.clone(), to: alice.clone(), references: 2, linked: false },
            Edge { from: other.clone(), to: alice.clone(), references: 0, linked: true },
        ];
        want.sort_by(|a, b| a.from.cmp(&b.from));
        assert_eq!(edges, want);
    }

    /// Manuscript: Part (a folder) holding Chapter (a folder) holding two
    /// essays, and a loose essay at the top.
    fn nested(dir: &TempDir) -> (Project, [String; 5]) {
        let mut p = Project::create(&dir.0, "Book").unwrap();
        let loose = p.manifest.binder[0].children[0].id.clone();
        let part = p.add_folder(&Place::Into("manuscript".into()), "Part").unwrap();
        let chapter = p.add_folder(&Place::Into(part.clone()), "Chapter").unwrap();
        let a = p.add_document(&Place::Into(chapter.clone()), "A").unwrap();
        let b = p.add_document(&Place::Into(chapter.clone()), "B").unwrap();
        (p, [loose, part, chapter, a, b])
    }

    fn ids(nodes: &[&Node]) -> Vec<String> {
        nodes.iter().map(|n| n.id.clone()).collect()
    }

    #[test]
    fn depth_gathers_what_is_deeper_into_one_card() {
        let dir = TempDir::new("canvas-depth");
        let (p, [loose, part, chapter, a, b]) = nested(&dir);
        let top = &p.manifest.binder[0];

        let all = shown(top, None);
        assert_eq!(ids(&all.cards), [loose.clone(), a.clone(), b.clone()]);
        let outlines: Vec<_> = all.folders.iter().map(|(n, cards, nesting)| (n.id.clone(), cards.clone(), *nesting)).collect();
        assert_eq!(outlines, [(part.clone(), vec![a.clone(), b.clone()], 1), (chapter.clone(), vec![a.clone(), b.clone()], 0)]);

        let one = shown(top, Some(1));
        assert_eq!(ids(&one.cards), [loose.clone(), part.clone()]);
        assert_eq!(one.stand_in[&a], part);
        assert!(one.folders.is_empty());

        let two = shown(top, Some(2));
        assert_eq!(ids(&two.cards), [loose, chapter.clone()]);
        assert_eq!(two.stand_in[&b], chapter);
        assert_eq!(two.folders.len(), 1, "Part, around Chapter's card");
    }

    #[test]
    fn each_folder_is_a_block_of_its_own() {
        let dir = TempDir::new("canvas-blocks");
        let (p, [loose, _, _, a, b]) = nested(&dir);
        assert_eq!(blocks(&p.manifest.binder[0]), [vec![loose], vec![a, b]]);
    }

    #[test]
    fn strings_roll_up_to_the_card_standing_for_them() {
        let edge = |from: &str, to: &str, references| Edge { from: from.into(), to: to.into(), references, linked: false };
        let stand_in: HashMap<String, String> =
            [("a", "ch"), ("b", "ch"), ("ch", "ch"), ("alice", "alice")].map(|(x, y)| (x.to_owned(), y.to_owned())).into();
        let edges = [edge("a", "alice", 2), edge("b", "alice", 3), edge("a", "b", 1), edge("a", "hidden", 1)];
        assert_eq!(roll_up(&edges, &stand_in), [edge("ch", "alice", 5)]);
    }

    #[test]
    fn a_card_for_a_folder_goes_where_its_contents_are() {
        let dir = TempDir::new("canvas-depth-place");
        let (p, [_, part, _, a, _]) = nested(&dir);
        let mut c = Canvas::default();
        c.places.insert(a, [480.0, 240.0]);
        let one = shown(&p.manifest.binder[0], Some(1));
        assert!(c.place_with_contents(&one.cards));
        assert_eq!(c.places[&part], [480.0, 240.0]);
        assert!(!c.place_with_contents(&one.cards), "once");
    }

    #[test]
    fn settle_draws_strung_cards_together_and_leaves_the_rest() {
        let card = |x: f32, y: f32, fixed| Body { rect: [x, y, 200.0, 76.0], fixed, group: 0 };
        let bodies = vec![card(0.0, 0.0, false), card(3000.0, 0.0, false), card(0.0, 2000.0, true), card(10.0, 10.0, false)];
        let placed = settle(&bodies, &[(0, 1), (1, 3)]);
        let gap = |a: [f32; 2], b: [f32; 2]| (a[0] - b[0]).hypot(a[1] - b[1]);
        assert!(gap(placed[0], placed[1]) < 1000.0, "strung cards came together: {placed:?}");
        assert_eq!(placed[2], [0.0, 2000.0], "a card with no strings stays put");
        for i in 0..4 {
            for j in i + 1..4 {
                let (a, b) = (placed[i], placed[j]);
                let apart = (a[0] - b[0]).abs() >= 200.0 + SETTLE_GAP - 0.5 || (a[1] - b[1]).abs() >= 76.0 + SETTLE_GAP - 0.5;
                assert!(apart, "{i} and {j} overlap: {placed:?}");
            }
        }
        assert_eq!(placed, settle(&bodies, &[(0, 1), (1, 3)]), "the same every time");
    }

    #[test]
    fn a_strings_lines_are_the_paragraphs_that_refer() {
        let dir = TempDir::new("canvas-lines");
        let mut project = Project::create(&dir.0, "Lines").unwrap();
        let mara = project.add_document(&Place::Into("characters".into()), "Mara").unwrap();
        let text = "She left at dawn. [[Mara]]\n\nNo one saw.\n\nThe river was high and [[Mara]] waited.\n\n[[Mara|-2]]\n";
        let lines = reference_lines(&project, text, &mara);
        assert_eq!(lines, vec!["She left at dawn.", "The river was high and waited."]);
        let long = format!("{} [[Mara]] {}", "word ".repeat(60), "more ".repeat(60));
        let lines = reference_lines(&project, &long, &mara);
        assert!(lines[0].starts_with('\u{2026}') && lines[0].ends_with('\u{2026}'), "{lines:?}");
    }

    #[test]
    fn saves_and_loads() {
        let dir = TempDir::new("save");
        fs::create_dir_all(&dir.0).unwrap();
        let mut c = Canvas::default();
        let note = c.add_note([3.0, 4.0], "Maybe the letter was never sent");
        c.toggle_tie(&note, "abc123");
        c.strings[0].label = "explains".into();
        c.hidden.insert("research".into());
        c.set_size(&note, Size::Large);
        c.set_edge_label("abc123", "def456", "fears");
        c.save(&dir.0).unwrap();
        assert_eq!(Canvas::load(&dir.0), c);
        assert_eq!(Canvas::load(&dir.0.join("nowhere")), Canvas::default());
    }

    #[test]
    fn two_computers_canvases_merge() {
        let mut base = Canvas::default();
        base.places.insert("a".into(), [0.0, 0.0]);
        base.places.insert("b".into(), [100.0, 0.0]);
        base.notes.push(Note { id: "note-1".into(), text: "An idea".into() });
        base.strings.push(Tie { a: "a".into(), b: "b".into(), label: "echoes".into() });
        let (mut ours, mut theirs) = (base.clone(), base.clone());
        // Here: a moved, a note written, the view changed.
        ours.places.insert("a".into(), [10.0, 10.0]);
        ours.notes.push(Note { id: "note-2".into(), text: "Mine".into() });
        ours.depth = Some(1);
        // There: b moved, the first note edited, a string tied and one cut.
        theirs.places.insert("b".into(), [200.0, 50.0]);
        theirs.notes[0].text = "An idea, grown".into();
        theirs.strings.clear();
        theirs.strings.push(Tie { a: "b".into(), b: "c".into(), label: String::new() });
        theirs.places.insert("c".into(), [300.0, 0.0]);
        let m = merge(&base, &ours, &theirs);
        assert_eq!(m.places["a"], [10.0, 10.0]);
        assert_eq!(m.places["b"], [200.0, 50.0]);
        assert_eq!(m.places["c"], [300.0, 0.0]);
        assert_eq!(m.notes.iter().map(|n| n.text.as_str()).collect::<Vec<_>>(), ["An idea, grown", "Mine"]);
        assert!(m.strings.iter().any(|s| s.joins("b", "c")), "tied there");
        assert!(!m.strings.iter().any(|s| s.joins("a", "b")), "cut there, untouched here");
        assert_eq!(m.depth, Some(1), "the view is this computer's own");
        // A note edited on both keeps both.
        let (mut o, mut t) = (base.clone(), base.clone());
        o.notes[0].text = "Here".into();
        t.notes[0].text = "There".into();
        assert_eq!(merge(&base, &o, &t).notes[0].text, "Here\n\nThere");
        // Nothing changed is nothing changed.
        assert_eq!(merge(&base, &base, &base), base);
    }

    #[test]
    fn sizes_and_string_labels_stay_with_their_cards() {
        let mut c = Canvas::default();
        let note = c.add_note([0.0, 0.0], "The storm");
        c.set_size(&note, Size::Large);
        c.set_size("abc123", Size::Small);
        assert_eq!((c.size(&note), c.size("abc123"), c.size("other1")), (Size::Large, Size::Small, Size::Normal));
        c.set_size("abc123", Size::Normal);
        assert!(!c.sizes.contains_key("abc123"), "the usual size isn't kept");

        c.set_edge_label("abc123", "def456", "fears");
        assert_eq!(c.edge_label("abc123", "def456"), "fears");
        assert_eq!(c.edge_label("def456", "abc123"), "", "a string the project draws runs one way");
        c.set_edge_label("abc123", "def456", "  ");
        assert!(c.edge_labels.is_empty(), "an empty label is forgotten");

        // A note made a document keeps its size.
        c.rename(&note, "ghi789");
        assert_eq!(c.size("ghi789"), Size::Large);
        // Gone from the project: its size and labels go too.
        c.set_edge_label("ghi789", "def456", "haunts");
        assert!(c.prune(|id| id == "def456"));
        assert!(c.sizes.is_empty() && c.edge_labels.is_empty());
    }

    #[test]
    fn sizes_and_string_labels_merge() {
        let mut base = Canvas::default();
        base.set_size("a", Size::Large);
        base.set_edge_label("a", "p", "fears");
        let (mut ours, mut theirs) = (base.clone(), base.clone());
        ours.set_size("b", Size::Small);
        theirs.set_size("a", Size::Normal);
        theirs.set_edge_label("b", "p", "loves");
        let m = merge(&base, &ours, &theirs);
        assert_eq!((m.size("a"), m.size("b")), (Size::Normal, Size::Small));
        assert_eq!((m.edge_label("a", "p"), m.edge_label("b", "p")), ("fears", "loves"));
        // Labelled differently on both: both kept.
        let (mut o, mut t) = (base.clone(), base.clone());
        o.set_edge_label("a", "p", "fears");
        o.set_edge_label("a", "p", "dreads");
        t.set_edge_label("a", "p", "hides from");
        assert_eq!(merge(&base, &o, &t).edge_label("a", "p"), "dreads / hides from");
    }

}
