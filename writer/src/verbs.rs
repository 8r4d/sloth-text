//! Stronger verbs for an adverb: "walked slowly" → ambled, trudged,
//! shuffled. No AI. Three places to look, in order:
//!
//! 1. Yours: `stronger-verbs.txt` in Writer's data folder, a line a pair
//!    (`walk slowly = amble, trudge`), to edit by hand or in the Stronger
//!    Verbs window. `= -` leaves a pair alone: no suggestions, and the
//!    adverb isn't marked.
//! 2. Looked up: `stronger-verbs-looked-up.txt` beside it, what Datamuse
//!    (online, if it's switched on) said, kept so it's asked once. Nothing
//!    there is yours until you keep it: choosing one of its words in the
//!    text keeps the pair, or Keep in the window.
//! 3. Built in: data/stronger-verbs.txt, made from Open English WordNet
//!    (scripts/make-stronger-verbs.py), with the verbs' irregular forms
//!    and a list of verbs.
//!
//! Verbs are kept in their base form (walk); the text's "walked" is found
//! as walk, and the suggestions are put in its tense (ambled).

use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::{Duration, Instant, SystemTime};

/// Your own file's name, in Writer's data folder.
pub const YOURS: &str = "stronger-verbs.txt";
/// What's been looked up online, beside it.
pub const LOOKED_UP: &str = "stronger-verbs-looked-up.txt";

/// What a new file of yours starts with.
const YOURS_HEADER: &str = "# Your stronger verbs, for Sloth Writer's Style marks (adverbs).\n\
# A line a pair: the verb (as in \"to walk\"), the adverb, then the verbs to\n\
# suggest, commas between:\n\
#     walk slowly = amble, trudge, shuffle\n\
# \"= -\" leaves a pair alone (not marked, no suggestions):\n\
#     smile slightly = -\n\
# Yours come before the ones looked up and the ones built in.\n";

const LOOKED_UP_HEADER: &str = "# Stronger verbs looked up online (Datamuse), kept so each pair is asked\n\
# once. A pair with nothing after = had no answer. Keep the ones you like\n\
# (Stronger Verbs window, or choose one in the text): they move to\n\
# stronger-verbs.txt. This file can be deleted at any time.\n";

/// Where a suggestion came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Yours,
    LookedUp,
    BuiltIn,
}

impl Source {
    pub fn name(self) -> &'static str {
        match self {
            Source::Yours => "yours",
            Source::LookedUp => "looked up",
            Source::BuiltIn => "WordNet",
        }
    }
}

/// A verb and an adverb, and what to say instead.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub verb: String,
    pub adverb: String,
    /// Empty: leave it alone (yours) or nothing found (looked up).
    pub options: Vec<String>,
}

impl Entry {
    pub fn key(&self) -> String {
        format!("{} {}", self.verb, self.adverb)
    }
}

/// A line of one of the files: kept as it was, so editing a pair in the
/// app leaves the rest of the file (and its comments) alone.
#[derive(Clone, Debug, PartialEq)]
enum Line {
    Other(String),
    Pair(Entry),
}

/// "walk slowly = amble, trudge" (or "= -").
fn parse_line(line: &str) -> Option<Entry> {
    let line = line.trim();
    if line.starts_with('#') {
        return None;
    }
    let (pair, options) = line.split_once('=')?;
    let mut words = pair.split_whitespace();
    let (verb, adverb) = (words.next()?.to_lowercase(), words.next()?.to_lowercase());
    if words.next().is_some() {
        return None;
    }
    let options = options.trim();
    let options = if options == "-" {
        Vec::new()
    } else {
        options.split(',').map(|o| o.trim().to_lowercase()).filter(|o| !o.is_empty()).collect()
    };
    Some(Entry { verb, adverb, options })
}

fn write_line(e: &Entry, yours: bool) -> String {
    if e.options.is_empty() {
        format!("{} {} = {}", e.verb, e.adverb, if yours { "-" } else { "" }).trim_end().to_owned()
    } else {
        format!("{} {} = {}", e.verb, e.adverb, e.options.join(", "))
    }
}

