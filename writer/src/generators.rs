//! Generators: names and places made up from letters, as a spark rather
//! than a finished name. You take the bits you like.
//!
//! Two kinds, from Brad's old web tools (8r4d.com/tools):
//!
//! - **Names**: a first name of 3 to 10 letters and a last name of 7 to 12,
//!   consonant and vowel in turn, from weighted letters (lots of s, t, l,
//!   m and n; lots of e).
//! - **Places**: one to four words of 3 to 16 letters each, mostly in turn
//!   but one letter in six the other sort, from clumpier letters (b, n, y).
//!
//! The letters come either from those pools (**Classic**) or from the names
//! already in the project and the Lore (**Your world**): a chain that knows
//! which letter tends to follow each pair, so what comes out sounds like
//! the same place. The **Wild** knob is how often the pattern breaks: a
//! Classic letter of the other sort, or in Your world a Classic letter in
//! place of the chain's.
//!
//! A word can be **held**: rolling again keeps it and makes the rest anew.
//! Nothing is made that's already a name in the project (or the Lore).

use std::collections::{HashMap, HashSet};

/// Names or places: their letters and shape.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Kind {
    #[default]
    Names,
    Places,
}

impl Kind {
    pub const ALL: [Kind; 2] = [Kind::Names, Kind::Places];

    pub fn title(self) -> &'static str {
        match self {
            Kind::Names => "Names",
            Kind::Places => "Places",
        }
    }

    fn consonants(self) -> &'static [u8] {
        match self {
            Kind::Names => b"bbbcddddfgggghhjkkkllllllmmmmmmnnnpppqrrrrssssssssttttttttvwxyz",
            Kind::Places => b"bbbbbbbbbbbcccdddfffggghhjkkkllllmmmmmmnnnnnnnnppppqrrsssssstttttvvwwxzz",
        }
    }

    fn vowels(self) -> &'static [u8] {
        match self {
            Kind::Names => b"aaaeeeeeeioooou",
            Kind::Places => b"aaeeeeiiiiioouuuuyyyyy",
        }
    }
}

/// Where the letters come from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Source {
    #[default]
    Classic,
    World,
}

/// The settings for one kind.
#[derive(Clone, Debug, PartialEq)]
pub struct Knobs {
    /// How many to make at a roll.
    pub count: usize,
    /// Letters in the first word, and in each after it (inclusive).
    pub first: (usize, usize),
    pub rest: (usize, usize),
    /// How many words (inclusive).
    pub words: (usize, usize),
    /// The first word starts with this.
    pub starts: String,
    /// One of the words has this in it.
    pub contains: String,
    /// How often the pattern breaks, from 0 to 1.
    pub wild: f32,
}

impl Knobs {
    /// As the old tools made them.
    pub fn classic(kind: Kind) -> Self {
        match kind {
            Kind::Names => Knobs { count: 10, first: (3, 10), rest: (7, 12), words: (2, 2), starts: String::new(), contains: String::new(), wild: 0.0 },
            Kind::Places => Knobs { count: 10, first: (3, 16), rest: (3, 16), words: (1, 4), starts: String::new(), contains: String::new(), wild: 1.0 / 6.0 },
        }
    }

    /// The letters for word `i`.
    fn length(&self, i: usize) -> (usize, usize) {
        let (a, b) = if i == 0 { self.first } else { self.rest };
        (a.max(1), b.max(a.max(1)))
    }
}

/// One made-up name or place: its words, and which are held.
#[derive(Clone, Debug, PartialEq)]
pub struct Made {
    pub words: Vec<String>,
    pub held: Vec<bool>,
}

impl Made {
    pub fn text(&self) -> String {
        self.words.join(" ")
    }
}

/// Which letter follows each pair, learned from names.
#[derive(Clone, Debug, Default)]
pub struct Chain {
    next: HashMap<(char, char), Vec<(char, u32)>>,
    /// The words it learned from, lowercase: never made again.
    known: HashSet<String>,
}

/// Start and end of a word, in the chain.
const START: char = '^';
const END: char = '$';

/// Short words in names and places that aren't the name: "The Harbour",
/// "Isle of Skye".
const SMALL: &[&str] = &["the", "of", "and", "a", "an", "in", "on", "at", "to", "by", "de", "la", "le", "el", "du", "van", "von", "mr", "mrs", "ms", "dr", "st", "old", "new"];

/// The words in a name worth learning from: letters only, lowercase.
pub fn name_words(name: &str) -> Vec<String> {
    name.split(|c: char| !c.is_alphabetic() && c != '\'')
        .map(|w| w.chars().filter(|c| c.is_alphabetic()).flat_map(char::to_lowercase).collect::<String>())
        .filter(|w| w.chars().count() >= 3 && !SMALL.contains(&w.as_str()))
        .collect()
}

