//! Log Today: the open project's day of writing, sent to the Writing Log's
//! address on a thread of its own, so the window never waits (see
//! writing_log.rs). From the Project menu, the Statistics window, or a
//! right-click on the status bar's goal ring.

use eframe::egui;

use super::WriterApp;
use crate::stats;
use crate::writing_log::{self, Report};

impl WriterApp {
    /// A Writing Log is set up, and a project's open.
    pub(super) fn can_log(&self) -> bool {
        self.project.is_some() && !self.settings.log_url.trim().is_empty() && !self.log_key.trim().is_empty()
    }

    /// What Log Today would send, as its hover says.
    pub(super) fn log_hint(&self) -> String {
        let minutes = self.stats.minutes(stats::today());
        if minutes == 0 {
            "Send today's writing time to your Writing Log (none yet today)".to_owned()
        } else {
            format!("Send today's writing to your Writing Log: {}", writing_log::minutes_text(minutes))
        }
    }

    /// Send today's minutes and words. Sending again later in the day brings
    /// the same entry up to date.
    pub(super) fn log_today(&mut self, now: f64) {
        if self.log_running.is_some() || !self.can_log() {
            return;
        }
        // What's been typed since the last autosave counts too.
        self.save_all();
        let today = stats::today();
        let minutes = self.stats.minutes(today);
        if minutes == 0 {
            self.set_status("Nothing to log yet: no writing time today".to_owned(), now);
            return;
        }
        let (words, _) = self.today_and_total();
        let Some(project) = self.project.as_mut() else { return };
        if project.manifest.sync_id.is_none() {
            self.manifest_dirty = true;
        }
        let kind = project.manifest.kind.name();
        let report = Report::new(&project.sync_id(), &project.manifest.title, kind, today, minutes, words);
        let (url, key) = (self.settings.log_url.clone(), self.log_key.clone());
        let (send, result) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = send.send(writing_log::send(&url, &key, &report));
        });
        self.log_running = Some(result);
        self.set_status("Logging today\u{2026}".to_owned(), now);
    }

    /// A Log Today finished: say how it went.
    pub(super) fn log_tick(&mut self, ctx: &egui::Context, now: f64) {
        let Some(running) = &self.log_running else { return };
        match running.try_recv() {
            Ok(Ok(said)) => {
                self.log_running = None;
                self.set_status(said, now);
            }
            Ok(Err(why)) => {
                self.log_running = None;
                self.error = Some(why);
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.log_running = None;
                self.error = Some("Log Today stopped before it finished. Try again.".to_owned());
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => ctx.request_repaint_after(std::time::Duration::from_millis(250)),
        }
    }

    pub(super) fn log_running(&self) -> bool {
        self.log_running.is_some()
    }
}