/// One of the two files of pairs: yours, or what's been looked up.
#[derive(Clone, Debug, Default)]
pub struct List {
    path: Option<PathBuf>,
    lines: Vec<Line>,
    /// When the file was last read or written, to read it again after it's
    /// edited elsewhere.
    modified: Option<SystemTime>,
    yours: bool,
}

impl List {
    fn load(path: Option<PathBuf>, yours: bool) -> Self {
        let mut list = List { path, lines: Vec::new(), modified: None, yours };
        list.read();
        list
    }

    fn read(&mut self) {
        let Some(path) = &self.path else { return };
        let text = std::fs::read_to_string(path).unwrap_or_default();
        self.lines = text.lines().map(|l| parse_line(l).map_or_else(|| Line::Other(l.to_owned()), Line::Pair)).collect();
        self.modified = modified(path);
    }

    /// Read it again if it changed on disk. Returns whether it did.
    fn refresh(&mut self) -> bool {
        let Some(path) = &self.path else { return false };
        let now = modified(path);
        if now != self.modified {
            self.read();
            return true;
        }
        false
    }

    fn save(&mut self) {
        let Some(path) = self.path.clone() else { return };
        let mut text = String::new();
        if self.lines.is_empty() || !self.lines.iter().any(|l| matches!(l, Line::Other(t) if t.starts_with('#'))) {
            text.push_str(if self.yours { YOURS_HEADER } else { LOOKED_UP_HEADER });
        }
        for line in &self.lines {
            match line {
                Line::Other(t) => text.push_str(t),
                Line::Pair(e) => text.push_str(&write_line(e, self.yours)),
            }
            text.push('\n');
        }
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if std::fs::write(&path, text).is_ok() {
            self.read();
        }
    }

    pub fn entries(&self) -> impl Iterator<Item = &Entry> {
        self.lines.iter().filter_map(|l| match l {
            Line::Pair(e) => Some(e),
            Line::Other(_) => None,
        })
    }

    pub fn len(&self) -> usize {
        self.entries().count()
    }

    pub fn get(&self, verb: &str, adverb: &str) -> Option<&Entry> {
        // The last line for a pair wins, as if it were written over the first.
        self.entries().filter(|e| e.verb == verb && e.adverb == adverb).last()
    }

    /// Put in a pair, or change it where it is.
    fn set(&mut self, entry: Entry) {
        let mut done = false;
        self.lines.retain_mut(|l| match l {
            Line::Pair(e) if e.verb == entry.verb && e.adverb == entry.adverb => {
                if done {
                    return false;
                }
                *e = entry.clone();
                done = true;
                true
            }
            _ => true,
        });
        if !done {
            self.lines.push(Line::Pair(entry));
        }
        self.save();
    }

    fn remove(&mut self, verb: &str, adverb: &str) {
        self.lines.retain(|l| !matches!(l, Line::Pair(e) if e.verb == verb && e.adverb == adverb));
        self.save();
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }
}

fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

// ----- built in ----------------------------------------------------------------

struct BuiltIn {
    pairs: HashMap<(String, String), Vec<String>>,
    /// A verb's irregular forms, by kind.
    forms: HashMap<String, Forms>,
    /// An irregular form's verb and kind: ran → (run, Past).
    irregular: HashMap<String, (String, Form)>,
    verbs: HashSet<String>,
}

#[derive(Clone, Debug, Default)]
struct Forms {
    past: Option<String>,
    participle: Option<String>,
    ing: Option<String>,
    s: Option<String>,
}

static BUILT_IN: LazyLock<BuiltIn> = LazyLock::new(|| built_in(include_str!("../data/stronger-verbs.txt")));

