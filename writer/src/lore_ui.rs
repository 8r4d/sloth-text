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

/// Where a linked profile stands with the Lore.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum LoreState {
    InStep,
    /// Changed here, waiting for the Lore to be closed elsewhere.
    Waiting,
    /// Changed here and there in the same place: to choose.
    Clash(Box<Conflict>),
    /// The Lore hasn't got it any more.
    Gone,
}

/// What a profile's form says about the Lore.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LoreLine {
    NotIn,
    InStep,
    Waiting,
    Clash,
    Gone,
}

/// Which side's paragraphs to keep, in a clash.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Keep {
    Book,
    Lore,
    Both,
}

/// What a profile's book copy and the Lore's changed in the same place:
/// its text's paragraphs (none, if the text's in step), its name, its
/// synopsis (the book's and the Lore's).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Conflict {
    pieces: Vec<lore::Piece>,
    title: Option<(String, String)>,
    synopsis: Option<(String, String)>,
}

impl Conflict {
    fn is_some(&self) -> bool {
        !self.pieces.is_empty() || self.title.is_some() || self.synopsis.is_some()
    }
}

/// A clash being settled.
pub(super) struct Resolving {
    id: String,
    conflict: Conflict,
    choices: Vec<Keep>,
    title: Keep,
    synopsis: Keep,
}

