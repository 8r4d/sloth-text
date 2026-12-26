//! Slow Pages on the start screen: its tile, while today's words are
//! short of the goal, and the popup to write them in. See slow_pages.rs.

use std::path::PathBuf;

use chrono::NaiveDate;
use eframe::egui::{self, RichText};

use super::WriterApp;
use super::projects_ui::{TILE, TileChoice, kind_color, paint_calendar};
use crate::project::Kind;
use crate::slow_pages;
use crate::stats;

/// How often Slow Pages syncs with the web helper, in seconds (and when
/// Writer starts, and soon after anything's written).
const WEB_SECONDS: f64 = 300.0;

/// Where words written but not yet added are kept between runs.
pub(super) const DRAFT_KEY: &str = "slow_pages_draft";

/// The popup, open: what's been written in it so far.
pub(super) struct SlowPopup {
    pub(super) text: String,
    /// Put the cursor in the text on the next frame.
    focus: bool,
    /// The last keystroke, for the writing time (see stats.rs).
    pub(super) last_typing: Option<f64>,
}

/// Where Slow Pages stands today, for its tile and its card.
#[derive(Clone, Copy)]
pub(super) struct SlowStatus {
    /// The project's made (otherwise the tile offers to start).
    pub(super) set_up: bool,
    pub(super) words: usize,
    pub(super) goal: usize,
    /// Days in a row before today with the goal met.
    pub(super) streak: u32,
}

impl SlowStatus {
    /// Under the title: how far today's come.
    pub(super) fn detail(&self) -> String {
        match (self.set_up, self.words) {
            (false, _) => "A few words every day".to_owned(),
            (true, 0) => format!("{} words to go today", stats::thousands(self.goal as u32)),
            (true, w) => format!("{} of {} words today", stats::thousands(w as u32), stats::thousands(self.goal as u32)),
        }
    }

    /// The run so far, if there is one: "5 days in a row".
    pub(super) fn run(&self) -> Option<String> {
        match self.streak {
            0 => None,
            1 => Some("1 day so far".to_owned()),
            n => Some(format!("{n} days in a row")),
        }
    }

    pub(super) fn title(&self) -> &'static str {
        if self.set_up { slow_pages::TITLE } else { "Start Slow Pages" }
    }

    /// For VoiceOver (and tests).
    pub(super) fn summary(&self) -> String {
        format!("{}, {}", self.title(), self.detail())
    }
}

impl WriterApp {
    /// The project, if it's set and still there.
    pub(super) fn slow_root(&self) -> Option<PathBuf> {
        let root = PathBuf::from(self.settings.slow_pages_root.as_deref()?);
        root.join(crate::project::MANIFEST_FILE).is_file().then_some(root)
    }

    /// The open project is the Slow Pages one.
    pub(super) fn slow_is_open(&self) -> bool {
        self.slow_root().is_some_and(|root| self.project.as_ref().is_some_and(|p| p.root == root))
    }

    /// An entry from the web's Slow Pages card, come in with a sync while
    /// the journal's open here: under its own day in that month's document
    /// (made if need be, and in its tab if it's open), counted on that day.
    pub(super) fn take_slow_web_entry(&mut self, date: NaiveDate, entry: &str) -> bool {
        let Some(project) = self.project.as_mut() else { return false };
        let Ok(id) = slow_pages::month_document(project, date) else { return false };
        let Some(path) = project.file_path(&id) else { return false };
        self.manifest_dirty = true;
        let tab = self.open.get(&id).copied();
        let old = match tab.and_then(|t| self.docs.get(t)) {
            Some(tab) => tab.doc.text.clone(),
            None => crate::project::read_text(&path).unwrap_or_default(),
        };
        let text = slow_pages::add_entry(&old, date, entry);
        let saved = match tab.and_then(|t| self.docs.get_mut(t)) {
            Some(tab) => {
                tab.doc.text = text.clone();
                tab.doc.save().is_ok()
            }
            None => sloth_core::document::write_atomically(&path, text.as_bytes()).is_ok(),
        };
        if !saved {
            return false;
        }
        // The document's count follows; the words are the entry's day's, not today's.
        self.note_moved(&id, &text);
        self.stats.add(date, slow_pages::day_words(&text, date) as i64 - slow_pages::day_words(&old, date) as i64);
        self.stats_dirty = true;
        self.slow_words = None;
        true
    }