impl Chain {
    /// Learn from these names (a word at a time).
    pub fn learn<'a>(names: impl IntoIterator<Item = &'a str>) -> Self {
        let mut chain = Chain::default();
        for name in names {
            for word in name_words(name) {
                if !chain.known.insert(word.clone()) {
                    continue;
                }
                let mut pair = (START, START);
                for c in word.chars().chain([END]) {
                    let list = chain.next.entry(pair).or_default();
                    match list.iter_mut().find(|(n, _)| *n == c) {
                        Some((_, count)) => *count += 1,
                        None => list.push((c, 1)),
                    }
                    pair = (pair.1, c);
                }
            }
        }
        chain
    }

    /// How many different words it learned from.
    pub fn words(&self) -> usize {
        self.known.len()
    }

    /// Enough to sound like anything.
    pub fn is_ready(&self) -> bool {
        self.words() >= READY
    }

    fn pick(&self, pair: (char, char), rng: &mut fastrand::Rng) -> Option<char> {
        let list = self.next.get(&pair)?;
        let total: u32 = list.iter().map(|(_, n)| n).sum();
        let mut at = rng.u32(0..total.max(1));
        for (c, n) in list {
            if at < *n {
                return Some(*c);
            }
            at -= n;
        }
        None
    }
}

/// Words a chain needs to learn from before it's offered.
pub const READY: usize = 5;

/// What a roll makes from.
pub struct Maker<'a> {
    pub kind: Kind,
    pub knobs: &'a Knobs,
    /// Your world's letters; Classic when `None`.
    pub chain: Option<&'a Chain>,
    /// Names already in use, lowercase (whole, and word by word).
    pub taken: &'a HashSet<String>,
}

/// Tries at a word before taking what comes.
const TRIES: usize = 200;

fn is_vowel(c: char) -> bool {
    matches!(c.to_ascii_lowercase(), 'a' | 'e' | 'i' | 'o' | 'u' | 'y')
}

fn capital(word: &str) -> String {
    let mut chars = word.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

impl Maker<'_> {
    /// A fresh one, at `knobs.count` of them a roll.
    pub fn make(&self, rng: &mut fastrand::Rng) -> Made {
        let (a, b) = self.knobs.words;
        let n = rng.usize(a.max(1)..=b.max(a.max(1)));
        let blank = Made { words: vec![String::new(); n], held: vec![false; n] };
        self.reroll(&blank, rng)
    }

    /// Again, keeping the held words.
    pub fn reroll(&self, made: &Made, rng: &mut fastrand::Rng) -> Made {
        // Nothing held: a fresh one (with its own number of words).
        if !made.held.contains(&true) && made.words.iter().any(|w| !w.is_empty()) {
            return self.make(rng);
        }
        let free: Vec<usize> = (0..made.words.len()).filter(|&i| !made.held[i]).collect();
        let contains = self.knobs.contains.trim().to_lowercase();
        // The word to put `contains` in, unless a held one has it already.
        let has = !contains.is_empty() && made.words.iter().zip(&made.held).any(|(w, &h)| h && w.to_lowercase().contains(&contains));
        let into = (!contains.is_empty() && !has && !free.is_empty()).then(|| free[rng.usize(0..free.len())]);
        let mut words = made.words.clone();
        for &i in &free {
            let starts = if i == 0 { self.knobs.starts.trim().to_lowercase() } else { String::new() };
            let inside = if into == Some(i) { contains.as_str() } else { "" };
            words[i] = capital(&self.word(i, &starts, inside, rng));
        }
        Made { words, held: made.held.clone() }
    }

    /// Word `i`: the right length, starting and containing what it should,
    /// and not one that's taken (if it can be helped).
    fn word(&self, i: usize, starts: &str, contains: &str, rng: &mut fastrand::Rng) -> String {
        let (min, max) = self.knobs.length(i);
        let min = min.max(starts.chars().count()).max(contains.chars().count());
        let max = max.max(min);
        let mut last = String::new();
        for _ in 0..TRIES {
            let word = match self.chain {
                Some(chain) => self.chain_word(chain, starts, min, max, rng),
                None => self.classic_word(starts, rng.usize(min..=max), rng),
            };
            let word = if contains.is_empty() || word.contains(contains) { word } else { splice(&word, contains, starts.chars().count(), rng) };
            if !self.taken.contains(&word) && self.chain.is_none_or(|c| !c.known.contains(&word)) {
                return word;
            }
            last = word;
        }
        last
    }

    /// A Classic letter: a vowel if `vowel` (or the other sort, as often as
    /// the Wild knob says).
    fn classic_letter(&self, vowel: bool, rng: &mut fastrand::Rng) -> char {
        let vowel = if rng.f32() < self.knobs.wild { !vowel } else { vowel };
        let pool = if vowel { self.kind.vowels() } else { self.kind.consonants() };
        pool[rng.usize(0..pool.len())] as char
    }

    /// The old tools' way: consonant first, then in turn by place (so a y
    /// drawn as a consonant in Names is followed by a vowel all the same).
    fn classic_word(&self, starts: &str, len: usize, rng: &mut fastrand::Rng) -> String {
        let mut word: String = starts.to_owned();
        let mut vowel = word.chars().last().is_some_and(|c| !is_vowel(c));
        while word.chars().count() < len {
            word.push(self.classic_letter(vowel, rng));
            vowel = !vowel;
        }
        word
    }

    /// From the chain, between `min` and `max` letters: where it hasn't
    /// a next letter (or the Wild knob says), a Classic one; where it would
    /// end too soon, on; at `max`, cut.
    fn chain_word(&self, chain: &Chain, starts: &str, min: usize, max: usize, rng: &mut fastrand::Rng) -> String {
        let mut word: String = starts.to_owned();
        let mut pair = (START, START);
        for c in word.chars() {
            pair = (pair.1, c);
        }
        while word.chars().count() < max {
            let wild = rng.f32() < self.knobs.wild;
            let c = match (!wild).then(|| chain.pick(pair, rng)).flatten() {
                Some(END) if word.chars().count() >= min => break,
                Some(c) if c != END => c,
                _ => self.classic_letter(word.chars().last().is_some_and(|c| !is_vowel(c)), rng),
            };
            word.push(c);
            pair = (pair.1, c);
        }
        word
    }
}

