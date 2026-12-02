//! Restore from Backup… (More): the project put back as it was in a
//! backup, and, with syncing on, sent to the helper and the other
//! computers as the newest (see backup.rs `restore`, sync.rs `rebase`).
//!
//! Replacing the files by hand doesn't do it: a backup holds the sync
//! record from its day, so the restored documents look unchanged since
//! then and the helper's newer versions win again. This keeps the record
//! as it is now and tells the next sync that what's here is the newest.
//! The project as it was just before is backed up first.

use std::path::PathBuf;

use eframe::egui::{self, RichText};

use super::WriterApp;

/// A backup chosen to restore: waiting on the person's say-so.
pub(super) struct Restoring {
    zip: PathBuf,
    /// The backup's project title, and when it was made.
    title: String,
    when: String,
}

impl WriterApp {
    /// Choose a backup, starting in this project's automatic backups.
    pub(super) fn restore_dialog(&mut self) {
        let Some(project) = &self.project else { return };
        let folder = crate::backup::auto_folder(&self.settings.backups_root(), &project.root);
        let mut dialog = rfd::FileDialog::new().set_title("Restore the Project from a Backup").add_filter("Backup", &["zip"]);
        if folder.is_dir() {
            dialog = dialog.set_directory(&folder);
        } else if let Some(folder) = self.settings.backup_folder.as_deref() {
            dialog = dialog.set_directory(folder);
        }
        if let Some(zip) = dialog.pick_file() {
            self.choose_backup(zip);
        }
    }

    /// A backup chosen: check it's a project's, then ask.
    pub(super) fn choose_backup(&mut self, zip: PathBuf) {
        match crate::backup::backup_title(&zip) {
            Ok(title) => {
                let when = std::fs::metadata(&zip)
                    .and_then(|m| m.modified())
                    .map(|t| chrono::DateTime::<chrono::Local>::from(t).format("%-d %B %Y at %H:%M").to_string())
                    .unwrap_or_default();
                self.restoring = Some(Restoring { zip, title, when });
            }
            Err(e) => self.error = Some(format!("Couldn't use that backup: {e}")),
        }
    }

    /// The box that asks before restoring.
    pub(super) fn restore_window(&mut self, ctx: &egui::Context) {
        let Some(r) = &self.restoring else { return };
        let here = self.project.as_ref().map(|p| p.title().to_owned()).unwrap_or_default();
        let synced = self.project.as_ref().is_some_and(|p| p.manifest.whole_sync || !p.ipad_documents().is_empty());
        let mut go = false;
        let mut cancel = false;
        egui::Modal::new(egui::Id::unique("restore-backup")).show(ctx, |ui| {
            ui.set_max_width(460.0);
            ui.heading("Restore from the backup?");
            ui.add_space(6.0);
            let file = r.zip.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            ui.label(format!("{here} goes back to how it was in {file}{}.", if r.when.is_empty() { String::new() } else { format!(", made {}", r.when) }));
            if !r.title.eq_ignore_ascii_case(&here) {
                ui.label(RichText::new(format!("This backup is of \u{201c}{}\u{201d}, not \u{201c}{here}\u{201d}.", r.title)).color(ui.visuals().warn_fg_color));
            }
            ui.add_space(6.0);
            ui.label("Everything written since is replaced: documents, the binder, notes and the Canvas. The project as it is now is backed up first, so it can be had back. Snapshots and the writing log stay as they are.");
            if synced {
                ui.add_space(6.0);
                ui.label("It's synced: the restored project goes to the web helper as the newest, and your other computers take it at their next sync. Let this computer sync before you write on them.");
            }
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui.button("Restore").clicked() {
                    go = true;
                }
                if ui.button("Cancel").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    cancel = true;
                }
            });
        });
        if cancel {
            self.restoring = None;
        }
        if go && let Some(r) = self.restoring.take() {
            let now = ctx.input(|i| i.time);
            self.restore_now(&r.zip, now);
        }
    }

    /// Back up the project as it is, close it, put the backup's back, open
    /// it again and sync.
    fn restore_now(&mut self, zip: &std::path::Path, now: f64) {
        let Some(project) = &self.project else { return };
        let root = project.root.clone();
        let title = project.title().to_owned();
        self.save_all();
        // The project as it is now, first, beside the automatic backups.
        let folder = crate::backup::auto_folder(&self.settings.backups_root(), &root);
        let stamp = chrono::Local::now().format("%Y-%m-%d %H.%M");
        let name = format!("{} {stamp} before restoring.zip", crate::project::portable_name(&title));
        let before = std::fs::create_dir_all(&folder).and_then(|()| crate::backup::back_up(&root, &folder, &name));
        let before = match before {
            Ok(path) => path,
            Err(e) => {
                self.error = Some(format!("Couldn't back up the project before restoring, so nothing's changed: {e}"));
                return;
            }
        };
        // A sync under way would bring the old state back in: let it go.
        self.sync_running = None;
        self.close_project();
        let restored = crate::backup::restore(zip, &root, &self.settings.device_id);
        self.open_project_anyway(&root);
        match restored {
            Ok(()) => {
                self.sync_now = true;
                let kept = before.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                self.set_status(format!("Restored from the backup. The project as it was is kept as {kept}."), now);
            }
            Err(e) => {
                let kept = before.display();
                self.error = Some(format!("Couldn't restore from the backup: {e}. If anything's missing, the project as it was is in {kept}."));
            }
        }
    }
}