    /// Where Slow Pages stands today, or `None` when it's off or today's
    /// words are written. Read once, then kept until something's written,
    /// a project closes or the day turns.
    pub(super) fn slow_status(&mut self) -> Option<SlowStatus> {
        if !self.settings.slow_pages {
            return None;
        }
        let today = stats::today();
        let goal = self.settings.slow_pages_goal.max(1) as usize;
        let root = self.slow_root();
        let (words, streak) = match self.slow_words {
            Some((day, words, streak)) if day == today => (words, streak),
            _ => {
                let words = root.as_ref().and_then(|r| slow_pages::words_on(r, today)).unwrap_or(0);
                let streak = root.as_ref().map_or(0, |r| slow_pages::streak(r, today, goal as u32));
                self.slow_words = Some((today, words, streak));
                (words, streak)
            }
        };
        let status = SlowStatus { set_up: root.is_some(), words, goal, streak };
        (!status.set_up || words < goal).then_some(status)
    }

    /// The tile on its own, for a start screen with no recent projects
    /// (otherwise it's with the deadlines, or a card in the card file).
    pub(super) fn slow_pages_tile(&mut self, ui: &mut egui::Ui) {
        let Some(status) = self.slow_status() else { return };
        let mut todo = None;
        ui.horizontal(|ui| {
            ui.add_space(((ui.available_width() - TILE.x) / 2.0).max(0.0));
            todo = tile(ui, &status);
        });
        ui.add_space(10.0);
        let root = self.slow_root().unwrap_or_default();
        self.act_on(ui.ctx(), todo.map(|t| (root, t)));
    }

    /// Open the popup; the first time, make the project first.
    pub(super) fn open_slow_pages(&mut self) {
        if self.slow_root().is_none() && !self.set_up_slow_pages() {
            return;
        }
        if self.slow_popup.is_none() {
            let text = self.slow_draft.take().unwrap_or_default();
            self.slow_popup = Some(SlowPopup { text, focus: true, last_typing: None });
        }
    }

    /// Ask where the project goes, and make it. Returns whether it's made.
    fn set_up_slow_pages(&mut self) -> bool {
        let Some(root) = rfd::FileDialog::new()
            .set_title("Where Should Slow Pages Live?")
            .set_file_name(slow_pages::TITLE)
            .save_file()
        else {
            return false;
        };
        self.make_slow_pages(root)
    }

    /// Make the project at `root` and remember it.
    pub(super) fn make_slow_pages(&mut self, root: PathBuf) -> bool {
        match slow_pages::create(&root, self.settings.slow_pages_goal.max(1)) {
            Ok(_) => {
                self.settings.slow_pages_root = Some(root.display().to_string());
                self.slow_words = None;
                true
            }
            Err(e) => {
                self.error = Some(format!("Couldn't make the Slow Pages project: {e}"));
                false
            }
        }
    }

