//! Profiles in the window. A profile is a document in a profile folder:
//! Characters (every project has it), or Locations, Objects, Factions,
//! Worldbuilding, Themes, or a folder of your own (added from the binder).
//!
//! Here: the form shown for a profile (name, description, a section per
//! characteristic, + Section, and the scenes it appears in), the window for
//! editing a kind's sections, and the part of a scene's inspector that links
//! profiles of each kind to it.

use eframe::egui::{self, FontId, RichText};

use super::WriterApp;
use crate::binder::BinderAction;
use crate::character::{Section, Sheet};
use crate::project::{CHARACTERS, Meta, ProfileKind};

/// The profile column's widest.
const COLUMN: f32 = 680.0;

/// The Sections window's state: a kind, and its names as being edited.
pub(super) struct EditingSections {
    kind: String,
    names: Vec<String>,
}

/// A profile as its form is editing it, and the file text it was last
/// written as (to notice changes from elsewhere).
pub(super) struct ProfileSheet {
    written: String,
    sheet: Sheet,
}

/// "+ Characteristic" for characters, "+ Section" for the rest.
fn add_label(kind: &ProfileKind) -> &'static str {
    if kind.id == CHARACTERS { "+ Characteristic" } else { "+ Section" }
}

impl WriterApp {
    /// If this item is a profile, its kind.
    pub(super) fn profile_kind_of(&self, id: &str) -> Option<ProfileKind> {
        self.project.as_ref()?.profile_of(id).cloned()
    }

