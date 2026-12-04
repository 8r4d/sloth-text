//! The Reckoner: a document of plain lines whose sums (dates, story days,
//! ages, journeys, money, word budgets) are worked out, each answer shown
//! beside its line (reckon_ui.rs). See RECKONER.md at the repo root.
//!
//! A line is one of:
//! - `name = expression`: worked out, and the name stands for it below
//!   (`the trial = Day 1 + 9 days`). Names can have spaces and
//!   apostrophes; the longest one that fits is read.
//! - `1 crown = 12 shillings`: a unit, here a made-up one. A unit never
//!   seen before (`shillings`) starts a family of its own; answers in it
//!   come in its largest whole units (`1 crown 4 shillings`).
//! - `Day 1 = 3 March 1887`: story days. `Day 10` is then a date, and
//!   every date answer says which story day it falls on.
//! - an expression alone: worked out (`Mara's age at the trial`).
//! - anything else (prose, headings, `<!-- notes -->`): no answer.
//!
//! Everything is pure: `reckon` takes the text and gives one answer (or
//! none) per line, worked out top to bottom.

use std::collections::BTreeMap;

use chrono::{Datelike, Months, NaiveDate, NaiveDateTime, NaiveTime, TimeDelta, Timelike};

/// One line's answer.
#[derive(Clone, Debug, PartialEq)]
pub struct Answer {
    pub text: String,
    /// Something couldn't be worked out: `text` is "?" and `hover` why.
    pub error: bool,
    /// More to know, on hovering: an error's reason, or a caveat.
    pub hover: Option<String>,
    /// A name given a new value here (from this line on, it's this).
    pub redefined: bool,
}

impl Answer {
    fn ok(text: String) -> Self {
        Self { text, error: false, hover: None, redefined: false }
    }

    fn error(why: String) -> Self {
        Self { text: "?".to_owned(), error: true, hover: Some(why), redefined: false }
    }
}

/// Each line's answer, for `text` split at `\n`.
pub fn reckon(text: &str) -> Vec<Option<Answer>> {
    let mut env = Env::new();
    let mut in_note = false;
    text.split('\n').map(|line| env.line(&prose_only(line, &mut in_note))).collect()
}

/// The line without `<!-- notes -->` (which can run over several lines),
/// `[[tag]]` brackets or a list's dash, with the symbols it can be typed
/// with (× ÷ − and curly apostrophes) made plain.
fn prose_only(line: &str, in_note: &mut bool) -> String {
    let mut out = String::new();
    let mut rest = line;
    loop {
        if *in_note {
            match rest.find("-->") {
                Some(end) => {
                    rest = &rest[end + 3..];
                    *in_note = false;
                }
                None => break,
            }
        } else {
            match rest.find("<!--") {
                Some(start) => {
                    out.push_str(&rest[..start]);
                    rest = &rest[start + 4..];
                    *in_note = true;
                }
                None => {
                    out.push_str(rest);
                    break;
                }
            }
        }
    }
    let out = out.replace("[[", "").replace("]]", "");
    let out = out.trim();
    let out = out.strip_prefix("- ").unwrap_or(out);
    out.chars()
        .map(|c| match c {
            '\u{d7}' => '*',
            '\u{f7}' => '/',
            '\u{2212}' | '\u{2013}' => '-',
            '\u{2019}' | '\u{2018}' => '\'',
            c => c,
        })
        .collect()
}

// ----- values ---------------------------------------------------------------

/// What a measured amount is a measure of.
#[derive(Clone, Debug, PartialEq)]
enum Dim {
    Length,
    Mass,
    Speed,
    Words,
    /// A family of made-up units (money, say), by its smallest unit.
    Count(String),
}

#[derive(Clone, Debug, PartialEq)]
enum Value {
    Number(f64),
    /// A fraction: 15% is 0.15.
    Percent(f64),
    /// An amount in its dimension's base unit (metres, kilograms, metres a
    /// second, words, a family's smallest unit), shown in `unit`.
    Qty { amount: f64, dim: Dim, unit: String },
    Date(NaiveDate),
    DateTime(NaiveDateTime),
    Time(NaiveTime),
    /// A length of time: calendar months (years are twelve) and seconds.
    Dur { months: i64, secs: f64 },
    /// Someone's age: years and months.
    Age { years: i64, months: i64 },
}

/// The average month, for a span in months that has to become seconds.
const MONTH_SECS: f64 = 30.436_875 * 86_400.0;

impl Value {
    fn dur(secs: f64) -> Self {
        Value::Dur { months: 0, secs }
    }
}

/// A unit: what it measures, and how many of the base unit one is.
#[derive(Clone, Debug)]
struct Unit {
    dim: Dim,
    factor: f64,
    /// As shown: "km" (never plural), or a word made plural as needed.
    name: String,
    short: bool,
}

/// Units of time, which make spans rather than amounts: months, or seconds.
fn time_unit(word: &str) -> Option<(i64, f64)> {
    Some(match word {
        "year" | "years" | "yr" | "yrs" => (12, 0.0),
        "month" | "months" => (1, 0.0),
        "fortnight" | "fortnights" => (0, 14.0 * 86_400.0),
        "week" | "weeks" | "wk" | "wks" => (0, 7.0 * 86_400.0),
        "day" | "days" | "d" => (0, 86_400.0),
        "hour" | "hours" | "h" | "hr" | "hrs" => (0, 3_600.0),
        "minute" | "minutes" | "min" | "mins" => (0, 60.0),
        "second" | "seconds" | "s" | "sec" | "secs" => (0, 1.0),
        _ => return None,
    })
}

/// The units Writer knows without being told.
fn built_in(word: &str) -> Option<Unit> {
    let (dim, factor, name, short) = match word {
        "m" | "metre" | "metres" | "meter" | "meters" => (Dim::Length, 1.0, "m", true),
        "km" | "kilometre" | "kilometres" | "kilometer" | "kilometers" => (Dim::Length, 1000.0, "km", true),
        "cm" => (Dim::Length, 0.01, "cm", true),
        "mi" | "mile" | "miles" => (Dim::Length, 1609.344, "mi", true),
        "yard" | "yards" | "yd" | "yds" => (Dim::Length, 0.9144, "yard", false),
        "foot" | "feet" | "ft" => (Dim::Length, 0.3048, "ft", true),
        "inch" | "inches" | "in." => (Dim::Length, 0.0254, "inch", false),
        "pace" | "paces" => (Dim::Length, 0.762, "pace", false),
        "league" | "leagues" => (Dim::Length, 4828.032, "league", false),
        "kg" | "kilogram" | "kilograms" | "kilo" | "kilos" => (Dim::Mass, 1.0, "kg", true),
        "g" | "gram" | "grams" => (Dim::Mass, 0.001, "g", true),
        "lb" | "lbs" | "pound" | "pounds" => (Dim::Mass, 0.453_592_37, "lb", true),
        "oz" | "ounce" | "ounces" => (Dim::Mass, 0.028_349_523_125, "oz", true),
        "stone" | "stones" | "st" => (Dim::Mass, 6.350_293_18, "stone", true),
        "km/h" | "kph" | "kmh" => (Dim::Speed, 1.0 / 3.6, "km/h", true),
        "mph" | "mi/h" => (Dim::Speed, 0.447_04, "mph", true),
        "knot" | "knots" | "kn" => (Dim::Speed, 0.514_444, "knots", true),
        "m/s" => (Dim::Speed, 1.0, "m/s", true),
        "word" | "words" => (Dim::Words, 1.0, "word", false),
        _ => return None,
    };
    Some(Unit { dim, factor, name: name.to_owned(), short })
}

