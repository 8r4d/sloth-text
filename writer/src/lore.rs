//! The Lore: one project kept as the record of a shared universe's
//! characters, places and the rest, with each book keeping linked copies
//! (see BUGFEATURES.md and the Guide's page "The Lore").
//!
//! This is Gather into Lore, the first step: the same profile in several
//! projects, found by kind and name (its title or an Also known as), is
//! brought together into one Lore profile, and every book's copy is
//! replaced by it and linked to it (`Meta::lore`). Nothing is lost: a
//! book's version that says more than Lore's is added at the end, under a
//! note saying where it came from, and a one-line version becomes the
//! profile's synopsis.
//!
//! Only the working out and the writing are here; the window is
//! lore_ui.rs. Everything is done on projects as they are on disk, closed.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::character::Sheet;
use crate::project::{Place, ProfileKind, Project, THREADS};
use crate::references::{self, Target};

/// One profile in one project.
#[derive(Clone, Debug, PartialEq)]
pub struct Copy {
    pub root: PathBuf,
    /// The project's title.
    pub project: String,
    pub kind: ProfileKind,
    pub id: String,
    pub title: String,
    pub text: String,
    pub synopsis: String,
    /// Already linked to this Lore profile.
    pub linked: Option<String>,
}

impl Copy {
    /// What it goes by, lower case: its title and its Also known as.
    fn names(&self) -> Vec<String> {
        let mut out = vec![key(&self.title)];
        let sheet = Sheet::parse(&self.text);
        if let Some(aka) = sheet.sections.iter().find(|s| s.heading.trim().eq_ignore_ascii_case("Also known as")) {
            out.extend(aka.text.split([',', ';', '\n']).map(key).filter(|k| !k.is_empty()));
        }
        out
    }
}

fn key(name: &str) -> String {
    name.trim().trim_end_matches('.').trim().to_lowercase()
}

/// What happens to one copy's text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fate {
    /// Its text is the profile's.
    Chosen,
    /// Already said by the chosen text (or empty): nothing to keep.
    Same,
    /// A line or two: the profile's synopsis.
    Synopsis,
    /// Says something else: added at the end.
    Added,
    /// Left out (you chose to).
    Dropped,
}

/// The same profile across the projects.
#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    /// The Lore's copy, if it has one: its index in `copies`.
    pub lore: Option<usize>,
    pub copies: Vec<Copy>,
    pub fates: Vec<Fate>,
    pub title: String,
    pub synopsis: String,
    /// Gather it (new ones, and ones already in Lore, start ticked).
    pub include: bool,
}

/// Longest a version can be, in characters, and still be a one-line
/// summary (one paragraph).
const SHORT: usize = 300;

/// A one-paragraph summary, not a profile.
pub fn short(text: &str) -> bool {
    let t = text.trim();
    !t.is_empty() && t.chars().count() <= SHORT && !t.contains("\n\n")
}

