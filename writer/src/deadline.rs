//! Deadlines: a date a document is due, set in the inspector (rarely). A
//! document with one gets its own tile and card on the start screen, which
//! open the project straight into that document in Focus mode.

use std::fs;
use std::io;
use std::path::Path;

use chrono::{Datelike, Days, NaiveDate};

use crate::project::{MANIFEST_FILE, Manifest, Role};
use sloth_core::document::write_atomically;

/// A document that's due, as the start screen shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct Due {
    /// The document's binder id.
    pub id: String,
    pub title: String,
    pub date: NaiveDate,
    pub words: u32,
    pub target: Option<u32>,
}

/// The documents with deadlines in a project (not the Trash's), soonest
/// first.
pub fn due_in(root: &Path, manifest: &Manifest) -> Vec<Due> {
    let mut due: Vec<Due> = manifest
        .binder
        .iter()
        .filter(|top| top.role != Some(Role::Trash))
        .flat_map(|top| top.subtree())
        .filter(|n| n.is_document())
        .filter_map(|n| {
            let date = crate::stats::parse_date(n.meta.deadline.as_deref()?)?;
            let words = n
                .path
                .as_ref()
                .and_then(|p| crate::project::read_text(&root.join(p)).ok())
                .map_or(0, |text| crate::app::inspector::count_words(&text) as u32);
            Some(Due { id: n.id.clone(), title: n.title.clone(), date, words, target: n.meta.target_words.filter(|&t| t > 0) })
        })
        .collect();
    due.sort_by(|a, b| a.date.cmp(&b.date).then_with(|| a.title.cmp(&b.title)));
    due
}

/// Take a document's deadline off in a project that isn't open.
pub fn clear_in(root: &Path, id: &str) -> io::Result<()> {
    let path = root.join(MANIFEST_FILE);
    let mut manifest: Manifest = ron::from_str(&fs::read_to_string(&path)?).map_err(io::Error::other)?;
    fn clear(nodes: &mut [crate::project::Node], id: &str) -> bool {
        nodes.iter_mut().any(|n| {
            if n.id == id {
                n.meta.deadline = None;
                true
            } else {
                clear(&mut n.children, id)
            }
        })
    }
    if !clear(&mut manifest.binder, id) {
        return Ok(());
    }
    let text = ron::ser::to_string_pretty(&manifest, ron::ser::PrettyConfig::default()).map_err(io::Error::other)?;
    write_atomically(&path, text.as_bytes())
}

