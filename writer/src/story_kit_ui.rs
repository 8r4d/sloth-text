//! New Short Story…: a project ready for one story, from the start screen.
//! Its title, how long it's meant to be and, if it's due, when; then
//! where it lives. See `story::make_story`.

use eframe::egui::{self, RichText};

use super::WriterApp;
use crate::story::{self, NewStory, STORY_TARGETS};

/// The window, while it's open.
pub(super) struct StoryKit {
    pub(super) title: String,
    /// Which of `STORY_TARGETS`, or (past the end) your own number.
    pub(super) length: usize,
    pub(super) own: u32,
    pub(super) deadline: String,
    focus: bool,
}

impl StoryKit {
    fn new() -> Self {
        StoryKit { title: String::new(), length: 1, own: 3_000, deadline: String::new(), focus: true }
    }

    fn target(&self) -> u32 {
        STORY_TARGETS.get(self.length).map_or(self.own, |(_, t)| *t).max(1)
    }
}

impl WriterApp {
    pub(super) fn start_story_kit(&mut self) {
        self.story_kit = Some(StoryKit::new());
    }

    pub(super) fn story_kit_window(&mut self, ctx: &egui::Context) {
        let Some(kit) = self.story_kit.as_mut() else { return };
        let today = crate::stats::today();
        let due = crate::deadline::parse(&kit.deadline, today);
        let deadline_ok = kit.deadline.trim().is_empty() || due.is_some();
        let mut make = false;
        let mut cancel = false;
        egui::Modal::new(egui::Id::unique("new-short-story")).show(ctx, |ui| {
            ui.set_width(400.0);
            ui.horizontal(|ui| {
                ui.heading("New Short Story");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| super::about_ui::help_button(ui, "short-stories"));
            });
            ui.label(RichText::new("A project for one story: the story itself, with its target, and Characters and Threads ready beside it.").weak());
            ui.add_space(8.0);
            egui::Grid::new("story-kit").num_columns(2).spacing([10.0, 8.0]).show(ui, |ui| {
                ui.label("Title");
                let field = ui.add(egui::TextEdit::singleline(&mut kit.title).hint_text("The Ferryman").desired_width(f32::INFINITY));
                if kit.focus {
                    field.request_focus();
                    kit.focus = !field.has_focus();
                }
                ui.end_row();
                ui.label("Length");
                ui.vertical(|ui| {
                    for (i, (name, words)) in STORY_TARGETS.iter().enumerate() {
                        ui.radio_value(&mut kit.length, i, format!("{name}, {} words", crate::stats::thousands(*words)));
                    }
                    ui.horizontal(|ui| {
                        ui.radio_value(&mut kit.length, STORY_TARGETS.len(), "Your own:");
                        let own = ui.add(egui::DragValue::new(&mut kit.own).range(100..=40_000).speed(50).suffix(" words"));
                        if own.changed() {
                            kit.length = STORY_TARGETS.len();
                        }
                    });
                });
                ui.end_row();
                ui.label("Due");
                ui.vertical(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut kit.deadline).hint_text("Optional: Dec 31, friday, in 3 weeks").desired_width(f32::INFINITY));
                    match due {
                        Some(date) => {
                            ui.label(RichText::new(crate::deadline::written(date, today)).small().weak());
                        }
                        None if !deadline_ok => {
                            ui.label(RichText::new("Not a date Writer knows").small().color(ui.visuals().warn_fg_color));
                        }
                        None => {}
                    }
                });
                ui.end_row();
            });
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
                if ui.add_enabled(deadline_ok, egui::Button::new("Choose Where\u{2026}")).clicked() || (deadline_ok && enter) {
                    make = true;
                }
                if ui.button("Cancel").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    cancel = true;
                }
            });
        });
        if cancel {
            self.story_kit = None;
        } else if make {
            let story = NewStory { title: kit.title.trim().to_owned(), target: kit.target(), deadline: due };
            let name = if story.title.is_empty() { "Untitled Story".to_owned() } else { story.title.clone() };
            if let Some(root) = rfd::FileDialog::new().set_title("Save the Story As").set_file_name(&name).save_file() {
                self.make_new_story(&root, &story);
            }
        }
    }

    /// Make the story's project at `root`, and open it at the story.
    pub(super) fn make_new_story(&mut self, root: &std::path::Path, story: &NewStory) {
        match story::make_story(root, story) {
            Ok((project, id)) => {
                self.story_kit = None;
                self.set_project(project);
                self.select(id);
            }
            Err(e) => self.error = Some(format!("Couldn't make the story: {e}")),
        }
    }
}
