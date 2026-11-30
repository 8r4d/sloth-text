//! Stronger verbs in the window (see verbs.rs): suggestions for adverbs in
//! the right-click menu, looked up online in the background when that's on,
//! and the Stronger Verbs window to keep, edit and add your own.

use std::collections::HashSet;
use std::path::PathBuf;
use std::thread::JoinHandle;
use std::time::Duration;

use eframe::egui::{self, RichText};

use super::WriterApp;
use crate::verbs::{self, Source, Store, Suggestion};

/// What a fix's key starts with, for a stronger verb.
pub(super) const KEY: &str = "verbs:";

/// The pair a fix's key is for: "verbs:walk slowly" → (walk, slowly).
pub(super) fn pair(key: &str) -> Option<(String, String)> {
    let (v, a) = key.strip_prefix(KEY)?.split_once(' ')?;
    Some((v.to_owned(), a.to_owned()))
}

/// A pair being looked up online, on a thread.
type Lookup = (String, String, JoinHandle<Result<Vec<String>, String>>);

/// Your pairs and what's been looked up, a lookup under way, and the window.
pub(super) struct VerbsState {
    pub store: Store,
    lookup: Option<Lookup>,
    /// Pairs that couldn't be looked up (offline, say): not asked again
    /// until Writer starts again.
    failed: HashSet<(String, String)>,
    pub show_window: bool,
    form: Form,
    filter: String,
}

#[derive(Default)]
struct Form {
    verb: String,
    adverb: String,
    words: String,
    leave_alone: bool,
}

impl VerbsState {
    pub fn new(dir: Option<PathBuf>) -> Self {
        VerbsState {
            store: Store::load(dir.as_deref()),
            lookup: None,
            failed: HashSet::new(),
            show_window: false,
            form: Form::default(),
            filter: String::new(),
        }
    }

    fn edit(&mut self, verb: &str, adverb: &str) {
        let (words, leave) = match self.store.find(verb, adverb) {
            Some((w, Source::Yours)) => (w.join(", "), w.is_empty()),
            Some((w, _)) => (w.join(", "), false),
            None => (String::new(), false),
        };
        self.form = Form { verb: verb.to_owned(), adverb: adverb.to_owned(), words, leave_alone: leave };
        self.show_window = true;
    }
}

impl WriterApp {
    /// Look up the next pair nobody knows, one at a time, if that's on.
    pub(super) fn verbs_lookups(&mut self, ctx: &egui::Context, pending: &[(String, String)]) {
        if let Some((_, _, handle)) = &self.verbs.lookup {
            if !handle.is_finished() {
                ctx.request_repaint_after(Duration::from_millis(200));
                return;
            }
            let (verb, adverb, handle) = self.verbs.lookup.take().expect("there");
            match handle.join() {
                Ok(Ok(words)) => self.verbs.store.add_looked_up(&verb, &adverb, words),
                _ => {
                    self.verbs.failed.insert((verb, adverb));
                }
            }
            ctx.request_repaint();
        }
        if !self.settings.verbs_online || cfg!(test) {
            return;
        }
        let next = pending.iter().find(|(v, a)| !self.verbs.failed.contains(&(v.clone(), a.clone())) && self.verbs.store.find(v, a).is_none());
        if let Some((verb, adverb)) = next.cloned() {
            let (v, a) = (verb.clone(), adverb.clone());
            let handle = std::thread::spawn(move || verbs::look_up(&v, &a));
            self.verbs.lookup = Some((verb, adverb, handle));
            ctx.request_repaint_after(Duration::from_millis(200));
        }
    }

    /// A suggestion as the right-click menu shows it.
    pub(super) fn verb_fix(s: &Suggestion) -> sloth_core::editor::Fix {
        sloth_core::editor::Fix {
            range: s.range.clone(),
            message: format!("{} {} \u{2192} {} ({})", s.verb, s.adverb, s.words.join(", "), s.source.name()),
            options: s.replacements.clone(),
            key: format!("{KEY}{}", s.key()),
            ignore_label: format!("Leave \u{201c}{}\u{201d} Alone", s.key()),
            actions: vec!["Edit These Suggestions\u{2026}".to_owned()],
        }
    }

    /// A stronger verb was chosen in the text: one looked up becomes yours.
    pub(super) fn verb_chosen(&mut self, key: &str, with: &str) {
        let Some((verb, adverb)) = pair(key) else { return };
        let Some(s) = self.style.verbs.iter().find(|s| s.verb == verb && s.adverb == adverb) else { return };
        if s.source != Source::LookedUp {
            return;
        }
        let word = s.replacements.iter().position(|r| r == with).map(|i| s.words[i].clone());
        self.verbs.store.keep(&verb, &adverb, word.as_deref());
    }

    /// Leave a pair alone (not marked, no suggestions), in your list.
    pub(super) fn verb_leave_alone(&mut self, key: &str) {
        if let Some((verb, adverb)) = pair(key) {
            self.verbs.store.set_yours(&verb, &adverb, Vec::new());
        }
    }