/// "shillings" → "shilling", "pennies" → "penny": the name a unit is kept by.
fn singular(word: &str) -> String {
    match word {
        "pence" => return "penny".to_owned(),
        "feet" => return "foot".to_owned(),
        _ => {}
    }
    if let Some(stem) = word.strip_suffix("ies").filter(|s| !s.is_empty()) {
        return format!("{stem}y");
    }
    for end in ["ches", "shes", "sses", "xes"] {
        if word.ends_with(end) {
            return word[..word.len() - 2].to_owned();
        }
    }
    match word.strip_suffix('s') {
        Some(stem) if !stem.ends_with('s') && !stem.is_empty() => stem.to_owned(),
        _ => word.to_owned(),
    }
}

fn plural(word: &str) -> String {
    if word == "penny" {
        return "pence".to_owned();
    }
    if word == "foot" {
        return "feet".to_owned();
    }
    if let Some(stem) = word.strip_suffix('y')
        && !stem.ends_with(['a', 'e', 'i', 'o', 'u'])
    {
        return format!("{stem}ies");
    }
    if ["s", "x", "ch", "sh"].iter().any(|e| word.ends_with(e)) {
        return format!("{word}es");
    }
    format!("{word}s")
}

// ----- the names and units so far ------------------------------------------

struct Env {
    /// By lower-case name: the value, and whether the person gave it.
    names: BTreeMap<String, (Value, bool)>,
    /// Units the person made, by singular lower-case name.
    units: BTreeMap<String, Unit>,
    day_one: Option<NaiveDate>,
}

/// Why a line couldn't be worked out.
enum Fail {
    /// A word that's no name or unit: on a line without `=`, that's prose.
    Unknown(String),
    Wrong(String),
}

type R<T> = Result<T, Fail>;

fn wrong<T>(why: impl Into<String>) -> R<T> {
    Err(Fail::Wrong(why.into()))
}

impl Env {
    fn new() -> Self {
        let mut names = BTreeMap::new();
        for (name, h, m) in [("dawn", 6, 0), ("noon", 12, 0), ("dusk", 18, 0), ("midnight", 0, 0)] {
            names.insert(name.to_owned(), (Value::Time(NaiveTime::from_hms_opt(h, m, 0).expect("a time")), false));
        }
        Self { names, units: BTreeMap::new(), day_one: None }
    }

    fn unit(&self, word: &str) -> Option<Unit> {
        let key = singular(word);
        self.units.get(&key).or_else(|| self.units.get(word)).cloned().or_else(|| built_in(word))
    }

    fn line(&mut self, line: &str) -> Option<Answer> {
        if line.is_empty() || line.starts_with('#') {
            return None;
        }
        match split_definition(line) {
            Some((name, expr)) => Some(self.define(name, expr)),
            None => match self.evaluate(line, false) {
                Ok((value, trivial)) if !trivial => Some(self.show(&value)),
                Ok(_) => None,
                Err(Fail::Unknown(_)) => None,
                Err(Fail::Wrong(why)) => Some(Answer::error(why)),
            },
        }
    }

    /// `name = expr`, `1 crown = 12 shillings` or `Day 1 = date`.
    fn define(&mut self, name: &str, expr: &str) -> Answer {
        let key = name.to_lowercase();
        // A unit: a number, then its name.
        if let Some((n, unit)) = name.split_once(' ').and_then(|(n, u)| Some((parse_plain_number(n)?, u.trim()))).filter(|(_, u)| !u.is_empty() && !u.contains(' ')) {
            return match self.evaluate(expr, true) {
                Ok((Value::Qty { amount, dim, .. }, _)) if n != 0.0 => {
                    let key = singular(&unit.to_lowercase());
                    let factor = amount / n;
                    // A family's smallest unit, now told in a smaller one
                    // (1 shilling = 12 pence, after 1 crown = 12 shillings):
                    // the family joins the smaller one's.
                    let base = Dim::Count(key.clone());
                    if dim != base {
                        for u in self.units.values_mut().filter(|u| u.dim == base) {
                            u.dim = dim.clone();
                            u.factor *= factor;
                        }
                    }
                    self.units.insert(key.clone(), Unit { dim, factor, name: key, short: false });
                    Answer { text: String::new(), error: false, hover: None, redefined: false }
                }
                Ok((Value::Dur { .. }, _)) => Answer::error("A unit of time can't be made: days, weeks and the rest are known already".to_owned()),
                Ok(_) => Answer::error(format!("Say what one {unit} is, in another unit: 1 crown = 12 shillings")),
                Err(Fail::Unknown(w)) => Answer::error(format!("Don't know \u{201c}{w}\u{201d}")),
                Err(Fail::Wrong(why)) => Answer::error(why),
            };
        }
        let value = match self.evaluate(expr, false) {
            Ok(v) => v,
            Err(Fail::Unknown(w)) => return Answer::error(format!("Don't know \u{201c}{w}\u{201d}")),
            Err(Fail::Wrong(why)) => return Answer::error(why),
        };
        let (value, trivial) = value;
        if key == "day 1" {
            return match value {
                Value::Date(d) => {
                    self.day_one = Some(d);
                    self.show(&value)
                }
                Value::DateTime(dt) => {
                    self.day_one = Some(dt.date());
                    self.show(&value)
                }
                _ => Answer::error("Day 1 is a date: Day 1 = 3 March 1887".to_owned()),
            };
        }
        if name.is_empty() || name.chars().all(|c| c.is_ascii_digit() || c == ' ') {
            return Answer::error("Give it a name before the =".to_owned());
        }
        let redefined = self.names.get(&key).is_some_and(|(_, given)| *given);
        self.names.insert(key, (value.clone(), true));
        // A plain amount repeats what's written: no answer. Dates say their weekday.
        let mut answer = if trivial && !matches!(value, Value::Date(_) | Value::DateTime(_)) { Answer::ok(String::new()) } else { self.show(&value) };
        if redefined {
            answer.redefined = true;
            answer.hover = Some(answer.hover.map_or(String::new(), |h| format!("{h}\n")) + &format!("A new value for \u{201c}{name}\u{201d}: from here on, it's this"));
        }
        answer
    }