/// A date as typed: `2026-12-15`, `Dec 15`, `15 December 2026`,
/// `12/15`, `today`, `tomorrow`, `friday`, `in 3 days`, `in 2 weeks`. A
/// month and day with no year is the next one to come.
pub fn parse(text: &str, today: NaiveDate) -> Option<NaiveDate> {
    let t = text.trim().to_lowercase().replace(',', " ");
    let t = t.trim_end_matches('.');
    if t.is_empty() {
        return None;
    }
    if let Some(d) = crate::stats::parse_date(t) {
        return Some(d);
    }
    match t {
        "today" => return Some(today),
        "tomorrow" => return today.checked_add_days(Days::new(1)),
        _ => {}
    }
    if let Some(rest) = t.strip_prefix("in ") {
        let mut words = rest.split_whitespace();
        let n: u64 = match words.next()? {
            "a" | "one" => 1,
            "two" => 2,
            "three" => 3,
            n => n.parse().ok()?,
        };
        let days = match words.next()?.trim_end_matches('s') {
            "day" => n,
            "week" => n * 7,
            "month" => return today.checked_add_months(chrono::Months::new(n as u32)),
            _ => return None,
        };
        return words.next().is_none().then(|| today.checked_add_days(Days::new(days))).flatten();
    }
    // A weekday: the next one (a week on, if it's today).
    if let Some(weekday) = weekday(t) {
        let ahead = (7 + weekday.num_days_from_monday() as i64 - today.weekday().num_days_from_monday() as i64 - 1) % 7 + 1;
        return today.checked_add_days(Days::new(ahead as u64));
    }
    // A month and a day, either way round, and maybe a year; or 12/15.
    let parts: Vec<&str> = t.split(|c: char| c.is_whitespace() || c == '/').filter(|p| !p.is_empty()).collect();
    let (mut month, mut day, mut year) = (None, None, None);
    // A weekday before a date ("Tue 15 Dec", as it's shown) says nothing more.
    let parts: Vec<&str> = parts.into_iter().filter(|p| weekday(p).is_none()).collect();
    let numbers_only = parts.iter().all(|p| p.chars().all(|c| c.is_ascii_digit()));
    for (i, part) in parts.iter().enumerate() {
        let digits = part.trim_end_matches(|c: char| c.is_alphabetic());
        if let Ok(n) = digits.parse::<u32>() {
            if n > 31 {
                year = Some(n as i32);
            } else if numbers_only && i == 0 && month.is_none() {
                // 12/15 or 12 15: month first, as Americans and Canadians write it.
                month = Some(n);
            } else if day.is_none() {
                day = Some(n);
            } else {
                return None;
            }
        } else if let Some(m) = month_of(part) {
            month = Some(m);
        } else {
            return None;
        }
    }
    let (month, day) = (month?, day?);
    match year {
        Some(y) => NaiveDate::from_ymd_opt(y, month, day),
        None => {
            let this_year = NaiveDate::from_ymd_opt(today.year(), month, day)?;
            if this_year >= today { Some(this_year) } else { NaiveDate::from_ymd_opt(today.year() + 1, month, day) }
        }
    }
}

fn month_of(word: &str) -> Option<u32> {
    const MONTHS: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
    if word.len() < 3 {
        return None;
    }
    let word = word.trim_end_matches('.');
    MONTHS.iter().position(|m| word.starts_with(m) && (word.len() == 3 || full_month(m).starts_with(word))).map(|i| i as u32 + 1)
}

fn full_month(short: &str) -> &'static str {
    match short {
        "jan" => "january",
        "feb" => "february",
        "mar" => "march",
        "apr" => "april",
        "may" => "may",
        "jun" => "june",
        "jul" => "july",
        "aug" => "august",
        "sep" => "september",
        "oct" => "october",
        "nov" => "november",
        _ => "december",
    }
}

fn weekday(word: &str) -> Option<chrono::Weekday> {
    use chrono::Weekday::*;
    let days = [("mon", Mon), ("tue", Tue), ("wed", Wed), ("thu", Thu), ("fri", Fri), ("sat", Sat), ("sun", Sun)];
    let word = word.trim_start_matches("next ");
    days.iter().find(|(short, _)| word.len() >= 3 && word.starts_with(short) && word.chars().all(char::is_alphabetic)).map(|&(_, d)| d)
}

/// The date written out: "Tue 15 Dec 2026" (no year if it's this year).
pub fn written(date: NaiveDate, today: NaiveDate) -> String {
    if date.year() == today.year() { date.format("%a %-d %b").to_string() } else { date.format("%a %-d %b %Y").to_string() }
}

/// How far off it is: "due today", "due tomorrow", "in 5 days", "in 3
/// weeks", "1 day overdue".
pub fn how_soon(date: NaiveDate, today: NaiveDate) -> String {
    let days = (date - today).num_days();
    match days {
        0 => "due today".to_owned(),
        1 => "due tomorrow".to_owned(),
        2..=20 => format!("in {days} days"),
        21..=89 => format!("in {} weeks", days / 7),
        d if d >= 90 => format!("in {} months", d / 30),
        -1 => "1 day overdue".to_owned(),
        d => format!("{} days overdue", -d),
    }
}

/// How pressing it is, for the accent: overdue, within three days, or not
/// yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Urgency {
    Overdue,
    Soon,
    Later,
}