    /// The selected profile, as a form. Edits go straight into the
    /// document's text (so it autosaves like any other document).
    pub(super) fn profile_form(&mut self, ui: &mut egui::Ui, id: &str, kind: &ProfileKind) {
        let Some(project) = &self.project else { return };
        let title = project.node(id).map(|n| n.title.clone()).unwrap_or_default();
        let appearances: Vec<(String, String)> =
            project.appearances(&kind.id, id).into_iter().map(|n| (n.id.clone(), n.title.clone())).collect();
        let Some(text) = self.tab_of(id).map(|t| t.doc.text.clone()) else { return };
        let target = crate::references::Target { kind: kind.id.clone(), id: id.to_owned() };
        let links = self.backlinks(ui.input(|i| i.time), &target);
        let mut jump = None;
        // The form edits its own copy, exactly as typed: re-reading the file
        // every frame would trim a space typed at the end before the next
        // word arrives. The file is read again only if it changed from
        // outside the form (a restore, a rename, another program).
        let original = match self.profile_sheet.get(id) {
            Some(c) if c.written == text => c.sheet.clone(),
            _ => Sheet::parse(&text),
        };
        let mut sheet = original.clone();
        // The text at the size chosen in Settings, like any document's, with
        // the name and headings in step (26 and 15 beside the old fixed 16).
        let size = self.settings.font_size;
        let prose = FontId::new(size, sloth_core::fonts::prose_family());
        let mut rename = None;
        let mut open = None;
        let lore_line = self.lore_line(id);
        let mut lore_act: Option<super::lore_ui::LoreLine> = None;

        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            let side = ((ui.available_width() - COLUMN) / 2.0).max(0.0);
            ui.horizontal_top(|ui| {
                ui.add_space(side);
                ui.vertical(|ui| {
                    ui.set_max_width(COLUMN.min(ui.available_width()));
                    ui.label(RichText::new(&kind.item).small().weak());
                    // Where it stands with the Lore, if there's one.
                    if let Some(line) = lore_line {
                        use super::lore_ui::LoreLine;
                        ui.horizontal_wrapped(|ui| {
                            let weak = |t: &str| RichText::new(t).small().weak();
                            match line {
                                LoreLine::InStep => {
                                    ui.label(weak("From the Lore \u{b7} in step"));
                                }
                                LoreLine::Waiting => {
                                    ui.label(weak("From the Lore \u{b7} changes wait until it's closed on the other computer"));
                                }
                                LoreLine::Gone => {
                                    ui.label(weak("Linked to the Lore, which hasn't got it any more"));
                                }
                                LoreLine::Clash => {
                                    ui.label(RichText::new("Changed here and in the Lore in the same place").small().color(ui.visuals().warn_fg_color));
                                    if ui.small_button("Choose\u{2026}").clicked() {
                                        lore_act = Some(LoreLine::Clash);
                                    }
                                }
                                LoreLine::NotIn => {
                                    ui.label(weak("Not in the Lore"));
                                    if ui.small_button("Add to the Lore").on_hover_text("Put it in your Lore project, and keep this copy in step with it").clicked() {
                                        lore_act = Some(LoreLine::NotIn);
                                    }
                                }
                            }
                        });
                    }

                    // The name: the item's title.
                    let buffer = self.profile_name.entry(id.to_owned()).or_insert_with(|| title.clone());
                    let name = ui.add(
                        egui::TextEdit::singleline(buffer)
                            .font(FontId::new(size * 1.625, sloth_core::fonts::prose_family()))
                            .hint_text("Name")
                            .frame(egui::Frame::NONE)
                            .desired_width(f32::INFINITY),
                    );
                    if name.lost_focus() && buffer.trim() != title && !buffer.trim().is_empty() {
                        rename = Some(buffer.clone());
                    } else if !name.has_focus() && *buffer != title {
                        *buffer = title.clone();
                    }
                    ui.add_space(8.0);

                    ui.add(
                        egui::TextEdit::multiline(&mut sheet.description)
                            .font(prose.clone())
                            .hint_text("A few lines to start.")
                            .desired_rows(4)
                            .desired_width(f32::INFINITY),
                    );

                    // A section per characteristic.
                    let mut remove = None;
                    let mut swap = None;
                    let count = sheet.sections.len();
                    for (i, section) in sheet.sections.iter_mut().enumerate() {
                        ui.add_space(14.0);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&section.heading).strong().size(size * 0.9375));
                            ui.menu_button("\u{2026}", |ui| {
                                if ui.add_enabled(i > 0, egui::Button::new("Move Up")).clicked() {
                                    swap = Some((i - 1, i));
                                    ui.close();
                                }
                                if ui.add_enabled(i + 1 < count, egui::Button::new("Move Down")).clicked() {
                                    swap = Some((i, i + 1));
                                    ui.close();
                                }
                                ui.separator();
                                if ui.button("Remove Section").clicked() {
                                    remove = Some(i);
                                    ui.close();
                                }
                            });
                        });
                        ui.add(
                            egui::TextEdit::multiline(&mut section.text)
                                .id_salt(("section", id, &section.heading))
                                .font(prose.clone())
                                .desired_rows(3)
                                .desired_width(f32::INFINITY),
                        );
                    }
                    if let Some((a, b)) = swap {
                        sheet.sections.swap(a, b);
                    }
                    if let Some(i) = remove {
                        sheet.sections.remove(i);
                    }

                    ui.add_space(14.0);
                    ui.menu_button(add_label(kind), |ui| {
                        let unused: Vec<&String> = kind.sections.iter().filter(|c| !sheet.has(c)).collect();
                        if unused.is_empty() {
                            ui.weak("Every section is here.");
                        }
                        for heading in unused {
                            if ui.button(heading).clicked() {
                                sheet.sections.push(Section { heading: heading.clone(), text: String::new() });
                                ui.close();
                            }
                        }
                        ui.separator();
                        let edit = if kind.id == CHARACTERS { "Edit Characteristics\u{2026}" } else { "Edit Sections\u{2026}" };
                        if ui.button(edit).clicked() {
                            self.editing_sections = Some(EditingSections { kind: kind.id.clone(), names: kind.sections.clone() });
                            ui.close();
                        }
                    });

                    // Where they appear.
                    ui.add_space(22.0);
                    ui.label(RichText::new("Appears in").small().weak());
                    if appearances.is_empty() {
                        ui.weak(format!("No scenes yet. Add this {} to a scene in its inspector.", kind.item.to_lowercase()));
                    }
                    for (scene, scene_title) in &appearances {
                        if ui.link(scene_title).clicked() {
                            open = Some(scene.clone());
                        }
                    }
                    // Where its [[references]] are, by sub-essay.
                    jump = Self::referenced_in(ui, &title, &links);
                });
            });
        });

        let written = if sheet != original { sheet.to_text() } else { text };
        if let Some(tab) = self.tab_of(id)
            && tab.doc.text != written
        {
            tab.doc.text = written.clone();
        }
        self.profile_sheet.insert(id.to_owned(), ProfileSheet { written, sheet });
        match lore_act {
            Some(super::lore_ui::LoreLine::Clash) => self.start_resolving(id),
            Some(super::lore_ui::LoreLine::NotIn) => {
                let now = ui.input(|i| i.time);
                self.add_profile_to_lore(id, now);
            }
            _ => {}
        }
        if let Some(name) = rename {
            self.apply(BinderAction::FinishRename { id: id.to_owned(), title: name });
        }
        if let Some(scene) = open {
            self.select(scene);
        }
        if let Some(link) = jump {
            self.go_to_backlink(&ui.ctx().clone(), &link);
        }
    }

    /// Open the Sections window for a kind of profile.
    pub(super) fn edit_sections(&mut self, kind: &str) {
        if let Some(kind) = self.project.as_ref().and_then(|p| p.profile_kind(kind)) {
            self.editing_sections = Some(EditingSections { kind: kind.id.clone(), names: kind.sections.clone() });
        }
    }

    /// The Sections window: a kind's list of sections. Renaming one renames
    /// that section in every profile of the kind.
    pub(super) fn sections_window(&mut self, ctx: &egui::Context) {
        let Some(editing) = self.editing_sections.as_mut() else { return };
        let Some(kind) = self.project.as_ref().and_then(|p| p.profile_kind(&editing.kind)).cloned() else {
            self.editing_sections = None;
            return;
        };
        let title = if kind.id == CHARACTERS { "Characteristics".to_owned() } else { format!("{} Sections", kind.item) };
        let mut open = true;
        let mut renamed = None;
        let mut list_changed = None;
        egui::Window::new(title)
            .id(egui::Id::unique("profile-sections"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(320.0)
            .pivot(egui::Align2::CENTER_CENTER)
            .default_pos(ctx.content_rect().center())
            .show(ctx, |ui| {
                ui.weak(format!("The sections a {} can have.", kind.item.to_lowercase()));
                ui.add_space(6.0);
                let mut remove = None;
                for (i, name) in editing.names.iter_mut().enumerate() {
                    ui.horizontal(|ui| {
                        let field = ui.add(egui::TextEdit::singleline(name).desired_width(200.0));
                        // Applied on leaving the field: a rename touches every profile.
                        if field.lost_focus()
                            && let Some(old) = kind.sections.get(i)
                            && name.trim() != old
                            && !name.trim().is_empty()
                        {
                            renamed = Some((old.clone(), name.trim().to_owned()));
                        }
                        if ui.button("Remove").on_hover_text("Profiles keep any section they have").clicked() {
                            remove = Some(i);
                        }
                    });
                }
                if let Some(i) = remove {
                    editing.names.remove(i);
                    list_changed = Some(editing.names.clone());
                }
                ui.add_space(6.0);
                if ui.button("Add Section").clicked() {
                    editing.names.push("New section".to_owned());
                    list_changed = Some(editing.names.clone());
                }
            });
        if !open {
            self.editing_sections = None;
        }
        if let Some((old, new)) = renamed {
            self.rename_section(&kind.id, &old, &new);
        } else if let Some(list) = list_changed
            && let Some(project) = self.project.as_mut()
        {
            project.set_sections(&kind.id, list.into_iter().map(|n| n.trim().to_owned()).filter(|n| !n.is_empty()).collect());
            self.manifest_dirty = true;
        }
    }

    /// Rename a section in a kind's list and in every profile of that kind
    /// that has it (open ones in the editor, the rest on disk).
    pub(super) fn rename_section(&mut self, kind: &str, old: &str, new: &str) {
        let Some(project) = self.project.as_mut() else { return };
        let Some(sections) = project.profile_kind(kind).map(|k| k.sections.clone()) else { return };
        let sections = sections.into_iter().map(|s| if s == old { new.to_owned() } else { s }).collect();
        project.set_sections(kind, sections);
        self.manifest_dirty = true;
        let items: Vec<String> = project.profile_items(kind).into_iter().map(|n| n.id.clone()).collect();
        let mut failed = Vec::new();
        for id in items {
            if let Some(tab) = self.open.get(&id).and_then(|&t| self.docs.get_mut(t)) {
                let mut sheet = Sheet::parse(&tab.doc.text);
                if sheet.rename(old, new) {
                    tab.doc.text = sheet.to_text();
                }
                continue;
            }
            let Some(path) = self.project.as_ref().and_then(|p| p.file_path(&id)) else { continue };
            let Ok(text) = crate::project::read_text(&path) else { continue };
            let mut sheet = Sheet::parse(&text);
            if sheet.rename(old, new)
                && let Err(e) = sloth_core::document::write_atomically(&path, sheet.to_text().as_bytes())
            {
                failed.push(format!("{} ({e})", path.display()));
            }
        }
        if !failed.is_empty() {
            self.error = Some(format!("Couldn't rename the section in {}", failed.join(", ")));
        }
    }

    /// A scene's inspector: who and what appears in it, a part per kind
    /// (Characters, Locations…).
    ///
    /// Profiles the text refers to (`referenced`) are listed too, fainter:
    /// they come and go with their `[[references]]`. Clicking one opens it
    /// in the split pane (returned).
    /// The profiles (by id) named in a document's text, notes left out: by
    /// a [[tag]], or by name as the Tracker finds them (a thread only by
    /// its Also known as). Looked for again every couple of seconds.
    pub(super) fn named_in(&mut self, now: f64, doc: &str) -> Vec<String> {
        if let Some(cache) = &self.named
            && cache.doc == doc
            && now - cache.at < NAMED_REFRESH
        {
            return cache.found.clone();
        }
        let found = self.find_named(doc);
        self.named = Some(NamedCache { doc: doc.to_owned(), at: now, found: found.clone() });
        found
    }

    fn find_named(&self, doc: &str) -> Vec<String> {
        let Some(project) = &self.project else { return Vec::new() };
        let mut found: Vec<String> = self.referenced_by(doc).into_iter().filter(|t| !t.is_document()).map(|t| t.id).collect();
        let text = crate::compile::strip_notes(&self.document_text(doc).unwrap_or_default());
        for kind in &project.manifest.profiles {
            for node in project.profile_items(&kind.id) {
                if found.contains(&node.id) {
                    continue;
                }
                let sheet = Sheet::parse(&self.document_text(&node.id).unwrap_or_default());
                let aliases = sheet.sections.iter().find(|s| s.heading.trim().eq_ignore_ascii_case("Also known as")).map(|s| s.text.clone()).unwrap_or_default();
                let title = if kind.id == crate::project::THREADS { "" } else { node.title.as_str() };
                if crate::presence::mentions(&text, &crate::presence::names(title, &aliases)) {
                    found.push(node.id.clone());
                }
            }
        }
        found
    }

    /// In This Scene: for each kind, the profiles in the scene as pills,
    /// then those named in its text but not in it (`named`, by id) as
    /// fainter suggestions, then + to add one by hand. Returns a profile
    /// to open in the split.
    pub(super) fn scene_profiles(&self, ui: &mut egui::Ui, meta: &mut Meta, named: &[String]) -> Option<ScenePick> {
        let Some(project) = &self.project else { return None };
        let mut open = None;
        let mut from_lore = None;
        // The Lore, if there's one and this isn't it: for + … From the Lore….
        let lore = self.settings.lore_root.as_deref().filter(|l| std::path::Path::new(l) != project.root && std::path::Path::new(l).join(crate::project::MANIFEST_FILE).is_file());
        for kind in &project.manifest.profiles {
            let all: Vec<(String, String)> =
                project.profile_items(&kind.id).into_iter().map(|n| (n.id.clone(), n.title.clone())).collect();
            let linked = meta.links.get(&kind.id).cloned().unwrap_or_default();
            ui.add_space(10.0);
            ui.label(RichText::new(&kind.name).small().weak());
            let mut remove = None;
            let mut add = None;
            let mut add_named: Vec<String> = Vec::new();
            let threads = kind.id == crate::project::THREADS;
            ui.horizontal_wrapped(|ui| {
                for (id, title) in all.iter().filter(|(id, _)| linked.contains(id)) {
                    // A thread: whether the scene opens it, moves it along or closes it.
                    let label = match meta.threads.get(id).filter(|_| threads) {
                        Some(crate::project::ThreadMark::Opens) => format!("Opens: {title}"),
                        Some(crate::project::ThreadMark::Closes) => format!("Closes: {title}"),
                        _ => title.clone(),
                    };
                    let parts: &[&str] = if threads { &[&label, "\u{25bc}", "\u{d7}"] } else { &[&label, "\u{d7}"] };
                    match wrapping(ui, ("scene-pill", id), parts, |ui| scene_pill(ui, meta, id, title, threads)) {
                        Some(Pill::Open) => open = Some(id.clone()),
                        Some(Pill::Remove) => remove = Some(id.clone()),
                        None => {}
                    }
                }
                // Named in the text, not in the scene, not dismissed.
                let suggested: Vec<&(String, String)> =
                    all.iter().filter(|(id, _)| named.contains(id) && !linked.contains(id) && !meta.dismissed.contains(id)).collect();
                for (id, title) in &suggested {
                    match wrapping(ui, ("suggestion-pill", id), &[title, "+", "\u{d7}"], |ui| suggestion_pill(ui, title)) {
                        Some(Suggestion::Open) => open = Some(id.clone()),
                        Some(Suggestion::Add) => add_named.push(id.clone()),
                        Some(Suggestion::Dismiss) => meta.dismissed.push(id.clone()),
                        None => {}
                    }
                }
                if suggested.len() > 1
                    && ui.add(egui::Button::new(RichText::new("Add All Named").small()).frame(false)).on_hover_text("Put everyone suggested here in the scene").clicked()
                {
                    add_named.extend(suggested.iter().map(|(id, _)| id.clone()));
                }
                ui.menu_button(format!("+ {}", kind.item), |ui| {
                    let unlinked: Vec<&(String, String)> = all.iter().filter(|(id, _)| !linked.contains(id)).collect();
                    if all.is_empty() {
                        ui.weak(format!("Add some in the {} folder first.", kind.name));
                    } else if unlinked.is_empty() {
                        ui.weak("They're all here.");
                    }
                    for (id, title) in unlinked {
                        if ui.button(title).clicked() {
                            add = Some(id.clone());
                            ui.close();
                        }
                    }
                    if lore.is_some() && !threads {
                        ui.separator();
                        if ui.button("From the Lore\u{2026}").on_hover_text("Bring some in from your Lore project, into this book and this scene").clicked() {
                            from_lore = Some(kind.id.clone());
                            ui.close();
                        }
                    }
                });
            });
            // The Tracker's notes for this scene: what each one does here.
            let noted: Vec<(String, String)> = all.iter().filter(|(id, _)| meta.plan.contains_key(id)).cloned().collect();
            for (id, title) in noted {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("{title}:")).small());
                    if !linked.contains(&id) {
                        ui.label(RichText::new("noted, not in this scene yet").small().color(ui.visuals().warn_fg_color));
                        if ui.small_button("Add").on_hover_text("Put it in In This Scene").clicked() {
                            add = Some(id.clone());
                        }
                    }
                });
                let Some(text) = meta.plan.get_mut(&id) else { continue };
                let edit = egui::TextEdit::multiline(text).hint_text("What it does in this scene").desired_rows(1).desired_width(f32::INFINITY);
                let response = ui.add(edit).on_hover_text("A note from the Tracker; empty it to remove it");
                if response.lost_focus() && text.trim().is_empty() {
                    meta.plan.remove(&id);
                }
            }
            for id in add.into_iter().chain(add_named) {
                // Put in by hand: no longer dismissed.
                meta.dismissed.retain(|d| *d != id);
                let list = meta.links.entry(kind.id.clone()).or_default();
                if !list.contains(&id) {
                    list.push(id);
                }
            }
            if let Some(id) = remove {
                let list = meta.links.entry(kind.id.clone()).or_default();
                list.retain(|c| *c != id);
                if list.is_empty() {
                    meta.links.remove(&kind.id);
                }
            }
        }
        match (open, from_lore) {
            (Some(id), _) => Some(ScenePick::Open(id)),
            (None, Some(kind)) => Some(ScenePick::FromLore(kind)),
            (None, None) => None,
        }
    }
}

