//! Back Up: the whole project folder (documents, snapshots, the project
//! file, sync record and statistics) as one dated zip file somewhere else,
//! such as another drive or a cloud folder.
//!
//! Automatic backups go in a folder of their own per project (see
//! `auto_folder`), made when a project closes and once a day, only when
//! something changed, keeping the newest few. Backups made by hand are
//! never pruned.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use zip::write::SimpleFileOptions;

/// Files not worth keeping (the Finder's, and editors' leftovers).
fn skip(name: &str) -> bool {
    // The lock says who has the project open: refreshed all the time, and
    // meaningless in a backup.
    name == ".DS_Store" || name.ends_with('~') || name.starts_with("._") || name == crate::lock::FILE_NAME
}

/// The backup's file name: "The Long Winter 2026-11-22 14.05.zip".
pub fn file_name(title: &str, when: chrono::NaiveDateTime) -> String {
    format!("{} {}.zip", crate::project::portable_name(title), when.format("%Y-%m-%d %H.%M"))
}

/// Zip the project at `root` into `folder`, as `name`. Inside, everything is
/// in a folder named like the project's, so unzipping gives the project
/// back as it was. Returns the zip's path.
pub fn back_up(root: &Path, folder: &Path, name: &str) -> io::Result<PathBuf> {
    // A backup inside the project would be backed up next time, and again…
    let (root_abs, folder_abs) = (root.canonicalize()?, folder.canonicalize()?);
    if folder_abs.starts_with(&root_abs) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "Choose a folder outside the project."));
    }
    let top = root_abs.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "Project".into());
    let path = folder.join(name);
    // Written beside, then renamed: never a half-made zip under the real name.
    let partial = folder.join(format!(".{name}.partial"));
    let result = write_zip(&root_abs, &top, &partial).and_then(|()| fs::rename(&partial, &path));
    if result.is_err() {
        let _ = fs::remove_file(&partial);
    }
    result.map(|()| path)
}

/// Where automatic backups go unless another folder is chosen: Backups in
/// Writer's data folder (~/Library/Application Support/Sloth Writer on a
/// Mac; see places.rs).
pub fn default_root() -> PathBuf {
    let Some(data) = crate::places::data_dir() else {
        // Nowhere better: at least somewhere.
        return std::env::temp_dir().join("Sloth Writer Backups");
    };
    let root = data.join("Backups");
    bring_over_from_temp(&root);
    root
}

/// Before 1.42.3, Windows and Linux without a home folder set kept
/// automatic backups in the temporary folder, which the system may clear.
/// Move them to the proper place, once, if they're there.
fn bring_over_from_temp(root: &Path) {
    use std::sync::Once;
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        if cfg!(test) {
            return;
        }
        let old = std::env::temp_dir().join("Library/Application Support/Sloth Writer/Backups");
        if old.is_dir() && !root.exists() {
            if let Some(parent) = root.parent() {
                let _ = fs::create_dir_all(parent);
            }
            let _ = fs::rename(&old, root);
        }
    });
}

/// A project's automatic backups: a folder named like the project's own.
pub fn auto_folder(backups: &Path, project_root: &Path) -> PathBuf {
    let name = project_root.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "Project".into());
    backups.join(name)
}

/// The newest backup in a folder, and when it was made.
pub fn newest(folder: &Path) -> Option<(PathBuf, SystemTime)> {
    zips(folder).into_iter().max_by_key(|(_, t)| *t)
}

/// The zips in a folder, with when each was made.
fn zips(folder: &Path) -> Vec<(PathBuf, SystemTime)> {
    let Ok(entries) = fs::read_dir(folder) else { return Vec::new() };
    entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "zip"))
        .filter_map(|p| Some((p.clone(), fs::metadata(&p).ok()?.modified().ok()?)))
        .collect()
}

/// Whether anything in the project changed after `since`.
pub fn changed_since(root: &Path, since: SystemTime) -> bool {
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else { continue };
        for entry in entries.filter_map(Result::ok) {
            let Ok(meta) = entry.metadata() else { continue };
            if meta.is_dir() {
                stack.push(entry.path());
            } else if meta.modified().is_ok_and(|t| t > since) && !skip(&entry.file_name().to_string_lossy()) {
                return true;
            }
        }
    }
    false
}