/// Text compared without regard to spacing or case.
fn plain(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

impl Group {
    fn new(copy: Copy, lore: bool) -> Self {
        Group { lore: lore.then_some(0), title: copy.title.clone(), copies: vec![copy], fates: vec![Fate::Chosen], synopsis: String::new(), include: true }
    }

    pub fn kind(&self) -> &ProfileKind {
        &self.copies[0].kind
    }

    /// The copy whose text is the profile's.
    pub fn chosen(&self) -> usize {
        self.fates.iter().position(|f| *f == Fate::Chosen).unwrap_or(0)
    }

    /// The titles it goes by, as written, each once.
    pub fn titles(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for c in &self.copies {
            if !out.iter().any(|t| t.eq_ignore_ascii_case(&c.title)) {
                out.push(c.title.clone());
            }
        }
        out
    }

    /// Choose `i`'s text; the rest are worked out again around it.
    pub fn choose(&mut self, i: usize) {
        self.settle(Some(i));
    }

    /// Work out what happens to each copy: Lore's text kept (or the
    /// longest, if Lore hasn't got it), one-liners as the synopsis, the
    /// rest added if they say anything more. `chosen`: the text to keep,
    /// if you've said.
    fn settle(&mut self, chosen: Option<usize>) {
        let longest = (0..self.copies.len()).max_by_key(|&i| self.copies[i].text.trim().chars().count()).unwrap_or(0);
        let chosen = chosen.or(self.lore).unwrap_or(longest);
        let kept = plain(&self.copies[chosen].text);
        self.synopsis = self.lore.map(|l| self.copies[l].synopsis.clone()).filter(|s| !s.trim().is_empty()).unwrap_or_default();
        if self.synopsis.is_empty() {
            self.synopsis = self.copies.iter().map(|c| c.synopsis.clone()).find(|s| !s.trim().is_empty()).unwrap_or_default();
        }
        self.fates = (0..self.copies.len())
            .map(|i| {
                let text = plain(&self.copies[i].text);
                if i == chosen {
                    Fate::Chosen
                } else if text.is_empty() || kept.contains(&text) {
                    Fate::Same
                } else if short(&self.copies[i].text) {
                    Fate::Synopsis
                } else {
                    Fate::Added
                }
            })
            .collect();
        // A one-liner that isn't the synopsis already: the synopsis.
        if self.synopsis.is_empty()
            && let Some(i) = self.fates.iter().position(|f| *f == Fate::Synopsis)
        {
            self.synopsis = self.copies[i].text.trim().to_owned();
        }
        // The rest of the one-liners say something more: keep them.
        for i in 0..self.copies.len() {
            if self.fates[i] == Fate::Synopsis && plain(&self.copies[i].text) != plain(&self.synopsis) {
                self.fates[i] = Fate::Added;
            }
        }
        // Only a one-liner anywhere: it's the synopsis too.
        if self.synopsis.is_empty() && short(&self.copies[chosen].text) {
            self.synopsis = self.copies[chosen].text.trim().to_owned();
        }
    }

    /// The profile's text: the chosen one, then each added, after a note
    /// of where it came from.
    pub fn text(&self) -> String {
        let mut out = self.copies[self.chosen()].text.trim_end().to_owned();
        for (c, fate) in self.copies.iter().zip(&self.fates) {
            if *fate == Fate::Added {
                if !out.is_empty() {
                    out.push_str("\n\n");
                }
                out.push_str(&format!("<!-- From {}: -->\n{}", c.project, c.text.trim()));
            }
        }
        out
    }

    /// In which projects, Lore first: "Lore, Underfoot, Save State".
    pub fn found_in(&self) -> String {
        let mut out: Vec<String> = Vec::new();
        for c in &self.copies {
            if !out.contains(&c.project) {
                out.push(c.project.clone());
            }
        }
        out.join(", ")
    }

    /// In Lore and nowhere else: nothing to do.
    pub fn only_in_lore(&self) -> bool {
        self.lore.is_some() && self.copies.len() == 1
    }

    /// Say what happens to copy `i` (choosing it makes its text the
    /// profile's, and the rest are worked out again around it).
    pub fn set_fate(&mut self, i: usize, fate: Fate) {
        if fate == Fate::Chosen {
            self.choose(i);
            return;
        }
        if self.fates[i] == Fate::Chosen {
            return;
        }
        self.fates[i] = fate;
        if fate == Fate::Synopsis {
            self.synopsis = self.copies[i].text.trim().to_owned();
        }
    }

    /// Something only in books: new to Lore.
    pub fn is_new(&self) -> bool {
        self.lore.is_none()
    }

    /// Worth a look: two versions that both say something.
    pub fn differs(&self) -> bool {
        self.fates.contains(&Fate::Added)
    }
}

/// Every profile in a project, threads left out (they're one story's).
pub fn read(root: &Path) -> io::Result<Vec<Copy>> {
    let project = Project::open(root)?;
    let mut out = Vec::new();
    for kind in project.profile_kinds() {
        if kind.id == THREADS {
            continue;
        }
        for node in project.profile_items(&kind.id) {
            let text = project.file_path(&node.id).and_then(|p| fs::read_to_string(p).ok()).unwrap_or_default();
            out.push(Copy {
                root: root.to_path_buf(),
                project: project.title().to_owned(),
                kind: kind.clone(),
                id: node.id.clone(),
                title: node.title.clone(),
                text,
                synopsis: node.meta.synopsis.clone(),
                linked: node.meta.lore.clone(),
            });
        }
    }
    Ok(out)
}

/// Lore's profiles and the books', brought together: each of Lore's a
/// group, and each book's copy in the group of the same kind it shares a
/// name with (or is already linked to), or a new group of its own.
pub fn gather(lore: Vec<Copy>, books: Vec<Copy>) -> Vec<Group> {
    let mut groups: Vec<Group> = lore.into_iter().map(|c| Group::new(c, true)).collect();
    for copy in books {
        let names = copy.names();
        let home = groups.iter().position(|g| {
            g.kind().id == copy.kind.id
                && (copy.linked.as_ref().is_some_and(|l| g.lore.is_some_and(|i| g.copies[i].id == *l))
                    || g.copies.iter().any(|c| c.names().iter().any(|n| names.contains(n))))
        });
        match home {
            Some(g) => groups[g].copies.push(copy),
            None => groups.push(Group::new(copy, false)),
        }
    }
    for g in &mut groups {
        g.settle(None);
        // Only in Lore: nothing to gather.
        g.include = !g.only_in_lore();
    }
    groups
}

/// "Same as": `from` is the same as `into` (one person by two names, say).
/// Its copies join `into`'s, which keeps its title (choose another after),
/// and `from` goes. Returns the joined group's index after.
pub fn join(groups: &mut Vec<Group>, into: usize, from: usize) -> usize {
    if into == from || into >= groups.len() || from >= groups.len() {
        return into;
    }
    let taken = groups.remove(from);
    let into = if from < into { into - 1 } else { into };
    let g = &mut groups[into];
    g.include = true;
    let offset = g.copies.len();
    if g.lore.is_none() {
        g.lore = taken.lore.map(|l| l + offset);
    }
    g.copies.extend(taken.copies);
    g.settle(None);
    into
}

/// What gathering did.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Gathered {
    /// New to Lore.
    pub added: usize,
    /// Already in Lore, brought up to date.
    pub updated: usize,
    /// Book copies replaced and linked.
    pub linked: usize,
}