fn built_in(text: &str) -> BuiltIn {
    let mut pairs = HashMap::new();
    let mut forms: HashMap<String, Forms> = HashMap::new();
    let mut verbs = HashSet::new();
    for line in text.lines() {
        if let Some(list) = line.strip_prefix("verbs: ") {
            verbs.extend(list.split_whitespace().map(str::to_owned));
        } else if let Some((verb, list)) = line.split_once(" : ") {
            let verb = verb.trim();
            let all: Vec<&str> = list.split(',').map(str::trim).collect();
            let mut f = Forms::default();
            let (ing, rest): (Vec<&str>, Vec<&str>) = all.iter().partition(|w| w.ends_with("ing"));
            f.ing = ing.first().map(|w| w.to_string());
            let (s, rest): (Vec<&str>, Vec<&str>) = rest.iter().partition(|w| **w == format!("{verb}s") || **w == format!("{verb}es") || verb == "be" && **w == "is" || verb == "have" && **w == "has");
            f.s = s.first().map(|w| w.to_string());
            // Of two, the one like "taken" or "gone" is the participle.
            let looks_participle = |w: &str| w.ends_with('n') || w.ends_with("ne") || w.ends_with("um");
            match rest.as_slice() {
                [] => {}
                [one] => f.past = Some(one.to_string()),
                many => {
                    f.past = many.iter().find(|w| !looks_participle(w)).or(many.first()).map(|w| w.to_string());
                    f.participle = many.iter().find(|w| Some(w.to_string()) != f.past).map(|w| w.to_string());
                }
            }
            forms.insert(verb.to_owned(), f);
        } else if let Some(e) = parse_line(line) {
            pairs.insert((e.verb, e.adverb), e.options);
        }
    }
    let mut irregular = HashMap::new();
    for (verb, f) in &forms {
        for (w, form) in [(&f.past, Form::Past), (&f.participle, Form::Past), (&f.ing, Form::Ing), (&f.s, Form::S)] {
            if let Some(w) = w {
                irregular.entry(w.clone()).or_insert((verb.clone(), form));
            }
        }
    }
    for (verb, _) in pairs.keys() {
        verbs.insert(verb.clone());
    }
    BuiltIn { pairs, forms, irregular, verbs }
}

/// How many pairs come built in.
pub fn built_in_count() -> usize {
    BUILT_IN.pairs.len()
}

/// The built-in suggestions for a pair.
pub fn built_in_for(verb: &str, adverb: &str) -> Option<&'static [String]> {
    BUILT_IN.pairs.get(&(verb.to_owned(), adverb.to_owned())).map(Vec::as_slice)
}

// ----- the verb's forms -----------------------------------------------------------

/// Which form of a verb a word is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    Base,
    Past,
    Ing,
    S,
}

fn is_vowel(c: char) -> bool {
    matches!(c, 'a' | 'e' | 'i' | 'o' | 'u')
}

/// Ends in consonant, vowel, consonant, as plod or stop: the last is
/// doubled (plodded) in one-syllable verbs.
fn doubles(verb: &str) -> bool {
    let c: Vec<char> = verb.chars().collect();
    let n = c.len();
    n >= 3
        && !is_vowel(c[n - 1])
        && !matches!(c[n - 1], 'w' | 'x' | 'y')
        && is_vowel(c[n - 2])
        && !is_vowel(c[n - 3])
        && c.iter().filter(|c| is_vowel(**c)).count() == 1
}

/// The forms a word might be, of the verbs it might be: walked is
/// (walk, Past); smiled (smile, Past), not smil.
fn lemmas(word: &str, known: &dyn Fn(&str) -> bool) -> Vec<(String, Form)> {
    let mut out = Vec::new();
    if let Some((verb, form)) = BUILT_IN.irregular.get(word) {
        out.push((verb.clone(), *form));
    }
    if known(word) {
        out.push((word.to_owned(), Form::Base));
    }
    let mut try_stem = |stem: String, form: Form| {
        if stem.len() >= 2 && known(&stem) && !out.iter().any(|(v, _)| *v == stem) {
            out.push((stem, form));
        }
    };
    let undouble = |s: &str| -> Option<String> {
        let c: Vec<char> = s.chars().collect();
        (c.len() >= 3 && c[c.len() - 1] == c[c.len() - 2] && !is_vowel(c[c.len() - 1])).then(|| c[..c.len() - 1].iter().collect())
    };
    if let Some(s) = word.strip_suffix("ied") {
        try_stem(format!("{s}y"), Form::Past);
    }
    if let Some(s) = word.strip_suffix("ed") {
        try_stem(format!("{s}e"), Form::Past);
        try_stem(s.to_owned(), Form::Past);
        if let Some(u) = undouble(s) {
            try_stem(u, Form::Past);
        }
    }
    if let Some(s) = word.strip_suffix("ying") {
        try_stem(format!("{s}ie"), Form::Ing);
    }
    if let Some(s) = word.strip_suffix("ing") {
        try_stem(s.to_owned(), Form::Ing);
        try_stem(format!("{s}e"), Form::Ing);
        if let Some(u) = undouble(s) {
            try_stem(u, Form::Ing);
        }
    }
    if let Some(s) = word.strip_suffix("ies") {
        try_stem(format!("{s}y"), Form::S);
    }
    if let Some(s) = word.strip_suffix("es") {
        try_stem(s.to_owned(), Form::S);
    }
    if let Some(s) = word.strip_suffix('s') {
        try_stem(s.to_owned(), Form::S);
    }
    out
}