/// What In This Scene asks the app to do.
pub(super) enum ScenePick {
    /// Open this profile in the split.
    Open(String),
    /// Bring profiles of this kind in from the Lore, into the scene too.
    FromLore(String),
}

/// A pill (a group of buttons in a frame) in a wrapping row. A row wraps
/// before a widget only when it knows the widget's width beforehand, and
/// a group's isn't known until it's drawn; so each pill asks for the room
/// it took last frame, and goes onto the next line when that won't fit,
/// rather than running past the panel's edge (and making the panel, and
/// the window, wider).
/// The first time, before it's been drawn, its width is worked out from
/// its words (`parts`: each button's text), a little over rather than under.
fn wrapping<R>(ui: &mut egui::Ui, key: impl std::hash::Hash + std::fmt::Debug, parts: &[&str], add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let key = egui::Id::unique(key);
    let guess = || {
        let font = egui::TextStyle::Button.resolve(ui.style());
        let words: f32 = parts.iter().map(|p| ui.fonts_mut(|f| f.layout_no_wrap((*p).to_owned(), font.clone(), egui::Color32::WHITE).size().x)).sum();
        // Each button's padding and the space after it, the dividers, the frame.
        let each = 2.0 * ui.spacing().button_padding.x + ui.spacing().item_spacing.x + 8.0;
        words + each * parts.len() as f32 + 14.0
    };
    let width = ui.data(|d| d.get_temp::<f32>(key)).unwrap_or_else(guess).min(ui.max_rect().width());
    let height = ui.spacing().interact_size.y;
    let shown = ui.allocate_ui_with_layout(egui::vec2(width, height), egui::Layout::left_to_right(egui::Align::Center), add);
    let took = shown.response.rect.width();
    if (took - width).abs() > 0.5 {
        ui.data_mut(|d| d.insert_temp(key, took));
        ui.ctx().request_repaint();
    }
    shown.inner
}

