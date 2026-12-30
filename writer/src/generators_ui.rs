//! The Generators window: names and places made up from letters (see
//! generators.rs). Roll, hold the words you like and roll again, keep the
//! ones that spark (with the project, trimmed to the bit you want), and
//! send one to the text, the Glossary or a new profile.

use std::collections::HashSet;

use eframe::egui::{self, RichText};
use sloth_core::{editing, editor};

use super::WriterApp;
use crate::generators::{Chain, Kind, Knobs, Made, Maker, Source};
use crate::project::{CHARACTERS, Place, THREADS};

/// Kinds of profile that aren't places: their names don't teach Places.
const NOT_PLACES: &[&str] = &[CHARACTERS, THREADS, "themes", "sources", "objects"];

/// The window, while it's open.
pub(super) struct Generators {
    kind: Kind,
    source: [Source; 2],
    knobs: [Knobs; 2],
    made: [Vec<Made>; 2],
    /// Your world's letters, for Names and for Places.
    chains: [Chain; 2],
    /// Names in use (the project's profiles, and the Lore's).
    taken: HashSet<String>,
    rng: fastrand::Rng,
}

/// Where a name or place is sent.
enum Send {
    Copy(String),
    Insert(String),
    Glossary(String),
    /// A new profile of this kind, by this name.
    Profile(String, String),
}

fn index(kind: Kind) -> usize {
    match kind {
        Kind::Names => 0,
        Kind::Places => 1,
    }
}

impl Generators {
    /// Roll: every one again (keeping held words), as many as asked for.
    fn roll(&mut self) {
        let i = index(self.kind);
        let source = self.source[i];
        let chain = (source == Source::World && self.chains[i].is_ready()).then_some(&self.chains[i]);
        let maker = Maker { kind: self.kind, knobs: &self.knobs[i], chain, taken: &self.taken };
        let count = self.knobs[i].count.clamp(1, 40);
        let made = &mut self.made[i];
        made.truncate(count);
        for m in made.iter_mut() {
            *m = maker.reroll(m, &mut self.rng);
        }
        while made.len() < count {
            made.push(maker.make(&mut self.rng));
        }
    }
}

#[cfg(test)]
impl Generators {
    /// The words of what's showing, for tests.
    pub(super) fn made_words(&self) -> Vec<Vec<String>> {
        self.made[index(self.kind)].iter().map(|m| m.words.clone()).collect()
    }
}

impl WriterApp {
    pub(super) fn open_generators(&mut self) {
        if self.generators.is_some() {
            return;
        }
        let (names, places, all) = self.names_in_use();
        let mut g = Generators {
            kind: Kind::Names,
            source: [Source::Classic; 2],
            knobs: [Knobs::classic(Kind::Names), Knobs::classic(Kind::Places)],
            made: [Vec::new(), Vec::new()],
            chains: [Chain::learn(names.iter().map(String::as_str)), Chain::learn(places.iter().map(String::as_str))],
            taken: crate::generators::taken(all.iter().map(String::as_str)),
            rng: fastrand::Rng::new(),
        };
        g.roll();
        self.generators = Some(g);
    }

    /// The names of the project's profiles and the Lore's: characters',
    /// places' (locations, realms and the like), and every one.
    fn names_in_use(&self) -> (Vec<String>, Vec<String>, Vec<String>) {
        let (mut names, mut places, mut all) = (Vec::new(), Vec::new(), Vec::new());
        let mut add = |kind: &str, title: &str| {
            if kind == CHARACTERS {
                names.push(title.to_owned());
            } else if !NOT_PLACES.contains(&kind) {
                places.push(title.to_owned());
            }
            all.push(title.to_owned());
        };
        if let Some(project) = &self.project {
            for kind in project.profile_kinds() {
                for node in project.profile_items(&kind.id) {
                    add(&kind.id, &node.title);
                }
            }
        }
        if let Some(root) = self.lore_root() {
            for copy in crate::lore::read(&root).unwrap_or_default() {
                add(&copy.kind.id, &copy.title);
            }
        }
        (names, places, all)
    }