/// A verb in a form: (amble, Past) is ambled.
pub fn inflect(verb: &str, form: Form) -> String {
    let irregular = BUILT_IN.forms.get(verb);
    let c: Vec<char> = verb.chars().collect();
    let last = c.last().copied().unwrap_or(' ');
    let before = if c.len() >= 2 { c[c.len() - 2] } else { ' ' };
    match form {
        Form::Base => verb.to_owned(),
        Form::Past => {
            if let Some(p) = irregular.and_then(|f| f.past.clone()) {
                p
            } else if last == 'e' {
                format!("{verb}d")
            } else if last == 'y' && !is_vowel(before) {
                format!("{}ied", &verb[..verb.len() - 1])
            } else if doubles(verb) {
                format!("{verb}{last}ed")
            } else {
                format!("{verb}ed")
            }
        }
        Form::Ing => {
            if let Some(p) = irregular.and_then(|f| f.ing.clone()) {
                p
            } else if let Some(stem) = verb.strip_suffix("ie") {
                format!("{stem}ying")
            } else if last == 'e' && !matches!(before, 'e' | 'y' | 'o') {
                format!("{}ing", &verb[..verb.len() - 1])
            } else if doubles(verb) {
                format!("{verb}{last}ing")
            } else {
                format!("{verb}ing")
            }
        }
        Form::S => {
            if let Some(p) = irregular.and_then(|f| f.s.clone()) {
                p
            } else if verb.ends_with('s') || verb.ends_with('x') || verb.ends_with('z') || verb.ends_with("ch") || verb.ends_with("sh") {
                format!("{verb}es")
            } else if last == 'y' && !is_vowel(before) {
                format!("{}ies", &verb[..verb.len() - 1])
            } else {
                format!("{verb}s")
            }
        }
    }
}

fn capitalised(word: &str, like: &str) -> String {
    if like.chars().next().is_some_and(char::is_uppercase) {
        let mut c = word.chars();
        c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
    } else {
        word.to_owned()
    }
}

// ----- in the text ------------------------------------------------------------------

/// Suggestions for an adverb in the text, ready to put in.
#[derive(Clone, Debug, PartialEq)]
pub struct Suggestion {
    /// The adverb, and its verb (with any words between: "closed the
    /// door quietly").
    pub range: Range<usize>,
    pub verb: String,
    pub adverb: String,
    /// The verbs, as listed (amble).
    pub words: Vec<String>,
    /// Each in the text's form, with what came between: what replaces
    /// `range` ("ambled", "eased the door").
    pub replacements: Vec<String>,
    pub source: Source,
}

impl Suggestion {
    pub fn key(&self) -> String {
        format!("{} {}", self.verb, self.adverb)
    }
}

/// What's known about an adverb in the text.
#[derive(Clone, Debug, PartialEq)]
pub enum Advice {
    Suggest(Suggestion),
    /// Yours says leave it alone.
    LeaveAlone,
    /// Nothing known: worth looking up, for this verb.
    Unknown { verb: String, adverb: String },
    Nothing,
}

/// A word near the adverb: where, and as written.
struct Near<'a> {
    range: Range<usize>,
    text: &'a str,
}