/// Delete all but the newest `keep` zips in a folder. Returns how many went.
pub fn prune(folder: &Path, keep: usize) -> io::Result<usize> {
    let mut all = zips(folder);
    all.sort_by_key(|(_, t)| std::cmp::Reverse(*t));
    let mut removed = 0;
    for (path, _) in all.into_iter().skip(keep.max(1)) {
        fs::remove_file(path)?;
        removed += 1;
    }
    Ok(removed)
}

/// Why an automatic backup is being considered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum When {
    /// The project is closing (or Writer quitting): back up if anything changed.
    Closing,
    /// A daily check: back up if the newest is a day old and anything changed.
    Daily,
}

/// An automatic backup, if one is due: into the project's folder under
/// `backups`, then pruned to the newest `keep`. `Ok(None)` when there was
/// nothing to do.
pub fn automatic(root: &Path, title: &str, backups: &Path, keep: usize, when: When) -> io::Result<Option<PathBuf>> {
    let folder = auto_folder(backups, root);
    let last = newest(&folder);
    if let Some((_, made)) = &last {
        let age = SystemTime::now().duration_since(*made).unwrap_or_default();
        if when == When::Daily && age < Duration::from_secs(24 * 60 * 60) {
            return Ok(None);
        }
        if !changed_since(root, *made) {
            return Ok(None);
        }
    }
    fs::create_dir_all(&folder)?;
    let name = file_name(title, chrono::Local::now().naive_local());
    let path = back_up(root, &folder, &name)?;
    prune(&folder, keep)?;
    Ok(Some(path))
}

/// A zip of these files, each under the name given (paths inside the zip).
pub fn zip_files(files: &[(String, PathBuf)], to: &Path) -> io::Result<()> {
    let mut zip = zip::ZipWriter::new(fs::File::create(to)?);
    let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for (name, source) in files {
        zip.start_file(name.as_str(), options).map_err(io::Error::other)?;
        zip.write_all(&fs::read(source)?)?;
    }
    zip.finish().map_err(io::Error::other)?.sync_all()
}

fn write_zip(root: &Path, top: &str, to: &Path) -> io::Result<()> {
    let mut zip = zip::ZipWriter::new(fs::File::create(to)?);
    let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    zip.add_directory(format!("{top}/"), options).map_err(io::Error::other)?;
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let mut entries: Vec<_> = fs::read_dir(&dir)?.collect::<Result<_, _>>()?;
        entries.sort_by_key(|e| e.file_name());
        for entry in entries {
            let name = entry.file_name().to_string_lossy().into_owned();
            if skip(&name) {
                continue;
            }
            let path = entry.path();
            let rel = path.strip_prefix(root).map_err(io::Error::other)?;
            let inside = format!("{top}/{}", rel.to_string_lossy().replace('\\', "/"));
            let kind = entry.file_type()?;
            if kind.is_dir() {
                zip.add_directory(format!("{inside}/"), options).map_err(io::Error::other)?;
                stack.push(path);
            } else if kind.is_file() {
                zip.start_file(inside, options).map_err(io::Error::other)?;
                zip.write_all(&fs::read(&path)?)?;
            }
        }
    }
    zip.finish().map_err(io::Error::other)?.sync_all()
}

// ----- restoring ---------------------------------------------------------------------

/// The note a restore leaves for this computer's next sync: "the project
/// as it is here is the newest; send it" (see sync.rs, `Input::rebase`).
pub fn restored_flag(device: &str) -> String {
    format!(".sloth/restored-{device}.txt")
}

/// What a restore leaves as it is, by path inside the project: every
/// computer's sync record and the lock (they're about now, not the
/// backup's day), the writing log (the days written since still count),
/// and snapshots (the backup's are added to them, none taken away).
fn kept_on_restore(rel: &str) -> bool {
    let rel = rel.trim_end_matches('/');
    rel == format!(".sloth/{}", crate::lock::FILE_NAME)
        || rel == ".sloth/stats.ron"
        || (rel.starts_with(".sloth/sync") && rel.ends_with(".ron"))
        || rel == crate::snapshots::FOLDER
        || rel.starts_with(&format!("{}/", crate::snapshots::FOLDER))
}

