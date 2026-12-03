//! Gather into Lore's window (More → Gather into Lore…): choose the Lore
//! and the books, look over what's shared and what's new, then gather.
//! The working out and the writing are in lore.rs; this asks, backs every
//! project up, and closes the open one while it's changed on disk.

use std::path::{Path, PathBuf};

use eframe::egui::{self, RichText};

use super::WriterApp;
use crate::lore::{self, Fate, Group};

/// The window's state.
pub(super) struct Gathering {
    lore: Option<PathBuf>,
    /// Projects to gather from: (folder, title, ticked).
    books: Vec<(PathBuf, String, bool)>,
    /// What was found, once looked for.
    groups: Option<Vec<Group>>,
    /// What it did, once done.
    done: Option<String>,
}

/// A project's title from its folder, if it's one of Writer's.
fn title(root: &Path) -> Option<String> {
    super::projects_ui::title_of(root).map(|(t, _)| t)
}

impl WriterApp {
    /// More → Gather into Lore…: the projects you've had open, the Lore
    /// chosen if it's been chosen before.
    pub(super) fn start_gathering(&mut self) {
        let lore = self.settings.lore_root.as_ref().map(PathBuf::from).filter(|p| title(p).is_some());
        let mut roots: Vec<PathBuf> = self.project.iter().map(|p| p.root.clone()).collect();
        for r in &self.recent {
            if !roots.contains(r) {
                roots.push(r.clone());
            }
        }
        let books = roots
            .into_iter()
            .filter(|r| Some(r) != lore.as_ref() && r.join(crate::project::MANIFEST_FILE).is_file())
            .filter_map(|r| Some((r.clone(), title(&r)?, false)))
            .collect();
        self.gathering = Some(Gathering { lore, books, groups: None, done: None });
    }

    pub(super) fn gather_window(&mut self, ctx: &egui::Context) {
        let Some(state) = self.gathering.as_mut() else { return };
        let mut open = true;
        let mut go = false;
        egui::Window::new("Gather into Lore")
            .open(&mut open)
            .collapsible(false)
            .default_width(640.0)
            .default_height(560.0)
            .pivot(egui::Align2::CENTER_CENTER)
            .default_pos(ctx.content_rect().center())
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.weak("One project keeps your universe's characters and places; each book keeps copies linked to it.");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| super::about_ui::help_button(ui, "lore"));
                });
                ui.separator();
                if let Some(done) = &state.done {
                    ui.label(done);
                    return;
                }
                if state.groups.is_none() {
                    pick(ui, state);
                } else {
                    go = review(ui, state);
                }
            });
        if !open {
            self.gathering = None;
        } else if go {
            self.gather_now(ctx);
        }
    }

    /// Back up every project it touches, close the open one if it's among
    /// them, gather, and open it again.
    fn gather_now(&mut self, ctx: &egui::Context) {
        let Some(state) = self.gathering.as_ref() else { return };
        let (Some(lore_root), Some(groups)) = (state.lore.clone(), state.groups.clone()) else { return };
        let mut roots = vec![lore_root.clone()];
        for g in groups.iter().filter(|g| g.include) {
            for c in &g.copies {
                if !roots.contains(&c.root) {
                    roots.push(c.root.clone());
                }
            }
        }
        for root in &roots {
            if let crate::lock::Holder::Other(lock) = crate::lock::holder(root) {
                let name = title(root).unwrap_or_default();
                self.error = Some(format!("{name} is open on {}. Close it there, then gather; nothing's changed.", lock.host));
                return;
            }
        }
        let stamp = chrono::Local::now().format("%Y-%m-%d %H.%M");
        for root in &roots {
            let name = title(root).unwrap_or_default();
            let folder = crate::backup::auto_folder(&self.settings.backups_root(), root);
            let zip = format!("{} {stamp} before gathering into Lore.zip", crate::project::portable_name(&name));
            if let Err(e) = std::fs::create_dir_all(&folder).and_then(|()| crate::backup::back_up(root, &folder, &zip)) {
                self.error = Some(format!("Couldn't back up {name}, so nothing's changed: {e}"));
                return;
            }
        }
        // The open project is changed on disk: closed while that happens.
        let reopen = self.project.as_ref().map(|p| p.root.clone()).filter(|r| roots.contains(r));
        if reopen.is_some() {
            self.sync_running = None;
            self.close_project();
        }
        let result = lore::apply(&lore_root, &groups);
        if let Some(root) = reopen {
            self.open_project(&root);
        }
        let now = ctx.input(|i| i.time);
        match result {
            Ok(done) => {
                self.settings.lore_root = Some(lore_root.display().to_string());
                let books = roots.len() - 1;
                let said = format!(
                    "Done. The Lore has {} new and {} brought up to date; {} cop{} in {} book{} replaced and linked to it. Every project was backed up first (\u{201c}before gathering into Lore\u{201d}).",
                    done.added,
                    done.updated,
                    done.linked,
                    if done.linked == 1 { "y" } else { "ies" },
                    books,
                    if books == 1 { "" } else { "s" },
                );
                self.set_status("Gathered into the Lore".to_owned(), now);
                if let Some(state) = self.gathering.as_mut() {
                    state.done = Some(said);
                }
            }
            Err(e) => {
                self.error = Some(format!("Gathering stopped partway: {e}. Every project was backed up first (\u{201c}before gathering into Lore\u{201d}); restore from those if anything looks wrong."));
            }
        }
    }

    #[cfg(test)]
    pub(super) fn gathering_for_test(&mut self, lore: PathBuf, books: &[PathBuf]) {
        let books = books.iter().map(|b| (b.clone(), title(b).unwrap_or_default(), true)).collect();
        self.gathering = Some(Gathering { lore: Some(lore), books, groups: None, done: None });
    }

    #[cfg(test)]
    pub(super) fn gathered_groups(&mut self) -> Option<&mut Vec<Group>> {
        self.gathering.as_mut()?.groups.as_mut()
    }
}