/// What was clicked on a pill in In This Scene.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pill {
    Open,
    Remove,
}

/// One profile in In This Scene, as a split pill: its name opens it in the
/// split, the \u{d7} takes it out of the scene. A thread has a \u{25bc}
/// between them to say whether the scene opens it, moves it along or
/// closes it.
fn scene_pill(ui: &mut egui::Ui, meta: &mut Meta, id: &str, title: &str, thread: bool) -> Option<Pill> {
    let mut clicked = None;
    let visuals = ui.visuals().widgets.inactive;
    egui::Frame::new()
        .fill(visuals.weak_bg_fill)
        .stroke(visuals.bg_stroke)
        .corner_radius(visuals.corner_radius)
        .inner_margin(egui::Margin::symmetric(5, 0))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            ui.horizontal(|ui| {
                let label = match thread.then(|| meta.threads.get(id).copied()).flatten() {
                    Some(crate::project::ThreadMark::Opens) => format!("Opens: {title}"),
                    Some(crate::project::ThreadMark::Closes) => format!("Closes: {title}"),
                    None => title.to_owned(),
                };
                if ui.add(egui::Button::new(label).frame(false)).on_hover_text("Open it in the split").clicked() {
                    clicked = Some(Pill::Open);
                }
                if thread {
                    WriterApp::thread_mark_menu(ui, meta, id);
                }
                // The split: a line between the name and the \u{d7}.
                ui.add_space(3.0);
                let at = ui.cursor().left();
                ui.add_space(3.0);
                let x = ui.add(egui::Button::new("\u{d7}").frame(false)).on_hover_text("Remove from this scene");
                let stroke = egui::Stroke::new(1.0, ui.visuals().weak_text_color().gamma_multiply(0.6));
                ui.painter().vline(at, x.rect.y_range().shrink(3.0), stroke);
                if x.clicked() {
                    meta.threads.remove(id);
                    clicked = Some(Pill::Remove);
                }
            });
        });
    clicked
}