    /// The popup: today's date, a page to write on, and the count toward
    /// the goal. Done adds the words to the month's document; closing it
    /// any other way keeps them here for later.
    pub(super) fn slow_pages_popup(&mut self, ctx: &egui::Context) {
        let Some(popup) = self.slow_popup.as_mut() else { return };
        let today = stats::today();
        let goal = self.settings.slow_pages_goal.max(1) as usize;
        let before = self.slow_words.filter(|(d, ..)| *d == today).map_or(0, |(_, w, _)| w);
        let mut open = true;
        let mut done = false;
        let mut later = false;
        egui::Window::new(format!("Slow Pages \u{b7} {}", today.format("%A, %-d %B")))
            .id(egui::Id::unique("slow-pages"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(520.0)
            .pivot(egui::Align2::CENTER_CENTER)
            .default_pos(ctx.content_rect().center())
            .show(ctx, |ui| {
                ui.set_width(520.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(prompt(today)).weak().italics());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| super::about_ui::help_button(ui, "slow-pages"));
                });
                ui.add_space(6.0);
                let field = ui.add(
                    egui::TextEdit::multiline(&mut popup.text)
                        .hint_text("Whatever's there. No one's grading it.")
                        .font(egui::FontId::proportional(16.0))
                        .desired_rows(12)
                        .desired_width(f32::INFINITY),
                );
                // The time it takes counts as writing, for the Writing Log.
                if field.changed() {
                    let now = ui.input(|i| i.time);
                    self.slow_seconds += stats::typing_gap(popup.last_typing, now);
                    popup.last_typing = Some(now);
                }
                // Until it takes: a new window's first frame is only for sizing.
                if popup.focus {
                    field.request_focus();
                    popup.focus = !field.has_focus();
                }
                ui.add_space(6.0);
                let now = before + crate::app::inspector::count_words(&popup.text);
                ui.horizontal(|ui| {
                    let reached = now >= goal;
                    let count = format!("{} of {} words today", stats::thousands(now as u32), stats::thousands(goal as u32));
                    let count = if reached { RichText::new(format!("{count} \u{2714}")).color(kind_color(Kind::Journal)) } else { RichText::new(count).weak() };
                    ui.label(count);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let command_enter = ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Enter));
                        let has_words = !popup.text.trim().is_empty();
                        let hint = sloth_core::keys::shown("Add it to this month\u{2019}s page (\u{2318}Return)");
                        if ui.add_enabled(has_words, egui::Button::new("Done")).on_hover_text(hint).clicked() || (has_words && command_enter) {
                            done = true;
                        }
                        if ui.button("Later").on_hover_text("Put it away; what you've written waits here until you're back").clicked() {
                            later = true;
                        }
                    });
                });
                let bar = ui.allocate_space(egui::vec2(ui.available_width(), 3.0)).1;
                let accent = kind_color(Kind::Journal);
                ui.painter().rect_filled(bar, 1.5, accent.gamma_multiply(0.18));
                let share = (now as f32 / goal as f32).clamp(0.0, 1.0);
                ui.painter().rect_filled(egui::Rect::from_min_size(bar.min, egui::vec2(bar.width() * share, bar.height())), 1.5, accent.gamma_multiply(0.85));
            });
        if done {
            self.save_slow_entry();
        } else if later || !open || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            // Kept: the words wait until it's opened again (saved with the
            // app's state, so through a quit too).
            self.slow_draft = self.slow_popup.take().map(|p| p.text).filter(|t| !t.trim().is_empty());
        }
    }

    /// Now and then, Slow Pages with the web helper: today's figures out,
    /// what was written on the web in (see `slow_pages::sync_web`). On a
    /// thread, so the window never waits. Not while the project's open,
    /// here or on another computer: what's in it is theirs to change.
    pub(super) fn slow_web_tick(&mut self, ctx: &egui::Context, now: f64) {
        if let Some(running) = &self.slow_web {
            match running.try_recv() {
                Ok(Ok(came_in)) => {
                    self.slow_web = None;
                    if came_in > 0 {
                        // Read again, and the web sent the figures with them in.
                        self.slow_words = None;
                        if let Some(root) = self.slow_root() {
                            self.tile_facts.remove(&root);
                        }
                        self.slow_web_soon = true;
                    }
                }
                // Offline, or the helper said no: try again next time.
                Ok(Err(_)) | Err(std::sync::mpsc::TryRecvError::Disconnected) => self.slow_web = None,
                Err(std::sync::mpsc::TryRecvError::Empty) => ctx.request_repaint_after(std::time::Duration::from_millis(500)),
            }
            return;
        }
        if !self.settings.slow_pages || self.settings.helper_url.trim().is_empty() || self.helper_token.trim().is_empty() {
            return;
        }
        let Some(root) = self.slow_root() else { return };
        let due = std::mem::take(&mut self.slow_web_soon) || self.slow_web_at.is_none_or(|at| now - at >= WEB_SECONDS);
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(WEB_SECONDS));
        if !due || self.project.as_ref().is_some_and(|p| p.root == root) || matches!(crate::lock::holder(&root), crate::lock::Holder::Other(_)) {
            return;
        }
        self.slow_web_at = Some(now);
        let (url, token) = (self.settings.helper_url.clone(), self.helper_token.clone());
        let goal = self.settings.slow_pages_goal.max(1);
        let (send, result) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut helper = crate::sync::Http::new(&url, &token);
            let _ = send.send(slow_pages::sync_web(&mut helper, &root, stats::today(), goal));
        });
        self.slow_web = Some(result);
    }

    /// Done: the words into the month's document, under today.
    fn save_slow_entry(&mut self) {
        let Some(root) = self.slow_root() else {
            self.error = Some("The Slow Pages project isn't where it was. Choose it again in Settings.".to_owned());
            return;
        };
        if let crate::lock::Holder::Other(lock) = crate::lock::holder(&root) {
            self.error = Some(format!("Slow Pages is open on {}. Close it there, then try again; your words are still here.", lock.host));
            return;
        }
        if self.project.as_ref().is_some_and(|p| p.root == root) {
            self.error = Some("Slow Pages is open here: write in it there, or close it first; your words are still here.".to_owned());
            return;
        }
        let Some(popup) = self.slow_popup.as_ref() else { return };
        let today = stats::today();
        // The time it took goes in with the words, so Log Today from Slow
        // Pages sends it.
        match slow_pages::write_entry(&root, today, &popup.text, self.slow_seconds.round() as u32) {
            Ok(words) => {
                self.slow_seconds = 0.0;
                self.slow_popup = None;
                self.slow_draft = None;
                let goal = self.settings.slow_pages_goal.max(1);
                let streak = slow_pages::streak(&root, today, goal);
                self.slow_words = Some((today, words, streak));
                self.tile_facts.remove(&root);
                // The web's card catches up.
                self.slow_web_soon = true;
                // Short of the goal, the tile says how far; met, it's gone, so say so.
                if words >= goal as usize {
                    let run = if streak > 1 { format!(" That\u{2019}s {streak} days in a row.") } else { String::new() };
                    self.notice = Some(format!("Today\u{2019}s Slow Pages are written.{run} See you tomorrow."));
                }
            }
            Err(e) => self.error = Some(format!("Couldn't save to Slow Pages: {e}")),
        }
    }
}