    pub(super) fn verb_action(&mut self, key: &str, _action: usize) {
        if let Some((verb, adverb)) = pair(key) {
            self.verbs.edit(&verb, &adverb);
        }
    }

    pub(super) fn open_verbs_window(&mut self) {
        self.verbs.show_window = true;
    }

    /// The Stronger Verbs window.
    pub(super) fn verbs_window(&mut self, ctx: &egui::Context) {
        if !self.verbs.show_window {
            return;
        }
        self.verbs.store.refresh();
        let mut open = true;
        let mut online = self.settings.verbs_online;
        let mut save = None;
        let mut remove = None;
        let mut forget = None;
        let mut keep = None;
        let mut keep_all = false;
        let mut edit = None;
        let state = &mut self.verbs;
        egui::Window::new("Stronger Verbs")
            .id(egui::Id::unique("verbs-window"))
            .open(&mut open)
            .default_width(600.0)
            .default_height(560.0)
            .min_width(420.0)
            .resizable(true)
            .show(ctx, |ui| {
                ui.add(
                    egui::Label::new(
                        RichText::new(format!(
                            "Suggestions for an adverb and its verb (Style \u{2192} Adverbs): right-click a marked adverb to use one. Yours come first, then the ones looked up, then {} built in from WordNet.",
                            verbs::built_in_count()
                        ))
                        .small()
                        .weak(),
                    )
                    .wrap(),
                );
                ui.add_space(4.0);
                ui.checkbox(&mut online, "Look up the ones nobody knows, online")
                    .on_hover_text("Asks Datamuse (datamuse.com) for verbs meaning the verb and adverb together. Only those two words are sent, never your text. What comes back is kept on this computer, asked once.");
                ui.add_space(6.0);

                // Add, or change.
                ui.label(RichText::new("Add or change a pair").small().weak());
                let form = &mut state.form;
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut form.verb).hint_text("walk").desired_width(90.0));
                    ui.add(egui::TextEdit::singleline(&mut form.adverb).hint_text("slowly").desired_width(90.0));
                    ui.label("\u{2192}");
                    ui.add_enabled(!form.leave_alone, egui::TextEdit::singleline(&mut form.words).hint_text("amble, trudge, shuffle").desired_width(ui.available_width()));
                });
                let (v, a) = (form.verb.trim().to_lowercase(), form.adverb.trim().to_lowercase());
                ui.horizontal(|ui| {
                    ui.checkbox(&mut form.leave_alone, "Leave it alone").on_hover_text("Not marked, and nothing suggested");
                    let words: Vec<String> = form.words.split(',').map(|w| w.trim().to_lowercase()).filter(|w| !w.is_empty()).collect();
                    let ok = !v.is_empty() && !a.is_empty() && (form.leave_alone || !words.is_empty());
                    if ui.add_enabled(ok, egui::Button::new("Save")).clicked() {
                        save = Some((v.clone(), a.clone(), if form.leave_alone { Vec::new() } else { words }));
                    }
                });
                // What's known already, to start from.
                if !v.is_empty() && !a.is_empty() {
                    let mut known = Vec::new();
                    if let Some(e) = state.store.looked_up.get(&v, &a) {
                        known.push(("Looked up", e.options.clone()));
                    }
                    if let Some(w) = verbs::built_in_for(&v, &a) {
                        known.push(("WordNet", w.to_vec()));
                    }
                    for (from, words) in known.into_iter().filter(|(_, w)| !w.is_empty()) {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new(format!("{from}: {}", words.join(", "))).small().weak());
                            if ui.small_button("Use These").clicked() {
                                form.words = words.join(", ");
                                form.leave_alone = false;
                            }
                        });
                    }
                }
                ui.add_space(6.0);
                ui.separator();
                ui.add(egui::TextEdit::singleline(&mut state.filter).hint_text("Find a verb or adverb").desired_width(f32::INFINITY));
                let filter = state.filter.trim().to_lowercase();
                let shown = |e: &&verbs::Entry| filter.is_empty() || e.verb.contains(&filter) || e.adverb.contains(&filter) || e.options.iter().any(|o| o.contains(&filter));
                egui::ScrollArea::vertical().auto_shrink([false, true]).show(ui, |ui| {
                    let yours: Vec<verbs::Entry> = state.store.yours.entries().filter(shown).cloned().collect();
                    egui::CollapsingHeader::new(format!("Yours ({})", state.store.yours.len())).default_open(true).show(ui, |ui| {
                        if yours.is_empty() {
                            ui.weak("None yet: save a pair above, keep one looked up, or choose a looked-up verb in the text.");
                        }
                        for (i, e) in yours.iter().enumerate() {
                            pair_row(ui, i, RichText::new(e.key()).strong(), &e.options, "left alone", 2, |ui| {
                                if ui.small_button("Remove").clicked() {
                                    remove = Some((e.verb.clone(), e.adverb.clone()));
                                }
                                if ui.small_button("Edit").clicked() {
                                    edit = Some((e.verb.clone(), e.adverb.clone()));
                                }
                            });
                        }
                    });
                    let looked: Vec<verbs::Entry> = state.store.looked_up.entries().filter(shown).cloned().collect();
                    egui::CollapsingHeader::new(format!("Looked up ({})", state.store.looked_up.len())).default_open(true).show(ui, |ui| {
                        if looked.is_empty() {
                            ui.weak(if online { "Nothing yet: pairs nobody knows are looked up as they're marked." } else { "Nothing: looking up online is off." });
                        } else if looked.iter().any(|e| !e.options.is_empty()) && ui.small_button("Keep All").on_hover_text("Make every pair shown here yours").clicked() {
                            keep_all = true;
                        }
                        for (i, e) in looked.iter().enumerate() {
                            pair_row(ui, i, RichText::new(e.key()), &e.options, "nothing found", 3, |ui| {
                                if ui.small_button("Forget").on_hover_text("Take it out (it may be looked up again)").clicked() {
                                    forget = Some((e.verb.clone(), e.adverb.clone()));
                                }
                                if ui.small_button("Edit").on_hover_text("Change it, and make it yours").clicked() {
                                    edit = Some((e.verb.clone(), e.adverb.clone()));
                                }
                                if !e.options.is_empty() && ui.small_button("Keep").on_hover_text("Make it yours").clicked() {
                                    keep = Some((e.verb.clone(), e.adverb.clone()));
                                }
                            });
                        }
                    });
                });
                ui.separator();
                if let Some(path) = state.store.yours.path().map(|p| p.to_path_buf()) {
                    ui.horizontal(|ui| {
                        if ui.button("Show the Files").on_hover_text("Both are plain text, a line a pair, to edit by hand or keep a copy of").clicked()
                            && let Some(dir) = path.parent()
                        {
                            let _ = std::fs::create_dir_all(dir);
                            let _ = opener::open(dir);
                        }
                        ui.label(RichText::new(format!("{} and {}", verbs::YOURS, verbs::LOOKED_UP)).small().weak());
                    });
                }
            });
        let state = &mut self.verbs;
        if let Some((v, a, words)) = save {
            state.store.set_yours(&v, &a, words);
            if state.store.looked_up.get(&v, &a).is_some() {
                state.store.remove_looked_up(&v, &a);
            }
            state.form = Form::default();
        }
        if let Some((v, a)) = edit {
            state.edit(&v, &a);
        }
        if let Some((v, a)) = remove {
            state.store.remove_yours(&v, &a);
        }
        if let Some((v, a)) = forget {
            state.store.remove_looked_up(&v, &a);
        }
        if let Some((v, a)) = keep {
            state.store.keep(&v, &a, None);
        }
        if keep_all {
            let filter = state.filter.trim().to_lowercase();
            let all: Vec<(String, String)> = state
                .store
                .looked_up
                .entries()
                .filter(|e| !e.options.is_empty())
                .filter(|e| filter.is_empty() || e.verb.contains(&filter) || e.adverb.contains(&filter) || e.options.iter().any(|o| o.contains(&filter)))
                .map(|e| (e.verb.clone(), e.adverb.clone()))
                .collect();
            for (v, a) in all {
                state.store.keep(&v, &a, None);
            }
        }
        self.settings.verbs_online = online;
        if !open {
            self.verbs.show_window = false;
        }
    }
}