    pub(super) fn generators_window(&mut self, ctx: &egui::Context) {
        let Some(g) = self.generators.as_mut() else { return };
        let Some(project) = self.project.as_ref() else {
            self.generators = None;
            return;
        };
        let kinds: Vec<(String, String)> = project.profile_kinds().iter().filter(|k| k.id != THREADS).map(|k| (k.id.clone(), k.item.clone())).collect();
        let mut kept = project.manifest.kept.clone();
        let can_insert = self.selected.as_ref().is_some_and(|id| self.open.contains_key(id));
        let accent = ctx.global_style().visuals.hyperlink_color;
        let mut sends: Vec<Send> = Vec::new();
        let mut keep: Vec<String> = Vec::new();
        let mut kept_changed = false;
        let mut open = true;
        egui::Window::new("Generators")
            .id(egui::Id::unique("generators"))
            .open(&mut open)
            .default_width(560.0)
            .resizable(true)
            .show(ctx, |ui| {
                let was = (g.kind, g.source);
                ui.horizontal(|ui| {
                    for kind in Kind::ALL {
                        ui.selectable_value(&mut g.kind, kind, kind.title());
                    }
                    ui.separator();
                    let i = index(g.kind);
                    ui.selectable_value(&mut g.source[i], Source::Classic, "Classic").on_hover_text("Letters picked at random, consonant and vowel in turn");
                    let ready = g.chains[i].is_ready();
                    let world = ui.add_enabled(ready, egui::Button::selectable(g.source[i] == Source::World, "Your world"));
                    let what = if g.kind == Kind::Names { "characters" } else { "locations, realms and the like" };
                    let world = if ready {
                        world.on_hover_text(format!("Letters that follow one another as they do in your {what}' names (this project's, and the Lore's)"))
                    } else {
                        world.on_disabled_hover_text(format!("Once there are a few more {what} (in this project or the Lore), names that sound like them"))
                    };
                    if world.clicked() {
                        g.source[i] = Source::World;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| super::about_ui::help_button(ui, "generators"));
                });
                if (g.kind, g.source) != was {
                    // Another kind, or other letters: a fresh lot (keeping held words).
                    g.roll();
                }
                ui.add_space(4.0);
                knobs_ui(ui, g.kind, &mut g.knobs[index(g.kind)]);
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.button("Roll").on_hover_text("Make them again, keeping the words you're holding").clicked() {
                        g.roll();
                    }
                    ui.weak("Click a word to hold it while you roll.");
                });
                ui.separator();
                let i = index(g.kind);
                egui::ScrollArea::vertical().id_salt("generated").max_height(280.0).auto_shrink([false, true]).show(ui, |ui| {
                    for made in g.made[i].iter_mut() {
                        ui.horizontal(|ui| {
                            for (w, word) in made.words.iter().enumerate() {
                                let held = made.held[w];
                                let text = if held { RichText::new(word).strong().color(accent) } else { RichText::new(word) };
                                let button = ui.add(egui::Button::new(text).frame(held).selected(held));
                                let button = button.on_hover_text(if held { "Held: click to let it go" } else { "Click to hold this word while you roll" });
                                if button.clicked() {
                                    made.held[w] = !held;
                                }
                                button.context_menu(|ui| {
                                    if ui.button("Keep Just This Word").clicked() {
                                        keep.push(word.clone());
                                    }
                                    if let Some(send) = send_menu(ui, word, &kinds, can_insert) {
                                        sends.push(send);
                                    }
                                });
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let text = made.text();
                                ui.menu_button("\u{2026}", |ui| {
                                    if let Some(send) = send_menu(ui, &text, &kinds, can_insert) {
                                        sends.push(send);
                                    }
                                })
                                .response
                                .on_hover_text("Copy it, put it in the text, or make it a profile");
                                if ui.small_button("Keep").on_hover_text("Keep it with the project, below").clicked() {
                                    keep.push(text);
                                }
                            });
                        });
                    }
                });
                ui.separator();
                ui.label(RichText::new(format!("Kept ({})", kept.len())).strong());
                if kept.is_empty() {
                    ui.weak("Keep the ones that spark. They stay with the project, and you can trim each to the bit you like.");
                }
                let mut remove = None;
                egui::ScrollArea::vertical().id_salt("kept").max_height(180.0).auto_shrink([false, true]).show(ui, |ui| {
                    for (k, name) in kept.iter_mut().enumerate() {
                        ui.horizontal(|ui| {
                            let edit = ui.add(egui::TextEdit::singleline(name).desired_width(260.0)).on_hover_text("Trim it to the bit you like");
                            if edit.changed() {
                                kept_changed = true;
                            }
                            ui.menu_button("\u{2026}", |ui| {
                                if let Some(send) = send_menu(ui, name.trim(), &kinds, can_insert) {
                                    sends.push(send);
                                }
                            });
                            if ui.small_button("\u{d7}").on_hover_text("Let it go").clicked() {
                                remove = Some(k);
                            }
                        });
                    }
                });
                if let Some(k) = remove {
                    kept.remove(k);
                    kept_changed = true;
                }
            });
        if !open {
            self.generators = None;
        }
        for name in keep {
            if !kept.iter().any(|k| k.trim().eq_ignore_ascii_case(name.trim())) {
                kept.push(name);
                kept_changed = true;
            }
        }
        if kept_changed && let Some(project) = self.project.as_mut() {
            project.manifest.kept = kept;
            self.manifest_dirty = true;
        }
        for send in sends {
            self.send_generated(ctx, send);
        }
    }

    fn send_generated(&mut self, ctx: &egui::Context, send: Send) {
        match send {
            Send::Copy(text) => ctx.copy_text(text),
            Send::Insert(text) => {
                let Some(id) = self.selected.clone() else { return };
                let Some(tab) = self.tab_of(&id) else { return };
                let tab_id = tab.id;
                editor::apply_edit(ctx, tab_id, &mut tab.doc.text, |t, sel| editing::replace(t, sel, &text));
                ctx.memory_mut(|m| m.request_focus(editor::editor_id(tab_id)));
            }
            Send::Glossary(text) => self.start_glossary_add(text),
            Send::Profile(kind, name) => self.make_generated_profile(&kind, &name),
        }
    }

    /// A new profile of `kind` called `name`, opened beside the text.
    pub(super) fn make_generated_profile(&mut self, kind: &str, name: &str) {
        let Some(project) = self.project.as_mut() else { return };
        match project.add_document(&Place::Into(kind.to_owned()), name) {
            Ok(id) => {
                // Not made again, now it's in use.
                if let Some(g) = self.generators.as_mut() {
                    g.taken.extend(crate::generators::taken([name]));
                }
                self.open_in_split(id);
            }
            Err(e) => self.error = Some(format!("Couldn't make the profile: {e}")),
        }
    }
}