/// A gentle nudge to start, one a day.
fn prompt(day: NaiveDate) -> &'static str {
    const PROMPTS: [&str; 7] = [
        "What's on your mind this morning?",
        "Start with what you can hear right now.",
        "What's been hanging around in your head?",
        "Write down yesterday, slowly.",
        "What are you putting off, and why?",
        "Something small you noticed lately.",
        "Keep the pen moving. Anything will do.",
    ];
    PROMPTS[chrono::Datelike::ordinal0(&day) as usize % PROMPTS.len()]
}

/// The right-click menu, on the tile and the card.
pub(super) fn slow_menu(ui: &mut egui::Ui, set_up: bool, choice: &mut Option<TileChoice>) {
    if ui.button("Write\u{2026}").clicked() {
        *choice = Some(TileChoice::SlowPages);
        ui.close();
    }
    if set_up && ui.button("Open Project").clicked() {
        *choice = Some(TileChoice::Open);
        ui.close();
    }
    ui.separator();
    if ui.button("Settings\u{2026}").on_hover_text("The daily goal, where it lives, or turn it off").clicked() {
        *choice = Some(TileChoice::SlowSettings);
        ui.close();
    }
}

fn hint(status: &SlowStatus) -> &'static str {
    if status.set_up { "A few unhurried words for today" } else { "A journal of its own, a little every day: choose where it lives, then write" }
}

/// The tile: a calendar page for today, and the words so far against the
/// goal. Click to write; right-click for the project or Settings.
pub(super) fn tile(ui: &mut egui::Ui, status: &SlowStatus) -> Option<TileChoice> {
    let (rect, response) = ui.allocate_exact_size(TILE, egui::Sense::click());
    let today = stats::today();
    let summary = status.summary();
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &summary));
    let response = response.on_hover_text(hint(status));
    let mut choice = None;
    if response.clicked() {
        choice = Some(TileChoice::SlowPages);
    }
    response.context_menu(|ui| slow_menu(ui, status.set_up, &mut choice));

    if ui.is_rect_visible(rect) {
        let hovered = response.hovered();
        let accent = kind_color(Kind::Journal);
        let painter = ui.painter_at(rect.expand(2.0));
        let line = if hovered { accent.gamma_multiply(0.9) } else { ui.visuals().widgets.noninteractive.bg_stroke.color };
        painter.rect(rect, 10.0, ui.visuals().extreme_bg_color, egui::Stroke::new(if hovered { 1.5 } else { 1.0 }, line), egui::StrokeKind::Inside);
        let strip = egui::Rect::from_min_max(rect.left_top() + egui::vec2(0.0, 10.0), egui::pos2(rect.left() + 3.0, rect.bottom() - 10.0));
        painter.rect_filled(strip, 1.5, accent);

        let inner = rect.shrink2(egui::vec2(14.0, 12.0));
        paint_calendar(ui, &painter, egui::Rect::from_min_size(inner.left_top(), egui::vec2(34.0, 38.0)), today, accent, 1.0);
        let strong = ui.visuals().strong_text_color();
        let weak = ui.visuals().weak_text_color();
        let layout = |text: &str, size: f32, color: egui::Color32, width: f32| {
            let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), egui::FontId::proportional(size), color);
            job.wrap = egui::text::TextWrapping::truncate_at_width(width);
            ui.fonts_mut(|f| f.layout_job(job))
        };
        // By the calendar: the run so far, or the day.
        let beside = status.run().unwrap_or_else(|| today.format("%A").to_string());
        let day = layout(&format!("{} {beside}", Kind::Journal.icon()), 10.5, weak, inner.width() - 44.0);
        painter.galley(egui::pos2(inner.left() + 44.0, inner.top() + 2.0), day, weak);
        let title = layout(status.title(), 15.0, strong, inner.width());
        let detail = layout(&status.detail(), 11.0, weak, inner.width());
        let detail_top = inner.bottom() - detail.size().y;
        painter.galley(egui::pos2(inner.left(), detail_top - 2.0 - title.size().y), title, strong);
        painter.galley(egui::pos2(inner.left(), detail_top), detail, weak);
        if status.set_up {
            let bar = egui::Rect::from_min_max(egui::pos2(rect.left() + 10.0, rect.bottom() - 5.0), egui::pos2(rect.right() - 10.0, rect.bottom() - 3.0));
            progress(&painter, bar, status, accent, 1.0);
        }
    }
    choice
}