    /// Work out an expression. `new_units`: an unknown word after a number
    /// starts a family of units (a unit's definition). Also says whether it
    /// was only an amount, written out (nothing worked out).
    fn evaluate(&mut self, expr: &str, new_units: bool) -> R<(Value, bool)> {
        let lower = expr.to_lowercase();
        // Ages: "Mara's age at the trial", "age of Mara at the trial".
        let age = lower
            .split_once("'s age at ")
            .or_else(|| lower.strip_prefix("age of ").and_then(|rest| rest.split_once(" at ")));
        if let Some((who, when)) = age {
            let born = match self.names.get(&format!("{} born", who.trim())) {
                Some((v, _)) => v.clone(),
                None => {
                    // As written, capitals and all.
                    let start = who.as_ptr() as usize - lower.as_ptr() as usize;
                    let shown = if expr.len() == lower.len() { expr[start..start + who.len()].trim() } else { who.trim() };
                    return wrong(format!("Say when {shown} was born first: {shown} born = 2 June 1871"));
                }
            };
            let (at, _) = self.evaluate(when, false)?;
            let (born, at) = match (as_date(&born), as_date(&at)) {
                (Some(b), Some(a)) => (b, a),
                _ => return wrong("An age is from a date of birth to a date"),
            };
            if at < born {
                return wrong("That's before they were born");
            }
            let months = calendar_months(born, at);
            return Ok((Value::Age { years: months / 12, months: months % 12 }, false));
        }
        let tokens = tokenize(&lower, self)?;
        let trivial = !tokens.iter().any(|t| matches!(t, Tok::Op(_) | Tok::Name(_) | Tok::DayN | Tok::At | Tok::Of | Tok::In));
        let mut p = Parser { tokens: &tokens, at: 0, env: self, new_units };
        let mut value = p.expr()?;
        // "… in shillings": shown in that unit.
        if p.peek() == Some(&Tok::In) {
            p.at += 1;
            let Some(Tok::Word(unit)) = p.next().cloned() else { return wrong("Say what to show it in: … in shillings") };
            value = p.convert(value, &unit)?;
        }
        if let Some(t) = p.peek() {
            return match t {
                Tok::Word(w) => Err(Fail::Unknown(w.clone())),
                _ => wrong("Something's left over at the end"),
            };
        }
        Ok((value, trivial))
    }

    // ----- showing answers --------------------------------------------------

    fn show(&self, value: &Value) -> Answer {
        let mut hover = None;
        let text = match value {
            Value::Number(n) => number(*n),
            Value::Percent(p) => format!("{}%", number(p * 100.0)),
            Value::Qty { amount, dim, unit } => self.show_qty(*amount, dim, unit),
            Value::Date(d) => {
                hover = old_calendar(*d);
                format!("{}{}", d.format("%a %-d %b %Y"), self.story_day(*d))
            }
            Value::DateTime(dt) => {
                hover = old_calendar(dt.date());
                format!("{}{}", dt.format("%a %-d %b %Y, %H:%M"), self.story_day(dt.date()))
            }
            Value::Time(t) => t.format("%H:%M").to_string(),
            Value::Dur { months, secs } => span(*months, *secs),
            Value::Age { years, months } => {
                // Years and months for a child; years alone from 18.
                if *years >= 18 || *months == 0 {
                    count(*years as f64, "year")
                } else {
                    format!("{} {}", count(*years as f64, "year"), count(*months as f64, "month"))
                }
            }
        };
        Answer { text, error: false, hover, redefined: false }
    }

    fn story_day(&self, d: NaiveDate) -> String {
        let Some(one) = self.day_one else { return String::new() };
        let n = (d - one).num_days() + 1;
        match n {
            n if n >= 1 => format!(" \u{b7} Day {n}"),
            0 => " \u{b7} the day before Day 1".to_owned(),
            // Within a month of it: a birthday long before says nothing.
            n if n > -30 => format!(" \u{b7} {} days before Day 1", fmt_int(1 - n)),
            _ => String::new(),
        }
    }

    fn show_qty(&self, amount: f64, dim: &Dim, unit: &str) -> String {
        // A made-up family: in its largest whole units, unless asked for one.
        if let Dim::Count(_) = dim
            && unit.is_empty()
        {
            let mut family: Vec<&Unit> = self.units.values().filter(|u| u.dim == *dim).collect();
            family.sort_by(|a, b| b.factor.total_cmp(&a.factor));
            let mut left = amount.abs();
            let mut parts = Vec::new();
            for (i, u) in family.iter().enumerate() {
                let last = i + 1 == family.len();
                let n = if last { left / u.factor } else { (left / u.factor + 1e-9).floor() };
                if n.abs() > 1e-9 || (last && parts.is_empty()) {
                    parts.push(count(n, &u.name));
                }
                left -= n * u.factor;
            }
            let sign = if amount < 0.0 { "\u{2212}" } else { "" };
            return format!("{sign}{}", parts.join(" "));
        }
        let u = self.unit(unit).unwrap_or(Unit { dim: dim.clone(), factor: 1.0, name: unit.to_owned(), short: false });
        let n = amount / u.factor;
        // Words are whole.
        let n = if *dim == Dim::Words { n.round() } else { n };
        if u.short { format!("{} {}", number(n), u.name) } else { count(n, &u.name) }
    }
}

/// `name = expression`, at the first `=` (not one in `==`).
fn split_definition(line: &str) -> Option<(&str, &str)> {
    let at = line.find('=')?;
    if line[at + 1..].starts_with('=') {
        return None;
    }
    Some((line[..at].trim(), line[at + 1..].trim()))
}

fn as_date(v: &Value) -> Option<NaiveDate> {
    match v {
        Value::Date(d) => Some(*d),
        Value::DateTime(dt) => Some(dt.date()),
        _ => None,
    }
}

/// Whole months from `a` to `b` (a ≤ b).
fn calendar_months(a: NaiveDate, b: NaiveDate) -> i64 {
    let mut months = (b.year() as i64 - a.year() as i64) * 12 + b.month() as i64 - a.month() as i64;
    if b.day() < a.day() {
        months -= 1;
    }
    months
}

/// From `a` to `b`, in months and then days (and time).
fn between(a: NaiveDateTime, b: NaiveDateTime) -> Value {
    if b < a {
        let Value::Dur { months, secs } = between(b, a) else { unreachable!() };
        return Value::Dur { months: -months, secs: -secs };
    }
    let mut months = calendar_months(a.date(), b.date());
    let mut anchor = a.checked_add_months(Months::new(months as u32)).unwrap_or(a);
    if anchor > b && months > 0 {
        months -= 1;
        anchor = a.checked_add_months(Months::new(months as u32)).unwrap_or(a);
    }
    // Under two months: just days, as "the trial − Day 1" reads best.
    if months < 2 {
        return Value::dur((b - a).num_seconds() as f64);
    }
    Value::Dur { months, secs: (b - anchor).num_seconds() as f64 }
}

fn old_calendar(d: NaiveDate) -> Option<String> {
    (d.year() < 1752).then(|| "Before 1752, Britain and its colonies used the old (Julian) calendar: this is the date as we count it now".to_owned())
}

