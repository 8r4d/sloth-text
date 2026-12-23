//! Moss's window: a quiet box for a few words for one project, opened from
//! the sprig on its tile or card on the start screen. Done adds them to the
//! project's Moss (see moss.rs); Later keeps them for next time, through a
//! quit too.

use std::collections::HashMap;
use std::path::PathBuf;

use eframe::egui::{self, RichText};

use super::WriterApp;
use crate::stats;

/// Where the words not yet added are kept, by project, between runs.
pub(super) const DRAFTS_KEY: &str = "moss_drafts";

/// The window, open for a project.
pub(super) struct MossPopup {
    pub(super) root: PathBuf,
    title: String,
    pub(super) text: String,
    /// Put the cursor in the text on the next frame.
    focus: bool,
    /// The last keystroke, for the writing time (see stats.rs).
    pub(super) last_typing: Option<f64>,
}

/// Words put away with Later, and the time they took, by project.
#[derive(Default)]
pub(super) struct MossDrafts {
    pub(super) text: HashMap<PathBuf, String>,
    pub(super) seconds: HashMap<PathBuf, f64>,
}

/// The sprig on a tile or card that opens Moss, in `rect`. Faint until
/// the pointer's over what it sits on (`lit`), the accent when over it.
/// Drawn over the tile, not laid out: it takes no room of its own.
pub(super) fn sprig(ui: &mut egui::Ui, rect: egui::Rect, lit: bool, title: &str) -> bool {
    let response = ui.interact(rect, ui.scope_id().with(("moss", title)), egui::Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Moss for {title}")));
    let visuals = ui.visuals();
    let color = if response.hovered() {
        visuals.hyperlink_color
    } else {
        visuals.weak_text_color().gamma_multiply(if lit { 1.0 } else { 0.45 })
    };
    ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, crate::icons::SPRIG, egui::FontId::proportional(rect.height() * 0.7), color);
    response.on_hover_text(format!("Moss: a few words for {title}, without opening it")).clicked()
}

impl WriterApp {
    /// Open Moss for a project, with what was put away for it.
    pub(super) fn open_moss(&mut self, root: PathBuf) {
        if self.moss_popup.as_ref().is_some_and(|p| p.root == root) {
            return;
        }
        self.put_moss_away();
        let title = super::projects_ui::title_of(&root).map_or_else(|| root.file_name().unwrap_or_default().to_string_lossy().into_owned(), |(t, _)| t);
        let text = self.moss_drafts.text.remove(&root).unwrap_or_default();
        self.moss_popup = Some(MossPopup { root, title, text, focus: true, last_typing: None });
    }

    /// Put the open window's words away for next time.
    fn put_moss_away(&mut self) {
        if let Some(popup) = self.moss_popup.take()
            && !popup.text.trim().is_empty()
        {
            self.moss_drafts.text.insert(popup.root, popup.text);
        }
    }

    pub(super) fn moss_window(&mut self, ctx: &egui::Context) {
        let Some(popup) = self.moss_popup.as_mut() else { return };
        let mut open = true;
        let (mut done, mut later) = (false, false);
        let seconds = self.moss_drafts.seconds.entry(popup.root.clone()).or_default();
        egui::Window::new(format!("{} Moss \u{b7} {}", crate::icons::SPRIG, popup.title))
            .id(egui::Id::unique("moss"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(520.0)
            .pivot(egui::Align2::CENTER_CENTER)
            .default_pos(ctx.content_rect().center())
            .show(ctx, |ui| {
                ui.set_width(520.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("A line, an idea, a scene's first sentence. No blank page here.").weak().italics());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| super::about_ui::help_button(ui, "moss"));
                });
                ui.add_space(6.0);
                let field = ui.add(
                    egui::TextEdit::multiline(&mut popup.text)
                        .hint_text("Whatever's there.")
                        .font(egui::FontId::proportional(16.0))
                        .desired_rows(10)
                        .desired_width(f32::INFINITY),
                );
                // The time it takes counts as writing, for the Writing Log.
                if field.changed() {
                    let now = ui.input(|i| i.time);
                    *seconds += stats::typing_gap(popup.last_typing, now);
                    popup.last_typing = Some(now);
                }
                // Until it takes: a new window's first frame is only for sizing.
                if popup.focus {
                    field.request_focus();
                    popup.focus = !field.has_focus();
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let words = super::inspector::count_words(&popup.text);
                    ui.label(RichText::new(format!("{} word{}", stats::thousands(words as u32), if words == 1 { "" } else { "s" })).weak());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let command_enter = ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Enter));
                        let has_words = !popup.text.trim().is_empty();
                        let hint = sloth_core::keys::shown("Add it to the project\u{2019}s Moss, in Notes (\u{2318}Return)");
                        if ui.add_enabled(has_words, egui::Button::new("Done")).on_hover_text(hint).clicked() || (has_words && command_enter) {
                            done = true;
                        }
                        if ui.button("Later").on_hover_text("Put it away; what you've written waits here until you're back").clicked() {
                            later = true;
                        }
                    });
                });
            });
        if done {
            self.save_moss();
        } else if later || !open || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.put_moss_away();
        }
    }

    /// Done: the words into the project's Moss.
    fn save_moss(&mut self) {
        let Some(popup) = self.moss_popup.as_ref() else { return };
        let root = popup.root.clone();
        if let crate::lock::Holder::Other(lock) = crate::lock::holder(&root) {
            self.error = Some(format!("{} is open on {}. Close it there, then try again; your words are still here.", popup.title, lock.host));
            return;
        }
        if self.project.as_ref().is_some_and(|p| p.root == root) {
            self.error = Some(format!("{} is open here: write in its Moss there; your words are still here.", popup.title));
            return;
        }
        let seconds = self.moss_drafts.seconds.get(&root).copied().unwrap_or(0.0).round() as u32;
        match crate::moss::add(&root, chrono::Local::now().naive_local(), &popup.text, seconds) {
            Ok(_) => {
                self.moss_popup = None;
                self.moss_drafts.seconds.remove(&root);
                self.tile_facts.remove(&root);
            }
            Err(e) => self.error = Some(format!("Couldn't add it to Moss: {e}")),
        }
    }

    /// What's kept between runs: the words not yet added, by project.
    pub(super) fn moss_drafts_to_keep(&self) -> HashMap<PathBuf, String> {
        let mut kept = self.moss_drafts.text.clone();
        if let Some(popup) = self.moss_popup.as_ref().filter(|p| !p.text.trim().is_empty()) {
            kept.insert(popup.root.clone(), popup.text.clone());
        }
        kept
    }
}
