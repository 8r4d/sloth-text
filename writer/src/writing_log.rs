//! The Writing Log: a project's day of writing (minutes, and its words),
//! sent with one click to a tracker of your own, a web address given in App
//! Settings. Nothing here knows which tracker: it posts a small JSON report
//! any of them can take, with a key as "Authorization: Bearer KEY":
//!
//! ```json
//! { "id": "sloth-k3x9…-20261206", "day": "2026-12-06", "minutes": 45,
//!   "words": 1240, "project": "The Long Winter", "kind": "Novel",
//!   "app": "Sloth Writer" }
//! ```
//!
//! `id` is the project's and the day's, so sending again later that day
//! should bring the tracker's entry up to date rather than add another.
//! `kind` is the project's kind as Project Settings names it. A
//! tracker answers 2xx when it's logged, with a `message` to show if it
//! likes; otherwise an `error` saying what was wrong.

use std::time::Duration;

use chrono::NaiveDate;
use serde_json::{Value, json};

/// A project's day of writing, ready to send.
#[derive(Clone, Debug, PartialEq)]
pub struct Report {
    pub id: String,
    pub day: NaiveDate,
    pub minutes: u32,
    pub words: u32,
    pub project: String,
    /// The project's kind, as Project Settings names it ("Novel").
    pub kind: String,
}

impl Report {
    /// `project_id`: the project's own id (its sync id), the same on every
    /// computer it's synced to.
    pub fn new(project_id: &str, project: &str, kind: &str, day: NaiveDate, minutes: u32, words: u32) -> Self {
        let id = format!("sloth-{project_id}-{}", day.format("%Y%m%d"));
        Report { id, day, minutes, words, project: project.to_owned(), kind: kind.to_owned() }
    }

    pub fn json(&self) -> Value {
        json!({
            "id": self.id,
            "day": crate::stats::key(self.day),
            "minutes": self.minutes,
            "words": self.words,
            "project": self.project,
            "kind": self.kind,
            "app": "Sloth Writer",
        })
    }
}

/// Send it: what the tracker said when it's logged, or why it wasn't.
pub fn send(url: &str, key: &str, report: &Report) -> Result<String, String> {
    let agent: ureq::Agent =
        ureq::Agent::config_builder().http_status_as_error(false).timeout_global(Some(Duration::from_secs(30))).build().into();
    let mut answer = agent
        .post(url.trim())
        .header("Authorization", &format!("Bearer {}", key.trim()))
        .send_json(report.json())
        .map_err(|e| format!("Couldn't reach the Writing Log's address ({e})."))?;
    let status = answer.status().as_u16();
    let body: Value = answer.body_mut().read_json().unwrap_or(Value::Null);
    let said = |field: &str| body.get(field).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned);
    if (200..300).contains(&status) {
        Ok(said("message").unwrap_or_else(|| format!("Logged {}.", minutes_text(report.minutes))))
    } else {
        Err(match (said("error").or_else(|| said("message")), status) {
            (Some(why), _) => format!("The Writing Log said no: {why}"),
            (None, 401 | 403) => "The Writing Log said no: check the key in App Settings.".to_owned(),
            (None, 404) => "Nothing's at the Writing Log's address: check it in App Settings.".to_owned(),
            (None, status) => format!("The Writing Log said no (status {status})."),
        })
    }
}

/// "1 minute", "45 minutes", "1 hr 20 min".
pub fn minutes_text(minutes: u32) -> String {
    match minutes {
        1 => "1 minute".to_owned(),
        m if m < 60 => format!("{m} minutes"),
        m if m % 60 == 0 => format!("{} hr", m / 60),
        m => format!("{} hr {} min", m / 60, m % 60),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;

    fn day() -> NaiveDate {
        crate::stats::parse_date("2026-12-06").unwrap()
    }

    #[test]
    fn a_report_is_the_projects_and_the_days() {
        let report = Report::new("k3x9q2", "The Long Winter", "Novel", day(), 45, 1240);
        assert_eq!(report.id, "sloth-k3x9q2-20261206");
        let sent = report.json();
        assert_eq!(sent["day"], "2026-12-06");
        assert_eq!(sent["minutes"], 45);
        assert_eq!(sent["words"], 1240);
        assert_eq!(sent["project"], "The Long Winter");
        assert_eq!(sent["kind"], "Novel");
        // Ids a tracker can take: letters, digits and dashes, 36 at most.
        let long = Report::new(&crate::project::random_id(16), "x", "Writing", day(), 1, 0).id;
        assert!(long.len() <= 36 && long.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'), "{long}");
    }

    #[test]
    fn minutes_read_as_time() {
        assert_eq!(minutes_text(1), "1 minute");
        assert_eq!(minutes_text(45), "45 minutes");
        assert_eq!(minutes_text(120), "2 hr");
        assert_eq!(minutes_text(80), "1 hr 20 min");
    }

    /// A tracker that answers once, with `status` and `body`, and hands
    /// back what it was sent.
    fn tracker(status: u16, body: &'static str) -> (String, std::thread::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/api.php?action=log", listener.local_addr().unwrap());
        let handle = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let (mut head, mut length) = (String::new(), 0);
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                if let Some(n) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    length = n.trim().parse().unwrap();
                }
                if line == "\r\n" {
                    break;
                }
                head.push_str(&line);
            }
            let mut sent = vec![0; length];
            reader.read_exact(&mut sent).unwrap();
            let reply = format!("HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
            stream.write_all(reply.as_bytes()).unwrap();
            format!("{head}\n{}", String::from_utf8(sent).unwrap())
        });
        (url, handle)
    }

    #[test]
    fn sent_with_the_key_and_the_trackers_message_shown() {
        let (url, got) = tracker(200, r#"{"message": "Added 45 minutes to Writing"}"#);
        let report = Report::new("k3x9q2", "The Long Winter", "Novel", day(), 45, 1240);
        assert_eq!(send(&url, " the-key ", &report), Ok("Added 45 minutes to Writing".to_owned()));
        let got = got.join().unwrap();
        assert!(got.starts_with("POST /api.php?action=log "), "{got}");
        assert!(got.to_ascii_lowercase().contains("authorization: bearer the-key\r\n"), "{got}");
        let body: Value = serde_json::from_str(got.split_once("\n\n").unwrap().1).unwrap();
        assert_eq!(body, report.json());

        // A tracker with nothing to say.
        let (url, _) = tracker(201, "");
        assert_eq!(send(&url, "k", &report), Ok("Logged 45 minutes.".to_owned()));
    }

    #[test]
    fn a_refusal_says_why() {
        let report = Report::new("k3x9q2", "The Long Winter", "Novel", day(), 45, 1240);
        let (url, _) = tracker(404, r#"{"error": "There's no Writing discipline to log it in."}"#);
        assert_eq!(send(&url, "k", &report), Err("The Writing Log said no: There's no Writing discipline to log it in.".to_owned()));
        let (url, _) = tracker(403, "<html>Forbidden</html>");
        assert_eq!(send(&url, "k", &report), Err("The Writing Log said no: check the key in App Settings.".to_owned()));
        // Nobody there.
        let closed = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/", closed.local_addr().unwrap());
        drop(closed);
        assert!(send(&url, "k", &report).unwrap_err().starts_with("Couldn't reach"));
    }
}