fn write_base(path: &Path, text: &str) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    sloth_core::document::write_atomically(path, text.as_bytes())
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
    pub(super) fn lore_root(&self) -> Option<PathBuf> {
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

    // ----- keeping in step ------------------------------------------------------

    /// Every so often (and when `now` says so), each of the open book's
    /// linked profiles against the Lore's: a change on one side goes to the
    /// other, changes on both are merged, and a paragraph changed on both
    /// is left for you to choose. Nothing's sent while the Lore is open on
    /// another computer.
    pub(super) fn keep_in_step(&mut self, now: f64, force: bool) {
        if !force && self.lore_checked.is_some_and(|t| now - t < super::LORE_STEP_SECONDS) {
            return;
        }
        if self.project.is_none() {
            return;
        }
        self.lore_checked = Some(now);
        let Some(lore_root) = self.lore_root() else { return };
        let Some(project) = &self.project else { return };
        let book_root = project.root.clone();
        // (book id, Lore id, name, synopsis)
        let linked: Vec<(String, String, String, String)> = project
            .profile_kinds()
            .iter()
            .flat_map(|k| project.profile_items(&k.id))
            .filter_map(|n| Some((n.id.clone(), n.meta.lore.clone()?, n.title.clone(), n.meta.synopsis.clone())))
            .collect();
        if linked.is_empty() {
            return;
        }
        let Ok(mut lore) = crate::project::Project::open(&lore_root) else { return };
        let can_send = !matches!(crate::lock::holder(&lore_root), crate::lock::Holder::Other(_));
        let (mut came, mut went, mut new_clashes) = (0, 0, Vec::new());
        let mut states = std::collections::HashMap::new();
        // Names and synopses to change, here and in the Lore, and what's
        // agreed once they are.
        let (mut renames_here, mut synopses_here) = (Vec::new(), Vec::new());
        let (mut renames_there, mut synopses_there) = (Vec::new(), Vec::new());
        let mut agreed_now = Vec::new();
        for (id, lore_id, title, synopsis) in linked {
            let Some(lore_path) = lore.file_path(&lore_id).filter(|p| p.is_file()) else {
                states.insert(id, LoreState::Gone);
                continue;
            };
            let Some(lore_node) = lore.node(&lore_id) else { continue };
            let (lore_title, lore_synopsis) = (lore_node.title.clone(), lore_node.meta.synopsis.clone());
            let (Some(book_text), Ok(lore_text)) = (self.document_text(&id), std::fs::read_to_string(&lore_path)) else { continue };
            let (mut from, mut to, mut waiting) = (false, false, false);
            let mut clash = Conflict::default();

            // The text.
            let base_path = lore::base_path(&book_root, &lore_id);
            let base = std::fs::read_to_string(&base_path).ok();
            match lore::step(base.as_deref(), &book_text, &lore_text) {
                lore::Step::Agreed => {
                    if base.as_deref() != Some(book_text.as_str()) {
                        let _ = write_base(&base_path, &book_text);
                    }
                }
                lore::Step::FromLore(text) => {
                    self.set_book_text(&id, &text);
                    let _ = write_base(&base_path, &text);
                    from = true;
                }
                lore::Step::ToLore(text) | lore::Step::Merged(text) if can_send => {
                    if text != book_text {
                        self.set_book_text(&id, &text);
                    }
                    if sloth_core::document::write_atomically(&lore_path, text.as_bytes()).is_ok() {
                        let _ = write_base(&base_path, &text);
                        to = true;
                    } else {
                        waiting = true;
                    }
                }
                lore::Step::ToLore(_) | lore::Step::Merged(_) => waiting = true,
                lore::Step::Clash(pieces) => clash.pieces = pieces,
            }

            // The name and synopsis.
            let agreed = lore::read_agreed(&book_root, &lore_id);
            let mut next = lore::Agreed { title: title.clone(), synopsis: synopsis.clone() };
            match lore::field(agreed.as_ref().map(|a| a.title.as_str()), &title, &lore_title) {
                lore::Field::Agreed => {}
                lore::Field::FromLore(t) => {
                    renames_here.push((id.clone(), t.clone()));
                    next.title = t;
                    from = true;
                }
                lore::Field::ToLore(t) if can_send => {
                    renames_there.push((lore_id.clone(), t));
                    to = true;
                }
                lore::Field::ToLore(_) => waiting = true,
                lore::Field::Clash(b, l) => {
                    clash.title = Some((b, l));
                    next.title = agreed.as_ref().map(|a| a.title.clone()).unwrap_or_default();
                }
            }
            match lore::field(agreed.as_ref().map(|a| a.synopsis.as_str()), &synopsis, &lore_synopsis) {
                lore::Field::Agreed => {}
                lore::Field::FromLore(t) => {
                    synopses_here.push((id.clone(), t.clone()));
                    next.synopsis = t;
                    from = true;
                }
                lore::Field::ToLore(t) if can_send => {
                    synopses_there.push((lore_id.clone(), t));
                    to = true;
                }
                lore::Field::ToLore(_) => waiting = true,
                lore::Field::Clash(b, l) => {
                    clash.synopsis = Some((b, l));
                    next.synopsis = agreed.as_ref().map(|a| a.synopsis.clone()).unwrap_or_default();
                }
            }
            if !waiting && agreed.as_ref() != Some(&next) {
                agreed_now.push((lore_id.clone(), next));
            }
            came += usize::from(from);
            went += usize::from(to);
            let state = if clash.is_some() {
                if !matches!(self.lore_states.get(&id), Some(LoreState::Clash(_))) {
                    new_clashes.push(title);
                }
                LoreState::Clash(Box::new(clash))
            } else if waiting {
                LoreState::Waiting
            } else {
                LoreState::InStep
            };
            states.insert(id, state);
        }

        // Names and synopses into the Lore, in one go.
        if !renames_there.is_empty() || !synopses_there.is_empty() {
            let mut sent = || -> std::io::Result<()> {
                for (lore_id, t) in &renames_there {
                    let kind = lore.profile_of(lore_id).map(|k| k.id.clone()).unwrap_or_default();
                    lore::rename(&mut lore, &kind, lore_id, t)?;
                }
                for (lore_id, t) in &synopses_there {
                    if let Some(mut meta) = lore.node(lore_id).map(|n| n.meta.clone()) {
                        meta.synopsis = t.clone();
                        lore.set_meta(lore_id, meta);
                    }
                }
                lore.save()
            };
            if let Err(e) = sent() {
                self.error = Some(format!("Couldn't keep the Lore in step: {e}"));
                agreed_now.clear();
            }
        }
        // And here.
        for (id, t) in synopses_here {
            if let Some(project) = self.project.as_mut()
                && let Some(mut meta) = project.node(&id).map(|n| n.meta.clone())
            {
                meta.synopsis = t;
                project.set_meta(&id, meta);
                self.manifest_dirty = true;
            }
        }
        for (id, t) in renames_here {
            self.profile_name.remove(&id);
            self.apply(super::BinderAction::FinishRename { id, title: t });
        }
        for (lore_id, agreed) in agreed_now {
            let _ = lore::write_agreed(&book_root, &lore_id, &agreed);
        }
        self.lore_states = states;
        if came + went > 0 {
            let mut said = Vec::new();
            if came > 0 {
                said.push(format!("{came} from the Lore"));
            }
            if went > 0 {
                said.push(format!("{went} to it"));
            }
            self.set_status(format!("Kept in step with the Lore: {}", said.join(", ")), now);
        }
        if !new_clashes.is_empty() {
            self.notice = Some(format!(
                "{} changed here and in the Lore in the same place. Choose what to keep in {} profile.",
                new_clashes.join(", "),
                if new_clashes.len() == 1 { "its" } else { "each" }
            ));
        }
    }

    /// A book document's text, changed from outside the editor: in its tab
    /// if it's open (to be saved as usual), or on disk. Not counted as
    /// written today.
    fn set_book_text(&mut self, id: &str, text: &str) {
        self.note_moved(id, text);
        if let Some(tab) = self.tab_of(id) {
            tab.doc.text = text.to_owned();
            return;
        }
        if let Some(path) = self.project.as_ref().and_then(|p| p.file_path(id))
            && let Err(e) = sloth_core::document::write_atomically(&path, text.as_bytes())
        {
            self.error = Some(format!("Couldn't save {}: {e}", path.display()));
        }
    }

    /// For a profile's form: where it stands with the Lore, if there's one.
    pub(super) fn lore_line(&self, id: &str) -> Option<LoreLine> {
        self.lore_root()?;
        let project = self.project.as_ref()?;
        if project.profile_of(id)?.id == crate::project::THREADS {
            return None;
        }
        let node = project.node(id)?;
        if node.meta.lore.is_none() {
            return Some(LoreLine::NotIn);
        }
        Some(match self.lore_states.get(id) {
            Some(LoreState::Clash(_)) => LoreLine::Clash,
            Some(LoreState::Waiting) => LoreLine::Waiting,
            Some(LoreState::Gone) => LoreLine::Gone,
            _ => LoreLine::InStep,
        })
    }

    /// Add to the Lore: a book's profile in, and this copy linked to it.
    pub(super) fn add_profile_to_lore(&mut self, id: &str, now: f64) {
        let Some(lore_root) = self.lore_root() else { return };
        if let crate::lock::Holder::Other(lock) = crate::lock::holder(&lore_root) {
            self.error = Some(format!("The Lore is open on {}. Close it there, then add it.", lock.host));
            return;
        }
        let Some(project) = &self.project else { return };
        let Some(node) = project.node(id) else { return };
        let Some(kind) = project.profile_of(id).cloned() else { return };
        let text = self.document_text(id).unwrap_or_default();
        let copy = lore::Copy {
            root: project.root.clone(),
            project: project.title().to_owned(),
            kind,
            id: id.to_owned(),
            title: node.title.clone(),
            text: text.clone(),
            synopsis: node.meta.synopsis.clone(),
            linked: None,
        };
        match lore::add_to_lore(&lore_root, &copy) {
            Ok(lore_id) => {
                let book_root = copy.root.clone();
                let _ = write_base(&lore::base_path(&book_root, &lore_id), &text);
                let _ = lore::write_agreed(&book_root, &lore_id, &lore::Agreed { title: copy.title.clone(), synopsis: copy.synopsis.clone() });
                if let Some(project) = self.project.as_mut()
                    && let Some(mut meta) = project.node(id).map(|n| n.meta.clone())
                {
                    meta.lore = Some(lore_id);
                    project.set_meta(id, meta);
                    self.manifest_dirty = true;
                }
                self.lore_states.insert(id.to_owned(), LoreState::InStep);
                self.set_status(format!("{} is in the Lore now", copy.title), now);
            }
            Err(e) => self.error = Some(format!("Couldn't add it to the Lore: {e}")),
        }
    }

    /// Choose…: the clash in a profile, to settle.
    pub(super) fn start_resolving(&mut self, id: &str) {
        if let Some(LoreState::Clash(c)) = self.lore_states.get(id) {
            let clashes = c.pieces.iter().filter(|p| matches!(p, lore::Piece::Clash { .. })).count();
            self.lore_resolving = Some(Resolving { id: id.to_owned(), conflict: (**c).clone(), choices: vec![Keep::Lore; clashes], title: Keep::Lore, synopsis: Keep::Lore });
        }
    }

    pub(super) fn resolve_window(&mut self, ctx: &egui::Context) {
        let Some(r) = self.lore_resolving.as_mut() else { return };
        let title = self.project.as_ref().and_then(|p| p.node(&r.id)).map(|n| n.title.clone()).unwrap_or_default();
        let (mut open, mut done) = (true, false);
        egui::Window::new(format!("{title}: the Book and the Lore"))
            .open(&mut open)
            .collapsible(false)
            .default_width(720.0)
            .default_height(520.0)
            .pivot(egui::Align2::CENTER_CENTER)
            .default_pos(ctx.content_rect().center())
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.weak("Changed here and in the Lore in the same place. Everything else is already in step.");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| super::about_ui::help_button(ui, "lore"));
                });
                ui.separator();
                egui::ScrollArea::vertical().auto_shrink([false, true]).max_height(ui.available_height() - 40.0).show(ui, |ui| {
                    // A name or synopsis: one or the other.
                    for (label, pair, choice) in [("Name", &r.conflict.title, &mut r.title), ("Synopsis", &r.conflict.synopsis, &mut r.synopsis)] {
                        let Some((book, lore)) = pair else { continue };
                        ui.label(RichText::new(label).small().weak());
                        ui.columns(2, |cols| {
                            cols[0].radio_value(choice, Keep::Book, RichText::new(format!("This book: {book}")));
                            cols[1].radio_value(choice, Keep::Lore, RichText::new(format!("The Lore: {lore}")));
                        });
                        ui.add_space(6.0);
                        ui.separator();
                    }
                    let mut n = 0;
                    for piece in &r.conflict.pieces {
                        match piece {
                            lore::Piece::Same(paras) => {
                                for p in paras {
                                    let start: String = p.chars().take(140).collect();
                                    let more = if p.chars().count() > 140 { "\u{2026}" } else { "" };
                                    ui.add(egui::Label::new(RichText::new(format!("{start}{more}")).small().weak()).wrap());
                                }
                            }
                            lore::Piece::Clash { book, lore } => {
                                let choice = &mut r.choices[n];
                                ui.add_space(6.0);
                                ui.columns(2, |cols| {
                                    for (col, (label, paras, keep)) in cols.iter_mut().zip([("This book", book, Keep::Book), ("The Lore", lore, Keep::Lore)]) {
                                        col.radio_value(choice, keep, RichText::new(label).strong());
                                        let text = if paras.is_empty() { "(taken out)".to_owned() } else { paras.join("\n\n") };
                                        col.add(egui::Label::new(text).wrap());
                                    }
                                });
                                ui.radio_value(choice, Keep::Both, "Both, the book's first");
                                ui.add_space(6.0);
                                ui.separator();
                                n += 1;
                            }
                        }
                    }
                });
                if ui.button("Keep These, Here and in the Lore").clicked() {
                    done = true;
                }
            });
        if done {
            self.finish_resolving();
        } else if !open {
            self.lore_resolving = None;
        }
    }

    /// The choices made: to the book and the Lore, and agreed.
    fn finish_resolving(&mut self) {
        let Some(r) = self.lore_resolving.take() else { return };
        let Some(lore_root) = self.lore_root() else { return };
        if let crate::lock::Holder::Other(lock) = crate::lock::holder(&lore_root) {
            self.error = Some(format!("The Lore is open on {}. Close it there, then choose again.", lock.host));
            return;
        }
        let Some(node) = self.project.as_ref().and_then(|p| p.node(&r.id)) else { return };
        let Some(lore_id) = node.meta.lore.clone() else { return };
        let (book_title, book_synopsis) = (node.title.clone(), node.meta.synopsis.clone());
        let Ok(mut lore) = crate::project::Project::open(&lore_root) else { return };
        let Some(lore_path) = lore.file_path(&lore_id) else { return };
        let book_root = self.project.as_ref().map(|p| p.root.clone()).unwrap_or_default();
        let pick = |keep: Keep, pair: &Option<(String, String)>, mine: &str| match (pair, keep) {
            (Some((b, _)), Keep::Book) => b.clone(),
            (Some((_, l)), _) => l.clone(),
            (None, _) => mine.to_owned(),
        };
        let title = pick(r.title, &r.conflict.title, &book_title);
        let synopsis = pick(r.synopsis, &r.conflict.synopsis, &book_synopsis);
        // The text, if it clashed.
        if !r.conflict.pieces.is_empty() {
            let text = lore::settle(&r.conflict.pieces, |i, book, lore| match r.choices[i] {
                Keep::Book => book.to_vec(),
                Keep::Lore => lore.to_vec(),
                Keep::Both => [book, lore].concat(),
            });
            self.set_book_text(&r.id, &text);
            if let Err(e) = sloth_core::document::write_atomically(&lore_path, text.as_bytes()) {
                self.error = Some(format!("Couldn't save it to the Lore: {e}"));
                return;
            }
            let _ = write_base(&lore::base_path(&book_root, &lore_id), &text);
        }
        // The name and synopsis, both sides.
        let kind = lore.profile_of(&lore_id).map(|k| k.id.clone()).unwrap_or_default();
        let there = lore::rename(&mut lore, &kind, &lore_id, &title).and_then(|()| {
            if let Some(mut meta) = lore.node(&lore_id).map(|n| n.meta.clone()) {
                meta.synopsis = synopsis.clone();
                lore.set_meta(&lore_id, meta);
            }
            lore.save()
        });
        if let Err(e) = there {
            self.error = Some(format!("Couldn't save it to the Lore: {e}"));
            return;
        }
        if let Some(project) = self.project.as_mut()
            && let Some(mut meta) = project.node(&r.id).map(|n| n.meta.clone())
        {
            meta.synopsis = synopsis.clone();
            project.set_meta(&r.id, meta);
            self.manifest_dirty = true;
        }
        if title != book_title {
            self.profile_name.remove(&r.id);
            self.apply(super::BinderAction::FinishRename { id: r.id.clone(), title: title.clone() });
        }
        let _ = lore::write_agreed(&book_root, &lore_id, &lore::Agreed { title, synopsis });
        self.lore_states.insert(r.id.clone(), LoreState::InStep);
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