/// The pair's own column, wide enough for most "verb adverb" keys.
const PAIR_WIDTH: f32 = 150.0;
/// Room kept for each small button at a row's right-hand end.
const BUTTON_WIDTH: f32 = 62.0;

/// One pair in the Stronger Verbs window: the pair, its verbs filling the
/// middle (wrapping onto more lines rather than squeezing), and `buttons`
/// at the right, laid out right to left. Every other row is shaded.
fn pair_row(ui: &mut egui::Ui, index: usize, key: RichText, options: &[String], none: &str, buttons: usize, add_buttons: impl FnOnce(&mut egui::Ui)) {
    let background = ui.painter().add(egui::Shape::Noop);
    let gap = ui.spacing().item_spacing.x * 2.0;
    let width = ui.available_width();
    let words_width = (width - PAIR_WIDTH - BUTTON_WIDTH * buttons as f32 - gap * 2.0).max(80.0);
    let row = ui.horizontal_top(|ui| {
        ui.allocate_ui_with_layout(egui::vec2(PAIR_WIDTH, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
            ui.set_width(PAIR_WIDTH);
            ui.add(egui::Label::new(key).wrap());
        });
        ui.add_space(gap);
        ui.allocate_ui_with_layout(egui::vec2(words_width, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
            ui.set_width(words_width);
            if options.is_empty() {
                ui.weak(none);
            } else {
                ui.add(egui::Label::new(options.join(", ")).wrap());
            }
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), add_buttons);
    });
    let rect = row.response.rect.expand2(egui::vec2(4.0, 2.0));
    if index % 2 == 1 {
        ui.painter().set(background, egui::Shape::rect_filled(rect, 2.0, ui.visuals().faint_bg_color));
    }
    ui.add_space(4.0);
}