/// The knobs for one kind: lengths, starts and contains, how wild, how many.
fn knobs_ui(ui: &mut egui::Ui, kind: Kind, knobs: &mut Knobs) {
    egui::Grid::new("generator-knobs").num_columns(4).spacing([10.0, 6.0]).show(ui, |ui| {
        match kind {
            Kind::Names => {
                ui.label("First name");
                range(ui, &mut knobs.first, 1..=20, "letters");
                ui.label("Last name");
                range(ui, &mut knobs.rest, 1..=20, "letters");
            }
            Kind::Places => {
                ui.label("Words");
                range(ui, &mut knobs.words, 1..=6, "");
                ui.label("Each");
                range(ui, &mut knobs.first, 1..=24, "letters");
                knobs.rest = knobs.first;
            }
        }
        ui.end_row();
        ui.label("Starts with");
        ui.add(egui::TextEdit::singleline(&mut knobs.starts).desired_width(90.0)).on_hover_text("The first word starts with these letters");
        ui.label("Contains");
        ui.add(egui::TextEdit::singleline(&mut knobs.contains).desired_width(90.0)).on_hover_text("One of the words has these letters in it");
        ui.end_row();
        ui.label("Wild");
        ui.add(egui::Slider::new(&mut knobs.wild, 0.0..=0.6).show_value(false))
            .on_hover_text("How often the pattern breaks: to the left, easy to say; to the right, clumps and gibberish to take bits from");
        ui.label("How many");
        ui.add(egui::DragValue::new(&mut knobs.count).range(1..=40));
        ui.end_row();
    });
}

/// From `a` to `b`, kept in order.
fn range(ui: &mut egui::Ui, (a, b): &mut (usize, usize), limits: std::ops::RangeInclusive<usize>, unit: &str) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        ui.add(egui::DragValue::new(a).range(limits.clone()));
        ui.label("to");
        ui.add(egui::DragValue::new(b).range(limits));
        if !unit.is_empty() {
            ui.weak(unit);
        }
    });
    if *b < *a {
        *b = *a;
    }
}

/// Copy, put in the text, add to the Glossary, or make a profile.
fn send_menu(ui: &mut egui::Ui, text: &str, kinds: &[(String, String)], can_insert: bool) -> Option<Send> {
    let mut send = None;
    if ui.button("Copy").clicked() {
        send = Some(Send::Copy(text.to_owned()));
    }
    let insert = ui.add_enabled(can_insert, egui::Button::new("Put in the Text"));
    if insert.on_disabled_hover_text("Open a document to write it in").on_hover_text("At the cursor, in the document you're writing").clicked() {
        send = Some(Send::Insert(text.to_owned()));
    }
    if ui.button("Add to Glossary\u{2026}").clicked() {
        send = Some(Send::Glossary(text.to_owned()));
    }
    if !kinds.is_empty() {
        ui.separator();
        for (kind, item) in kinds {
            if ui.button(format!("New {item}")).on_hover_text(format!("A {} profile called {text}", item.to_lowercase())).clicked() {
                send = Some(Send::Profile(kind.clone(), text.to_owned()));
            }
        }
    }
    if send.is_some() {
        ui.close();
    }
    send
}