/// Today's words against the goal, as a thin bar.
fn progress(painter: &egui::Painter, bar: egui::Rect, status: &SlowStatus, accent: egui::Color32, fade: f32) {
    painter.rect_filled(bar, 1.0, accent.gamma_multiply(0.18 * fade));
    let done = (status.words as f32 / status.goal as f32).clamp(0.0, 1.0);
    painter.rect_filled(egui::Rect::from_min_size(bar.min, egui::vec2(bar.width() * done, bar.height())), 1.0, accent.gamma_multiply(0.85 * fade));
}

/// Slow Pages as the card file's front card: an index card with today's
/// calendar page, the run so far, and today's words against the goal.
/// Click to write; right-click for its menu.
pub(super) fn slow_card(ui: &mut egui::Ui, painter: &egui::Painter, rect: egui::Rect, id: egui::Id, status: &SlowStatus, accent: egui::Color32, fade: f32) -> Option<TileChoice> {
    let visuals = ui.visuals().clone();
    let strong = visuals.strong_text_color().gamma_multiply(fade);
    let weak = visuals.weak_text_color().gamma_multiply(fade);
    // Drawn larger with the card file (see card_file_ui.rs).
    let k = rect.height() / super::card_file_ui::CARD.y;
    let inner = rect.shrink2(egui::vec2(22.0, 16.0) * k);
    let today = stats::today();

    let response = ui.interact(rect, id, egui::Sense::click());
    let summary = status.summary();
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &summary));
    let response = response.on_hover_text(hint(status));
    let mut choice = None;
    if response.clicked() {
        choice = Some(TileChoice::SlowPages);
    }
    response.context_menu(|ui| slow_menu(ui, status.set_up, &mut choice));
    if response.hovered() {
        painter.rect_stroke(rect, 6.0 * k, egui::Stroke::new(1.5, accent.gamma_multiply(0.8 * fade)), egui::StrokeKind::Inside);
    }

    // The index card's ruled line under the heading.
    let rule = rect.top() + 58.0 * k;
    painter.line_segment([egui::pos2(rect.left() + 1.0, rule), egui::pos2(rect.right() - 1.0, rule)], egui::Stroke::new(1.0, accent.gamma_multiply(0.7 * fade)));
    paint_calendar(ui, painter, egui::Rect::from_min_size(inner.left_top(), egui::vec2(36.0, 40.0) * k), today, accent, fade);
    let fit = |text: &str, size: f32, c: egui::Color32, width: f32| {
        let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), egui::FontId::proportional(size), c);
        job.wrap = egui::text::TextWrapping::truncate_at_width(width);
        ui.fonts_mut(|f| f.layout_job(job))
    };
    let heading = fit(&today.format("%A, %-d %B").to_string(), 15.0 * k, strong, inner.width() - 50.0 * k);
    painter.galley(egui::pos2(inner.left() + 48.0 * k, inner.top() + 2.0 * k), heading, strong);
    let beside = status.run().unwrap_or_else(|| "A little every day".to_owned());
    let run = fit(&format!("{} {beside}", Kind::Journal.icon()), 11.5 * k, weak, inner.width() - 50.0 * k);
    painter.galley(egui::pos2(inner.left() + 48.0 * k, inner.top() + 22.0 * k), run, weak);

    let title = fit(status.title(), 24.0 * k, strong, inner.width());
    painter.galley(egui::pos2(inner.center().x - title.size().x / 2.0, rule + 18.0 * k), title, strong);
    let detail = fit(&status.detail(), 12.5 * k, weak, inner.width());
    let y = rule + 58.0 * k;
    painter.galley(egui::pos2(inner.center().x - detail.size().x / 2.0, y), detail, weak);
    if status.set_up {
        let bar = egui::Rect::from_min_size(egui::pos2(inner.left() + 60.0 * k, y + 24.0 * k), egui::vec2(inner.width() - 120.0 * k, 2.0 * k));
        progress(painter, bar, status, accent, fade);
    }
    choice
}