/// The project a backup holds: its folder's name inside the zip, and the
/// project's title. An error if it isn't a Writer project's backup.
pub fn backup_title(zip_path: &Path) -> io::Result<String> {
    let mut archive = zip::ZipArchive::new(fs::File::open(zip_path)?).map_err(io::Error::other)?;
    let top = top_folder(&mut archive)?;
    let mut manifest = archive.by_name(&format!("{top}/{}", crate::project::MANIFEST_FILE)).map_err(|_| not_a_backup())?;
    let mut text = String::new();
    io::Read::read_to_string(&mut manifest, &mut text)?;
    let manifest: crate::project::Manifest = ron::from_str(&text).map_err(|_| not_a_backup())?;
    Ok(manifest.title)
}

fn not_a_backup() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "This isn't a backup of a Sloth Writer project.")
}

/// The one folder everything in a backup is in.
fn top_folder(archive: &mut zip::ZipArchive<fs::File>) -> io::Result<String> {
    let mut top: Option<String> = None;
    for i in 0..archive.len() {
        let entry = archive.by_index(i).map_err(io::Error::other)?;
        let Some(path) = entry.enclosed_name() else { return Err(not_a_backup()) };
        let Some(first) = path.components().next() else { continue };
        let first = first.as_os_str().to_string_lossy().into_owned();
        match &top {
            None => top = Some(first),
            Some(t) if *t == first => {}
            Some(_) => return Err(not_a_backup()),
        }
    }
    top.ok_or_else(not_a_backup)
}

/// Put the project at `root` back as it was in the backup `zip_path`:
/// everything in it replaced by the backup's (but see `kept_on_restore`),
/// and a note left for `device`'s next sync to send it as the newest.
/// The backup's unpacked beside the project first, so a broken zip
/// changes nothing.
pub fn restore(zip_path: &Path, root: &Path, device: &str) -> io::Result<()> {
    let mut archive = zip::ZipArchive::new(fs::File::open(zip_path)?).map_err(io::Error::other)?;
    let top = top_folder(&mut archive)?;
    if archive.by_name(&format!("{top}/{}", crate::project::MANIFEST_FILE)).is_err() {
        return Err(not_a_backup());
    }
    let parent = root.parent().ok_or_else(|| io::Error::other("The project has no folder around it."))?;
    let name = root.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let staging = parent.join(format!(".{name}.restoring"));
    let _ = fs::remove_dir_all(&staging);
    fs::create_dir_all(&staging)?;
    let unpacked = (|| -> io::Result<()> {
        for i in 0..archive.len() {
            let mut entry = archive.by_index(i).map_err(io::Error::other)?;
            let Some(path) = entry.enclosed_name() else { continue };
            let Ok(rel) = path.strip_prefix(&top) else { continue };
            let rel_text = rel.to_string_lossy().replace('\\', "/");
            if rel_text.is_empty() || (kept_on_restore(&rel_text) && !rel_text.starts_with(crate::snapshots::FOLDER)) {
                continue;
            }
            let to = staging.join(rel);
            if entry.is_dir() {
                fs::create_dir_all(&to)?;
            } else {
                if let Some(dir) = to.parent() {
                    fs::create_dir_all(dir)?;
                }
                io::copy(&mut entry, &mut fs::File::create(&to)?)?;
            }
        }
        Ok(())
    })();
    if let Err(e) = unpacked {
        let _ = fs::remove_dir_all(&staging);
        return Err(e);
    }
    // Clear out what's being replaced, then move the backup's in.
    clear(root, root)?;
    move_in(&staging, root)?;
    let _ = fs::remove_dir_all(&staging);
    let note = format!("Restored from {}\n", zip_path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default());
    let flag = root.join(restored_flag(device));
    if let Some(dir) = flag.parent() {
        fs::create_dir_all(dir)?;
    }
    fs::write(flag, note)
}