/// `word` with `bit` put in at a random place after its first `keep`
/// letters (over what was there, so the length stays near).
fn splice(word: &str, bit: &str, keep: usize, rng: &mut fastrand::Rng) -> String {
    let chars: Vec<char> = word.chars().collect();
    let keep = keep.min(chars.len());
    let bit_len = bit.chars().count();
    let mut out: String = chars[..keep].iter().collect();
    if chars.len() - keep <= bit_len {
        out.push_str(bit);
        return out;
    }
    let at = rng.usize(keep..=chars.len() - bit_len);
    out.extend(&chars[keep..at]);
    out.push_str(bit);
    out.extend(&chars[at + bit_len..]);
    out
}

/// Names in use, lowercase: each whole, and each of its words.
pub fn taken<'a>(names: impl IntoIterator<Item = &'a str>) -> HashSet<String> {
    let mut out = HashSet::new();
    for name in names {
        out.insert(name.trim().to_lowercase());
        out.extend(name_words(name));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn maker<'a>(kind: Kind, knobs: &'a Knobs, chain: Option<&'a Chain>, taken: &'a HashSet<String>) -> Maker<'a> {
        Maker { kind, knobs, chain, taken }
    }

    #[test]
    fn classic_names_are_consonant_then_vowel_in_turn() {
        let knobs = Knobs::classic(Kind::Names);
        let taken = HashSet::new();
        let m = maker(Kind::Names, &knobs, None, &taken);
        let mut rng = fastrand::Rng::with_seed(1);
        for _ in 0..200 {
            let made = m.make(&mut rng);
            assert_eq!(made.words.len(), 2);
            let (first, last) = (&made.words[0], &made.words[1]);
            assert!((3..=10).contains(&first.len()), "{first}");
            assert!((7..=12).contains(&last.len()), "{last}");
            for word in [first, last] {
                assert!(word.chars().next().unwrap().is_uppercase());
                for (i, c) in word.to_lowercase().chars().enumerate() {
                    // y is a consonant in Names' letters.
                    let vowel = "aeiou".contains(c);
                    assert_eq!(vowel, i % 2 == 1, "{word}");
                }
            }
        }
    }

    #[test]
    fn classic_places_break_the_pattern_about_one_letter_in_six() {
        let knobs = Knobs::classic(Kind::Places);
        let taken = HashSet::new();
        let m = maker(Kind::Places, &knobs, None, &taken);
        let mut rng = fastrand::Rng::with_seed(2);
        let (mut breaks, mut letters, mut counts) = (0, 0, [0; 5]);
        for _ in 0..2000 {
            let made = m.make(&mut rng);
            counts[made.words.len()] += 1;
            for word in &made.words {
                assert!((3..=16).contains(&word.len()), "{word}");
                // Against its place: consonant, vowel, consonant…
                for (i, c) in word.to_lowercase().chars().enumerate() {
                    letters += 1;
                    if is_vowel(c) != (i % 2 == 1) {
                        breaks += 1;
                    }
                }
            }
        }
        assert_eq!(counts[0], 0);
        assert!(counts[1..].iter().all(|&n| n > 300), "{counts:?}");
        let rate = breaks as f32 / letters as f32;
        assert!((0.12..0.22).contains(&rate), "{rate}");
    }

    #[test]
    fn starts_with_and_contains_are_kept_to() {
        let mut knobs = Knobs::classic(Kind::Places);
        knobs.starts = "Ka".into();
        knobs.contains = "dra".into();
        let taken = HashSet::new();
        let mut rng = fastrand::Rng::with_seed(3);
        let chain = Chain::learn(["Kandrel", "Mirrowen", "Ostravel", "Dunmere", "Calloway", "Brindlemoor"]);
        for chain in [None, Some(&chain)] {
            let m = maker(Kind::Places, &knobs, chain, &taken);
            for _ in 0..100 {
                let made = m.make(&mut rng);
                assert!(made.words[0].starts_with("Ka"), "{made:?}");
                assert!(made.words.iter().any(|w| w.to_lowercase().contains("dra")), "{made:?}");
            }
        }
    }

    #[test]
    fn held_words_stay_and_the_rest_change() {
        let knobs = Knobs::classic(Kind::Names);
        let taken = HashSet::new();
        let m = maker(Kind::Names, &knobs, None, &taken);
        let mut rng = fastrand::Rng::with_seed(4);
        let mut made = m.make(&mut rng);
        made.held[0] = true;
        let first = made.words[0].clone();
        let mut changed = 0;
        for _ in 0..20 {
            let next = m.reroll(&made, &mut rng);
            assert_eq!(next.words[0], first);
            assert!(next.held[0] && !next.held[1]);
            if next.words[1] != made.words[1] {
                changed += 1;
            }
        }
        assert!(changed > 15);
        // All held: nothing to change.
        made.held = vec![true, true];
        assert_eq!(m.reroll(&made, &mut rng), made);
    }

    #[test]
    fn your_world_sounds_like_its_names_but_isnt_one() {
        let names = ["Thorvald", "Thrain", "Torvik", "Harald", "Ragnhild", "Sigrun", "Halvard", "Torstein", "Bjorn Ironside", "Ingrid of the Fjords"];
        let chain = Chain::learn(names);
        assert!(chain.is_ready());
        assert!(chain.known.contains("ironside") && !chain.known.contains("the"));
        let taken = taken(names);
        let knobs = Knobs { wild: 0.0, ..Knobs::classic(Kind::Names) };
        let m = maker(Kind::Names, &knobs, Some(&chain), &taken);
        let mut rng = fastrand::Rng::with_seed(5);
        let mut pairs_seen = 0;
        let mut pairs = 0;
        for _ in 0..200 {
            for word in m.make(&mut rng).words {
                let lower = word.to_lowercase();
                assert!(!taken.contains(&lower), "{word} is taken");
                let chars: Vec<char> = lower.chars().collect();
                for w in chars.windows(2) {
                    pairs += 1;
                    if chain.next.keys().any(|&(a, b)| (a, b) == (w[0], w[1])) {
                        pairs_seen += 1;
                    }
                }
            }
        }
        // Most of its letter pairs are ones the names have.
        assert!(pairs_seen as f32 / pairs as f32 > 0.8, "{pairs_seen}/{pairs}");
    }

    #[test]
    fn a_chain_needs_a_few_names() {
        assert!(!Chain::learn(["Mara", "Tom"]).is_ready());
        assert_eq!(name_words("The Isle of Skye"), ["isle", "skye"]);
        assert_eq!(Chain::learn(["Mara", "mara", "MARA"]).words(), 1);
    }

    #[test]
    fn taken_names_are_left_alone() {
        // With only one word possible, it's made anyway (rather than nothing).
        let knobs = Knobs { first: (3, 3), starts: "bab".into(), words: (1, 1), ..Knobs::classic(Kind::Names) };
        let taken = taken(["Bab"]);
        let m = maker(Kind::Names, &knobs, None, &taken);
        let mut rng = fastrand::Rng::with_seed(6);
        assert_eq!(m.make(&mut rng).words, ["Bab"]);
        // With room, never.
        let knobs = Knobs { first: (3, 4), words: (1, 1), ..Knobs::classic(Kind::Names) };
        let taken: HashSet<String> = ["bab", "bob", "tes"].iter().map(|s| s.to_string()).collect();
        let m = maker(Kind::Names, &knobs, None, &taken);
        for _ in 0..300 {
            let w = m.make(&mut rng).words[0].to_lowercase();
            assert!(!taken.contains(&w));
        }
    }
}