// ----- numbers, shown --------------------------------------------------------

fn fmt_int(n: i64) -> String {
    let digits = n.abs().to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    if n < 0 { format!("\u{2212}{out}") } else { out }
}

/// A number as a writer would write it: 1,200, 3.5, at most two decimals.
fn number(n: f64) -> String {
    let rounded = (n * 100.0).round() / 100.0;
    let whole = rounded.trunc();
    let frac = (rounded - whole).abs();
    let int = fmt_int(whole as i64);
    let int = if whole == 0.0 && rounded < 0.0 { "\u{2212}0".to_owned() } else { int };
    if frac < 1e-9 {
        return int;
    }
    let decimals = format!("{frac:.2}");
    format!("{int}{}", decimals.trim_start_matches('0').trim_end_matches('0'))
}

fn count(n: f64, unit: &str) -> String {
    let one = (n.abs() - 1.0).abs() < 1e-9;
    format!("{} {}", number(n), if one { unit.to_owned() } else { plural(unit) })
}

/// A span of time: "2 years 3 months", "9 days", "3 h 20 min".
fn span(months: i64, secs: f64) -> String {
    let negative = months < 0 || (months == 0 && secs < 0.0);
    let (months, secs) = if negative { (-months, -secs) } else { (months, secs) };
    let mut parts = Vec::new();
    if months >= 12 {
        parts.push(count((months / 12) as f64, "year"));
    }
    if months % 12 != 0 {
        parts.push(count((months % 12) as f64, "month"));
    }
    let mut secs = secs.round() as i64;
    let days = secs / 86_400;
    secs %= 86_400;
    if days != 0 {
        parts.push(count(days as f64, "day"));
    }
    if secs / 3600 != 0 {
        parts.push(format!("{} h", secs / 3600));
    }
    if secs % 3600 / 60 != 0 {
        parts.push(format!("{} min", secs % 3600 / 60));
    }
    if secs % 60 != 0 && days == 0 && months == 0 {
        parts.push(format!("{} s", secs % 60));
    }
    if parts.is_empty() {
        return "no time".to_owned();
    }
    format!("{}{}", if negative { "\u{2212}" } else { "" }, parts.join(" "))
}

// ----- reading a line --------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Num(f64),
    Pct(f64),
    Date(NaiveDate),
    Time(NaiveTime),
    /// A name the person gave (or dawn, noon…), by its lower-case key.
    Name(String),
    /// "Day 10": the number follows as `Num`.
    DayN,
    Word(String),
    Op(char),
    At,
    Of,
    In,
}

const MONTHS: [&str; 12] = ["january", "february", "march", "april", "may", "june", "july", "august", "september", "october", "november", "december"];
const WEEKDAYS: [&str; 7] = ["monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday"];

fn month_of(word: &str) -> Option<u32> {
    if word.len() < 3 {
        return None;
    }
    MONTHS.iter().position(|m| *m == word || (word.len() <= 4 && m.starts_with(word.trim_end_matches('.')))).map(|i| i as u32 + 1)
}

fn parse_plain_number(s: &str) -> Option<f64> {
    s.replace(',', "").parse().ok()
}

/// The words of a line, lower case, with where each starts.
fn words(s: &str) -> Vec<(usize, &str)> {
    let mut out = Vec::new();
    let mut start = None;
    for (i, c) in s.char_indices() {
        let part = c.is_alphanumeric() || c == '\'';
        match (part, start) {
            (true, None) => start = Some(i),
            (false, Some(st)) => {
                out.push((st, &s[st..i]));
                start = None;
            }
            _ => {}
        }
    }
    if let Some(st) = start {
        out.push((st, &s[st..]));
    }
    out
}

/// A date written at the start of `s`: "3 March 1887", "March 3, 1887",
/// "1887-03-03", with or without its weekday. Its length in bytes too.
fn date_at(s: &str) -> Option<(NaiveDate, usize)> {
    let mut rest = s;
    let mut used = 0;
    // A weekday first ("Thu 3 Mar 1887", as answers read) is let by.
    if let Some((_, w)) = words(rest).first().copied()
        && w.len() >= 3
        && WEEKDAYS.iter().any(|d| d.starts_with(w))
    {
        let after = &rest[w.len()..];
        let skip = after.len() - after.trim_start_matches([',', ' ']).len();
        if skip > 0 && after.trim_start_matches([',', ' ']).starts_with(|c: char| c.is_ascii_alphanumeric()) {
            used = w.len() + skip;
            rest = &rest[used..];
        }
    }
    // ISO: 1887-03-03.
    let iso: String = rest.chars().take(10).collect();
    if iso.len() == 10 && iso.as_bytes()[4] == b'-' && iso.as_bytes()[7] == b'-'
        && let Ok(d) = NaiveDate::parse_from_str(&iso, "%Y-%m-%d")
    {
        return Some((d, used + 10));
    }
    let ws = words(rest);
    let num = |w: &str| w.parse::<u32>().ok();
    // 3 March 1887
    if let [(_, d), (_, m), (ys, y), ..] = ws.as_slice()
        && let (Some(d), Some(m)) = (num(d), month_of(m))
        && y.len() >= 3
        && let Ok(y) = y.parse::<i32>()
        && rest[..*ys].chars().all(|c| c.is_alphanumeric() || c == ' ' || c == '.' || c == ',')
    {
        return NaiveDate::from_ymd_opt(y, m, d).map(|date| (date, used + ys + y.to_string().len()));
    }
    // March 3, 1887
    if let [(_, m), (_, d), (ys, y), ..] = ws.as_slice()
        && let (Some(m), Some(d)) = (month_of(m), num(d))
        && y.len() >= 3
        && let Ok(y) = y.parse::<i32>()
        && rest[..*ys].chars().all(|c| c.is_alphanumeric() || c == ' ' || c == '.' || c == ',')
    {
        return NaiveDate::from_ymd_opt(y, m, d).map(|date| (date, used + ys + y.to_string().len()));
    }
    None
}

/// A time of day at the start of `s`: "21:20", "9pm", "9:30 am".
fn time_at(s: &str) -> Option<(NaiveTime, usize)> {
    let digits = s.chars().take_while(char::is_ascii_digit).count();
    if digits == 0 || digits > 2 {
        return None;
    }
    let mut h: u32 = s[..digits].parse().ok()?;
    let mut used = digits;
    let mut m = 0;
    let mut clock = false;
    if s[used..].starts_with(':') {
        let mins = &s[used + 1..];
        if mins.len() >= 2 && mins.as_bytes()[..2].iter().all(u8::is_ascii_digit) && !mins[2..].starts_with(|c: char| c.is_ascii_digit()) {
            m = mins[..2].parse().ok()?;
            used += 3;
            clock = true;
        } else {
            return None;
        }
    }
    let after = s[used..].trim_start();
    let gap = s.len() - used - after.len();
    let half = ["am", "a.m.", "pm", "p.m."].iter().find(|w| after.starts_with(**w) && !after[w.len()..].starts_with(|c: char| c.is_alphanumeric()));
    match half {
        Some(w) => {
            if h == 0 || h > 12 {
                return None;
            }
            let pm = w.starts_with('p');
            h = match (h, pm) {
                (12, false) => 0,
                (12, true) => 12,
                (h, true) => h + 12,
                (h, false) => h,
            };
            used += gap + w.len();
        }
        None if !clock => return None,
        None => {}
    }
    NaiveTime::from_hms_opt(h, m, 0).map(|t| (t, used))
}