/// The words before (nearest first) and after an adverb, within its
/// clause: not past punctuation or a quotation mark.
fn neighbours<'t>(text: &'t str, adverb: &Range<usize>) -> (Vec<Near<'t>>, Vec<Near<'t>>) {
    let stops = |c: char| matches!(c, '.' | ',' | ';' | ':' | '!' | '?' | '"' | '\u{201c}' | '\u{201d}' | '(' | ')' | '\u{2014}' | '\u{2013}' | '\n');
    let words = |s: &'t str, offset: usize| -> Vec<Near<'t>> {
        let mut out = Vec::new();
        let mut start = None;
        for (i, c) in s.char_indices().chain(std::iter::once((s.len(), ' '))) {
            let wordy = c.is_alphabetic() || c == '\'' || c == '\u{2019}';
            match (wordy, start) {
                (true, None) => start = Some(i),
                (false, Some(st)) => {
                    out.push(Near { range: offset + st..offset + i, text: &s[st..i] });
                    start = None;
                }
                _ => {}
            }
        }
        out
    };
    let before_start = text[..adverb.start].rfind(stops).map_or(0, |i| i + text[i..].chars().next().map_or(1, char::len_utf8));
    let after_end = text[adverb.end..].find(stops).map_or(text.len(), |i| adverb.end + i);
    let mut before = words(&text[before_start..adverb.start], before_start);
    before.reverse();
    let after = words(&text[adverb.end..after_end], adverb.end);
    (before, after)
}

/// Your pairs, the ones looked up and the built-in ones together.
#[derive(Debug, Default)]
pub struct Store {
    pub yours: List,
    pub looked_up: List,
    /// Goes up with each change, for what's worked out from these to know
    /// to work it out again.
    pub generation: u64,
    checked: Option<Instant>,
}

impl Store {
    /// The files in `dir` (Writer's data folder); `None` keeps nothing on
    /// disk (in tests).
    pub fn load(dir: Option<&Path>) -> Self {
        Store {
            yours: List::load(dir.map(|d| d.join(YOURS)), true),
            looked_up: List::load(dir.map(|d| d.join(LOOKED_UP)), false),
            generation: 0,
            checked: None,
        }
    }

    /// Read the files again if they've changed (they can be edited by
    /// hand), at most every two seconds.
    pub fn refresh(&mut self) {
        if self.checked.is_some_and(|t| t.elapsed() < Duration::from_secs(2)) {
            return;
        }
        self.checked = Some(Instant::now());
        if self.yours.refresh() | self.looked_up.refresh() {
            self.generation += 1;
        }
    }

    /// Whether a word is a verb (in its base form) that's known.
    pub fn known_verb(&self, word: &str) -> bool {
        BUILT_IN.verbs.contains(word) || self.yours.entries().any(|e| e.verb == word) || self.looked_up.entries().any(|e| e.verb == word)
    }

    /// What to suggest for a pair, and from where. `Some` with no words:
    /// leave it alone (yours), or nothing was found (looked up).
    pub fn find(&self, verb: &str, adverb: &str) -> Option<(Vec<String>, Source)> {
        if let Some(e) = self.yours.get(verb, adverb) {
            return Some((e.options.clone(), Source::Yours));
        }
        if let Some(e) = self.looked_up.get(verb, adverb) {
            return Some((e.options.clone(), Source::LookedUp));
        }
        built_in_for(verb, adverb).map(|o| (o.to_vec(), Source::BuiltIn))
    }

    /// What's known about the adverb at `adverb` in `text`: the verb beside
    /// it (just before or after, or a couple of words before: "closed the
    /// door quietly"), and what to say instead.
    pub fn advise(&self, text: &str, adverb: Range<usize>) -> Advice {
        let Some(adverb_text) = text.get(adverb.clone()) else { return Advice::Nothing };
        let a = adverb_text.to_lowercase();
        let (before, after) = neighbours(text, &adverb);
        // Nearest first: just before, just after, then further before.
        let mut tries: Vec<(&Near, bool)> = Vec::new();
        tries.extend(before.first().map(|n| (n, true)));
        tries.extend(after.first().map(|n| (n, false)));
        tries.extend(before.iter().skip(1).take(2).map(|n| (n, true)));
        let known = |w: &str| self.known_verb(w);
        let mut unknown = None;
        for (near, is_before) in tries {
            let word = near.text.to_lowercase().replace('\u{2019}', "'");
            for (verb, form) in lemmas(&word, &known) {
                match self.find(&verb, &a) {
                    Some((options, source)) if !options.is_empty() => {
                        let (range, between) = if is_before {
                            (near.range.start..adverb.end, text[near.range.end..adverb.start].trim_end())
                        } else {
                            (adverb.start..near.range.end, "")
                        };
                        let like = if is_before { near.text } else { adverb_text };
                        let replacements = options.iter().map(|o| format!("{}{between}", capitalised(&inflect(o, form), like))).collect();
                        return Advice::Suggest(Suggestion { range, verb, adverb: a, words: options, replacements, source });
                    }
                    Some((_, Source::Yours)) => return Advice::LeaveAlone,
                    Some(_) => {}
                    None => {
                        if unknown.is_none() && BUILT_IN.verbs.contains(&verb) {
                            unknown = Some(verb);
                        }
                    }
                }
            }
        }
        match unknown {
            Some(verb) => Advice::Unknown { verb, adverb: a },
            None => Advice::Nothing,
        }
    }