/// The name and synopsis a book's copy and the Lore's last agreed on,
/// beside the text's base (see `base_path`).
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Agreed {
    pub title: String,
    pub synopsis: String,
}

/// Where a book keeps the agreed name and synopsis for a Lore profile.
pub fn agreed_path(book: &Path, lore_id: &str) -> PathBuf {
    book.join(".sloth").join("lore").join(format!("{lore_id}.json"))
}

pub fn read_agreed(book: &Path, lore_id: &str) -> Option<Agreed> {
    serde_json::from_str(&fs::read_to_string(agreed_path(book, lore_id)).ok()?).ok()
}

pub fn write_agreed(book: &Path, lore_id: &str, agreed: &Agreed) -> io::Result<()> {
    let path = agreed_path(book, lore_id);
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let json = serde_json::to_string_pretty(agreed).map_err(io::Error::other)?;
    sloth_core::document::write_atomically(&path, json.as_bytes())
}

/// Where a book keeps the text it and Lore last agreed on, for each
/// profile (by Lore's id): to tell later which side has changed since.
pub fn base_path(book: &Path, lore_id: &str) -> PathBuf {
    book.join(".sloth").join("lore").join(format!("{lore_id}.md"))
}

/// Whether a book has this Lore profile already: linked to it, or of the
/// same kind and title.
pub fn in_book(book: &Project, copy: &Copy) -> bool {
    book.profile_items(&copy.kind.id).iter().any(|n| n.meta.lore.as_deref() == Some(copy.id.as_str()) || n.title.eq_ignore_ascii_case(&copy.title))
}

/// Bring Lore profiles into a book (open or not): each a linked copy, in
/// its kind's folder (made if the book hasn't got one), with the Lore's
/// synopsis and the agreed text kept as the base. Returns the new ids.
pub fn bring_in(book: &mut Project, picked: &[Copy]) -> io::Result<Vec<String>> {
    let mut out = Vec::new();
    for copy in picked {
        let kind = match book.profile_kinds().iter().find(|k| k.id == copy.kind.id) {
            Some(k) => k.id.clone(),
            None => book.add_profile_folder(copy.kind.clone())?,
        };
        let id = book.add_document(&Place::Into(kind), &copy.title)?;
        write(book, &id, &copy.text)?;
        if let Some(mut meta) = book.node(&id).map(|n| n.meta.clone()) {
            meta.synopsis = copy.synopsis.clone();
            meta.lore = Some(copy.id.clone());
            book.set_meta(&id, meta);
        }
        let base = base_path(&book.root, &copy.id);
        if let Some(dir) = base.parent() {
            fs::create_dir_all(dir)?;
        }
        sloth_core::document::write_atomically(&base, copy.text.as_bytes())?;
        write_agreed(&book.root.clone(), &copy.id, &Agreed { title: copy.title.clone(), synopsis: copy.synopsis.clone() })?;
        out.push(id);
    }
    book.save()?;
    Ok(out)
}

/// A book's profile into the Lore at `lore_root` (closed): made in its
/// kind's folder (the folder too, if the Lore hasn't got one), with its
/// text and synopsis. Returns the Lore's id for it, to link the book's
/// copy to.
pub fn add_to_lore(lore_root: &Path, copy: &Copy) -> io::Result<String> {
    let mut lore = Project::open(lore_root)?;
    let kind = match lore.profile_kinds().iter().find(|k| k.id == copy.kind.id) {
        Some(k) => k.id.clone(),
        None => lore.add_profile_folder(copy.kind.clone())?,
    };
    let id = lore.add_document(&Place::Into(kind), &copy.title)?;
    write(&lore, &id, &copy.text)?;
    if let Some(mut meta) = lore.node(&id).map(|n| n.meta.clone()) {
        meta.synopsis = copy.synopsis.clone();
        lore.set_meta(&id, meta);
    }
    lore.save()?;
    Ok(id)
}