/// A number at the start of `s`: 1,200, 3.5, ½, 3½. Its length too.
fn number_at(s: &str) -> Option<(f64, usize)> {
    let fraction = |c: char| match c {
        '\u{bd}' => Some(0.5),
        '\u{bc}' => Some(0.25),
        '\u{be}' => Some(0.75),
        '\u{2153}' => Some(1.0 / 3.0),
        '\u{2154}' => Some(2.0 / 3.0),
        _ => None,
    };
    let mut end = 0;
    let bytes = s.as_bytes();
    while end < bytes.len() {
        let c = bytes[end];
        // A digit; a comma before three more (1,200); a decimal point.
        let thousands = c == b',' && end > 0 && bytes.len() >= end + 4 && bytes[end + 1..end + 4].iter().all(u8::is_ascii_digit) && !bytes.get(end + 4).is_some_and(u8::is_ascii_digit);
        let point = c == b'.' && bytes.get(end + 1).is_some_and(u8::is_ascii_digit) && !s[..end].contains('.');
        if !(c.is_ascii_digit() || thousands || point) {
            break;
        }
        end += 1;
    }
    let mut value = if end > 0 { parse_plain_number(&s[..end])? } else { 0.0 };
    if let Some(c) = s[end..].chars().next()
        && let Some(f) = fraction(c)
    {
        value += f;
        end += c.len_utf8();
    }
    (end > 0).then_some((value, end))
}

fn tokenize(s: &str, env: &Env) -> R<Vec<Tok>> {
    let mut tokens = Vec::new();
    let mut i = 0;
    let boundary = |at: usize| s[at..].chars().next().is_none_or(|c| !c.is_alphanumeric());
    while i < s.len() {
        let rest = &s[i..];
        let c = rest.chars().next().expect("not at the end");
        if c.is_whitespace() || c == ',' {
            i += c.len_utf8();
            continue;
        }
        // A name the person gave: the longest that fits.
        if let Some(name) = env.names.keys().filter(|n| rest.starts_with(n.as_str()) && boundary(i + n.len())).max_by_key(|n| n.len()) {
            tokens.push(Tok::Name(name.clone()));
            i += name.len();
            continue;
        }
        if let Some((d, len)) = date_at(rest) {
            tokens.push(Tok::Date(d));
            i += len;
            continue;
        }
        if let Some((t, len)) = time_at(rest) {
            tokens.push(Tok::Time(t));
            i += len;
            continue;
        }
        if let Some((n, len)) = number_at(rest) {
            if rest[len..].starts_with('%') {
                tokens.push(Tok::Pct(n / 100.0));
                i += len + 1;
            } else {
                tokens.push(Tok::Num(n));
                i += len;
            }
            continue;
        }
        if "+-*/()".contains(c) {
            tokens.push(Tok::Op(c));
            i += 1;
            continue;
        }
        if c.is_alphabetic() {
            // A word, with a slash inside for km/h.
            let mut end = rest.find(|ch: char| !(ch.is_alphabetic() || ch == '\'')).unwrap_or(rest.len());
            if rest[end..].starts_with('/') && rest[end + 1..].starts_with(|ch: char| ch.is_alphabetic()) {
                end += 1 + rest[end + 1..].find(|ch: char| !ch.is_alphabetic()).unwrap_or(rest.len() - end - 1);
            }
            let word = &rest[..end];
            i += end;
            if rest[end..].starts_with('.') {
                i += 1;
            }
            tokens.push(match word {
                "at" => Tok::At,
                "of" => Tok::Of,
                "in" => Tok::In,
                "plus" | "and" => Tok::Op('+'),
                "minus" | "less" => Tok::Op('-'),
                "times" => Tok::Op('*'),
                "day" if number_at(s[i..].trim_start()).is_some() => Tok::DayN,
                w => Tok::Word(w.to_owned()),
            });
            continue;
        }
        return wrong(format!("Can't read \u{201c}{c}\u{201d}"));
    }
    Ok(tokens)
}

// ----- working it out --------------------------------------------------------

struct Parser<'a> {
    tokens: &'a [Tok],
    at: usize,
    env: &'a mut Env,
    new_units: bool,
}

