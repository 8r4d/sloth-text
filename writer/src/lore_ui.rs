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

/// More → From the Lore… (or + Character → From the Lore… in a scene):
/// the Lore's profiles, to bring into this book as linked copies.
pub(super) struct LorePicker {
    /// Only this kind (from a scene's + menu), or all.
    kind: Option<String>,
    /// The scene to put them in too.
    scene: Option<String>,
    /// The Lore's profiles, read when the window opened.
    copies: Vec<lore::Copy>,
    ticked: Vec<String>,
    search: String,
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

    /// The Lore's profiles to pick from: `kind` only, and into `scene`
    /// too, if given.
    pub(super) fn start_lore_picker(&mut self, kind: Option<String>, scene: Option<String>) {
        let copies = self.lore_root().and_then(|r| lore::read(&r).ok()).unwrap_or_default();
        self.lore_picker = Some(LorePicker { kind, scene, copies, ticked: Vec::new(), search: String::new() });
    }

    /// The Lore's folder, if it's set and still a project, and isn't the
    /// one open.
    fn lore_root(&self) -> Option<PathBuf> {
        let root = PathBuf::from(self.settings.lore_root.as_deref()?);
        let open_here = self.project.as_ref().is_some_and(|p| p.root == root);
        (!open_here && title(&root).is_some()).then_some(root)
    }

    pub(super) fn lore_picker_window(&mut self, ctx: &egui::Context) {
        let Some(picker) = self.lore_picker.as_mut() else { return };
        let Some(project) = self.project.as_ref() else { return };
        let lore_name = self.settings.lore_root.as_deref().map(Path::new).and_then(title);
        let open_here = self.settings.lore_root.as_deref().is_some_and(|l| Path::new(l) == project.root);
        let mut open = true;
        let mut bring = false;
        let mut choose = false;
        let scene_title = picker.scene.as_deref().and_then(|s| project.node(s)).map(|n| n.title.clone());
        egui::Window::new("From the Lore")
            .open(&mut open)
            .collapsible(false)
            .default_width(460.0)
            .default_height(520.0)
            .pivot(egui::Align2::CENTER_CENTER)
            .default_pos(ctx.content_rect().center())
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    match &lore_name {
                        Some(name) if !open_here => ui.weak(format!("Linked copies from {name}, to keep in step with it")),
                        Some(_) => ui.weak("This is the Lore: open a book to bring its people in"),
                        None => ui.weak("Choose your Lore project first"),
                    };
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| super::about_ui::help_button(ui, "lore"));
                });
                if lore_name.is_none() {
                    ui.add_space(6.0);
                    if ui.button("Choose the Lore\u{2026}").clicked() {
                        choose = true;
                    }
                    ui.weak("Or More \u{2192} Gather into Lore\u{2026}, which chooses it as it gathers.");
                    return;
                }
                if open_here {
                    return;
                }
                ui.add(egui::TextEdit::singleline(&mut picker.search).hint_text("Find by name").desired_width(f32::INFINITY));
                ui.separator();
                let find = picker.search.trim().to_lowercase();
                let mut kinds: Vec<(String, String)> = Vec::new();
                for c in &picker.copies {
                    if picker.kind.as_ref().is_none_or(|k| *k == c.kind.id) && !kinds.iter().any(|(id, _)| *id == c.kind.id) {
                        kinds.push((c.kind.id.clone(), c.kind.name.clone()));
                    }
                }
                egui::ScrollArea::vertical().auto_shrink([false, true]).max_height(ui.available_height() - 40.0).show(ui, |ui| {
                    if kinds.is_empty() {
                        ui.weak("Nothing of this kind in the Lore yet.");
                    }
                    for (kind, name) in &kinds {
                        let shown: Vec<&lore::Copy> =
                            picker.copies.iter().filter(|c| c.kind.id == *kind && (find.is_empty() || c.title.to_lowercase().contains(&find))).collect();
                        if shown.is_empty() {
                            continue;
                        }
                        ui.add_space(4.0);
                        ui.label(RichText::new(name).strong());
                        for c in shown {
                            let here = lore::in_book(project, c);
                            let mut on = here || picker.ticked.contains(&c.id);
                            ui.horizontal(|ui| {
                                let check = ui.add_enabled(!here, egui::Checkbox::new(&mut on, RichText::new(&c.title)));
                                if here {
                                    ui.label(RichText::new("in this book").small().weak());
                                } else if check.changed() {
                                    if on {
                                        picker.ticked.push(c.id.clone());
                                    } else {
                                        picker.ticked.retain(|t| *t != c.id);
                                    }
                                }
                            });
                            if !c.synopsis.trim().is_empty() {
                                ui.indent(("lore-syn", &c.id), |ui| ui.label(RichText::new(&c.synopsis).small().weak()));
                            }
                        }
                    }
                });
                ui.separator();
                let n = picker.ticked.len();
                let label = match (&scene_title, n) {
                    (_, 0) => "Bring In".to_owned(),
                    (Some(scene), _) => format!("Bring In {n}, into \u{201c}{scene}\u{201d} too"),
                    (None, _) => format!("Bring In {n}"),
                };
                if ui.add_enabled(n > 0, egui::Button::new(label)).clicked() {
                    bring = true;
                }
            });
        if choose
            && let Some(folder) = rfd::FileDialog::new().set_title("The Lore Project").pick_folder()
            && title(&folder).is_some()
        {
            self.settings.lore_root = Some(folder.display().to_string());
            let (kind, scene) = self.lore_picker.as_ref().map(|p| (p.kind.clone(), p.scene.clone())).unwrap_or_default();
            self.start_lore_picker(kind, scene);
            return;
        }
        if bring {
            let now = ctx.input(|i| i.time);
            self.bring_in_from_lore(now);
        }
        if !open {
            self.lore_picker = None;
        }
    }

    /// The ticked ones in, as linked copies (and into the scene, if
    /// opened from one).
    fn bring_in_from_lore(&mut self, now: f64) {
        let Some(picker) = self.lore_picker.take() else { return };
        let picked: Vec<lore::Copy> = picker.copies.into_iter().filter(|c| picker.ticked.contains(&c.id)).collect();
        let Some(project) = self.project.as_mut() else { return };
        let made = match lore::bring_in(project, &picked) {
            Ok(made) => made,
            Err(e) => {
                self.error = Some(format!("Couldn't bring them in from the Lore: {e}"));
                return;
            }
        };
        if let Some(scene) = &picker.scene
            && let Some(mut meta) = project.node(scene).map(|n| n.meta.clone())
        {
            for (id, copy) in made.iter().zip(&picked) {
                let list = meta.links.entry(copy.kind.id.clone()).or_default();
                if !list.contains(id) {
                    list.push(id.clone());
                }
            }
            project.set_meta(scene, meta);
        }
        self.manifest_dirty = true;
        self.named = None;
        let n = made.len();
        self.set_status(format!("Brought {n} in from the Lore"), now);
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