/// Remove everything under `dir` that a restore replaces.
fn clear(root: &Path, dir: &Path) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        let rel = path.strip_prefix(root).map_err(io::Error::other)?.to_string_lossy().replace('\\', "/");
        if kept_on_restore(&rel) {
            continue;
        }
        if path.is_dir() {
            clear(root, &path)?;
            // Empty now unless it holds something kept.
            if fs::read_dir(&path)?.next().is_none() {
                fs::remove_dir(&path)?;
            }
        } else {
            fs::remove_file(&path)?;
        }
    }
    Ok(())
}

/// Move everything in `from` into `to`, folder into folder, a file of the
/// same name replaced (a snapshot the backup has too: the same one).
fn move_in(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let path = entry?.path();
        let target = to.join(path.file_name().unwrap_or_default());
        if path.is_dir() {
            move_in(&path, &target)?;
        } else {
            if target.exists() {
                fs::remove_file(&target)?;
            }
            fs::rename(&path, &target)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restoring_brings_the_backup_back_but_keeps_the_sync_records_log_and_snapshots() {
        let base = std::env::temp_dir().join(format!("writer-restore-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let root = base.join("Book");
        let backups = base.join("Backups");
        fs::create_dir_all(&backups).unwrap();
        let mut project = crate::project::Project::create(&root, "Book").unwrap();
        let doc = project.add_document(&crate::project::Place::Into("manuscript".into()), "Chapter").unwrap();
        fs::write(project.file_path(&doc).unwrap(), "The good draft.").unwrap();
        fs::create_dir_all(root.join(".sloth")).unwrap();
        fs::write(root.join(".sloth/sync-mac.ron"), "(seq: 1)").unwrap();
        let zip = back_up(&root, &backups, "Book.zip").unwrap();
        assert_eq!(backup_title(&zip).unwrap(), "Book");

        // Then it goes wrong: the draft's reverted, a stray document's added,
        // the sync record and the log move on, a snapshot's taken.
        fs::write(project.file_path(&doc).unwrap(), "An old draft.").unwrap();
        let stray = project.add_document(&crate::project::Place::Into("manuscript".into()), "Stray").unwrap();
        let stray_file = project.file_path(&stray).unwrap();
        fs::write(root.join(".sloth/sync-mac.ron"), "(seq: 9)").unwrap();
        fs::write(root.join(".sloth/stats.ron"), "(days: {})").unwrap();
        fs::create_dir_all(root.join("snapshots")).unwrap();
        fs::write(root.join("snapshots/kept.md"), "since").unwrap();

        restore(&zip, &root, "mac").unwrap();
        let back = crate::project::Project::open(&root).unwrap();
        assert_eq!(fs::read_to_string(back.file_path(&doc).unwrap()).unwrap(), "The good draft.");
        assert!(back.node(&stray).is_none() && !stray_file.exists(), "what came after is gone");
        assert_eq!(fs::read_to_string(root.join(".sloth/sync-mac.ron")).unwrap(), "(seq: 9)", "the sync record's kept");
        assert_eq!(fs::read_to_string(root.join(".sloth/stats.ron")).unwrap(), "(days: {})", "the writing log's kept");
        assert!(root.join("snapshots/kept.md").exists(), "snapshots since are kept");
        assert!(root.join(restored_flag("mac")).exists(), "the next sync sends it as the newest");
        assert!(!base.join(".Book.restoring").exists());

        // Not a backup: nothing changes.
        let bogus = backups.join("bogus.zip");
        zip_files(&[("notes.txt".to_owned(), root.join(".sloth/sync-mac.ron"))], &bogus).unwrap();
        assert!(restore(&bogus, &root, "mac").is_err());
        assert_eq!(fs::read_to_string(back.file_path(&doc).unwrap()).unwrap(), "The good draft.");
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn backup_names_work_on_windows_too() {
        let when = chrono::NaiveDate::from_ymd_opt(2026, 11, 22).unwrap().and_hms_opt(14, 5, 0).unwrap();
        assert_eq!(file_name("What Now? Part 1/2", when), "What Now- Part 1-2 2026-11-22 14.05.zip");
    }

    #[test]
    fn names_say_what_and_when() {
        let when = chrono::NaiveDate::from_ymd_opt(2026, 11, 22).unwrap().and_hms_opt(14, 5, 0).unwrap();
        assert_eq!(file_name("The Long Winter", when), "The Long Winter 2026-11-22 14.05.zip");
        assert_eq!(file_name("Either/Or: A Novel", when), "Either-Or- A Novel 2026-11-22 14.05.zip");
    }

    #[test]
    fn the_whole_project_goes_in_and_nothing_else() {
        let base = std::env::temp_dir().join(format!("sloth-writer-backup-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let root = base.join("Book");
        fs::create_dir_all(root.join("manuscript")).unwrap();
        fs::create_dir_all(root.join(".sloth")).unwrap();
        fs::write(root.join("project.ron"), "(title: \"Book\")").unwrap();
        fs::write(root.join("manuscript/one.md"), "Words.").unwrap();
        fs::write(root.join(".sloth/stats.ron"), "()").unwrap();
        fs::write(root.join(".DS_Store"), "junk").unwrap();
        let out = base.join("Backups");
        fs::create_dir_all(&out).unwrap();

        let zip_path = back_up(&root, &out, "Book.zip").unwrap();
        let mut zip = zip::ZipArchive::new(fs::File::open(&zip_path).unwrap()).unwrap();
        let mut names: Vec<String> = zip.file_names().map(String::from).collect();
        names.sort();
        assert_eq!(names, ["Book/", "Book/.sloth/", "Book/.sloth/stats.ron", "Book/manuscript/", "Book/manuscript/one.md", "Book/project.ron"]
            .map(String::from));
        let mut text = String::new();
        io::Read::read_to_string(&mut zip.by_name("Book/manuscript/one.md").unwrap(), &mut text).unwrap();
        assert_eq!(text, "Words.");
        assert_eq!(fs::read_dir(&out).unwrap().count(), 1, "no partial file left");

        // Not inside the project itself.
        assert!(back_up(&root, &root.join("manuscript"), "Book.zip").is_err());
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn automatic_backups_only_when_changed_and_keep_the_newest() {
        let base = std::env::temp_dir().join(format!("sloth-writer-auto-backup-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let root = base.join("Book");
        fs::create_dir_all(root.join("manuscript")).unwrap();
        fs::write(root.join("manuscript/one.md"), "Words.").unwrap();
        let backups = base.join("Backups");
        let folder = auto_folder(&backups, &root);

        // The first: there's none yet.
        assert!(automatic(&root, "Book", &backups, 2, When::Closing).unwrap().is_some());
        // Nothing changed since: nothing to do, closing or daily.
        assert!(automatic(&root, "Book", &backups, 2, When::Closing).unwrap().is_none());
        assert!(automatic(&root, "Book", &backups, 2, When::Daily).unwrap().is_none());
        // Daily waits a day even after a change; closing doesn't.
        std::thread::sleep(Duration::from_millis(1100));
        fs::write(root.join("manuscript/one.md"), "More words.").unwrap();
        assert!(automatic(&root, "Book", &backups, 2, When::Daily).unwrap().is_none());
        assert!(automatic(&root, "Book", &backups, 2, When::Closing).unwrap().is_some());

        // Pruning keeps the newest. (The two real ones are one zip if they
        // were made in the same minute, the second replacing the first, or
        // two if a minute turned between them: count rather than assume.)
        let real = zips(&folder).len();
        for i in 0..3 {
            let path = folder.join(format!("Book 2020-01-0{} 10.00.zip", i + 1));
            fs::write(&path, "old").unwrap();
            let when = SystemTime::now() - Duration::from_secs(86_400 * (10 - i));
            fs::File::options().write(true).open(&path).unwrap().set_modified(when).unwrap();
        }
        assert_eq!(prune(&folder, 2).unwrap(), real + 3 - 2);
        let left: Vec<_> = zips(&folder).into_iter().map(|(p, _)| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
        assert_eq!(left.len(), 2);
        assert!(left.iter().any(|n| !n.starts_with("Book 2020")), "the newest stays: {left:?}");
        assert!(!left.iter().any(|n| n.starts_with("Book 2020-01-01")), "the oldest goes: {left:?}");
        let _ = fs::remove_dir_all(&base);
    }
}