    /// Your own pair, written to your file.
    pub fn set_yours(&mut self, verb: &str, adverb: &str, options: Vec<String>) {
        let e = Entry { verb: verb.trim().to_lowercase(), adverb: adverb.trim().to_lowercase(), options };
        if e.verb.is_empty() || e.adverb.is_empty() {
            return;
        }
        self.yours.set(e);
        self.generation += 1;
    }

    pub fn remove_yours(&mut self, verb: &str, adverb: &str) {
        self.yours.remove(verb, adverb);
        self.generation += 1;
    }

    pub fn remove_looked_up(&mut self, verb: &str, adverb: &str) {
        self.looked_up.remove(verb, adverb);
        self.generation += 1;
    }

    /// What Datamuse said (even if nothing), kept.
    pub fn add_looked_up(&mut self, verb: &str, adverb: &str, options: Vec<String>) {
        self.looked_up.set(Entry { verb: verb.to_owned(), adverb: adverb.to_owned(), options });
        self.generation += 1;
    }

    /// A looked-up pair made yours (`first`, the one chosen, put first),
    /// and taken out of what's looked up.
    pub fn keep(&mut self, verb: &str, adverb: &str, first: Option<&str>) {
        let Some(e) = self.looked_up.get(verb, adverb).cloned() else { return };
        let mut options = e.options;
        if let Some(f) = first
            && let Some(i) = options.iter().position(|o| o == f)
        {
            let w = options.remove(i);
            options.insert(0, w);
        }
        if options.is_empty() {
            return;
        }
        self.yours.set(Entry { verb: e.verb, adverb: e.adverb, options });
        self.looked_up.remove(verb, adverb);
        self.generation += 1;
    }
}

// ----- online --------------------------------------------------------------------

/// Ask Datamuse for verbs meaning `verb adverb`: only those two words are
/// sent. Its answers are kept if they're verbs (in their base form), not
/// the verb itself, and in its first tier (see `TIER`), up to six.
pub fn look_up(verb: &str, adverb: &str) -> Result<Vec<String>, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(8))).build().into();
    let words: Vec<serde_json::Value> = agent
        .get("https://api.datamuse.com/words")
        .query("ml", format!("{verb} {adverb}"))
        .query("md", "p")
        .query("max", "40")
        .call()
        .map_err(|e| e.to_string())?
        .body_mut()
        .read_json()
        .map_err(|e| e.to_string())?;
    Ok(datamuse_verbs(verb, &words))
}

/// Datamuse's scores come in tiers, the best matches about 100,000 above
/// the rest ("smile sheepishly": grin and smirk, then ram and bleat).
/// Answers this far below the best are left out.
const TIER: i64 = 50_000;