/// First: which project is the Lore, and which books to gather from.
fn pick(ui: &mut egui::Ui, state: &mut Gathering) {
    ui.label(RichText::new("The Lore").strong());
    ui.horizontal(|ui| {
        let shown = state.lore.as_deref().and_then(title).unwrap_or_else(|| "Choose a project".to_owned());
        let mut chosen = None;
        egui::ComboBox::from_id_salt("lore-project").selected_text(shown).width(260.0).show_ui(ui, |ui| {
            for (root, name, _) in &state.books {
                if ui.selectable_label(false, name).clicked() {
                    chosen = Some(root.clone());
                }
            }
        });
        if ui.button("Choose\u{2026}").on_hover_text("A project's folder").clicked()
            && let Some(folder) = rfd::FileDialog::new().set_title("The Lore Project").pick_folder()
            && title(&folder).is_some()
        {
            chosen = Some(folder);
        }
        if let Some(root) = chosen {
            if let Some(old) = state.lore.replace(root.clone())
                && let Some(name) = title(&old)
            {
                state.books.push((old, name, false));
            }
            state.books.retain(|(r, ..)| *r != root);
        }
    });
    ui.weak("Where the characters, places and the rest are kept as they really are.");
    ui.add_space(10.0);
    ui.label(RichText::new("Gather from").strong());
    egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
        for (_, name, on) in &mut state.books {
            ui.checkbox(on, name.as_str());
        }
    });
    if ui.button("Add Another\u{2026}").clicked()
        && let Some(folder) = rfd::FileDialog::new().set_title("A Project to Gather From").pick_folder()
        && let Some(name) = title(&folder)
        && Some(&folder) != state.lore.as_ref()
        && !state.books.iter().any(|(r, ..)| *r == folder)
    {
        state.books.push((folder, name, true));
    }
    ui.add_space(10.0);
    let ready = state.lore.is_some() && state.books.iter().any(|(.., on)| *on);
    if ui.add_enabled(ready, egui::Button::new("Look for What They Share")).on_disabled_hover_text("Choose the Lore and at least one book").clicked() {
        let Some(lore_root) = state.lore.clone() else { return };
        let mut books = Vec::new();
        for (root, ..) in state.books.iter().filter(|(.., on)| *on) {
            books.extend(lore::read(root).unwrap_or_default());
        }
        state.groups = Some(lore::gather(lore::read(&lore_root).unwrap_or_default(), books));
    }
}

/// Then: what's shared and what's new, to look over. True to gather.
fn review(ui: &mut egui::Ui, state: &mut Gathering) -> bool {
    let Some(groups) = state.groups.as_mut() else { return false };
    let lore_name = state.lore.as_deref().and_then(title).unwrap_or_default();
    let mut back = false;
    ui.horizontal(|ui| {
        if ui.button("\u{2190} Back").clicked() {
            back = true;
        }
        let from: Vec<&str> = state.books.iter().filter(|(.., on)| *on).map(|(_, n, _)| n.as_str()).collect();
        ui.weak(format!("Into {lore_name}, from {}", from.join(", ")));
    });
    if back {
        state.groups = None;
        return false;
    }
    let only = groups.iter().filter(|g| g.only_in_lore()).count();
    let mut join: Option<(usize, usize)> = None;
    ui.add_space(4.0);
    egui::ScrollArea::vertical().auto_shrink([false, true]).max_height(ui.available_height() - 90.0).show(ui, |ui| {
        for (heading, new) in [("In the Lore and in the books", false), ("New to the Lore", true)] {
            let shown: Vec<usize> = (0..groups.len()).filter(|&i| !groups[i].only_in_lore() && groups[i].is_new() == new).collect();
            if shown.is_empty() {
                continue;
            }
            ui.add_space(6.0);
            ui.label(RichText::new(format!("{heading} ({})", shown.len())).strong());
            for i in shown {
                // Others of its kind, for Same as.
                let others: Vec<(usize, String)> =
                    (0..groups.len()).filter(|&j| j != i && groups[j].kind().id == groups[i].kind().id).map(|j| (j, groups[j].title.clone())).collect();
                if let Some(target) = group_row(ui, &mut groups[i], i, &others) {
                    join = Some((target, i));
                }
            }
        }
        if only > 0 {
            ui.add_space(6.0);
            ui.weak(format!("{only} only in the Lore: nothing to do. Use Same as on one above if it's one of them by another name."));
        }
    });
    if let Some((into, from)) = join {
        // Into Lore's, if one of them is.
        let (into, from) = if groups[from].lore.is_some() && groups[into].lore.is_none() { (from, into) } else { (into, from) };
        lore::join(groups, into, from);
    }
    ui.separator();
    let ticked = groups.iter().filter(|g| g.include).count();
    ui.weak("Every project is backed up first. A book's copies become the Lore's text, linked to it; nothing that says more is lost (it's added at the end, with where it came from).");
    ui.add_space(4.0);
    ui.add_enabled(ticked > 0, egui::Button::new(format!("Gather {ticked}"))).clicked()
}