/// How often In This Scene looks through the text again, in seconds.
const NAMED_REFRESH: f64 = 2.0;

/// The profiles named in a document, as last looked for.
pub(super) struct NamedCache {
    doc: String,
    at: f64,
    found: Vec<String>,
}

/// What was clicked on a suggestion in In This Scene.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Suggestion {
    Open,
    Add,
    Dismiss,
}

/// A profile named in the text but not in the scene: a fainter pill, an
/// outline only. Its name opens it in the split, + puts it in the scene,
/// \u{d7} stops suggesting it here.
fn suggestion_pill(ui: &mut egui::Ui, title: &str) -> Option<Suggestion> {
    let mut clicked = None;
    let visuals = ui.visuals().widgets.inactive;
    let weak = ui.visuals().weak_text_color();
    egui::Frame::new()
        .stroke(egui::Stroke::new(1.0, weak.gamma_multiply(0.5)))
        .corner_radius(visuals.corner_radius)
        .inner_margin(egui::Margin::symmetric(5, 0))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            ui.horizontal(|ui| {
                let name = egui::Button::new(RichText::new(title).italics().color(weak)).frame(false);
                if ui.add(name).on_hover_text("Named in the text, not in this scene: click to open it").clicked() {
                    clicked = Some(Suggestion::Open);
                }
                let line = |ui: &mut egui::Ui| {
                    ui.add_space(3.0);
                    let at = ui.cursor().left();
                    ui.add_space(3.0);
                    at
                };
                let a = line(ui);
                let add = ui.add(egui::Button::new("+").frame(false)).on_hover_text("Put it in this scene");
                let b = line(ui);
                let no = ui.add(egui::Button::new("\u{d7}").frame(false)).on_hover_text("Don't suggest it for this scene");
                let stroke = egui::Stroke::new(1.0, weak.gamma_multiply(0.5));
                for (at, r) in [(a, add.rect), (b, no.rect)] {
                    ui.painter().vline(at, r.y_range().shrink(3.0), stroke);
                }
                if add.clicked() {
                    clicked = Some(Suggestion::Add);
                }
                if no.clicked() {
                    clicked = Some(Suggestion::Dismiss);
                }
            });
        });
    clicked
}