/// Rename a profile in a project, its [[references]] everywhere in the
/// project following.
pub fn rename(project: &mut Project, kind: &str, id: &str, title: &str) -> io::Result<()> {
    if project.node(id).is_some_and(|n| n.title == title) {
        return Ok(());
    }
    let target = Target { kind: kind.to_owned(), id: id.to_owned() };
    for doc in project.documents().into_iter().map(|n| n.id.clone()).collect::<Vec<_>>() {
        let Some(path) = project.file_path(&doc) else { continue };
        let Ok(text) = fs::read_to_string(&path) else { continue };
        if let Some(new) = references::renamed(project, &text, &target, title) {
            sloth_core::document::write_atomically(&path, new.as_bytes())?;
        }
    }
    project.rename(id, title)?;
    Ok(())
}

fn write(project: &Project, id: &str, text: &str) -> io::Result<()> {
    let path = project.file_path(id).ok_or_else(|| io::Error::other("no file"))?;
    let old = fs::read_to_string(&path).unwrap_or_default();
    if old != text {
        sloth_core::document::write_atomically(&path, text.as_bytes())?;
    }
    Ok(())
}

/// Do it: the groups ticked go into the Lore at `lore_root` (made, or
/// brought up to date and renamed), then each book's copies are replaced
/// by them and linked. The projects must be closed, and backed up first.
pub fn apply(lore_root: &Path, groups: &[Group]) -> io::Result<Gathered> {
    let mut done = Gathered::default();
    let mut lore = Project::open(lore_root)?;
    // Lore's id for each group gathered, and its final text.
    let mut ids: Vec<Option<(String, String)>> = Vec::new();
    for g in groups {
        if !g.include {
            ids.push(None);
            continue;
        }
        let text = g.text();
        let kind = match lore.profile_kinds().iter().find(|k| k.id == g.kind().id) {
            Some(k) => k.id.clone(),
            None => lore.add_profile_folder(g.kind().clone())?,
        };
        let id = match g.lore {
            Some(l) => {
                let id = g.copies[l].id.clone();
                rename(&mut lore, &kind, &id, &g.title)?;
                done.updated += 1;
                id
            }
            None => {
                done.added += 1;
                lore.add_document(&Place::Into(kind.clone()), &g.title)?
            }
        };
        write(&lore, &id, &text)?;
        if let Some(mut meta) = lore.node(&id).map(|n| n.meta.clone()) {
            meta.synopsis = g.synopsis.clone();
            lore.set_meta(&id, meta);
        }
        ids.push(Some((id, text)));
    }
    lore.save()?;

    // Each book, once, with its copies.
    let mut books: Vec<PathBuf> = Vec::new();
    for g in groups.iter().filter(|g| g.include) {
        for c in &g.copies {
            if c.root != lore_root && !books.contains(&c.root) {
                books.push(c.root.clone());
            }
        }
    }
    for root in books {
        let mut book = Project::open(&root)?;
        for (g, id) in groups.iter().zip(&ids) {
            let Some((lore_id, text)) = id else { continue };
            for c in g.copies.iter().filter(|c| c.root == root) {
                rename(&mut book, &c.kind.id, &c.id, &g.title)?;
                write(&book, &c.id, text)?;
                if let Some(mut meta) = book.node(&c.id).map(|n| n.meta.clone()) {
                    meta.synopsis = g.synopsis.clone();
                    meta.lore = Some(lore_id.clone());
                    book.set_meta(&c.id, meta);
                }
                let base = base_path(&root, lore_id);
                if let Some(dir) = base.parent() {
                    fs::create_dir_all(dir)?;
                }
                sloth_core::document::write_atomically(&base, text.as_bytes())?;
                write_agreed(&root, lore_id, &Agreed { title: g.title.clone(), synopsis: g.synopsis.clone() })?;
                done.linked += 1;
            }
        }
        book.save()?;
    }
    Ok(done)
}

// ----- keeping in step ----------------------------------------------------------
//
// A book's linked copy, the Lore's profile and the base (the text they
// last agreed on, kept in the book's .sloth/lore) say which side changed:
// only one, and it goes to the other; both, and they're merged paragraph
// by paragraph, a paragraph changed differently on both sides being the
// only thing ever asked about.

/// A text's paragraphs (between blank lines), each without the space
/// around it.
pub fn paragraphs(text: &str) -> Vec<String> {
    text.replace("\r\n", "\n").split("\n\n").map(|p| p.trim_matches('\n').trim_end().to_owned()).filter(|p| !p.trim().is_empty()).collect()
}

/// A piece of a merged text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Piece {
    /// Agreed (or changed on one side only): these paragraphs.
    Same(Vec<String>),
    /// Changed differently on both sides: the book's and the Lore's.
    Clash { book: Vec<String>, lore: Vec<String> },
}

