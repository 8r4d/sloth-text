//! Discovery notes: ⌘D jots an idea where you're writing (a subplot, a
//! character insight, a thread to weave in later) without touching the
//! text. Each is kept on its document's meta with where it was jotted;
//! the inspector lists the document's, More → Discoveries… the whole
//! project's. From either: go back to the place, tick it off, or promote
//! it into the story: a part note there, a plan note for someone in the
//! scene, or a new planned scene after it.

use eframe::egui::{self, RichText};

use super::WriterApp;
use crate::project::{Discovery, Place};
use sloth_core::editor;

/// ⌘D's popup: the words so far, and where they belong.
pub(super) struct DiscoveryPopup {
    doc: String,
    at: usize,
    near: String,
    words: String,
    focus: bool,
}

/// What to do with a discovery note.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Act {
    GoThere,
    /// Done, or back to not done.
    Toggle,
    Remove,
    /// A part note above its paragraph, named with its words.
    ToPart,
    /// A plan note for this profile (by id) in the scene.
    ToPlan(String),
    /// A new planned scene after this document, its words the synopsis.
    ToScene,
}

/// How much of a paragraph's start is kept to find it again.
const NEAR: usize = 40;

/// The start of the paragraph (line) the character index `at` is in, up
/// to `NEAR` characters, leading spaces left out.
pub(super) fn near_of(text: &str, at: usize) -> String {
    let start = line_start(text, at);
    let line = text.chars().skip(start).take_while(|&c| c != '\n').collect::<String>();
    line.trim_start().chars().take(NEAR).collect::<String>().trim_end().to_owned()
}

/// The character index of the start of the line `at` is on.
fn line_start(text: &str, at: usize) -> usize {
    let before: Vec<char> = text.chars().take(at).collect();
    before.iter().rposition(|&c| c == '\n').map_or(0, |i| i + 1)
}

/// Where a note belongs now (a character index): the start of the
/// paragraph that still begins with its `near` (the nearest one to where
/// it was, if there are several), or where it was, kept inside the text.
pub(super) fn place_of(text: &str, note: &Discovery) -> usize {
    let len = text.chars().count();
    if !note.near.is_empty() {
        let mut at: usize = 0;
        let mut best: Option<usize> = None;
        for line in text.split('\n') {
            if line.trim_start().starts_with(&note.near) && best.is_none_or(|b| at.abs_diff(note.at) < b.abs_diff(note.at)) {
                best = Some(at);
            }
            at += line.chars().count() + 1;
        }
        if let Some(b) = best {
            return b;
        }
    }
    note.at.min(len)
}

/// The text with a part note named `name` above the paragraph at `at`
/// (a character index), and where that paragraph now starts.
pub(super) fn with_part_note(text: &str, at: usize, name: &str) -> (String, usize) {
    let start = line_start(text, at);
    let byte = text.char_indices().nth(start).map_or(text.len(), |(b, _)| b);
    let name = name.replace("-->", "\u{2192}").replace('\n', " ");
    let note = format!("<!-- part: {} -->\n", name.trim());
    let out = format!("{}{note}{}", &text[..byte], &text[byte..]);
    (out, start + note.chars().count())
}