impl Parser<'_> {
    fn peek(&self) -> Option<&Tok> {
        self.tokens.get(self.at)
    }

    fn next(&mut self) -> Option<&Tok> {
        let t = self.tokens.get(self.at);
        self.at += 1;
        t
    }

    fn expr(&mut self) -> R<Value> {
        let mut v = self.term()?;
        loop {
            match self.peek() {
                Some(Tok::Op('+')) => {
                    self.at += 1;
                    let r = self.term()?;
                    v = add(v, r)?;
                }
                Some(Tok::Op('-')) => {
                    self.at += 1;
                    let r = self.term()?;
                    v = sub(v, r)?;
                }
                _ => return Ok(v),
            }
        }
    }

    fn term(&mut self) -> R<Value> {
        let mut v = self.unary()?;
        loop {
            match self.peek() {
                Some(Tok::Op('*')) | Some(Tok::Of) => {
                    self.at += 1;
                    let r = self.unary()?;
                    v = mul(v, r)?;
                }
                Some(Tok::Op('/')) => {
                    self.at += 1;
                    let r = self.unary()?;
                    v = div(v, r)?;
                }
                Some(Tok::At) => {
                    self.at += 1;
                    let r = self.unary()?;
                    v = at(v, r)?;
                }
                // "2 years 3 months", "1 crown 4 shillings": one amount.
                Some(Tok::Num(_)) if matches!(v, Value::Qty { .. } | Value::Dur { .. }) => {
                    let r = self.unary()?;
                    v = add(v, r)?;
                }
                _ => return Ok(v),
            }
        }
    }

    fn unary(&mut self) -> R<Value> {
        if self.peek() == Some(&Tok::Op('-')) {
            self.at += 1;
            let v = self.unary()?;
            return mul(v, Value::Number(-1.0));
        }
        self.primary()
    }

    fn primary(&mut self) -> R<Value> {
        let Some(t) = self.next().cloned() else { return wrong("Something's missing at the end") };
        match t {
            Tok::Num(n) => match self.peek().cloned() {
                Some(Tok::Word(w)) => {
                    self.at += 1;
                    self.amount(n, &w)
                }
                _ => Ok(Value::Number(n)),
            },
            Tok::Pct(p) => Ok(Value::Percent(p)),
            Tok::Op('(') => {
                let v = self.expr()?;
                if self.next() != Some(&Tok::Op(')')) {
                    return wrong("A bracket isn't closed");
                }
                Ok(v)
            }
            Tok::Date(d) => match self.peek() {
                // "12 Mar 1887, 21:20"
                Some(Tok::Time(t)) => {
                    let t = *t;
                    self.at += 1;
                    Ok(Value::DateTime(d.and_time(t)))
                }
                _ => Ok(Value::Date(d)),
            },
            Tok::Time(t) => Ok(Value::Time(t)),
            Tok::Name(name) => Ok(self.env.names.get(&name).map(|(v, _)| v.clone()).expect("a name read from the names")),
            Tok::DayN => {
                let Some(Tok::Num(n)) = self.next().cloned() else { return wrong("Day what? Day 10") };
                let Some(one) = self.env.day_one else { return wrong("Say when Day 1 is first: Day 1 = 3 March 1887") };
                let d = one + TimeDelta::days(n as i64 - 1);
                Ok(Value::Date(d))
            }
            Tok::Word(w) => Err(Fail::Unknown(w)),
            Tok::Op(c) => wrong(format!("A number or a name was expected before \u{201c}{c}\u{201d}")),
            Tok::At | Tok::Of | Tok::In => wrong("A number or a name was expected first"),
        }
    }

    /// `n` of a unit: a span of time, or an amount.
    fn amount(&mut self, n: f64, word: &str) -> R<Value> {
        if let Some((months, secs)) = time_unit(word) {
            if months != 0 {
                if n.fract() != 0.0 {
                    return Ok(Value::dur(n * months as f64 * MONTH_SECS));
                }
                return Ok(Value::Dur { months: n as i64 * months, secs: 0.0 });
            }
            return Ok(Value::dur(n * secs));
        }
        if let Some(u) = self.env.unit(word) {
            let unit = if matches!(u.dim, Dim::Count(_)) { String::new() } else { singular(word) };
            return Ok(Value::Qty { amount: n * u.factor, dim: u.dim, unit });
        }
        // A unit never seen: in a definition, a new family; elsewhere too,
        // so "3 apples + 2 apples" works, as one would hope.
        if self.new_units || !word.is_empty() {
            let key = singular(word);
            self.env.units.insert(key.clone(), Unit { dim: Dim::Count(key.clone()), factor: 1.0, name: key.clone(), short: false });
            return Ok(Value::Qty { amount: n, dim: Dim::Count(key), unit: String::new() });
        }
        Err(Fail::Unknown(word.to_owned()))
    }

    /// Shown in another unit: "purse in shillings", "trek in miles".
    fn convert(&self, v: Value, word: &str) -> R<Value> {
        if let Some((months, secs)) = time_unit(word) {
            let Value::Dur { months: m, secs: s } = v else { return wrong(format!("Only a span of time is in {word}")) };
            let total = m as f64 * MONTH_SECS + s;
            let per = if months != 0 { months as f64 * MONTH_SECS } else { secs };
            let name = singular(word);
            let name = match name.as_str() {
                "h" | "hr" => "hour".to_owned(),
                "min" => "minute".to_owned(),
                "d" => "day".to_owned(),
                "wk" => "week".to_owned(),
                "yr" => "year".to_owned(),
                _ => name,
            };
            return Ok(Value::Qty { amount: total / per, dim: Dim::Count(name.clone()), unit: name });
        }
        let Some(u) = self.env.unit(word) else { return Err(Fail::Unknown(word.to_owned())) };
        match v {
            Value::Qty { amount, dim, .. } if dim == u.dim => {
                let unit = if u.short || built_in(word).is_some() { word.to_owned() } else { singular(word) };
                Ok(Value::Qty { amount, dim, unit })
            }
            _ => wrong(format!("That isn't something measured in {word}")),
        }
    }
}

// ----- arithmetic ------------------------------------------------------------

fn add(a: Value, b: Value) -> R<Value> {
    use Value::*;
    Ok(match (a, b) {
        (Number(x), Number(y)) => Number(x + y),
        (Percent(x), Percent(y)) => Percent(x + y),
        (Qty { amount: x, dim: d1, unit }, Qty { amount: y, dim: d2, .. }) if d1 == d2 => Qty { amount: x + y, dim: d1, unit },
        (Qty { .. }, Qty { .. }) => return wrong("Those are measured in different units"),
        (Dur { months: m1, secs: s1 }, Dur { months: m2, secs: s2 }) => Dur { months: m1 + m2, secs: s1 + s2 },
        (Date(d), Dur { months, secs }) | (Dur { months, secs }, Date(d)) => after(d.and_time(NaiveTime::MIN), months, secs, true)?,
        (DateTime(d), Dur { months, secs }) | (Dur { months, secs }, DateTime(d)) => after(d, months, secs, false)?,
        (Time(t), Dur { months: 0, secs }) | (Dur { months: 0, secs }, Time(t)) => Time(t + TimeDelta::seconds(secs.round() as i64)),
        (Date(d), Time(t)) | (Time(t), Date(d)) => DateTime(d.and_time(t)),
        (Date(_), Date(_)) => return wrong("Two dates can't be added: take one from the other for the time between"),
        (Number(_), Qty { .. } | Dur { .. }) | (Qty { .. } | Dur { .. }, Number(_)) => return wrong("Say what the number is: 3 days, 20 shillings"),
        _ => return wrong("Those can't be added"),
    })
}

fn sub(a: Value, b: Value) -> R<Value> {
    use Value::*;
    Ok(match (a, b) {
        (Date(x), Date(y)) => between(y.and_time(NaiveTime::MIN), x.and_time(NaiveTime::MIN)),
        (DateTime(x), DateTime(y)) => between(y, x),
        (DateTime(x), Date(y)) => between(y.and_time(NaiveTime::MIN), x),
        (Date(x), DateTime(y)) => between(y, x.and_time(NaiveTime::MIN)),
        (Time(x), Time(y)) => {
            let mut secs = (x - y).num_seconds();
            if secs < 0 {
                // Past midnight: dusk to dawn is the night between.
                secs += 86_400;
            }
            Value::dur(secs as f64)
        }
        (a, b) => add(a, mul(b, Number(-1.0))?)?,
    })
}

/// A date (or date and time) `months` and `secs` on. A plain date stays a
/// date when the span is whole days.
fn after(d: NaiveDateTime, months: i64, secs: f64, plain: bool) -> R<Value> {
    let moved = if months >= 0 { d.checked_add_months(Months::new(months as u32)) } else { d.checked_sub_months(Months::new((-months) as u32)) };
    let Some(moved) = moved.and_then(|m| m.checked_add_signed(TimeDelta::seconds(secs.round() as i64))) else {
        return wrong("That's further than the calendar goes");
    };
    let whole_days = (secs / 86_400.0).fract().abs() < 1e-9;
    Ok(if plain && whole_days && moved.time().num_seconds_from_midnight() == 0 { Value::Date(moved.date()) } else { Value::DateTime(moved) })
}