/// For each of `a`'s paragraphs, the one in `b` it's unchanged as, if any.
fn matched(a: &[String], b: &[String]) -> Vec<Option<usize>> {
    let mut out = vec![None; a.len()];
    for op in similar::capture_diff_slices(similar::Algorithm::Myers, a, b) {
        if let similar::DiffOp::Equal { old_index, new_index, len } = op {
            for k in 0..len {
                out[old_index + k] = Some(new_index + k);
            }
        }
    }
    out
}

/// Three-way merge by paragraph: between paragraphs all three still
/// share, a stretch changed on one side only takes that side's; changed
/// the same on both, either; changed differently, a clash.
pub fn merge3(base: &str, book: &str, lore: &str) -> Vec<Piece> {
    let (b, o, t) = (paragraphs(base), paragraphs(book), paragraphs(lore));
    let (mo, mt) = (matched(&b, &o), matched(&b, &t));
    let mut out: Vec<Piece> = Vec::new();
    let mut push = |piece: Piece| match (out.last_mut(), piece) {
        (Some(Piece::Same(have)), Piece::Same(more)) => have.extend(more),
        (_, Piece::Same(more)) if more.is_empty() => {}
        (_, piece) => out.push(piece),
    };
    let (mut ib, mut io, mut it) = (0, 0, 0);
    loop {
        // The next paragraph all three share, in order.
        let anchor = (ib..b.len()).find(|&j| mo[j].is_some_and(|x| x >= io) && mt[j].is_some_and(|x| x >= it));
        let (jb, jo, jt) = match anchor {
            Some(j) => (j, mo[j].unwrap_or(o.len()), mt[j].unwrap_or(t.len())),
            None => (b.len(), o.len(), t.len()),
        };
        let (cb, co, ct) = (&b[ib..jb], &o[io..jo], &t[it..jt]);
        if co == cb {
            push(Piece::Same(ct.to_vec()));
        } else if ct == cb || co == ct {
            push(Piece::Same(co.to_vec()));
        } else {
            for piece in merge_stretch(cb, co, ct) {
                push(piece);
            }
        }
        match anchor {
            Some(j) => {
                push(Piece::Same(vec![b[j].clone()]));
                (ib, io, it) = (j + 1, jo + 1, jt + 1);
            }
            None => break,
        }
    }
    out
}

/// A side's changes to a stretch of paragraphs: which of the base's it
/// replaces (none, for an insertion before that point), and with what. A
/// stretch replaced by as many paragraphs is taken one by one, so a
/// change to the next paragraph isn't tied to this one.
fn edits(base: &[String], side: &[String]) -> Vec<(std::ops::Range<usize>, Vec<String>)> {
    let mut out = Vec::new();
    for op in similar::capture_diff_slices(similar::Algorithm::Myers, base, side) {
        match op {
            similar::DiffOp::Equal { .. } => {}
            similar::DiffOp::Delete { old_index, old_len, .. } => out.push((old_index..old_index + old_len, Vec::new())),
            similar::DiffOp::Insert { old_index, new_index, new_len } => out.push((old_index..old_index, side[new_index..new_index + new_len].to_vec())),
            similar::DiffOp::Replace { old_index, old_len, new_index, new_len } if old_len == new_len => {
                for k in 0..old_len {
                    out.push((old_index + k..old_index + k + 1, vec![side[new_index + k].clone()]));
                }
            }
            similar::DiffOp::Replace { old_index, old_len, new_index, new_len } => {
                out.push((old_index..old_index + old_len, side[new_index..new_index + new_len].to_vec()));
            }
        }
    }
    out
}

/// Whether two edits touch the same paragraphs (or both insert at the
/// same point, or one inserts inside what the other replaces).
fn overlap(a: &std::ops::Range<usize>, b: &std::ops::Range<usize>) -> bool {
    if a.is_empty() && b.is_empty() {
        return a.start == b.start;
    }
    if a.is_empty() {
        return b.start < a.start && a.start < b.end;
    }
    if b.is_empty() {
        return a.start < b.start && b.start < a.end;
    }
    a.start < b.end && b.start < a.end
}