/// A scene's title from a note's words: its first sentence or line, cut
/// at a word to about 60 characters.
pub(super) fn scene_title(words: &str) -> String {
    let first = words.split(['\n', '.', '?', '!']).next().unwrap_or("").trim();
    if first.chars().count() <= 60 {
        return first.to_owned();
    }
    let mut out = String::new();
    for word in first.split_whitespace() {
        if out.chars().count() + word.chars().count() + 1 > 60 {
            break;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
    }
    format!("{out}\u{2026}")
}

/// A document's discovery notes, for its inspector: each with what you can
/// do with it. Ticking one off or removing it changes `list` here; the
/// rest is returned for the app to do, with the note's index. `people`:
/// who's In This Scene (id, title), for a plan note.
pub(super) fn discoveries_list(ui: &mut egui::Ui, list: &mut Vec<Discovery>, people: &[(String, String)]) -> Option<(usize, Act)> {
    let mut out = None;
    for (i, note) in list.iter().enumerate() {
        ui.add_space(4.0);
        let words = RichText::new(&note.words);
        let words = if note.done { words.strikethrough().weak() } else { words };
        ui.add(egui::Label::new(words).wrap());
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(&note.on).small().weak());
            if ui.small_button("Go There").on_hover_text("Where you were writing when it came to you").clicked() {
                out = Some((i, Act::GoThere));
            }
            let (label, hint) = if note.done { ("Not Done", "Back on the list") } else { ("Done", "Dealt with: crossed out, kept until you remove it") };
            if ui.small_button(label).on_hover_text(hint).clicked() {
                out = Some((i, Act::Toggle));
            }
            if let Some(act) = promote_menu(ui, people) {
                out = Some((i, act));
            }
            if ui.small_button("Remove").on_hover_text("Forget it").clicked() {
                out = Some((i, Act::Remove));
            }
        });
    }
    match out {
        Some((i, Act::Toggle)) => {
            list[i].done = !list[i].done;
            None
        }
        Some((i, Act::Remove)) => {
            list.remove(i);
            None
        }
        other => other,
    }
}

/// Promote ▸: make a note part of the story. It leaves the list.
fn promote_menu(ui: &mut egui::Ui, people: &[(String, String)]) -> Option<Act> {
    let mut out = None;
    let button = egui::Button::new("Promote \u{25b8}").small();
    egui::containers::menu::MenuButton::from_button(button).ui(ui, |ui| {
        if ui.button("To a Part Here").on_hover_text("A part note above the paragraph, named with these words, for the Story Map").clicked() {
            out = Some(Act::ToPart);
            ui.close();
        }
        if ui.button("To a New Scene After This").on_hover_text("A planned scene after this document, these words its synopsis").clicked() {
            out = Some(Act::ToScene);
            ui.close();
        }
        if people.is_empty() {
            ui.add_enabled(false, egui::Button::new("To a Note for\u{2026}")).on_disabled_hover_text("Put someone In This Scene first");
        } else {
            ui.menu_button("To a Note for", |ui| {
                for (id, title) in people {
                    if ui.button(title).on_hover_text("What they do in this scene: the Tracker's note").clicked() {
                        out = Some(Act::ToPlan(id.clone()));
                        ui.close();
                    }
                }
            });
        }
    });
    out
}

impl WriterApp {
    /// ⌘D: the popup, for the document being written in, at the cursor.
    pub(super) fn start_discovery(&mut self, ctx: &egui::Context) {
        let Some(doc) = self.selected.clone() else { return };
        let Some(tab) = self.tab_of(&doc) else { return };
        let at = editor::selection(ctx, tab.id).map_or(tab.doc.text.chars().count(), |s| s.start);
        let near = near_of(&tab.doc.text, at);
        self.discovery = Some(DiscoveryPopup { doc, at, near, words: String::new(), focus: true });
    }