fn datamuse_verbs(verb: &str, words: &[serde_json::Value]) -> Vec<String> {
    let known = |w: &str| BUILT_IN.verbs.contains(w);
    let mut out: Vec<String> = Vec::new();
    let mut best = None;
    for w in words {
        let Some(word) = w.get("word").and_then(|w| w.as_str()) else { continue };
        let score = w.get("score").and_then(|s| s.as_i64()).unwrap_or(0);
        if best.is_some_and(|b: i64| score < b - TIER) {
            break;
        }
        let is_verb = w.get("tags").and_then(|t| t.as_array()).is_some_and(|t| t.iter().any(|t| t == "v"));
        if !is_verb || !word.chars().all(|c| c.is_ascii_lowercase()) || word.ends_with("ly") {
            continue;
        }
        // Its base form, if it's a known verb: "murmured" is murmur.
        let Some((base, _)) = lemmas(word, &known).into_iter().next() else { continue };
        best.get_or_insert(score);
        if base != verb && !out.contains(&base) && BUILT_IN.irregular.get(&base).is_none_or(|(v, _)| v != verb) {
            out.push(base);
        }
        if out.len() == 6 {
            break;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> Store {
        Store::load(None)
    }

    fn suggest(s: &Store, text: &str, adverb: &str) -> Option<Suggestion> {
        let at = text.find(adverb).unwrap();
        match s.advise(text, at..at + adverb.len()) {
            Advice::Suggest(x) => Some(x),
            _ => None,
        }
    }

    #[test]
    fn the_built_in_list_is_read() {
        assert!(built_in_count() > 2000, "{}", built_in_count());
        let walk = built_in_for("walk", "wearily").unwrap();
        assert!(walk.iter().any(|w| w == "trudge"), "{walk:?}");
        assert!(BUILT_IN.verbs.contains("amble"));
        assert_eq!(BUILT_IN.forms["take"].past.as_deref(), Some("took"));
        assert_eq!(BUILT_IN.forms["go"].past.as_deref(), Some("went"));
    }

    #[test]
    fn verbs_in_any_form_and_back() {
        let known = |w: &str| BUILT_IN.verbs.contains(w);
        for (word, verb, form) in [
            ("walked", "walk", Form::Past),
            ("smiled", "smile", Form::Past),
            ("plodded", "plod", Form::Past),
            ("ran", "run", Form::Past),
            ("said", "say", Form::Past),
            ("carried", "carry", Form::Past),
            ("walking", "walk", Form::Ing),
            ("smiling", "smile", Form::Ing),
            ("walks", "walk", Form::S),
            ("walk", "walk", Form::Base),
        ] {
            assert_eq!(lemmas(word, &known).first(), Some(&(verb.to_owned(), form)), "{word}");
        }
        for (verb, form, want) in [
            ("amble", Form::Past, "ambled"),
            ("plod", Form::Past, "plodded"),
            ("trudge", Form::Ing, "trudging"),
            ("stop", Form::Ing, "stopping"),
            ("hurry", Form::Past, "hurried"),
            ("hurry", Form::S, "hurries"),
            ("whisper", Form::Past, "whispered"),
            ("slink", Form::Past, "slunk"),
            ("lie", Form::Ing, "lying"),
            ("dash", Form::S, "dashes"),
            ("stroll", Form::Past, "strolled"),
        ] {
            assert_eq!(inflect(verb, form), want, "{verb} {form:?}");
        }
    }

    #[test]
    fn suggestions_in_the_texts_form_with_what_comes_between() {
        let s = store();
        let x = suggest(&s, "She walked wearily home.", "wearily").unwrap();
        assert_eq!((x.verb.as_str(), x.adverb.as_str(), x.source), ("walk", "wearily", Source::BuiltIn));
        assert!(x.replacements.contains(&"trudged".to_owned()), "{:?}", x.replacements);
        assert_eq!(&"She walked wearily home."[x.range.clone()], "walked wearily");
        // The adverb first.
        let x = suggest(&s, "He quickly ran away.", "quickly").unwrap();
        assert_eq!(&"He quickly ran away."[x.range.clone()], "quickly ran");
        assert!(x.replacements.contains(&"dashed".to_owned()), "{:?}", x.replacements);
        // A couple of words between: they stay.
        let t = "She closed the door loudly.";
        let x = suggest(&s, t, "loudly").unwrap();
        assert_eq!(&t[x.range.clone()], "closed the door loudly");
        assert_eq!(x.replacements[0], "slammed the door");
        // Capitals kept.
        let t = "Walking slowly, she thought.";
        let x = suggest(&s, t, "slowly").unwrap();
        assert!(x.replacements.iter().all(|r| r.starts_with(char::is_uppercase)), "{:?}", x.replacements);
        // Not across punctuation.
        assert_eq!(suggest(&s, "She walked, wearily, home.", "wearily"), None);
    }

    #[test]
    fn yours_come_first_and_can_leave_a_pair_alone() {
        let mut s = store();
        s.set_yours("walk", "wearily", vec!["drag".into(), "slog".into()]);
        let x = suggest(&s, "She walked wearily home.", "wearily").unwrap();
        assert_eq!((x.replacements.clone(), x.source), (vec!["dragged".to_owned(), "slogged".to_owned()], Source::Yours));
        s.set_yours("smile", "slightly", Vec::new());
        assert_eq!(s.advise("He smiled slightly.", 10..18), Advice::LeaveAlone);
        s.remove_yours("walk", "wearily");
        assert_eq!(suggest(&s, "She walked wearily home.", "wearily").unwrap().source, Source::BuiltIn);
    }

    #[test]
    fn unknown_pairs_are_for_looking_up_then_kept() {
        let mut s = store();
        let t = "She smiled sheepishly.";
        assert_eq!(s.advise(t, 11..21), Advice::Unknown { verb: "smile".into(), adverb: "sheepishly".into() });
        s.add_looked_up("smile", "sheepishly", vec!["grin".into(), "simper".into()]);
        let x = suggest(&s, t, "sheepishly").unwrap();
        assert_eq!((x.replacements.clone(), x.source), (vec!["grinned".to_owned(), "simpered".to_owned()], Source::LookedUp));
        // Choosing simper keeps it, simper first.
        s.keep("smile", "sheepishly", Some("simper"));
        assert_eq!(s.yours.get("smile", "sheepishly").unwrap().options, ["simper", "grin"]);
        assert!(s.looked_up.get("smile", "sheepishly").is_none());
        // Nothing found is kept too, so it isn't asked again.
        s.add_looked_up("blink", "sheepishly", Vec::new());
        assert_eq!(s.advise("He blinked sheepishly.", 11..21), Advice::Nothing);
    }

    #[test]
    fn files_keep_their_comments_and_are_read_again_when_edited() {
        let dir = std::env::temp_dir().join(format!("sloth-verbs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(YOURS), "# mine\nwalk slowly = amble\n\n# more\nsmile slightly = -\n").unwrap();
        let mut s = Store::load(Some(&dir));
        assert_eq!(s.yours.len(), 2);
        assert_eq!(s.find("smile", "slightly"), Some((Vec::new(), Source::Yours)));
        s.set_yours("walk", "slowly", vec!["amble".into(), "stroll".into()]);
        s.set_yours("look", "angrily", vec!["glare".into()]);
        let text = std::fs::read_to_string(dir.join(YOURS)).unwrap();
        assert_eq!(text, "# mine\nwalk slowly = amble, stroll\n\n# more\nsmile slightly = -\nlook angrily = glare\n");
        s.add_looked_up("smile", "sheepishly", Vec::new());
        assert!(std::fs::read_to_string(dir.join(LOOKED_UP)).unwrap().contains("\nsmile sheepishly =\n"));
        // Edited by hand.
        std::thread::sleep(Duration::from_millis(20));
        std::fs::write(dir.join(YOURS), "walk slowly = mosey\n").unwrap();
        s.checked = None;
        let g = s.generation;
        s.refresh();
        // Some file systems keep whole seconds: refresh reads it again if the time moved.
        if s.generation != g {
            assert_eq!(s.find("walk", "slowly").unwrap().0, ["mosey"]);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Online: run with --ignored.
    #[test]
    #[ignore]
    fn looks_up_online() {
        let found = look_up("smile", "sheepishly").unwrap();
        eprintln!("smile sheepishly: {found:?}");
        let found = look_up("walk", "slowly").unwrap();
        eprintln!("walk slowly: {found:?}");
        assert!(!found.is_empty());
    }

    #[test]
    fn datamuses_answers_are_its_verbs_in_their_base_form() {
        let json: Vec<serde_json::Value> = serde_json::from_str(
            r#"[{"word":"murmured","score":10108847,"tags":["v"]},{"word":"mumbled","score":10107000,"tags":["v"]},{"word":"cool","tags":["adj"]},{"word":"said","score":10100000,"tags":["v"]},{"word":"murmur","score":10100000,"tags":["v","n"]},{"word":"in a whisper","tags":["v"]},{"word":"bleat","score":10003682,"tags":["v"]}]"#,
        )
        .unwrap();
        assert_eq!(datamuse_verbs("say", &json), ["murmur", "mumble"], "not bleat, a tier down");
    }
}