fn mul(a: Value, b: Value) -> R<Value> {
    use Value::*;
    let scale = |v: Value, k: f64| -> R<Value> {
        Ok(match v {
            Number(x) => Number(x * k),
            Percent(x) => Percent(x * k),
            Qty { amount, dim, unit } => Qty { amount: amount * k, dim, unit },
            Dur { months, secs } => {
                let m = months as f64 * k;
                if m.fract().abs() < 1e-9 { Dur { months: m as i64, secs: secs * k } } else { Value::dur(months as f64 * MONTH_SECS * k + secs * k) }
            }
            _ => return wrong("That can't be multiplied"),
        })
    };
    match (a, b) {
        (Percent(p), Number(x)) | (Number(x), Percent(p)) => Ok(Number(x * p)),
        (Number(x), v) | (v, Number(x)) => scale(v, x),
        (Percent(x), v) | (v, Percent(x)) => scale(v, x),
        (Qty { amount, dim: Dim::Speed, unit }, Dur { months, secs }) | (Dur { months, secs }, Qty { amount, dim: Dim::Speed, unit }) => {
            let metres = amount * (months as f64 * MONTH_SECS + secs);
            let shown = if unit.starts_with("mph") || unit.starts_with("mi") { "mi" } else { "km" };
            Ok(Qty { amount: metres, dim: Dim::Length, unit: shown.to_owned() })
        }
        _ => wrong("Those can't be multiplied"),
    }
}

fn div(a: Value, b: Value) -> R<Value> {
    use Value::*;
    let zero = |x: f64| x.abs() < 1e-12;
    Ok(match (a, b) {
        (_, Number(y)) if zero(y) => return wrong("That divides by nothing"),
        (v, Number(y)) => mul(v, Number(1.0 / y))?,
        (Number(x), Percent(y)) if !zero(y) => Number(x / y),
        (Qty { amount: x, dim: d1, .. }, Qty { amount: y, dim: d2, .. }) if d1 == d2 && !zero(y) => Number(x / y),
        (Qty { amount, dim: Dim::Length, .. }, Qty { amount: speed, dim: Dim::Speed, .. }) if !zero(speed) => Value::dur(amount / speed),
        (Qty { amount, dim: Dim::Length, unit }, Dur { months, secs }) => {
            let t = months as f64 * MONTH_SECS + secs;
            if zero(t) {
                return wrong("That divides by no time");
            }
            let shown = if unit == "mi" || unit == "mile" { "mph" } else { "km/h" };
            Qty { amount: amount / t, dim: Dim::Speed, unit: shown.to_owned() }
        }
        (Dur { months: m1, secs: s1 }, Dur { months: m2, secs: s2 }) => {
            let t = m2 as f64 * MONTH_SECS + s2;
            if zero(t) {
                return wrong("That divides by no time");
            }
            Number((m1 as f64 * MONTH_SECS + s1) / t)
        }
        _ => return wrong("Those can't be divided"),
    })
}