    /// The popup: a line to type in. Return keeps it, Esc doesn't.
    pub(super) fn discovery_popup(&mut self, ctx: &egui::Context) {
        let Some(popup) = self.discovery.as_mut() else { return };
        let (mut save, mut cancel) = (false, false);
        let mut open = true;
        egui::Window::new("Discovery Note")
            .id(egui::Id::unique("discovery-note"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, 80.0))
            .show(ctx, |ui| {
                ui.set_width(440.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("For later: it's kept beside the text, not in it.").weak());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| super::about_ui::help_button(ui, "discovery-notes"));
                });
                ui.add_space(4.0);
                let field = ui.add(
                    egui::TextEdit::singleline(&mut popup.words)
                        .hint_text("A subplot, a character, a thread to weave in\u{2026}")
                        .desired_width(f32::INFINITY),
                );
                if popup.focus {
                    field.request_focus();
                    popup.focus = !field.has_focus();
                }
                if field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    save = true;
                }
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let has_words = !popup.words.trim().is_empty();
                        if ui.add_enabled(has_words, egui::Button::new("Keep")).on_hover_text("Return").clicked() {
                            save = true;
                        }
                        if ui.button("Cancel").on_hover_text("Esc").clicked() {
                            cancel = true;
                        }
                    });
                });
            });
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            cancel = true;
        }
        if save && !popup.words.trim().is_empty() {
            let popup = self.discovery.take().expect("checked above");
            let note = Discovery { words: popup.words.trim().to_owned(), on: crate::stats::key(crate::stats::today()), at: popup.at, near: popup.near, done: false };
            self.change_meta(&popup.doc, |m| m.discoveries.push(note));
            self.back_to_writing(ctx, &popup.doc);
        } else if (cancel || !open)
            && let Some(popup) = self.discovery.take()
        {
            self.back_to_writing(ctx, &popup.doc);
        }
    }

    /// The cursor back in the document's text, after the popup.
    fn back_to_writing(&mut self, ctx: &egui::Context, doc: &str) {
        if let Some(tab) = self.tab_of(doc) {
            let id = editor::editor_id(tab.id);
            ctx.memory_mut(|m| m.request_focus(id));
        }
    }

    /// Change a node's meta, if it's there, marking the manifest to save.
    fn change_meta(&mut self, id: &str, change: impl FnOnce(&mut crate::project::Meta)) {
        let Some(project) = self.project.as_mut() else { return };
        let Some(mut meta) = project.node(id).map(|n| n.meta.clone()) else { return };
        change(&mut meta);
        if project.set_meta(id, meta) {
            self.manifest_dirty = true;
        }
    }

    #[cfg(test)]
    pub(super) fn change_meta_for_test(&mut self, id: &str, change: impl FnOnce(&mut crate::project::Meta)) {
        self.change_meta(id, change);
    }

    /// Who's In This Scene in a document (id, title), every kind.
    pub(super) fn in_scene(&self, doc: &str) -> Vec<(String, String)> {
        let Some(project) = &self.project else { return Vec::new() };
        let Some(node) = project.node(doc) else { return Vec::new() };
        node.meta.links.values().flatten().filter_map(|id| Some((id.clone(), project.node(id)?.title.clone()))).collect()
    }

    /// Do `act` with the document's `i`th discovery note.
    pub(super) fn discovery_act(&mut self, ctx: &egui::Context, doc: &str, i: usize, act: Act) {
        let Some(note) = self.project.as_ref().and_then(|p| p.node(doc)).and_then(|n| n.meta.discoveries.get(i)).cloned() else { return };
        match act {
            Act::GoThere => {
                self.select(doc.to_owned());
                let Some(tab) = self.current() else { return };
                let at = place_of(&tab.doc.text, &note);
                let id = tab.id;
                editor::set_selection(ctx, id, at..at);
                ctx.memory_mut(|m| m.request_focus(editor::editor_id(id)));
                self.reveal = Some(at);
            }
            Act::Toggle => self.change_meta(doc, |m| m.discoveries[i].done = !m.discoveries[i].done),
            Act::Remove => self.change_meta(doc, |m| {
                m.discoveries.remove(i);
            }),
            Act::ToPart => {
                self.select(doc.to_owned());
                let Some(tab) = self.current() else { return };
                let at = place_of(&tab.doc.text, &note);
                let (text, start) = with_part_note(&tab.doc.text, at, &note.words);
                tab.doc.text = text;
                let id = tab.id;
                editor::set_selection(ctx, id, start..start);
                self.reveal = Some(start);
                self.change_meta(doc, |m| {
                    m.discoveries.remove(i);
                });
            }
            Act::ToPlan(profile) => self.change_meta(doc, |m| {
                let plan = m.plan.entry(profile).or_default();
                if !plan.trim().is_empty() {
                    plan.push('\n');
                }
                plan.push_str(&note.words);
                m.discoveries.remove(i);
            }),
            Act::ToScene => {
                self.add_planned_scene(&Place::After(doc.to_owned()), &scene_title(&note.words), &note.words);
                self.change_meta(doc, |m| {
                    m.discoveries.remove(i);
                });
            }
        }
    }

    /// More → Discoveries…: every note in the project, document by
    /// document in binder order, with the done ones hidden unless asked.
    pub(super) fn discoveries_window(&mut self, ctx: &egui::Context) {
        if !self.show_discoveries {
            return;
        }
        let Some(project) = &self.project else { return };
        let docs: Vec<(String, String, Vec<Discovery>)> = project
            .documents()
            .into_iter()
            .filter(|n| !n.meta.discoveries.is_empty())
            .map(|n| (n.id.clone(), n.title.clone(), n.meta.discoveries.clone()))
            .collect();
        let mut open = true;
        let mut show_done = self.discoveries_done;
        let mut picked = None;
        egui::Window::new("Discoveries")
            .open(&mut open)
            .collapsible(false)
            .pivot(egui::Align2::CENTER_CENTER)
            .default_pos(ctx.content_rect().center())
            .default_width(420.0)
            .default_height(420.0)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.checkbox(&mut show_done, "Show done");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| super::about_ui::help_button(ui, "discovery-notes"));
                });
                ui.separator();
                let shown: usize = docs.iter().map(|(.., l)| l.iter().filter(|n| show_done || !n.done).count()).sum();
                if shown == 0 {
                    ui.weak(sloth_core::keys::shown("None yet. While writing, \u{2318}D jots one down where you are."));
                    return;
                }
                egui::ScrollArea::vertical().auto_shrink([false, true]).show(ui, |ui| {
                    for (doc, title, list) in &docs {
                        if !list.iter().any(|n| show_done || !n.done) {
                            continue;
                        }
                        ui.add_space(6.0);
                        ui.label(RichText::new(title).strong());
                        for (i, note) in list.iter().enumerate().filter(|(_, n)| show_done || !n.done) {
                            ui.horizontal(|ui| {
                                let mut done = note.done;
                                if ui.checkbox(&mut done, "").on_hover_text("Done").changed() {
                                    picked = Some((doc.clone(), i, Act::Toggle));
                                }
                                let words = RichText::new(&note.words);
                                let words = if note.done { words.strikethrough().weak() } else { words };
                                let link = egui::Button::new(words).frame(false).wrap();
                                if ui.add(link).on_hover_text(format!("{}: click to go there", note.on)).clicked() {
                                    picked = Some((doc.clone(), i, Act::GoThere));
                                }
                            });
                        }
                    }
                });
            });
        self.discoveries_done = show_done;
        if !open {
            self.show_discoveries = false;
        }
        if let Some((doc, i, act)) = picked {
            self.discovery_act(ctx, &doc, i, act);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(at: usize, near: &str) -> Discovery {
        Discovery { words: "x".into(), on: String::new(), at, near: near.into(), done: false }
    }

    #[test]
    fn a_note_remembers_its_paragraph() {
        let text = "Mara woke.\n\n  The letter came at noon, and she read it twice before burning it.";
        assert_eq!(near_of(text, 0), "Mara woke.");
        assert_eq!(near_of(text, 20), "The letter came at noon, and she read it");
        assert_eq!(near_of("", 0), "");
    }

    #[test]
    fn and_finds_it_again_after_the_text_changes() {
        let text = "Mara woke.\n\nThe letter came.";
        assert_eq!(place_of(text, &note(14, "The letter came")), 12);
        // A paragraph put in above: still found.
        let moved = "A new start.\n\nMara woke.\n\nThe letter came.";
        assert_eq!(place_of(moved, &note(14, "The letter came")), 26);
        // Two like it: the nearer one.
        let twice = "Rain.\nRain.\nRain.";
        assert_eq!(place_of(twice, &note(7, "Rain.")), 6);
        // Gone: where it was, inside the text.
        assert_eq!(place_of("Short.", &note(40, "The letter")), 6);
    }

    #[test]
    fn a_part_note_goes_above_the_paragraph() {
        let (text, at) = with_part_note("Mara woke.\nThe letter came.", 14, "The letter --> trouble");
        assert_eq!(text, "Mara woke.\n<!-- part: The letter \u{2192} trouble -->\nThe letter came.");
        assert_eq!(text.chars().skip(at).collect::<String>(), "The letter came.");
    }

    #[test]
    fn a_new_scene_is_named_from_the_first_sentence() {
        assert_eq!(scene_title("Tom finds the boat. Then he hides it."), "Tom finds the boat");
        let long = "Tom goes back to the harbour at night and finds that the boat he sank has been raised by someone";
        let title = scene_title(long);
        assert!(title.ends_with('\u{2026}') && title.chars().count() <= 61, "{title}");
    }
}