/// A stretch both sides changed: each side's edits, one paragraph at a
/// time, both taken where they don't touch; where they do, a clash of
/// just those paragraphs.
fn merge_stretch(base: &[String], book: &[String], lore: &[String]) -> Vec<Piece> {
    // Every edit, with its side (true: the book's), in base order.
    let mut all: Vec<(std::ops::Range<usize>, Vec<String>, bool)> =
        edits(base, book).into_iter().map(|(r, p)| (r, p, true)).chain(edits(base, lore).into_iter().map(|(r, p)| (r, p, false))).collect();
    all.sort_by_key(|(r, _, side)| (r.start, r.end, !side));
    // Edits that touch, in clusters.
    let mut clusters: Vec<Vec<usize>> = Vec::new();
    for i in 0..all.len() {
        let joins = clusters.last().is_some_and(|c| c.iter().any(|&j| overlap(&all[i].0, &all[j].0)));
        if joins {
            clusters.last_mut().expect("checked").push(i);
        } else {
            clusters.push(vec![i]);
        }
    }
    let mut out = Vec::new();
    let mut at = 0;
    for cluster in clusters {
        let start = cluster.iter().map(|&i| all[i].0.start).min().unwrap_or(at);
        let end = cluster.iter().map(|&i| all[i].0.end).max().unwrap_or(at);
        out.push(Piece::Same(base[at..start].to_vec()));
        // What each side makes of this part of the base.
        let side = |which: bool| {
            let mut paras = Vec::new();
            let mut k = start;
            for &i in cluster.iter().filter(|&&i| all[i].2 == which) {
                let (r, p, _) = &all[i];
                paras.extend(base[k..r.start].iter().cloned());
                paras.extend(p.iter().cloned());
                k = r.end;
            }
            paras.extend(base[k..end].iter().cloned());
            paras
        };
        let (from_book, from_lore) = (side(true), side(false));
        let theirs_only = cluster.iter().all(|&i| !all[i].2);
        let ours_only = cluster.iter().all(|&i| all[i].2);
        if ours_only || from_book == from_lore {
            out.push(Piece::Same(from_book));
        } else if theirs_only {
            out.push(Piece::Same(from_lore));
        } else {
            out.push(Piece::Clash { book: from_book, lore: from_lore });
        }
        at = end;
    }
    out.push(Piece::Same(base[at..].to_vec()));
    out
}

/// Pieces back into text, each clash settled by `pick` (its index among
/// the clashes, the book's paragraphs and the Lore's).
pub fn settle(pieces: &[Piece], mut pick: impl FnMut(usize, &[String], &[String]) -> Vec<String>) -> String {
    let mut paras: Vec<String> = Vec::new();
    let mut n = 0;
    for piece in pieces {
        match piece {
            Piece::Same(p) => paras.extend(p.iter().cloned()),
            Piece::Clash { book, lore } => {
                paras.extend(pick(n, book, lore));
                n += 1;
            }
        }
    }
    paras.join("\n\n")
}

/// Where a linked copy stands against the Lore.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    /// Both say the same.
    Agreed,
    /// Changed in the Lore only: this, into the book.
    FromLore(String),
    /// Changed in the book only: this, to the Lore.
    ToLore(String),
    /// Changed in both, in different places: this, to both.
    Merged(String),
    /// Changed in both in the same place: to choose.
    Clash(Vec<Piece>),
}

/// Where a name or synopsis stands: like `Step`, for one line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Field {
    Agreed,
    FromLore(String),
    ToLore(String),
    /// Changed differently on both sides: the book's and the Lore's.
    Clash(String, String),
}

/// Compare a name or synopsis. With no base (a copy linked before these
/// were kept), the Lore's is taken: it's the record.
pub fn field(base: Option<&str>, book: &str, lore: &str) -> Field {
    let same = |a: &str, b: &str| a.trim() == b.trim();
    if same(book, lore) {
        return Field::Agreed;
    }
    match base {
        Some(base) if same(book, base) => Field::FromLore(lore.trim().to_owned()),
        Some(base) if same(lore, base) => Field::ToLore(book.trim().to_owned()),
        Some(_) => Field::Clash(book.trim().to_owned(), lore.trim().to_owned()),
        None => Field::FromLore(lore.trim().to_owned()),
    }
}

