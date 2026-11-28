//! Project Settings (⌥⌘,): the choices that belong to the open project,
//! saved in it, beside App Settings (⌘,), which are the same for every
//! project. Statuses, labels and profile sections keep their own editors
//! (also opened from where they're used); this window opens them, so
//! there's one place to find everything about a project.

use eframe::egui::{self, RichText};

use super::WriterApp;
use super::inspector::label_color;
use super::projects_ui::kind_picker;
use super::settings_ui::group;
use crate::project::ToolSet;

impl WriterApp {
    pub(super) fn open_project_settings(&mut self) {
        if self.project.is_some() {
            self.project_settings_open = true;
            // The goal fields are filled afresh from the project.
            self.goal_fields = None;
        }
    }

    pub(super) fn project_settings_window(&mut self, ctx: &egui::Context) {
        if !self.project_settings_open {
            return;
        }
        let Some(project) = self.project.as_mut() else {
            self.project_settings_open = false;
            return;
        };
        let tools_before: Vec<(ToolSet, bool)> = ToolSet::ALL.into_iter().map(|t| (t, project.tools_on(t))).collect();
        let mut tools = tools_before.clone();
        let tracker_used = project.uses_tracker();
        let goals = &mut project.manifest.goals;
        let fields = self.goal_fields.get_or_insert_with(|| {
            [
                goals.daily.map(|n| n.to_string()).unwrap_or_default(),
                goals.total.map(|n| n.to_string()).unwrap_or_default(),
                goals.deadline.clone().unwrap_or_default(),
                goals.document.map(|n| n.to_string()).unwrap_or_default(),
            ]
        });
        let goals_before = goals.clone();
        let title = project.manifest.title.clone();
        let kind = project.manifest.kind;
        let mut new_at_top = project.manifest.new_at_top;
        let mut card_size = project.manifest.card_size;
        let mut whole_sync = project.manifest.whole_sync;
        let scene_break_before = project.manifest.scene_break.clone().unwrap_or_default();
        let mut scene_break = self.scene_break_field.get_or_insert_with(|| scene_break_before.clone()).clone();
        let helper_ready = !self.settings.helper_url.trim().is_empty() && !self.helper_token.trim().is_empty();
        let statuses = project.manifest.statuses.clone();
        let labels = project.manifest.labels.clone();
        let profiles = project.manifest.profiles.clone();

        let mut open = true;
        let mut rename = false;
        let mut new_kind = None;
        let mut edit_statuses = false;
        let mut edit_labels = false;
        let mut edit_sections = None;
        egui::Window::new("Project Settings")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(440.0)
            .pivot(egui::Align2::CENTER_CENTER)
            .default_pos(ctx.content_rect().center())
            .show(ctx, |ui| {
                let height = (ctx.content_rect().height() * 0.7).max(200.0);
                egui::ScrollArea::vertical().max_height(height).show(ui, |ui| {
                    ui.weak(sloth_core::keys::shown("These are saved in this project. App Settings (\u{2318},) are the same for every project."));

                    group(ui, "Project");
                    egui::Grid::new("project-settings-project").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
                        ui.label("Title");
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&title).strong());
                            if ui.button("Rename\u{2026}").clicked() {
                                rename = true;
                            }
                        });
                        ui.end_row();
                        ui.label("Kind");
                        let shown = RichText::new(format!("{}  {}", kind.icon(), kind.name()));
                        egui::ComboBox::from_id_salt("project-settings-kind").selected_text(shown).width(180.0).show_ui(ui, |ui| {
                            ui.set_min_width(380.0);
                            new_kind = kind_picker(ui, "project-settings-kinds", kind);
                        })
                        .response
                        .on_hover_text("Its icon on the start screen, and which tools it shows (below)");
                        ui.end_row();
                    });

                    group(ui, "Tools");
                    ui.weak(format!("What a {} project shows. Tick or untick to choose for this one; hidden tools keep everything you made with them.", kind.name()));
                    ui.add_space(4.0);
                    for (set, on) in &mut tools {
                        ui.checkbox(on, set.name());
                        let mut note = sloth_core::keys::shown(set.what());
                        if *on != kind.has_tools(*set) {
                            note.push_str(if *on { " (chosen here)" } else { " (hidden here)" });
                        }
                        if *set == ToolSet::Story && !*on && tracker_used {
                            note.push_str(". The Tracker stays: it's been used here");
                        }
                        ui.indent(set.name(), |ui| ui.label(RichText::new(note).small().weak()));
                    }

                    group(ui, "Binder");
                    ui.checkbox(&mut new_at_top, "New documents and folders go at the top of their folder")
                        .on_hover_text("Newest first, for a journal or blog. Off, a new item goes after the selected document, or at the bottom of the selected folder, in order.");
                    ui.horizontal(|ui| {
                        ui.label("Corkboard cards");
                        for size in crate::project::CardSize::ALL {
                            ui.selectable_value(&mut card_size, size, size.name());
                        }
                    })
                    .response
                    .on_hover_text("Smaller to see more of a folder at once; larger for longer synopses.");

                    group(ui, "Text");
                    egui::Grid::new("project-settings-text").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
                        ui.label("Scene break");
                        ui.horizontal(|ui| {
                            ui.add(egui::TextEdit::singleline(&mut scene_break).hint_text("#").desired_width(80.0).font(egui::TextStyle::Monospace))
                                .on_hover_text(sloth_core::keys::shown("What Scene Break (\u{21e7}\u{2318}\u{21a9}) puts on a line of its own, and what's read as one: Compile shows each as its scene break, Break Up splits at them. #, * * * and --- are always read as scene breaks too."));
                            ui.label(RichText::new(sloth_core::keys::shown("\u{21e7}\u{2318}\u{21a9} puts it in")).small().weak());
                        });
                        ui.end_row();
                        if let Some(problem) = scene_break_problem(&scene_break) {
                            ui.label("");
                            ui.label(RichText::new(problem).small().color(ui.visuals().warn_fg_color));
                            ui.end_row();
                        }
                    });

                    group(ui, "Goals");
                    super::stats_ui::goals_form(ui, goals, fields, true);

                    group(ui, "Statuses and Labels");
                    egui::Grid::new("project-settings-lists").num_columns(3).spacing([12.0, 8.0]).show(ui, |ui| {
                        ui.label("Statuses");
                        if ui.button("Edit\u{2026}").clicked() {
                            edit_statuses = true;
                        }
                        ui.add(egui::Label::new(RichText::new(statuses.join(", ")).weak()).wrap());
                        ui.end_row();
                        ui.label("Labels");
                        if ui.button("Edit\u{2026}").clicked() {
                            edit_labels = true;
                        }
                        ui.horizontal_wrapped(|ui| {
                            if labels.is_empty() {
                                ui.weak("None");
                            }
                            for label in &labels {
                                ui.label(RichText::new("\u{25cf}").color(label_color(label.color)));
                                ui.add_space(-6.0);
                                ui.weak(&label.name);
                            }
                        });
                        ui.end_row();
                    });

                    if !profiles.is_empty() {
                        group(ui, "Profiles");
                        ui.weak("The sections each kind of profile can have.");
                        ui.add_space(4.0);
                        egui::Grid::new("project-settings-profiles").num_columns(3).spacing([12.0, 8.0]).show(ui, |ui| {
                            for kind in &profiles {
                                ui.label(&kind.name);
                                if ui.button("Edit\u{2026}").clicked() {
                                    edit_sections = Some(kind.id.clone());
                                }
                                ui.add(egui::Label::new(RichText::new(kind.sections.join(", ")).weak()).wrap());
                                ui.end_row();
                            }
                        });
                    }

                    group(ui, "Web helper");
                    ui.add_enabled_ui(helper_ready, |ui| {
                        ui.checkbox(&mut whole_sync, "Sync the whole project, so other computers can share it")
                            .on_hover_text("Every document and the binder go to the web helper, and each computer that opens the project from it keeps its own copy in step. Changes made on two computers are merged; where both changed the same thing, this computer's is kept and the other's is noted or kept as a snapshot.");
                    });
                    if !helper_ready {
                        ui.weak("Set up the web helper in App Settings first.");
                    }
                });
            });

        self.scene_break_field = Some(scene_break.clone());
        let mark = scene_break.trim();
        if mark != scene_break_before && scene_break_problem(mark).is_none() {
            project.manifest.scene_break = (!mark.is_empty() && mark != "#").then(|| mark.to_owned());
            self.manifest_dirty = true;
        }
        if *goals != goals_before {
            self.manifest_dirty = true;
        }
        if whole_sync != project.manifest.whole_sync {
            project.manifest.whole_sync = whole_sync;
            self.manifest_dirty = true;
            self.sync_now = true;
        }
        if card_size != project.manifest.card_size {
            project.manifest.card_size = card_size;
            self.manifest_dirty = true;
        }
        if new_at_top != project.manifest.new_at_top
            && let Err(e) = project.set_new_at_top(new_at_top)
        {
            self.error = Some(format!("Couldn't change where new items go: {e}"));
        }
        for ((set, on), (_, was)) in tools.iter().zip(&tools_before) {
            if on != was
                && let Err(e) = project.set_tools(*set, *on)
            {
                self.error = Some(format!("Couldn't change the project's tools: {e}"));
            }
        }
        // (After the tools: what they say is kept as chosen, against the old kind.)
        if let Some(kind) = new_kind
            && let Err(e) = project.set_kind(kind)
        {
            self.error = Some(format!("Couldn't change the project's kind: {e}"));
        }
        if rename {
            self.start_renaming_project();
        }
        if edit_statuses {
            self.editing_statuses = true;
        }
        if edit_labels {
            self.editing_labels = true;
        }
        if let Some(kind) = edit_sections {
            self.edit_sections(&kind);
        }
        if !open {
            self.project_settings_open = false;
            self.scene_break_field = None;
        }
    }

    /// Insert Scene Break (More): the project's own, at the cursor.
    pub(super) fn insert_scene_break(&mut self, ctx: &egui::Context) {
        if let Some(tab) = self.current() {
            sloth_core::editor::insert_scene_break(ctx, tab.id, &mut tab.doc.text);
            self.focus_editor = true;
        }
    }
}

/// Why a scene break mark won't do, if it won't: it must be one line that
/// doesn't read as something else.
fn scene_break_problem(mark: &str) -> Option<&'static str> {
    let mark = mark.trim();
    if mark.is_empty() {
        None
    } else if sloth_core::markdown::heading_level(mark).is_some() {
        Some("That reads as a heading (a # and a space): leave out the space.")
    } else if mark.starts_with('>') || mark.starts_with("<!--") || mark.starts_with("[[") {
        Some("That reads as a quote, note or reference: start it with something else.")
    } else {
        None
    }
}