pub fn urgency(date: NaiveDate, today: NaiveDate) -> Urgency {
    match (date - today).num_days() {
        d if d < 0 => Urgency::Overdue,
        0..=3 => Urgency::Soon,
        _ => Urgency::Later,
    }
}

/// Words a day to reach `target` by `date`, counting today: from the
/// words there were when the day began, so the figure holds steady while
/// you write. Due today, or overdue: all of what's left.
pub fn per_day(target: u32, at_start: u32, date: NaiveDate, today: NaiveDate) -> u32 {
    let days_left = ((date - today).num_days() + 1).max(1) as u32;
    target.saturating_sub(at_start).div_ceil(days_left)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(s: &str) -> NaiveDate {
        crate::stats::parse_date(s).unwrap()
    }

    #[test]
    fn reads_dates_as_typed() {
        // A Monday.
        let today = day("2026-11-30");
        let read = |s: &str| parse(s, today).map(|d| d.to_string());
        assert_eq!(read("2026-12-15").as_deref(), Some("2026-12-15"));
        assert_eq!(read("Dec 15").as_deref(), Some("2026-12-15"));
        assert_eq!(read("december 15, 2027").as_deref(), Some("2027-12-15"));
        assert_eq!(read("15 Dec").as_deref(), Some("2026-12-15"));
        assert_eq!(read("15th December").as_deref(), Some("2026-12-15"));
        // As the inspector shows it.
        assert_eq!(read("Tue 15 Dec").as_deref(), Some("2026-12-15"));
        assert_eq!(read("Fri 15 Jan 2027").as_deref(), Some("2027-01-15"));
        assert_eq!(read("12/15").as_deref(), Some("2026-12-15"));
        // A day already gone this year: next year's.
        assert_eq!(read("Jan 10").as_deref(), Some("2027-01-10"));
        assert_eq!(read("today").as_deref(), Some("2026-11-30"));
        assert_eq!(read("tomorrow").as_deref(), Some("2026-12-01"));
        assert_eq!(read("friday").as_deref(), Some("2026-12-04"));
        assert_eq!(read("Mon").as_deref(), Some("2026-12-07"));
        assert_eq!(read("in 3 days").as_deref(), Some("2026-12-03"));
        assert_eq!(read("in 2 weeks").as_deref(), Some("2026-12-14"));
        assert_eq!(read("in a month").as_deref(), Some("2026-12-30"));
        for nonsense in ["", "soon", "Feb 30", "mayhem 3", "in 3 fortnights", "1 2 3"] {
            assert_eq!(read(nonsense), None, "{nonsense}");
        }
    }

    #[test]
    fn says_how_soon() {
        let today = day("2026-11-30");
        let said: Vec<String> = ["2026-11-30", "2026-12-01", "2026-12-05", "2026-12-28", "2027-04-01", "2026-11-29", "2026-11-20"]
            .map(|d| how_soon(day(d), today))
            .to_vec();
        assert_eq!(said, ["due today", "due tomorrow", "in 5 days", "in 4 weeks", "in 4 months", "1 day overdue", "10 days overdue"]);
        assert_eq!(written(day("2026-12-15"), today), "Tue 15 Dec");
        assert_eq!(written(day("2027-01-15"), today), "Fri 15 Jan 2027");
    }

    #[test]
    fn a_days_share_of_a_documents_target() {
        let today = day("2026-12-22");
        // 2,500 words, 1,240 written, due in four days (five, counting today).
        assert_eq!(per_day(2_500, 1_240, day("2026-12-26"), today), 252);
        assert_eq!(per_day(2_500, 1_240, today, today), 1_260, "due today: all of it");
        assert_eq!(per_day(2_500, 1_240, day("2026-12-20"), today), 1_260, "overdue: all of it");
        assert_eq!(per_day(2_500, 3_000, day("2026-12-26"), today), 0, "already there");
    }
}