/// Compare a book's copy with the Lore's, against the base (`None`: not
/// known, so any difference is a clash, of the whole).
pub fn step(base: Option<&str>, book: &str, lore: &str) -> Step {
    let same = |a: &str, b: &str| a.trim_end() == b.trim_end();
    if same(book, lore) {
        return Step::Agreed;
    }
    let Some(base) = base else {
        return Step::Clash(vec![Piece::Clash { book: paragraphs(book), lore: paragraphs(lore) }]);
    };
    if same(book, base) {
        return Step::FromLore(lore.to_owned());
    }
    if same(lore, base) {
        return Step::ToLore(book.to_owned());
    }
    let pieces = merge3(base, book, lore);
    if pieces.iter().any(|p| matches!(p, Piece::Clash { .. })) {
        Step::Clash(pieces)
    } else {
        Step::Merged(settle(&pieces, |_, b, _| b.to_vec()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::CHARACTERS;

    struct Dir(PathBuf);
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    fn dir(name: &str) -> Dir {
        let d = std::env::temp_dir().join(format!("sloth-lore-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        Dir(d)
    }

    /// A project with these characters (title, text).
    fn project(root: &Path, title: &str, people: &[(&str, &str)]) -> Project {
        let mut p = Project::create(root, title).unwrap();
        for (name, text) in people {
            let id = p.add_document(&Place::Into(CHARACTERS.into()), name).unwrap();
            fs::write(p.file_path(&id).unwrap(), text).unwrap();
        }
        p.save().unwrap();
        p
    }

    #[test]
    fn a_change_on_one_side_goes_to_the_other() {
        let base = "Dina is a reporter.\n\nShe keeps time.";
        assert_eq!(step(Some(base), base, base), Step::Agreed);
        let lore = "Dina is a political reporter.\n\nShe keeps time.";
        assert_eq!(step(Some(base), base, lore), Step::FromLore(lore.into()));
        assert_eq!(step(Some(base), lore, base), Step::ToLore(lore.into()));
        // The same change on both: in step.
        assert_eq!(step(Some(base), lore, lore), Step::Agreed);
    }

    #[test]
    fn names_and_synopses_go_the_same_way() {
        assert_eq!(field(Some("Dina"), "Dina", "Dina"), Field::Agreed);
        assert_eq!(field(Some("Dina"), "Dina", "Dina Rhoze"), Field::FromLore("Dina Rhoze".into()));
        assert_eq!(field(Some("Dina"), "Dina R.", "Dina"), Field::ToLore("Dina R.".into()));
        assert_eq!(field(Some("Dina"), "Dina R.", "Dina Rhoze"), Field::Clash("Dina R.".into(), "Dina Rhoze".into()));
        assert_eq!(field(None, "Dina R.", "Dina Rhoze"), Field::FromLore("Dina Rhoze".into()), "the Lore's, with no base");
    }

    #[test]
    fn changes_in_different_paragraphs_are_merged() {
        let base = "One.\n\nTwo.\n\nThree.";
        let book = "One, in the book.\n\nTwo.\n\nThree.\n\nFour, from the book.";
        let lore = "One.\n\nTwo.\n\nThree, in the Lore.";
        assert_eq!(step(Some(base), book, lore), Step::Merged("One, in the book.\n\nTwo.\n\nThree, in the Lore.\n\nFour, from the book.".into()));
        // A paragraph taken out on one side, another changed on the other.
        let book = "One.\n\nThree.";
        let lore = "One.\n\nTwo, changed.\n\nThree.";
        assert!(matches!(step(Some(base), book, lore), Step::Clash(_)), "taken out here, changed there: asked");
        let lore = "One, changed.\n\nTwo.\n\nThree.";
        assert_eq!(step(Some(base), book, lore), Step::Merged("One, changed.\n\nThree.".into()));
    }

    #[test]
    fn the_same_paragraph_changed_on_both_sides_is_asked_about() {
        let base = "One.\n\nTwo.\n\nThree.";
        let book = "One.\n\nTwo, as the book has it.\n\nThree.";
        let lore = "One.\n\nTwo, as the Lore has it.\n\nThree, too.";
        let Step::Clash(pieces) = step(Some(base), book, lore) else { panic!("a clash") };
        assert_eq!(
            pieces,
            [
                Piece::Same(vec!["One.".into()]),
                Piece::Clash { book: vec!["Two, as the book has it.".into()], lore: vec!["Two, as the Lore has it.".into()] },
                Piece::Same(vec!["Three, too.".into()]),
            ]
        );
        assert_eq!(settle(&pieces, |_, b, l| [b, l].concat()), "One.\n\nTwo, as the book has it.\n\nTwo, as the Lore has it.\n\nThree, too.");
        // No base: the whole, to choose.
        assert!(matches!(step(None, book, lore), Step::Clash(p) if p.len() == 1));
    }

    const DINA: &str = "Dina Rhoze is a political reporter.\n\n**Background**\nA long story about a campaign.";

    #[test]
    fn the_same_profile_is_found_across_projects() {
        let d = dir("find");
        project(&d.0.join("lore"), "Lore", &[("Dina Rhoze", DINA), ("Duke Wilcox", "A cook.\n\nHe runs the diner.")]);
        project(&d.0.join("book"), "Underfoot", &[("Dina Rhoze", "A political columnist for The Birchmontian."), ("Teah Clay", "A miner.")]);
        project(&d.0.join("other"), "Save State", &[("dina rhoze", "Dina Rhoze is a political reporter.\n\n**Background**\nA long story about a campaign."), ("Duke Watanabe", "A cook.\n\nHe runs the diner. He has a dog.")]);
        let books = [read(&d.0.join("book")).unwrap(), read(&d.0.join("other")).unwrap()].concat();
        let mut groups = gather(read(&d.0.join("lore")).unwrap(), books);
        let titles: Vec<&str> = groups.iter().map(|g| g.title.as_str()).collect();
        assert_eq!(titles, ["Dina Rhoze", "Duke Wilcox", "Teah Clay", "Duke Watanabe"]);

        // Dina: Lore's text, Underfoot's line the synopsis, Save State's the same.
        let dina = &groups[0];
        assert_eq!(dina.found_in(), "Lore, Underfoot, Save State");
        assert_eq!(dina.fates, [Fate::Chosen, Fate::Synopsis, Fate::Same]);
        assert_eq!(dina.synopsis, "A political columnist for The Birchmontian.");
        assert_eq!(dina.text(), DINA);
        assert!(!dina.differs());

        // Teah: new to Lore, her line her synopsis too.
        assert!(groups[2].is_new());
        assert_eq!(groups[2].synopsis, "A miner.");

        // Watanabe is Wilcox: joined, Lore's text kept, the book's added.
        let duke = join(&mut groups, 1, 3);
        assert_eq!(groups.len(), 3);
        let g = &groups[duke];
        assert_eq!(g.titles(), ["Duke Wilcox", "Duke Watanabe"]);
        assert_eq!(g.fates, [Fate::Chosen, Fate::Added]);
        assert!(g.differs());
        assert_eq!(g.text(), "A cook.\n\nHe runs the diner.\n\n<!-- From Save State: -->\nA cook.\n\nHe runs the diner. He has a dog.");
        // Or the book's text instead: Lore's is said by it, so nothing's added.
        groups[duke].choose(1);
        assert_eq!(groups[duke].fates, [Fate::Same, Fate::Chosen]);
    }

    #[test]
    fn gathering_writes_lore_and_links_the_books() {
        let d = dir("apply");
        let (lore_root, book_root) = (d.0.join("lore"), d.0.join("book"));
        project(&lore_root, "Lore", &[("Duke Wilcox", "A cook.\n\nHe runs the diner.")]);
        let book = project(&book_root, "Underfoot", &[("Duke Watanabe", "A cook who has a dog.\n\nA long history in the city that he rarely talks about."), ("Teah Clay", "A miner.")]);
        // A scene that names him: the reference follows the rename.
        let scene = book.manifest.binder[0].children[0].id.clone();
        fs::write(book.file_path(&scene).unwrap(), "[[Duke Watanabe]] waved.").unwrap();
        let lore_copies = read(&lore_root).unwrap();
        let wilcox = lore_copies[0].id.clone();
        let mut groups = gather(lore_copies, read(&book_root).unwrap());
        let duke = join(&mut groups, 0, 1);
        groups[duke].title = "Duke Watanabe".into();
        let done = apply(&lore_root, &groups).unwrap();
        assert_eq!(done, Gathered { added: 1, updated: 1, linked: 2 });

        // Lore: renamed, both versions kept, Teah added with her synopsis.
        let lore = Project::open(&lore_root).unwrap();
        assert_eq!(lore.node(&wilcox).unwrap().title, "Duke Watanabe");
        let lore_text = fs::read_to_string(lore.file_path(&wilcox).unwrap()).unwrap();
        assert!(lore_text.starts_with("A cook.\n\nHe runs the diner.\n\n<!-- From Underfoot: -->"), "{lore_text}");
        let teah = lore.profile_items(CHARACTERS).into_iter().find(|n| n.title == "Teah Clay").unwrap();
        assert_eq!(teah.meta.synopsis, "A miner.");

        // The book: its copies now Lore's text, linked, with the base kept.
        let book = Project::open(&book_root).unwrap();
        let copy = book.profile_items(CHARACTERS).into_iter().find(|n| n.title == "Duke Watanabe").unwrap();
        assert_eq!(copy.meta.lore.as_deref(), Some(wilcox.as_str()));
        assert_eq!(fs::read_to_string(book.file_path(&copy.id).unwrap()).unwrap(), lore_text);
        assert_eq!(fs::read_to_string(base_path(&book_root, &wilcox)).unwrap(), lore_text);
        assert_eq!(fs::read_to_string(book.file_path(&scene).unwrap()).unwrap(), "[[Duke Watanabe]] waved.");

        // Gathering again finds them linked: nothing new.
        let again = gather(read(&lore_root).unwrap(), read(&book_root).unwrap());
        assert!(again.iter().all(|g| !g.is_new() && !g.differs()), "{again:#?}");

        // Bringing one in from the Lore: a linked copy, here already or not.
        let mut book = Project::open(&book_root).unwrap();
        let lore_copies = read(&lore_root).unwrap();
        assert!(lore_copies.iter().all(|c| in_book(&book, c)), "all here after gathering");
        project(&d.0.join("lore2"), "Lore", &[("Cara Voss", "A detective.")]);
        let cara = read(&d.0.join("lore2")).unwrap();
        assert!(!in_book(&book, &cara[0]));
        let ids = bring_in(&mut book, &cara).unwrap();
        let node = book.node(&ids[0]).unwrap();
        assert_eq!((node.title.as_str(), node.meta.lore.as_deref()), ("Cara Voss", Some(cara[0].id.as_str())));
        assert_eq!(fs::read_to_string(book.file_path(&ids[0]).unwrap()).unwrap(), "A detective.");
        assert!(in_book(&book, &cara[0]));

    }
}
