//! Reckonings in the window: New Reckoning in the binder, and each line's
//! answer (reckon.rs) in a column beside the text, at its line's height.

use eframe::egui::{self, Rect, RichText, UiBuilder};

use super::WriterApp;
use crate::reckon::{self, Answer};

/// The answers' column at its widest, and the gap before it.
const COLUMN: f32 = 230.0;
pub(super) const GAP: f32 = 16.0;

/// The answers' column, out of `room` for it and the text: narrower in a
/// narrow window, so the text keeps most of it.
pub(super) fn column_width(room: f32) -> f32 {
    (room * 0.4).clamp(120.0, COLUMN)
}

/// Shown in a new Reckoning, for a start.
const STARTER: &str = "<!-- A sum on each line, its answer on the right. Name one to use it further down: the trial = Day 1 + 9 days. Help \u{2192} The Reckoner has the rest. -->\n\n";

/// A Reckoning's answers, and where each line with one starts (bytes), for
/// the editor to say where they are on screen.
pub(super) struct Reckoned {
    pub answers: Vec<Answer>,
    pub starts: Vec<usize>,
}

/// The answers for `text`, by the lines that have one.
pub(super) fn reckoned(text: &str) -> Reckoned {
    let mut starts = Vec::new();
    let mut answers = Vec::new();
    let mut at = 0;
    for (line, answer) in text.split('\n').zip(reckon::reckon(text)) {
        if let Some(a) = answer.filter(|a| !a.text.is_empty() || a.redefined) {
            starts.push(at);
            answers.push(a);
        }
        at += line.len() + 1;
    }
    Reckoned { answers, starts }
}

impl WriterApp {
    /// New Reckoning: a document of sums beside `near`, left out of
    /// compiling, named by typing as a new document is.
    pub(super) fn new_reckoning(&mut self, near: Option<String>) {
        let place = self.place_near(near.as_deref());
        let Some(project) = self.project.as_mut() else { return };
        let id = match project.add_document(&place, "Reckoning") {
            Ok(id) => id,
            Err(e) => {
                self.error = Some(e.to_string());
                return;
            }
        };
        let meta = project.node(&id).map(|n| n.meta.clone()).unwrap_or_default();
        project.set_meta(&id, crate::project::Meta { reckoner: true, exclude_from_compile: true, ..meta });
        if let Some(path) = project.file_path(&id)
            && let Err(e) = sloth_core::document::write_atomically(&path, STARTER.as_bytes())
        {
            self.error = Some(format!("Couldn't start the Reckoning: {e}"));
        }
        self.manifest_dirty = true;
        self.select(id.clone());
        self.start_rename(&id);
    }

    /// The document showing is a Reckoning.
    pub(super) fn showing_reckoning(&self) -> bool {
        let Some(id) = self.selected.as_deref() else { return false };
        self.open.contains_key(id) && self.project.as_ref().and_then(|p| p.node(id)).is_some_and(|n| n.meta.reckoner)
    }

    /// Each answer beside its line, in `column`, at the tops the editor
    /// gave for the lines' starts.
    pub(super) fn reckon_answers(&self, ui: &mut egui::Ui, column: Rect, reckoned: &Reckoned, tops: &[f32]) {
        // Typed into this frame: line up again next frame.
        if reckoned.answers.len() != tops.len() {
            ui.ctx().request_repaint();
            return;
        }
        let clip = column.intersect(ui.clip_rect());
        let warn = ui.visuals().warn_fg_color;
        for (answer, &top) in reckoned.answers.iter().zip(tops) {
            if top > clip.bottom() || top + 40.0 < clip.top() {
                continue;
            }
            let mut cell = ui.new_child(
                UiBuilder::new()
                    .id_salt(("reckon-answer", top as i64))
                    .max_rect(Rect::from_min_size(egui::pos2(column.left(), top + 6.0), egui::vec2(column.width(), 40.0)))
                    .layout(egui::Layout::left_to_right(egui::Align::Min)),
            );
            cell.set_clip_rect(clip);
            if answer.redefined {
                cell.label(RichText::new("\u{2022}").weak()).on_hover_text(answer.hover.clone().unwrap_or_default());
            }
            let text = if answer.error { RichText::new(&answer.text).color(warn) } else { RichText::new(&answer.text).weak() };
            let shown = cell.add(egui::Label::new(text).selectable(!answer.error).truncate());
            if let Some(why) = answer.hover.as_ref().filter(|_| !answer.redefined || answer.error) {
                shown.on_hover_text(why);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_are_placed_at_their_lines_starts() {
        let text = "# Sums\nx = 2 + 3\nprose here\ny = x * 2";
        let r = reckoned(text);
        assert_eq!(r.answers.iter().map(|a| a.text.as_str()).collect::<Vec<_>>(), ["5", "10"]);
        assert_eq!(r.starts, [7, 28]);
        assert_eq!(&text[r.starts[1]..], "y = x * 2");
    }
}