/// "40 km at 12 km/h" (how long), "the trial at dusk" (when).
fn at(a: Value, b: Value) -> R<Value> {
    match (a, b) {
        (a @ Value::Qty { dim: Dim::Length, .. }, b @ Value::Qty { dim: Dim::Speed, .. }) => div(a, b),
        (Value::Date(d), Value::Time(t)) => Ok(Value::DateTime(d.and_time(t))),
        (Value::DateTime(dt), Value::Time(t)) => Ok(Value::DateTime(dt.date().and_time(t))),
        _ => wrong("\u{201c}at\u{201d} goes between a distance and a speed (40 km at 12 km/h), or a day and a time (the trial at dusk)"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each line's answer text ("" for none, "?" for an error).
    fn answers(text: &str) -> Vec<String> {
        reckon(text).into_iter().map(|a| a.map_or(String::new(), |a| a.text)).collect()
    }

    fn one(text: &str) -> String {
        answers(text).pop().unwrap()
    }

    #[test]
    fn the_plan_reads_as_written() {
        let text = "Day 1 = 3 March 1887
the trial = Day 1 + 9 days
Mara born = 2 June 1871
Mara's age at the trial
ferry = 40 km at 12 km/h
arrive = the trial + 6 h + ferry
1 crown = 12 shillings
purse = 3 crowns - 20 shillings
story = 5,000 words
part 3 = story × 15%";
        assert_eq!(
            answers(text),
            [
                "Thu 3 Mar 1887 \u{b7} Day 1",
                "Sat 12 Mar 1887 \u{b7} Day 10",
                "Fri 2 Jun 1871",
                "15 years 9 months",
                "3 h 20 min",
                "Sat 12 Mar 1887, 09:20 \u{b7} Day 10",
                "",
                "1 crown 4 shillings",
                "",
                "750 words",
            ]
        );
    }

    #[test]
    fn numbers_and_arithmetic() {
        assert_eq!(one("x = 1,200 + 3.5"), "1,203.5");
        assert_eq!(one("x = (2 + 3) * 4 - 6 / 3"), "18");
        assert_eq!(one("x = 2 × 3 ÷ 4"), "1.5");
        assert_eq!(one("x = 10 − 12"), "\u{2212}2");
        assert_eq!(one("x = 3½ + ¼"), "3.75");
        assert_eq!(one("x = 15% of 200"), "30");
        assert_eq!(one("x = 1 / 3"), "0.33");
        assert_eq!(one("x = 12% + 3%"), "15%");
    }

    #[test]
    fn names_with_spaces_and_apostrophes_longest_first() {
        let text = "the ferry = 4\nthe ferry's fare = 2\nx = the ferry's fare + the ferry";
        assert_eq!(answers(text)[2], "6");
        assert_eq!(one("Mara\u{2019}s purse = 3\nMara's purse * 2"), "6");
        assert_eq!(one("Part 3 = 750\npart 3 + 1"), "751", "names aren't fussy about capitals");
    }

    #[test]
    fn a_name_given_again_is_marked_and_holds_from_there() {
        let r = reckon("x = 1\ny = x + 1\nx = 10\nz = x + 1");
        assert_eq!(r[1].as_ref().unwrap().text, "2");
        assert!(r[2].as_ref().unwrap().redefined);
        assert_eq!(r[3].as_ref().unwrap().text, "11");
        assert!(!r[1].as_ref().unwrap().redefined);
    }

    #[test]
    fn dates_in_their_usual_forms_with_weekdays() {
        for d in ["3 March 1887", "March 3, 1887", "1887-03-03", "3 Mar 1887", "Thu 3 Mar 1887", "Thursday, 3 March 1887"] {
            assert_eq!(one(&format!("d = {d}")), "Thu 3 Mar 1887", "{d}");
        }
        assert_eq!(one("d = 1 March 2024 + 1 month"), "Mon 1 Apr 2024");
        assert_eq!(one("d = 31 January 2023 + 1 month"), "Tue 28 Feb 2023", "the month's last day");
        assert_eq!(one("d = 3 March 1887 - 2 weeks"), "Thu 17 Feb 1887");
        let r = reckon("d = 4 July 1700");
        assert!(r[0].as_ref().unwrap().hover.as_ref().unwrap().contains("1752"), "the calendar caveat");
    }

    #[test]
    fn spans_between_dates_and_of_time() {
        assert_eq!(one("x = 12 March 1887 - 3 March 1887"), "9 days");
        assert_eq!(one("x = 3 March 1887 - 12 March 1887"), "\u{2212}9 days");
        assert_eq!(one("x = 1 June 1890 - 3 March 1887"), "3 years 2 months 29 days");
        assert_eq!(one("x = 2 years 3 months"), "", "an amount written out repeats itself");
        assert_eq!(one("x = 2 years 3 months + 1 year"), "3 years 3 months");
        assert_eq!(one("x = 90 min + 2 h"), "3 h 30 min");
        assert_eq!(one("x = 3 days * 2"), "6 days");
        assert_eq!(one("x = 3 weeks / 1 day"), "21");
        assert_eq!(one("x = 6 months / 2"), "3 months");
        assert_eq!(one("x = 6 h - 6 h"), "no time");
    }

    #[test]
    fn times_of_day() {
        assert_eq!(one("t = 21:20"), "");
        assert_eq!(one("t = 9pm + 30 min"), "21:30");
        assert_eq!(one("t = 9:15 am + 1 h"), "10:15");
        assert_eq!(one("t = dusk + 1 h"), "19:00");
        assert_eq!(one("dawn = 6:10\nt = dawn + 20 min"), "06:30", "dawn can be moved");
        assert_eq!(one("x = dawn - dusk"), "12 h", "dusk to dawn, over midnight");
        assert_eq!(one("x = 3 March 1887 at dusk"), "Thu 3 Mar 1887, 18:00");
        assert_eq!(one("x = 3 March 1887 + 21:20"), "Thu 3 Mar 1887, 21:20");
        assert_eq!(one("x = 12 Mar 1887, 21:20 + 3 h"), "Sun 13 Mar 1887, 00:20", "an answer, copied back in");
    }

    #[test]
    fn story_days() {
        let text = "Day 1 = 3 March 1887\nx = Day 3\ny = 1 March 1887\nz = 2 March 1887\nDay 12 - Day 2";
        assert_eq!(answers(text)[1], "Sat 5 Mar 1887 \u{b7} Day 3");
        assert_eq!(answers(text)[2], "Tue 1 Mar 1887 \u{b7} 2 days before Day 1");
        assert_eq!(answers(text)[3], "Wed 2 Mar 1887 \u{b7} the day before Day 1");
        assert_eq!(answers(text)[4], "10 days");
        let r = reckon("x = Day 3");
        assert!(r[0].as_ref().unwrap().error);
        assert!(r[0].as_ref().unwrap().hover.as_ref().unwrap().contains("Day 1"));
    }

    #[test]
    fn ages_in_years_and_months_until_eighteen() {
        let text = "Mara born = 2 June 1871\nage of Mara at 1 June 1880\nMara's age at 2 June 1871 + 34 years\nMara's age at 2 June 1880";
        let a = answers(text);
        assert_eq!(a[1], "8 years 11 months");
        assert_eq!(a[2], "34 years");
        assert_eq!(a[3], "9 years");
        let r = reckon("Joe's age at 3 March 1887");
        assert!(r[0].as_ref().unwrap().hover.as_ref().unwrap().contains("Joe born"));
        assert_eq!(one("Mara born = 2 June 1871\nMara's age at 1 May 1871"), "?");
    }

    #[test]
    fn units_built_in_and_converted() {
        assert_eq!(one("x = 40 km + 3 mi"), "44.83 km");
        assert_eq!(one("x = 3 mi + 40 km"), "27.85 mi");
        assert_eq!(one("x = 10 km in miles"), "6.21 mi");
        assert_eq!(one("x = 2 leagues in mi"), "6 mi");
        assert_eq!(one("x = 14 lb in stone"), "1 stone");
        assert_eq!(one("x = 40 km at 12 km/h"), "3 h 20 min");
        assert_eq!(one("x = 40 km / 12 km/h"), "3 h 20 min");
        assert_eq!(one("x = 5 km/h * 3 h"), "15 km");
        assert_eq!(one("x = 30 mi / 2 h"), "15 mph");
        assert_eq!(one("x = 3 h 20 min in minutes"), "200 minutes");
        assert_eq!(one("x = 40 km + 3 kg"), "?");
    }

    #[test]
    fn made_up_units_in_their_largest_whole_units() {
        let text = "1 crown = 12 shillings\n1 shilling = 12 pence\npurse = 3 crowns - 20 shillings\npurse in shillings\npurse in pence\nx = 30 pence\ny = purse - 3 crowns";
        let a = answers(text);
        assert_eq!(a[2], "1 crown 4 shillings");
        assert_eq!(a[3], "16 shillings");
        assert_eq!(a[4], "192 pence");
        assert_eq!(a[5], "");
        assert_eq!(answers(&format!("{text}\nx + 0 pence"))[7], "2 shillings 6 pence");
        assert_eq!(a[6], "\u{2212}1 crown 8 shillings");
        assert_eq!(one("1 league = 3 mi\nx = 2 leagues in mi"), "6 mi", "a built-in unit made again");
        assert_eq!(one("x = 3 apples + 2 apples"), "5 apples", "a unit never told of");
    }

    #[test]
    fn word_budgets() {
        let text = "story = 5,000 words\npart 1 = story * 10%\npart 3 = story × 15%\nleft = story - part 1 - part 3\nshare = part 3 / story";
        let a = answers(text);
        assert_eq!(a[1], "500 words");
        assert_eq!(a[3], "3,750 words");
        assert_eq!(a[4], "0.15");
        assert_eq!(one("x = 5,000 words / 3"), "1,667 words", "whole words");
    }

    #[test]
    fn prose_headings_and_notes_have_no_answer() {
        let text = "# The trial\nMara was 15 when it began.\n<!-- check this with the map -->\nx = 2 <!-- a guess --> + 3\n<!-- a note\nover lines = 4 -->\n\n- y = 1 + 1";
        assert_eq!(answers(text), ["", "", "", "5", "", "", "", "2"]);
    }

    #[test]
    fn errors_say_why() {
        let r = reckon("x = 3 + flurb\ny = (2 + 3\nz = 3 March 1887 + 4 March 1887\n = 4");
        let why = |i: usize| r[i].as_ref().unwrap().hover.clone().unwrap();
        assert!(r[0].as_ref().unwrap().error);
        assert!(why(0).contains("flurb"), "{}", why(0));
        assert!(why(1).contains("bracket"));
        assert!(why(2).contains("Two dates"));
        assert!(why(3).contains("name"));
    }
}