/// One profile: whether to gather it, its name, where it's found, what
/// happens, and its versions. Returns a group it's the same as.
fn group_row(ui: &mut egui::Ui, g: &mut Group, i: usize, others: &[(usize, String)]) -> Option<usize> {
    let mut same = None;
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.checkbox(&mut g.include, "");
        let titles = g.titles();
        if titles.len() > 1 {
            egui::ComboBox::from_id_salt(("lore-title", i)).selected_text(g.title.clone()).show_ui(ui, |ui| {
                for t in titles {
                    ui.selectable_value(&mut g.title, t.clone(), t);
                }
            });
        } else {
            ui.label(RichText::new(&g.title).strong());
        }
        ui.label(RichText::new(format!("{} \u{b7} {}", g.kind().item, g.found_in())).small().weak());
        ui.menu_button(RichText::new("Same as\u{2026}").small(), |ui| {
            ui.weak("One by two names: put them together");
            egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                for (j, name) in others {
                    if ui.button(name).clicked() {
                        same = Some(*j);
                        ui.close();
                    }
                }
            });
        });
    });
    ui.indent(("lore-group", i), |ui| {
        let (says, warn) = summary(g);
        let says = RichText::new(says).small();
        ui.label(if warn { says.color(ui.visuals().warn_fg_color) } else { says.weak() });
        if g.copies.len() > 1 {
            egui::CollapsingHeader::new(RichText::new("Versions").small()).id_salt(("lore-versions", i)).show(ui, |ui| versions(ui, g, i));
        }
    });
    same
}

/// What gathering does with it, in a line, and whether it's worth a look.
fn summary(g: &Group) -> (String, bool) {
    let chosen = &g.copies[g.chosen()].project;
    let mut parts = vec![if g.is_new() { format!("New, from {chosen}") } else if g.lore == Some(g.chosen()) { "The Lore's text kept".to_owned() } else { format!("{chosen}'s text") }];
    for (c, fate) in g.copies.iter().zip(&g.fates) {
        match fate {
            Fate::Synopsis => parts.push(format!("{}'s line becomes its synopsis", c.project)),
            Fate::Added => parts.push(format!("{}'s version says more: added at the end", c.project)),
            Fate::Dropped => parts.push(format!("{}'s left out", c.project)),
            Fate::Chosen | Fate::Same => {}
        }
    }
    if let Some(i) = g.lore
        && g.copies[i].title != g.title
    {
        parts.push(format!("renamed from {}", g.copies[i].title));
    }
    (parts.join("; "), g.differs())
}

/// Each copy: its project, what happens to it, and how it starts.
fn versions(ui: &mut egui::Ui, g: &mut Group, i: usize) {
    let mut set = None;
    for (k, c) in g.copies.iter().enumerate() {
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new(&c.project).small().strong());
            let fate = g.fates[k];
            let name = |f: Fate| match f {
                Fate::Chosen => "Its text",
                Fate::Same => "Already said",
                Fate::Synopsis => "The synopsis",
                Fate::Added => "Added at the end",
                Fate::Dropped => "Left out",
            };
            egui::ComboBox::from_id_salt(("lore-fate", i, k)).selected_text(RichText::new(name(fate)).small()).show_ui(ui, |ui| {
                for f in [Fate::Chosen, Fate::Added, Fate::Synopsis, Fate::Dropped] {
                    if ui.selectable_label(fate == f, name(f)).clicked() && fate != f {
                        set = Some((k, f));
                    }
                }
            });
        });
        let start: String = c.text.trim().chars().take(240).collect();
        let more = if c.text.trim().chars().count() > 240 { "\u{2026}" } else { "" };
        ui.add(egui::Label::new(RichText::new(format!("{start}{more}")).small().weak()).wrap());
    }
    if let Some((k, f)) = set {
        g.set_fate(k, f);
    }
}
