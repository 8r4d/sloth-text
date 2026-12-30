//! UI tests: run Writer's real UI in memory with `egui_kittest` (no window)
//! against a project in a scratch folder.

use std::fs;
use std::path::PathBuf;

use eframe::egui;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

use super::{Direction, WriterApp};
use crate::binder::BinderAction;
use crate::project::{Place, Project};

/// A scratch folder for one test's project, removed when dropped.
struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("sloth-writer-ui-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        Self(dir)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A project whose first document (`manuscript/untitled.md`) holds `text`.
fn project(dir: &TempDir, text: &str) -> Project {
    let project = Project::create(&dir.0, "Book").unwrap();
    fs::write(dir.0.join("manuscript/untitled.md"), text).unwrap();
    project
}

fn harness(project: Project) -> Harness<'static, WriterApp> {
    let mut harness = Harness::builder()
        .with_size([1000.0, 700.0])
        // Real frame times (the default is a quarter second a step, which
        // is too slow for a double-click to count as one).
        .with_step_dt(1.0 / 60.0)
        // The odd character no bundled font has (an emoji in a test's text)
        // is drawn as a box rather than failing the test.
        .allow_missing_glyphs()
        .build_eframe(|cc| WriterApp::new(cc, None));
    harness.state_mut().set_project(project);
    // Autosave asks for repaints, so step a fixed number of frames.
    harness.run_steps(3);
    harness
}

fn current_text(harness: &mut Harness<'static, WriterApp>) -> Option<String> {
    harness.state_mut().current().map(|t| t.doc.text.clone())
}

#[test]
fn every_icon_is_in_the_icon_font() {
    let dir = TempDir::new("icons");
    let harness = harness(project(&dir, ""));
    let font = egui::FontId::proportional(14.0);
    for (name, icon) in crate::icons::ALL {
        let found = harness.ctx.fonts_mut(|f| f.has_glyphs(&font, icon));
        assert!(found, "{name} isn't in writer-icons.ttf");
    }
}

#[test]
fn opens_the_first_document_and_autosaves_edits() {
    let dir = TempDir::new("autosave");
    let mut harness = harness(project(&dir, "Once upon"));

    harness.get_by_label(&format!("{} Untitled", crate::icons::DOCUMENT));
    assert_eq!(current_text(&mut harness).as_deref(), Some("Once upon"));

    harness.state_mut().current().unwrap().doc.text.push_str(" a time");
    // Pretend the last autosave was long ago.
    harness.state_mut().last_autosave = -100.0;
    harness.run_steps(1);
    assert_eq!(fs::read_to_string(dir.0.join("manuscript/untitled.md")).unwrap(), "Once upon a time");
}

#[test]
fn clicking_a_document_shows_it() {
    let dir = TempDir::new("click");
    let mut p = project(&dir, "one");
    p.add_document(&Place::Into("manuscript".into()), "Second").unwrap();
    fs::write(dir.0.join("manuscript/second.md"), "two").unwrap();
    let mut harness = harness(p);

    harness.get_by_label(&format!("{} Second", crate::icons::DOCUMENT)).click();
    harness.run_steps(3);
    assert_eq!(current_text(&mut harness).as_deref(), Some("two"));

    // Back again: the first document reopens where it was.
    harness.get_by_label(&format!("{} Untitled", crate::icons::DOCUMENT)).click();
    harness.run_steps(3);
    assert_eq!(current_text(&mut harness).as_deref(), Some("one"));
}

#[test]
fn a_new_document_is_named_by_typing() {
    let dir = TempDir::new("new");
    let mut harness = harness(project(&dir, ""));

    let selected = harness.state().selected.clone();
    harness.state_mut().new_item(selected, true);
    harness.run_steps(3);
    // The title field has focus with "Untitled" selected: typing replaces it.
    harness.event(egui::Event::Text("The Harbour".into()));
    harness.key_press(egui::Key::Enter);
    harness.run_steps(3);

    harness.get_by_label(&format!("{} The Harbour", crate::icons::DOCUMENT));
    assert!(dir.0.join("manuscript/the-harbour.md").is_file());
    let app = harness.state();
    let titles: Vec<&str> = app.project.as_ref().unwrap().manifest.binder[0]
        .children
        .iter()
        .map(|n| n.title.as_str())
        .collect();
    assert_eq!(titles, ["Untitled", "The Harbour"]);
}

#[test]
fn new_items_go_in_order_or_newest_first() {
    let dir = TempDir::new("new-at-top");
    let mut p = Project::create(&dir.0, "Story").unwrap();
    let chapter = p.add_folder(&Place::Into("manuscript".into()), "Chapter").unwrap();
    let a = p.add_document(&Place::Into(chapter.clone()), "A").unwrap();
    p.add_document(&Place::Into(chapter.clone()), "B").unwrap();
    let mut harness = harness(p);
    let titles = |harness: &Harness<'_, WriterApp>| -> Vec<String> {
        let project = harness.state().project.as_ref().unwrap();
        project.node(&chapter).unwrap().children.iter().map(|n| n.title.clone()).collect()
    };
    let rename_last = |harness: &mut Harness<'_, WriterApp>, title: &str| {
        harness.run_steps(3);
        harness.event(egui::Event::Text(title.into()));
        harness.key_press(egui::Key::Enter);
        harness.run_steps(3);
    };

    // In order (the default): after the selected document, or at the
    // bottom of the selected folder.
    harness.state_mut().new_item(Some(a.clone()), true);
    rename_last(&mut harness, "After A");
    harness.state_mut().new_item(Some(chapter.clone()), true);
    rename_last(&mut harness, "Last");
    assert_eq!(titles(&harness), ["A", "After A", "B", "Last"]);

    // Newest first: at the top of the folder, whether it or a document in
    // it is selected. It's remembered in the project.
    harness.state_mut().project.as_mut().unwrap().set_new_at_top(true).unwrap();
    harness.state_mut().new_item(Some(a.clone()), true);
    rename_last(&mut harness, "Newer");
    harness.state_mut().new_item(Some(chapter.clone()), false);
    rename_last(&mut harness, "Newest");
    assert_eq!(titles(&harness), ["Newest", "Newer", "A", "After A", "B", "Last"]);
    assert!(Project::open(&dir.0).unwrap().new_at_top());
}

#[test]
fn renaming_an_open_document_keeps_its_unsaved_words() {
    let dir = TempDir::new("rename");
    let mut harness = harness(project(&dir, "saved"));
    let id = harness.state().selected.clone().unwrap();

    harness.state_mut().current().unwrap().doc.text = "not saved yet".into();
    harness.state_mut().apply(BinderAction::FinishRename { id, title: "Chapter One".into() });
    harness.state_mut().save_all();

    assert!(!dir.0.join("manuscript/untitled.md").exists());
    assert_eq!(fs::read_to_string(dir.0.join("manuscript/chapter-one.md")).unwrap(), "not saved yet");
}

#[test]
fn trash_then_empty_closes_the_document() {
    let dir = TempDir::new("trash");
    let mut harness = harness(project(&dir, "cut me"));
    let id = harness.state().selected.clone().unwrap();

    harness.state_mut().apply(BinderAction::Trash(id.clone()));
    harness.run_steps(3);
    assert!(dir.0.join("trash/untitled.md").is_file());
    // Still selected and readable while in the Trash.
    assert_eq!(current_text(&mut harness).as_deref(), Some("cut me"));

    harness.state_mut().apply(BinderAction::EmptyTrash);
    harness.run_steps(3);
    harness.get_by_label("Empty Trash").click();
    harness.run_steps(3);

    assert!(!dir.0.join("trash/untitled.md").exists());
    let app = harness.state_mut();
    assert!(app.project.as_ref().unwrap().node(&id).is_none());
    assert_eq!(app.selected, None);
    assert!(app.current().is_none());
}

/// Drag one binder row onto another with the mouse. `fraction` is how far
/// down the target row to let go: near the top means before it, near the
/// bottom after it, the middle inside it.
fn drag(harness: &mut Harness<'static, WriterApp>, from: &str, to: &str, fraction: f32) {
    let start = harness.get_by_label(from).rect().center();
    let target = harness.get_by_label(to).rect();
    let end = egui::pos2(target.center().x, target.top() + target.height() * fraction);
    let button = |pos, pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    harness.event(egui::Event::PointerMoved(start));
    harness.run_steps(1);
    harness.event(button(start, true));
    harness.run_steps(1);
    for step in 1..=6 {
        harness.event(egui::Event::PointerMoved(start.lerp(end, step as f32 / 6.0)));
        harness.run_steps(1);
    }
    harness.event(button(end, false));
    harness.run_steps(3);
}

fn manuscript_titles(harness: &Harness<'static, WriterApp>) -> Vec<String> {
    harness.state().project.as_ref().unwrap().manifest.binder[0]
        .children
        .iter()
        .map(|n| n.title.clone())
        .collect()
}

#[test]
fn dragging_reorders_and_moves_between_folders() {
    let dir = TempDir::new("drag");
    let mut p = project(&dir, "");
    p.add_document(&Place::Into("manuscript".into()), "Second").unwrap();
    let mut harness = harness(p);

    // Onto the top edge of the first row: before it.
    drag(&mut harness, &format!("{} Second", crate::icons::DOCUMENT), &format!("{} Untitled", crate::icons::DOCUMENT), 0.1);
    assert_eq!(manuscript_titles(&harness), ["Second", "Untitled"]);

    // Onto the middle of a role folder: inside it, and the file follows.
    drag(&mut harness, &format!("{} Untitled", crate::icons::DOCUMENT), &format!("{} Notes", crate::icons::LIBRARY), 0.5);
    assert_eq!(manuscript_titles(&harness), ["Second"]);
    assert!(dir.0.join("notes/untitled.md").is_file());
    assert!(!dir.0.join("manuscript/untitled.md").exists());
    assert_eq!(harness.state().error, None);
}

#[test]
fn an_item_cant_be_dropped_inside_itself() {
    let dir = TempDir::new("drag-self");
    let mut p = project(&dir, "");
    let chapter = p.add_document(&Place::Into("manuscript".into()), "Chapter").unwrap();
    p.add_document(&Place::Into(chapter), "Scene").unwrap();
    let mut harness = harness(p);

    drag(&mut harness, &format!("{} Chapter", crate::icons::DOCUMENT), &format!("{} Scene", crate::icons::DOCUMENT), 0.5);
    assert_eq!(manuscript_titles(&harness), ["Untitled", "Chapter"]);
    // Refused quietly while dragging, rather than with an error afterwards.
    assert_eq!(harness.state().error, None);
}

// ----- changes made by other programs -----------------------------------------

/// Run one frame in which the outside-change check is due.
fn check_disk(harness: &mut Harness<'static, WriterApp>) {
    harness.state_mut().last_disk_check = -100.0;
    harness.run_steps(1);
}

/// Edit the open document in the app, then change its file "in another
/// program" (different length, so the change shows even within the file
/// system's timestamp resolution).
fn edit_both_sides(harness: &mut Harness<'static, WriterApp>, dir: &TempDir) -> PathBuf {
    let file = dir.0.join("manuscript/untitled.md");
    harness.state_mut().current().unwrap().doc.text = "my edit".into();
    fs::write(&file, "their longer edit").unwrap();
    file
}

#[test]
fn an_outside_change_reloads_an_unedited_document() {
    let dir = TempDir::new("outside-clean");
    let mut harness = harness(project(&dir, "old"));
    fs::write(dir.0.join("manuscript/untitled.md"), "new words").unwrap();

    check_disk(&mut harness);
    assert_eq!(current_text(&mut harness).as_deref(), Some("new words"));
    let status = harness.state().status.clone().unwrap().0;
    assert!(status.starts_with("Reloaded untitled.md"), "{status}");
}

#[test]
fn autosave_never_writes_over_an_outside_change() {
    let dir = TempDir::new("outside-autosave");
    let mut harness = harness(project(&dir, "old"));
    let file = edit_both_sides(&mut harness, &dir);

    // An autosave is due but the periodic check isn't: the save itself
    // must notice the change.
    harness.state_mut().last_disk_check = 1e9;
    harness.state_mut().last_autosave = -100.0;
    harness.run_steps(2);
    assert_eq!(fs::read_to_string(&file).unwrap(), "their longer edit");

    // The person chooses theirs: it's saved straight away.
    harness.get_by_label("Keep My Version").click();
    harness.run_steps(2);
    assert_eq!(fs::read_to_string(&file).unwrap(), "my edit");
    assert!(harness.query_by_label("Keep My Version").is_none());
}

#[test]
fn reload_from_disk_takes_the_other_version() {
    let dir = TempDir::new("outside-reload");
    let mut harness = harness(project(&dir, "old"));
    let file = edit_both_sides(&mut harness, &dir);

    check_disk(&mut harness);
    harness.get_by_label("Reload from Disk").click();
    harness.run_steps(2);
    assert_eq!(current_text(&mut harness).as_deref(), Some("their longer edit"));
    assert_eq!(fs::read_to_string(&file).unwrap(), "their longer edit");
}

#[test]
fn a_deleted_file_is_written_back() {
    let dir = TempDir::new("outside-deleted");
    let mut harness = harness(project(&dir, "keep these words"));
    let file = dir.0.join("manuscript/untitled.md");
    fs::remove_file(&file).unwrap();

    check_disk(&mut harness);
    assert_eq!(fs::read_to_string(&file).unwrap(), "keep these words");
    let status = harness.state().status.clone().unwrap().0;
    assert!(status.contains("again"), "{status}");
}

#[test]
fn quitting_waits_for_a_version_choice() {
    let dir = TempDir::new("outside-quit");
    let mut p = project(&dir, "old");
    p.add_document(&Place::Into("manuscript".into()), "Other").unwrap();
    let mut harness = harness(p);
    let conflicted = harness.state().selected.clone();
    edit_both_sides(&mut harness, &dir);
    check_disk(&mut harness);

    // Looking at another document when quitting: the conflict is shown.
    harness.get_by_label(&format!("{} Other", crate::icons::DOCUMENT)).click();
    harness.run_steps(2);
    assert!(!harness.state_mut().before_close());
    assert_eq!(harness.state().selected, conflicted);
    assert!(harness.state().error.is_some());

    harness.run_steps(1);
    harness.get_by_label("Keep My Version").click();
    harness.run_steps(2);
    assert!(harness.state_mut().before_close());
}

#[test]
fn typing_goes_straight_into_a_newly_opened_document() {
    let dir = TempDir::new("focus");
    let mut p = project(&dir, "");
    p.add_document(&Place::Into("manuscript".into()), "Second").unwrap();
    let mut harness = harness(p);

    harness.get_by_label(&format!("{} Second", crate::icons::DOCUMENT)).click();
    harness.run_steps(2);
    harness.event(egui::Event::Text("Hello".into()));
    harness.run_steps(2);
    assert_eq!(current_text(&mut harness).as_deref(), Some("Hello"));
}

// ----- find --------------------------------------------------------------------

/// Type into whatever has focus (the find field, once it's open).
fn type_text(harness: &mut Harness<'static, WriterApp>, text: &str) {
    harness.run_steps(2);
    harness.event(egui::Event::Text(text.into()));
    harness.run_steps(3);
}

#[test]
fn find_steps_through_the_open_document() {
    let dir = TempDir::new("find");
    let mut harness = harness(project(&dir, "the cat and the hat"));

    harness.state_mut().open_find(false);
    type_text(&mut harness, "the");
    assert_eq!(harness.state().find.current, Some(0..3));
    harness.get_by_label("1 of 2");

    let ctx = harness.ctx.clone();
    harness.state_mut().find_step(&ctx, Direction::Next);
    harness.run_steps(2);
    assert_eq!(harness.state().find.current, Some(12..15));
    harness.get_by_label("2 of 2");

    // Next again wraps round to the first.
    harness.state_mut().find_step(&ctx, Direction::Next);
    assert_eq!(harness.state().find.current, Some(0..3));
}

#[test]
fn project_search_lists_every_document_and_jumps_to_a_match() {
    let dir = TempDir::new("find-project");
    let mut p = project(&dir, "a whale");
    let second = p.add_document(&Place::Into("manuscript".into()), "Second").unwrap();
    fs::write(dir.0.join("manuscript/second.md"), "notes\nthe whale returns").unwrap();
    let cut = p.add_document(&Place::Into("manuscript".into()), "Cut").unwrap();
    fs::write(dir.0.join("manuscript/cut.md"), "a whale in the bin").unwrap();
    p.trash(&cut).unwrap();
    let mut harness = harness(p);

    harness.state_mut().open_find(true);
    type_text(&mut harness, "whale");
    // The trashed document isn't searched.
    harness.get_by_label("2 matches in 2 documents");
    harness.get_by_label("Untitled  (1)");
    harness.get_by_label("Second  (1)");

    // Line 2 of Second, as the results panel shows it.
    harness.get_by_label("     2  the whale returns").click();
    harness.run_steps(3);
    assert_eq!(harness.state().selected.as_deref(), Some(second.as_str()));
    assert_eq!(harness.state().find.current, Some(10..15));
    // The match is highlighted as the current one, with the cursor just
    // after it (egui collapses a selection to its end when it redraws).
    let tab = harness.state_mut().current().unwrap().id;
    assert_eq!(sloth_core::editor::selection(&harness.ctx, tab).map(|r| r.end), Some(15));
}

#[test]
fn a_search_result_in_a_closed_folder_opens_it_in_the_binder() {
    let dir = TempDir::new("find-reveal");
    let mut p = project(&dir, "nothing here");
    let chapter = p.add_folder(&Place::Into("manuscript".into()), "Chapter").unwrap();
    let deep = p.add_document(&Place::Into(chapter), "Deep").unwrap();
    fs::write(p.file_path(&deep).unwrap(), "a whale below").unwrap();
    let mut harness = harness(p);

    // Close Chapter with its arrow, just left of the row.
    let row = harness.get_by_label_contains("Chapter").rect();
    let arrow = egui::pos2(row.left() - 10.0, row.center().y);
    for pressed in [true, false] {
        harness.event(egui::Event::PointerMoved(arrow));
        harness.event(egui::Event::PointerButton { pos: arrow, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE });
        harness.run_steps(1);
    }
    harness.run_steps(20);
    assert!(harness.query_by_label_contains("Deep").is_none(), "Chapter is closed");

    harness.state_mut().open_find(true);
    type_text(&mut harness, "whale");
    // Closed, Chapter shows the match inside it.
    let marked = |h: &Harness<'static, WriterApp>, title: &str, n: usize| {
        h.query_by_label_contains(&format!("{title}{n}")).is_some() || h.query_by_label_contains(&format!("{title} {n}")).is_some()
    };
    assert!(marked(&harness, "Chapter", 1), "closed, it shows the match inside");
    harness.get_by_label("     1  a whale below").click();
    harness.run_steps(20);
    assert_eq!(harness.state().selected.as_deref(), Some(deep.as_str()));
    // Its row in the binder, now that Chapter is open again.
    assert!(marked(&harness, "Deep", 1), "its own match");
    assert!(!marked(&harness, "Chapter", 1), "open, the folder leaves it to the row");
    assert_eq!(harness.state().reveal_in_binder, None, "done once it's shown");
    // Results closed: no marks.
    harness.state_mut().show_results = false;
    harness.run_steps(2);
    assert!(!marked(&harness, "Deep", 1));
}

#[test]
fn replace_one_at_a_time_or_all_in_the_open_document() {
    let dir = TempDir::new("replace");
    let mut harness = harness(project(&dir, "the cat and the hat and the bat"));
    harness.state_mut().open_find(false);
    type_text(&mut harness, "the");
    harness.get_by_label("Replace…").click();
    harness.run_steps(2);
    harness.state_mut().find.replacement = "a".into();

    // Replace: the selected match, then on to the next.
    harness.get_by_label("Replace").click();
    harness.run_steps(2);
    assert_eq!(current_text(&mut harness).as_deref(), Some("a cat and the hat and the bat"));
    assert_eq!(harness.state().find.current, Some(10..13), "on to the next");

    harness.get_by_label("Replace All").click();
    harness.run_steps(2);
    assert_eq!(current_text(&mut harness).as_deref(), Some("a cat and a hat and a bat"));
    assert_eq!(harness.state().status.as_ref().map(|(m, _)| m.as_str()), Some("Replaced 2 occurrences"));
}

#[test]
fn replace_all_in_the_project_asks_and_snapshots_first() {
    let dir = TempDir::new("replace-project");
    let mut p = project(&dir, "The ferry left. The ferry came back.");
    let first = p.documents().into_iter().find(|n| n.title == "Untitled").unwrap().id.clone();
    let second = p.add_document(&Place::Into("notes".into()), "Timetable").unwrap();
    fs::write(p.file_path(&second).unwrap(), "ferry at noon").unwrap();
    let cut = p.add_document(&Place::Into("manuscript".into()), "Cut").unwrap();
    fs::write(p.file_path(&cut).unwrap(), "a ferry in the bin").unwrap();
    p.trash(&cut).unwrap();
    let mut harness = harness(p);

    harness.state_mut().open_find(true);
    type_text(&mut harness, "ferry");
    harness.get_by_label("Replace…").click();
    harness.run_steps(2);
    harness.state_mut().find.replacement = "boat".into();
    harness.get_by_label("Replace All").click();
    harness.run_steps(2);

    // It asks first, with what it'll do.
    assert_eq!(harness.state().confirm_project_replace, Some((3, 2)));
    harness.get_by_label("Replace 3 occurrences in 2 documents?");
    harness.get_all_by_label("Replace All").last().unwrap().click();
    harness.run_steps(3);
    assert_eq!(harness.state().confirm_project_replace, None);

    assert_eq!(current_text(&mut harness).as_deref(), Some("The boat left. The boat came back."));
    let project = harness.state().project.as_ref().unwrap();
    assert_eq!(fs::read_to_string(project.file_path(&second).unwrap()).unwrap(), "boat at noon");
    assert_eq!(fs::read_to_string(project.file_path(&cut).unwrap()).unwrap(), "a ferry in the bin", "not in the Trash");
    // Each changed document has a snapshot of how it was.
    for (id, was) in [(&first, "The ferry left. The ferry came back."), (&second, "ferry at noon")] {
        let snaps = crate::snapshots::list(&dir.0, id);
        assert_eq!(snaps.len(), 1);
        assert!(snaps[0].name.contains("Before replacing"), "{:?}", snaps[0].name);
        assert_eq!(fs::read_to_string(&snaps[0].path).unwrap(), was);
    }
    assert!(harness.state().status.as_ref().is_some_and(|(m, _)| m.starts_with("Replaced 3 occurrences in 2 documents")));
}

#[test]
fn project_search_sees_unsaved_edits() {
    let dir = TempDir::new("find-unsaved");
    let mut harness = harness(project(&dir, "nothing here"));
    harness.state_mut().current().unwrap().doc.text = "a fresh idea".into();

    harness.state_mut().open_find(true);
    type_text(&mut harness, "fresh");
    harness.get_by_label("1 match in 1 document");
}

#[test]
fn escape_closes_find() {
    let dir = TempDir::new("find-escape");
    let mut harness = harness(project(&dir, "text"));
    harness.state_mut().open_find(true);
    type_text(&mut harness, "te");
    harness.key_press(egui::Key::Escape);
    harness.run_steps(2);
    assert!(!harness.state().find.visible);
    assert!(!harness.state().show_results);
}

// ----- typing --------------------------------------------------------------------

#[test]
fn two_dashes_become_an_em_dash() {
    let dir = TempDir::new("dash");
    let mut harness = harness(project(&dir, ""));
    harness.run_steps(2); // the editor takes focus

    // One keystroke per frame, as when typing.
    for t in ["Wait", "-", "-", "what"] {
        harness.event(egui::Event::Text(t.into()));
        harness.run_steps(2);
    }
    assert_eq!(current_text(&mut harness).as_deref(), Some("Wait\u{2014}what"));

    // Both dashes arriving in one frame works too.
    harness.event(egui::Event::Text("-".into()));
    harness.event(egui::Event::Text("-".into()));
    harness.run_steps(2);
    assert_eq!(current_text(&mut harness).as_deref(), Some("Wait\u{2014}what\u{2014}"));

    // Fast typing: every key in a single frame.
    for c in " more--ish".chars() {
        harness.event(egui::Event::Text(c.to_string()));
    }
    harness.run_steps(2);
    assert_eq!(current_text(&mut harness).as_deref(), Some("Wait\u{2014}what\u{2014} more\u{2014}ish"));

    // An HTML comment's opener is left alone.
    for t in [" <!", "-", "-"] {
        harness.event(egui::Event::Text(t.into()));
        harness.run_steps(2);
    }
    assert_eq!(current_text(&mut harness).as_deref(), Some("Wait\u{2014}what\u{2014} more\u{2014}ish <!--"));
}

#[test]
fn the_right_click_menu_and_shortcuts_format_the_selection() {
    let dir = TempDir::new("format");
    let mut harness = harness(project(&dir, "a word here"));
    harness.run_steps(2); // the editor takes focus
    let tab = harness.state_mut().current().unwrap().id;
    let ctx = harness.ctx.clone();
    sloth_core::editor::set_selection(&ctx, tab, 2..6);

    harness.get_by_label("Document text").click_secondary();
    harness.run_steps(2);
    harness.get_by_label(&sloth_core::keys::shown("Bold \u{2318}B")).click();
    harness.run_steps(3);
    assert_eq!(current_text(&mut harness).as_deref(), Some("a **word** here"));
    assert_eq!(sloth_core::editor::selection(&ctx, tab), Some(4..8), "still the word");

    // ⌘I on the same selection, ⌘B again to take the bold off.
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::I);
    harness.run_steps(2);
    assert_eq!(current_text(&mut harness).as_deref(), Some("a ***word*** here"));
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::I);
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::B);
    harness.run_steps(2);
    assert_eq!(current_text(&mut harness).as_deref(), Some("a word here"));

    // ⇧⌘A makes it a note, and again takes it back.
    harness.key_press_modifiers(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, egui::Key::A);
    harness.run_steps(2);
    assert_eq!(current_text(&mut harness).as_deref(), Some("a <!-- word --> here"));
    harness.key_press_modifiers(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, egui::Key::A);
    harness.run_steps(2);
    assert_eq!(current_text(&mut harness).as_deref(), Some("a word here"));

    harness.get_by_label("Document text").click_secondary();
    harness.run_steps(2);
    harness.get_by_label("Heading").click();
    harness.run_steps(3);
    assert_eq!(current_text(&mut harness).as_deref(), Some("# a word here"));
}

// ----- inspector ---------------------------------------------------------------

#[test]
fn inspector_edits_are_saved_with_autosave() {
    let dir = TempDir::new("inspector");
    let mut harness = harness(project(&dir, ""));

    // Status: the first "None" is the status menu, the second the label's.
    harness.get_all_by_value("None").next().unwrap().click();
    harness.run_steps(2);
    harness.get_by_label("First draft").click();
    harness.run_steps(2);
    assert!(harness.state().manifest_dirty);
    let manifest = || fs::read_to_string(dir.0.join("project.ron")).unwrap();
    assert!(!manifest().contains("status: Some"), "not written on every change");

    harness.state_mut().last_autosave = -100.0;
    harness.run_steps(1);
    assert!(manifest().contains("status: Some(2)"), "{}", manifest());
    assert!(!harness.state().manifest_dirty);
}

#[test]
fn renaming_in_the_inspector_renames_the_file() {
    let dir = TempDir::new("inspector-title");
    let mut harness = harness(project(&dir, ""));

    // The field, then the text inside it: click the field.
    harness.get_all_by_value("Untitled").next().unwrap().click();
    harness.run_steps(2);
    // Replace the title: select all, type, leave the field.
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    harness.event(egui::Event::Text("Opening".into()));
    harness.run_steps(1);
    harness.key_press(egui::Key::Enter);
    harness.run_steps(3);

    assert!(dir.0.join("manuscript/opening.md").is_file());
    harness.get_by_label(&format!("{} Opening", crate::icons::DOCUMENT));
}

#[test]
fn the_manuscript_counts_every_document_in_it() {
    let dir = TempDir::new("inspector-words");
    let mut p = project(&dir, "one two three");
    p.add_document(&Place::Into("manuscript".into()), "Second").unwrap();
    fs::write(dir.0.join("manuscript/second.md"), "four five").unwrap();
    // Research doesn't count towards the manuscript.
    p.add_document(&Place::Into("research".into()), "Notes").unwrap();
    fs::write(dir.0.join("research/notes.md"), "six seven eight").unwrap();
    let mut harness = harness(p);

    harness.get_by_label(&format!("{} Manuscript", crate::icons::LIBRARY)).click();
    harness.run_steps(3);
    harness.get_by_label("5 words in the manuscript");
    assert_eq!(harness.state_mut().words_under("manuscript"), 5);

    // Typing in an open document counts straight away.
    let first = harness.state().project.as_ref().unwrap().manifest.binder[0].children[0].id.clone();
    harness.state_mut().select(first);
    harness.state_mut().current().unwrap().doc.text.push_str(" and more");
    assert_eq!(harness.state_mut().words_under("manuscript"), 7);
}

#[test]
fn labels_can_be_added_and_show_in_the_binder() {
    let dir = TempDir::new("inspector-labels");
    let mut harness = harness(project(&dir, ""));
    let starter = harness.state().project.as_ref().unwrap().manifest.labels.len();

    harness.state_mut().editing_labels = true;
    harness.run_steps(2);
    harness.get_by_label("Add Label").click();
    harness.run_steps(2);
    assert_eq!(harness.state().project.as_ref().unwrap().manifest.labels.len(), starter + 1);
    assert!(harness.state().manifest_dirty);

    // Give the document a label: its binder row gains a dot.
    let id = harness.state().selected.clone().unwrap();
    let meta = crate::project::Meta { label: Some(0), ..Default::default() };
    harness.state_mut().project.as_mut().unwrap().set_meta(&id, meta);
    harness.run_steps(2);
    harness.get_by_label(&format!("{} Untitled \u{25cf}", crate::icons::DOCUMENT));
}

// ----- corkboard and outline -----------------------------------------------------

/// A project with a chapter folder holding three scenes.
fn chapter_project(dir: &TempDir) -> (Project, String, Vec<String>) {
    let mut p = project(dir, "");
    let chapter = p.add_folder(&Place::Into("manuscript".into()), "Chapter").unwrap();
    let scenes = ["Arrival", "Letter", "Harbour"]
        .map(|t| p.add_document(&Place::Into(chapter.clone()), t).unwrap())
        .to_vec();
    (p, chapter, scenes)
}

fn chapter_titles(harness: &Harness<'static, WriterApp>, chapter: &str) -> Vec<String> {
    let project = harness.state().project.as_ref().unwrap();
    project.node(chapter).unwrap().children.iter().map(|n| n.title.clone()).collect()
}

/// A card or outline row's title (the binder has a row of the same name;
/// the view's comes after it).
fn in_view<'a>(harness: &'a Harness<'static, WriterApp>, label: &'a str) -> egui_kittest::Node<'a> {
    harness.get_all_by_label(label).last().unwrap()
}

/// Press at one point and let go at another, a few frames apart.
fn drag_points(harness: &mut Harness<'static, WriterApp>, start: egui::Pos2, end: egui::Pos2) {
    let button = |pos, pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    harness.event(egui::Event::PointerMoved(start));
    harness.run_steps(1);
    harness.event(button(start, true));
    harness.run_steps(1);
    for step in 1..=6 {
        harness.event(egui::Event::PointerMoved(start.lerp(end, step as f32 / 6.0)));
        harness.run_steps(1);
    }
    harness.event(button(end, false));
    harness.run_steps(3);
}

#[test]
fn a_card_with_no_synopsis_shows_how_the_document_opens() {
    let dir = TempDir::new("cards-opening");
    let (mut p, chapter, scenes) = chapter_project(&dir);
    fs::write(p.file_path(&scenes[0]).unwrap(), "# Arrival\n\nMara was *late*, and the ferry had gone.").unwrap();
    fs::write(p.file_path(&scenes[1]).unwrap(), "Dear Mara,").unwrap();
    p.set_meta(&scenes[1], crate::project::Meta { synopsis: "The letter.".into(), ..Default::default() });
    let mut harness = harness(p);
    harness.state_mut().show_inspector = false;
    harness.state_mut().select(chapter.clone());
    harness.run_steps(3);
    let items = harness.state_mut().view_items(&chapter, false);
    let openings: Vec<&str> = items.iter().map(|i| i.opening.as_str()).collect();
    assert_eq!(openings, ["Mara was late, and the ferry had gone.", "", ""], "a synopsis wins; an empty document has none");
    if let Ok(dir) = std::env::var("SHOT_DIR") {
        harness.render().unwrap().save(format!("{dir}/corkboard.png")).unwrap();
    }
}

#[test]
fn outline_rows_and_canvas_cards_show_openings_too() {
    let dir = TempDir::new("openings-everywhere");
    let (p, chapter, scenes) = chapter_project(&dir);
    fs::write(p.file_path(&scenes[0]).unwrap(), "# Arrival\n\nMara was *late*, and the ferry had gone.").unwrap();
    let mut harness = harness(p);
    harness.state_mut().show_inspector = false;
    harness.state_mut().select(chapter.clone());
    harness.run_steps(3);
    // The outline: everything under the folder, nested.
    let rows = harness.state_mut().view_items(&chapter, true);
    assert_eq!(rows[0].opening, "Mara was late, and the ferry had gone.");
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Num3);
    harness.run_steps(3);
    if let Ok(dir) = std::env::var("SHOT_DIR") {
        harness.render().unwrap().save(format!("{dir}/outline.png")).unwrap();
    }

    harness.get_by_label("Canvas").click();
    harness.run_steps(3);
    let canvas = harness.state().canvas.as_ref().unwrap();
    assert_eq!(canvas.openings().get(&scenes[0]).map(String::as_str), Some("Mara was late, and the ferry had gone."));
    assert!(!canvas.openings().contains_key(&scenes[1]), "nothing written, nothing to show");
    if let Ok(dir) = std::env::var("SHOT_DIR") {
        harness.render().unwrap().save(format!("{dir}/canvas.png")).unwrap();
    }
}

#[test]
fn a_folder_shows_its_items_as_cards() {
    let dir = TempDir::new("cards");
    let (p, chapter, scenes) = chapter_project(&dir);
    let mut harness = harness(p);
    // Out of the way: it shows the folder's own synopsis field.
    harness.state_mut().show_inspector = false;
    harness.state_mut().select(chapter.clone());
    harness.run_steps(3);

    harness.get_by_label("Corkboard");
    let titles: Vec<_> = [&format!("{} Arrival", crate::icons::DOCUMENT), &format!("{} Letter", crate::icons::DOCUMENT), &format!("{} Harbour", crate::icons::DOCUMENT)].map(|t| harness.get_all_by_label(t).count()).to_vec();
    assert_eq!(titles, [2, 2, 2], "each in the binder and on a card");

    // A synopsis typed on a card is the item's synopsis.
    let field = harness.get_all_by_value("").find(|n| n.rect().width() > 150.0 && n.rect().left() > 200.0).unwrap();
    field.focus();
    field.type_text("She arrives.");
    harness.run_steps(2);
    let project = harness.state().project.as_ref().unwrap();
    assert_eq!(project.node(&scenes[0]).unwrap().meta.synopsis, "She arrives.");
    assert!(harness.state().manifest_dirty);

    // Double-clicking a card opens it.
    let pos = in_view(&harness, &format!("{} Letter", crate::icons::DOCUMENT)).rect().center();
    harness.event(egui::Event::PointerMoved(pos));
    harness.run_steps(1);
    for _ in 0..2 {
        for pressed in [true, false] {
            harness.event(egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
            harness.run_steps(1);
        }
    }
    harness.run_steps(2);
    assert_eq!(harness.state().selected.as_deref(), Some(scenes[1].as_str()));
}

#[test]
fn dragging_a_card_reorders_the_folder() {
    let dir = TempDir::new("cards-drag");
    let (p, chapter, _) = chapter_project(&dir);
    let mut harness = harness(p);
    // Out of the way: it shows the folder's own synopsis field.
    harness.state_mut().show_inspector = false;
    harness.state_mut().select(chapter.clone());
    harness.run_steps(3);

    // Harbour onto the left half of Arrival's card: before it.
    let start = in_view(&harness, &format!("{} Harbour", crate::icons::DOCUMENT)).rect().center();
    let target = in_view(&harness, &format!("{} Arrival", crate::icons::DOCUMENT)).rect();
    drag_points(&mut harness, start, target.left_center() + egui::vec2(4.0, 20.0));
    assert_eq!(chapter_titles(&harness, &chapter), ["Harbour", "Arrival", "Letter"]);
}

#[test]
fn the_outline_edits_status_and_nests_by_dragging() {
    let dir = TempDir::new("outline");
    let (p, chapter, scenes) = chapter_project(&dir);
    let mut harness = harness(p);
    // Out of the way: it shows the folder's own synopsis field.
    harness.state_mut().show_inspector = false;
    harness.state_mut().select(chapter.clone());
    harness.run_steps(3);
    harness.get_by_label("Outline").click();
    harness.run_steps(3);

    // Status from the first row's menu.
    harness.get_all_by_value("\u{2014}").next().unwrap().click();
    harness.run_steps(2);
    harness.get_by_label("Revised").click();
    harness.run_steps(2);
    let project = harness.state().project.as_ref().unwrap();
    assert_eq!(project.node(&scenes[0]).unwrap().meta.status, Some(3));

    // Letter onto the middle of Arrival's row: inside it.
    let start = in_view(&harness, &format!("{} Letter", crate::icons::DOCUMENT)).rect().center();
    let target = in_view(&harness, &format!("{} Arrival", crate::icons::DOCUMENT)).rect();
    drag_points(&mut harness, start, target.center() + egui::vec2(0.0, 8.0));
    assert_eq!(chapter_titles(&harness, &chapter), ["Arrival", "Harbour"]);
    let project = harness.state().project.as_ref().unwrap();
    assert_eq!(project.node(&scenes[0]).unwrap().children[0].title, "Letter");
    // Nested rows show in the outline too.
    assert_eq!(harness.get_all_by_label(&format!("{} Letter", crate::icons::DOCUMENT)).count(), 2);
}

// ----- compile -------------------------------------------------------------------

#[test]
fn compile_summarises_the_manuscript_and_writes_it() {
    let dir = TempDir::new("compile");
    let mut harness = harness(project(&dir, "Saved words here."));
    // Unsaved edits are compiled too.
    harness.state_mut().current().unwrap().doc.text = "Typed *but* not saved yet.".into();

    harness.state_mut().compile_open = true;
    // A few frames: the window sizes itself, then settles in the middle.
    harness.run_steps(6);
    harness.get_by_label_contains("1 chapter, 5 words");

    // Choices are the project's, saved with it.
    harness.get_by_label("Markdown (.md)").click();
    harness.run_steps(2);
    let project = harness.state().project.as_ref().unwrap();
    assert_eq!(project.manifest.compile.format, crate::compile::Format::Markdown);
    assert!(harness.state().manifest_dirty);

    // What Compile… writes once a place is chosen.
    let manuscript = harness.state().gather_manuscript().unwrap();
    let out = dir.0.join("Book.md");
    let markdown = crate::compile::CompileSettings { format: crate::compile::Format::Markdown, ..Default::default() };
    super::compile_window::write_compiled(&manuscript, &markdown, &out).unwrap();
    let md = fs::read_to_string(&out).unwrap();
    assert!(md.contains("# Untitled\n\nTyped *but* not saved yet.\n"), "{md}");

    let docx = dir.0.join("Book.docx");
    super::compile_window::write_compiled(&manuscript, &crate::compile::CompileSettings::default(), &docx).unwrap();
    assert!(docx_rs::read_docx(&fs::read(&docx).unwrap()).unwrap().json().contains("not saved yet"));
}

// ----- snapshots -----------------------------------------------------------------

fn snapshot_list(harness: &Harness<'static, WriterApp>) -> Vec<crate::snapshots::Snapshot> {
    let app = harness.state();
    crate::snapshots::list(&app.project.as_ref().unwrap().root, app.selected.as_deref().unwrap())
}

#[test]
fn snapshots_are_taken_compared_restored_and_deleted() {
    let dir = TempDir::new("snapshots");
    let mut harness = harness(project(&dir, "The ferry had gone."));

    // Named, from the inspector.
    harness.state_mut().snapshot_name = "first draft".into();
    harness.get_by_label("Take").click();
    harness.run_steps(2);
    // Unnamed, with ⌘5, of the text as it is in the editor (unsaved).
    harness.state_mut().current().unwrap().doc.text = "The last ferry was gone.".into();
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Num5);
    harness.run_steps(2);
    let list = snapshot_list(&harness);
    assert_eq!(list.len(), 2);
    assert_eq!(list.iter().find(|s| s.name == "first draft").unwrap().text().unwrap(), "The ferry had gone.");

    // Compare the named one with the current text, then restore it.
    harness.get_by_label_contains("first draft").click();
    harness.run_steps(3);
    harness.get_by_label_contains("added since");
    harness.get_by_label("Restore This Version").click();
    harness.run_steps(3);
    assert_eq!(current_text(&mut harness).as_deref(), Some("The ferry had gone."));
    // What was there is kept, so the restore can be undone.
    let list = snapshot_list(&harness);
    let kept = list.iter().find(|s| s.name.starts_with("before restoring")).unwrap();
    assert_eq!(kept.text().unwrap(), "The last ferry was gone.");

    // Delete one, after confirming.
    harness.get_by_label_contains("first draft").click();
    harness.run_steps(3);
    harness.get_by_label("Delete Snapshot\u{2026}").click();
    harness.run_steps(2);
    harness.get_by_label("Delete").click();
    harness.run_steps(2);
    assert!(snapshot_list(&harness).iter().all(|s| s.name != "first draft"));
    assert_eq!(snapshot_list(&harness).len(), 2);
}

// ----- recent projects and renaming ----------------------------------------------

#[test]
fn recent_projects_are_listed_and_reopen() {
    let dir = TempDir::new("recent");
    let alpha = Project::create(&dir.0.join("Alpha"), "Alpha").unwrap();
    let beta = Project::create(&dir.0.join("Beta"), "Beta").unwrap();
    let mut harness = harness(alpha);
    harness.state_mut().set_project(beta);
    harness.state_mut().recent.push(dir.0.join("Gone"));
    harness.state_mut().close_project();
    harness.run_steps(3);

    // Newest first.
    let recent = harness.state().recent.clone();
    assert_eq!(recent[..2], [dir.0.join("Beta"), dir.0.join("Alpha")]);

    // A project that isn't there any more can be taken off the list.
    harness.get_by_label_contains("(not found)");
    harness.get_by_label("Remove").click();
    harness.run_steps(2);
    assert_eq!(harness.state().recent.len(), 2);

    harness.get_by_label_contains("Alpha,").click();
    harness.run_steps(3);
    assert_eq!(harness.state().project.as_ref().unwrap().title(), "Alpha");
    assert_eq!(harness.state().recent[0], dir.0.join("Alpha"));
}

/// Not a check: the start screen at bigger window sizes, tiles and card
/// file, for a person to look at.
/// `SHOT_DIR=/some/dir cargo test start_screen_sizes -- --ignored`
#[test]
#[ignore]
fn start_screen_sizes() {
    let Ok(shots) = std::env::var("SHOT_DIR") else { return };
    let dir = TempDir::new("start-sizes");
    let first = Project::create(&dir.0.join("Winter"), "The Long Winter").unwrap();
    let mut harness = harness(first);
    for title in ["Bellingham", "Morning Pages", "Harbour Lights", "The Ferry", "Short Things"] {
        let mut p = Project::create(&dir.0.join(title), title).unwrap();
        p.manifest.goals.total = Some(50_000);
        p.save().unwrap();
        fs::write(dir.0.join(title).join("manuscript/untitled.md"), "Rain again on the bay. ".repeat(400)).unwrap();
        harness.state_mut().set_project(p);
    }
    harness.state_mut().close_project();
    for (w, h) in [(1440.0, 900.0), (1920.0, 1200.0), (2560.0, 1440.0)] {
        harness.set_size(egui::vec2(w, h));
        for (view, name) in [(crate::app::settings_ui::StartView::Tiles, "tiles"), (crate::app::settings_ui::StartView::CardFile, "card-file")] {
            harness.state_mut().settings.start_view = view;
            harness.run_steps(30);
            harness.render().unwrap().save(format!("{shots}/start-{name}-{w}x{h}.png")).unwrap();
        }
    }
}

/// Not a check: a document open in each month's theme, for a person to
/// look at. `SHOT_DIR=/some/dir cargo test seasonal_themes -- --ignored`
#[test]
#[ignore]
fn seasonal_themes() {
    let Ok(shots) = std::env::var("SHOT_DIR") else { return };
    let dir = TempDir::new("seasonal");
    let text = "# The Ferry\n\nRain again on the bay. Mara counted the lamps along the quay, *one, two, three*, and lost her place.\n\n\"You're late,\" said the ferryman.\n\nShe had been late all winter.\n";
    let mut harness = harness(project(&dir, text));
    harness.set_size(egui::vec2(1000.0, 600.0));
    let ctx = harness.ctx.clone();
    for (n, &theme) in sloth_core::theme::SEASONAL.iter().enumerate() {
        harness.state_mut().settings.theme = theme;
        harness.state_mut().apply_settings(&ctx);
        harness.run_steps(3);
        harness.render().unwrap().save(format!("{shots}/month-{:02}.png", n + 1)).unwrap();
    }
}

#[test]
fn the_card_file_flips_a_to_z_and_opens_the_front_card() {
    let dir = TempDir::new("card-file");
    let winter = Project::create(&dir.0.join("Winter"), "The Long Winter").unwrap();
    let mut harness = harness(winter);
    for title in ["Bellingham", "Morning Pages"] {
        let mut p = Project::create(&dir.0.join(title), title).unwrap();
        p.manifest.goals.total = Some(50_000);
        p.save().unwrap();
        fs::write(dir.0.join(title).join("manuscript/untitled.md"), "Rain again on the bay. ".repeat(400)).unwrap();
        harness.state_mut().set_project(p);
    }
    harness.state_mut().settings.start_view = crate::app::settings_ui::StartView::CardFile;
    harness.state_mut().close_project();
    harness.run_steps(3);
    if let Ok(dir) = std::env::var("SHOT_DIR") {
        harness.render().unwrap().save(format!("{dir}/card-file.png")).unwrap();
        let ctx = harness.ctx.clone();
        harness.state_mut().settings.theme = sloth_core::theme::ThemeChoice::Severance;
        harness.state_mut().apply_settings(&ctx);
        harness.run_steps(3);
        harness.render().unwrap().save(format!("{dir}/card-file-severance.png")).unwrap();
        harness.state_mut().settings.screen_glow = true;
        harness.run_steps(2);
        harness.render().unwrap().save(format!("{dir}/card-file-severance-glow.png")).unwrap();
        harness.state_mut().settings.screen_glow = false;
        harness.state_mut().settings.theme = sloth_core::theme::ThemeChoice::SeveranceLight;
        harness.state_mut().apply_settings(&ctx);
        harness.run_steps(3);
        harness.render().unwrap().save(format!("{dir}/card-file-severance-light.png")).unwrap();
        for (theme, name) in [
            (sloth_core::theme::ThemeChoice::Fallout, "fallout"),
            (sloth_core::theme::ThemeChoice::FalloutLight, "fallout-light"),
            (sloth_core::theme::ThemeChoice::Newsroom, "newsroom"),
            (sloth_core::theme::ThemeChoice::Nostromo, "nostromo"),
            (sloth_core::theme::ThemeChoice::PastelHotel, "pastel-hotel"),
        ] {
            harness.state_mut().settings.theme = theme;
            harness.state_mut().settings.screen_glow = theme == sloth_core::theme::ThemeChoice::Fallout;
            harness.state_mut().apply_settings(&ctx);
            harness.run_steps(3);
            harness.render().unwrap().save(format!("{dir}/card-file-{name}.png")).unwrap();
        }
        harness.state_mut().settings.screen_glow = false;
    }

    // A to Z: Bellingham's in front, whatever was opened last.
    harness.get_by_label_contains("Bellingham,");
    // New, Open and Import, as icons named for VoiceOver.
    for name in ["New Project\u{2026}", "Open Project\u{2026}", "Import from Scrivener\u{2026}"] {
        harness.get_by_label(name);
    }
    harness.key_press(egui::Key::ArrowRight);
    harness.run_steps(15);
    harness.get_by_label_contains("Morning Pages,");
    // The scroll wheel, over the front card, flips back.
    let card = harness.get_by_label_contains("Morning Pages,").rect().center();
    harness.event(egui::Event::PointerMoved(card));
    harness.event(egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: egui::vec2(0.0, 120.0), modifiers: egui::Modifiers::NONE, phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel });
    harness.run_steps(20);
    harness.get_by_label_contains("Bellingham,");
    // A letter jumps to it; Return opens the card in front.
    harness.event(egui::Event::Text("t".into()));
    harness.run_steps(15);
    harness.key_press(egui::Key::Enter);
    harness.run_steps(3);
    assert_eq!(harness.state().project.as_ref().unwrap().title(), "The Long Winter");
}

#[test]
fn focus_bins_fill_by_chapter_and_each_lid_lifts_once() {
    let dir = TempDir::new("focus-bins");
    let mut p = project(&dir, "");
    p.manifest.goals.total = Some(300);
    let mut docs = Vec::new();
    for (title, words) in [("Arrival", 120), ("The Harbour", 40), ("Ice", 0)] {
        let chapter = p.add_folder(&Place::Into("manuscript".into()), title).unwrap();
        let doc = p.add_document(&Place::Into(chapter), "Scene").unwrap();
        fs::write(p.file_path(&doc).unwrap(), "word ".repeat(words)).unwrap();
        docs.push(doc);
    }
    p.node_mut_for_test(&docs[1]).meta.target_words = Some(160);
    p.save().unwrap();
    let mut harness = harness(p);
    harness.state_mut().select(docs[1].clone());
    harness.run_steps(3);
    let ctx = harness.ctx.clone();
    harness.state_mut().set_focus_mode(&ctx, true);
    harness.run_steps(5);
    if let Ok(dir) = std::env::var("SHOT_DIR") {
        harness.render().unwrap().save(format!("{dir}/focus-bins.png")).unwrap();
    }
    // A share is 100 words each (300 shared by three; the untitled document
    // at the top counts as a fourth bin, so 75): Arrival's is full.
    let (bins, total, target) = harness.state().bins();
    assert_eq!((bins.len(), total, target), (4, 160, Some(300)));
    let done = harness.state().stats.bins_done.clone();
    assert_eq!(done.len(), 1, "{done:?}");
    // The top bar is the open document's, towards its own target.
    harness.get_by_label("40 of 160 words (25%)");
}

#[test]
fn rewards_are_earned_once_and_the_highest_is_shown() {
    let dir = TempDir::new("rewards");
    let mut p = project(&dir, &"word ".repeat(120));
    p.manifest.goals.total = Some(100);
    p.save().unwrap();
    // Three days running, today included.
    let today = crate::stats::today();
    let mut stats = crate::stats::Stats::default();
    for back in 0..3 {
        stats.days.insert(crate::stats::key(today - chrono::Duration::days(back)), 50);
    }
    stats.save(&dir.0).unwrap();
    let mut harness = harness(p);
    harness.run_steps(20);
    if let Ok(dir) = std::env::var("SHOT_DIR") {
        harness.render().unwrap().save(format!("{dir}/rewards-finale.png")).unwrap();
    }
    // The manuscript's past its target: the party's shown, and every rung
    // passed is recorded (the streak's too), once.
    harness.get_by_label("The target, reached");
    let keys: Vec<String> = harness.state().stats.rewards.iter().map(|e| e.key.clone()).collect();
    assert_eq!(keys, ["manuscript-25", "manuscript-50", "manuscript-75", "manuscript-100", "streak-3"]);
}

#[test]
fn the_elevator_rides_up_and_away_when_a_project_opens() {
    let dir = TempDir::new("elevator");
    let mut harness = harness(project(&dir, "Rain on the bay."));
    harness.state_mut().close_project();
    harness.state_mut().settings.elevator = true;
    harness.run_steps(3);
    harness.state_mut().open_project_anyway(&dir.0);
    // (Nothing here depends on how fast the test's clock runs: slower
    // machines take fewer frames to finish the ride. And where the system
    // asks for less motion, as GitHub's Windows and Mac machines do, there's
    // no ride at all.)
    assert_eq!(harness.state().elevator.is_some(), sloth_core::motion::animate(), "a ride starts, unless motion's reduced");
    harness.run_steps(2);
    // Underneath, the project's already there and usable.
    assert_eq!(current_text(&mut harness).as_deref(), Some("Rain on the bay."));
    harness.run_steps(120);
    assert!(harness.state().elevator.is_none(), "and ends");
}

#[test]
fn the_elevator_door_comes_down_before_the_project_opens() {
    let dir = TempDir::new("elevator-down");
    let mut harness = harness(project(&dir, "Rain on the bay."));
    harness.state_mut().close_project();
    harness.state_mut().settings.elevator = true;
    harness.run_steps(3);
    let ctx = harness.ctx.clone();
    harness.state_mut().act_on(&ctx, Some((dir.0.clone(), super::projects_ui::TileChoice::Open)));
    if !sloth_core::motion::animate() {
        // Less motion asked for (GitHub's Windows and Mac machines): straight there.
        assert!(harness.state().project.is_some());
        return;
    }
    // The door's coming down over the start screen: nothing's opened yet.
    assert!(harness.state().project.is_none());
    // A second click while it's coming down doesn't open anything else.
    harness.state_mut().act_on(&ctx, Some((dir.0.clone(), super::projects_ui::TileChoice::Open)));
    assert!(harness.state().project.is_none());
    for _ in 0..200 {
        harness.run_steps(1);
        if harness.state().project.is_some() {
            break;
        }
    }
    // Shut: the project opened behind it, and the door rises on it.
    assert_eq!(current_text(&mut harness).as_deref(), Some("Rain on the bay."));
    assert!(harness.state().elevator.is_some());
    harness.run_steps(200);
    assert!(harness.state().elevator.is_none(), "and ends");
}

#[test]
fn a_synced_folders_conflict_copy_is_noticed_and_brought_in() {
    let dir = TempDir::new("strays");
    let p = project(&dir, "Mara was late.");
    // Dropbox's copy, made while the PC had it open too.
    fs::write(dir.0.join("manuscript/untitled (Writing PC's conflicted copy 2026-11-25).md"), "Mara was early.").unwrap();
    let mut harness = harness(p);
    harness.state_mut().check_strays();
    harness.run_steps(3);
    if let Ok(dir) = std::env::var("SHOT_DIR") {
        harness.render().unwrap().save(format!("{dir}/strays.png")).unwrap();
    }
    harness.get_by_label_contains("a copy of \u{201c}Untitled\u{201d} from Writing PC");
    harness.get_by_label("Bring Them In").click();
    harness.run_steps(3);
    let titles: Vec<String> = harness.state().project.as_ref().unwrap().manifest.binder[0].children.iter().map(|n| n.title.clone()).collect();
    assert_eq!(titles, ["Untitled", "Untitled (copy from Writing PC)"]);
    assert_eq!(current_text(&mut harness).as_deref(), Some("Mara was early."), "the copy's opened, to compare");
    assert!(harness.query_by_label("Bring Them In").is_none(), "and the bar's gone");
}

#[test]
fn renaming_the_project_renames_its_folder_too() {
    let dir = TempDir::new("rename-project");
    let old_root = dir.0.join("Working Title");
    let p = Project::create(&old_root, "Working Title").unwrap();
    fs::write(old_root.join("manuscript/untitled.md"), "words").unwrap();
    let mut harness = harness(p);
    harness.state_mut().current().unwrap().doc.text = "words, unsaved".into();

    // The title in the toolbar opens the window.
    harness.get_by_label("Working Title").click();
    harness.run_steps(3);
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    harness.event(egui::Event::Text("The Long Winter".into()));
    harness.run_steps(1);
    harness.get_by_label("Rename").click();
    harness.run_steps(3);

    let new_root = dir.0.join("The Long Winter");
    assert!(!old_root.exists());
    let app = harness.state_mut();
    assert_eq!(app.project.as_ref().unwrap().title(), "The Long Winter");
    assert_eq!(app.project.as_ref().unwrap().root, new_root);
    assert_eq!(app.recent, std::slice::from_ref(&new_root));
    // Unsaved words were saved before the move, and editing carries on.
    assert_eq!(app.current().unwrap().doc.text, "words, unsaved");
    assert_eq!(fs::read_to_string(new_root.join("manuscript/untitled.md")).unwrap(), "words, unsaved");
}

#[test]
fn a_projects_icon_is_chosen_from_its_tile_or_its_title() {
    let dir = TempDir::new("kind-tile");
    let p = Project::create(&dir.0.join("Snow"), "Snow").unwrap();
    let mut harness = harness(p);

    // In the project: click its title, pick an icon.
    harness.get_by_label("Snow").click();
    harness.run_steps(3);
    harness.get_by_label_contains("Short Fiction").click();
    harness.run_steps(2);
    assert_eq!(harness.state_mut().project.as_ref().unwrap().kind(), crate::project::Kind::ShortFiction);
    harness.get_by_label("Cancel").click();
    harness.run_steps(2);

    // On the start screen: the tile shows it; right-click to change it.
    harness.state_mut().close_project();
    harness.run_steps(3);
    harness.get_by_label_contains("Snow, Short Fiction").click_secondary();
    harness.run_steps(2);
    harness.get_by_label("Icon").hover();
    harness.run_steps(2);
    harness.get_by_label_contains("Podcast Script").click();
    harness.run_steps(3);
    harness.get_by_label_contains("Snow, Podcast Script");
    let reopened = Project::open(&dir.0.join("Snow")).unwrap();
    assert_eq!(reopened.kind(), crate::project::Kind::Podcast);
}

#[test]
fn a_profile_lists_where_it_is_referenced() {
    let dir = TempDir::new("references");
    let essay = "## On images\nThe gaze [[Ways of Seeing|p. 47]] is learned.\n\n## On ads\nNothing here.";
    let mut p = project(&dir, essay);
    let sources = crate::project::profile_presets().into_iter().map(|(k, _)| k).find(|k| k.id == "sources").unwrap();
    p.add_profile_folder(sources).unwrap();
    let berger = p.add_document(&Place::Into("sources".into()), "Ways of Seeing").unwrap();
    fs::write(p.file_path(&berger).unwrap(), "John Berger, 1972.").unwrap();
    let doc = p.documents()[0].id.clone();
    let mut harness = harness(p);

    harness.state_mut().select(berger);
    harness.run_steps(3);
    harness.get_by_label("Referenced in");
    harness.get_by_label("The gaze is learned.");
    harness.get_by_label("On images \u{b7} p. 47").click();
    harness.run_steps(3);

    // The essay opens with the reference selected.
    assert_eq!(harness.state().selected.as_deref(), Some(doc.as_str()));
    let tab = harness.state_mut().current().unwrap().id;
    let start = essay.find("[[").unwrap();
    let end = essay.find("]]").unwrap() + 2;
    assert_eq!(sloth_core::editor::selection(&harness.ctx, tab), Some(start..end));
    // References aren't words.
    let without = essay.replace(" [[Ways of Seeing|p. 47]]", "");
    assert_eq!(crate::app::inspector::count_words(essay), crate::app::inspector::count_words(&without));
}

/// A project whose one document says `text`, with a Sources folder holding
/// "Ways of Seeing" and a Concepts folder: the document is selected, and
/// typing goes at its end.
fn essay_with_sources(dir: &TempDir, text: &str) -> (Harness<'static, WriterApp>, String, String) {
    let mut p = project(dir, text);
    for id in ["sources", "concepts"] {
        let kind = crate::project::profile_presets().into_iter().map(|(k, _)| k).find(|k| k.id == id).unwrap();
        p.add_profile_folder(kind).unwrap();
    }
    let berger = p.add_document(&Place::Into("sources".into()), "Ways of Seeing").unwrap();
    let doc = p.documents()[0].id.clone();
    let mut harness = harness(p);
    harness.state_mut().select(doc.clone());
    harness.run_steps(2);
    harness.get_by_label("Document text").click();
    harness.run_steps(2);
    let tab = harness.state_mut().current().unwrap().id;
    let end = text.chars().count();
    sloth_core::editor::set_selection(&harness.ctx.clone(), tab, end..end);
    harness.run_steps(1);
    (harness, doc, berger)
}

#[test]
fn typing_double_brackets_suggests_profiles() {
    let dir = TempDir::new("suggest-ui");
    let (mut harness, ..) = essay_with_sources(&dir, "The gaze ");
    harness.event(egui::Event::Text("[[way".into()));
    harness.run_steps(3);
    harness.get_by_label("Ways of Seeing   Source");
    harness.key_press(egui::Key::Enter);
    harness.run_steps(3);
    assert_eq!(current_text(&mut harness).as_deref(), Some("The gaze [[Ways of Seeing]]"));
    assert!(harness.state().suggesting.is_none());
    // Typing on carries on after the reference.
    harness.event(egui::Event::Text(" applies.".into()));
    harness.run_steps(2);
    assert_eq!(current_text(&mut harness).as_deref(), Some("The gaze [[Ways of Seeing]] applies."));
}

#[test]
fn a_new_profile_can_be_made_from_a_reference() {
    let dir = TempDir::new("suggest-new");
    let (mut harness, ..) = essay_with_sources(&dir, "It sells ");
    harness.event(egui::Event::Text("[[envy".into()));
    harness.run_steps(3);
    harness.get_by_label_contains("New Concept").click();
    harness.run_steps(3);
    assert_eq!(current_text(&mut harness).as_deref(), Some("It sells [[envy]]"));
    let app = harness.state();
    let project = app.project.as_ref().unwrap();
    let envy = project.profile_items("concepts");
    assert_eq!(envy.iter().map(|n| n.title.as_str()).collect::<Vec<_>>(), ["envy"]);
    // Esc puts the suggestions away.
    harness.event(egui::Event::Text(" [[w".into()));
    harness.run_steps(3);
    assert!(harness.state().suggesting.is_some());
    harness.key_press(egui::Key::Escape);
    harness.run_steps(2);
    assert!(harness.state().suggesting.is_none());
}

#[test]
fn renaming_a_profile_renames_references_to_it() {
    let dir = TempDir::new("rename-refs");
    let (mut harness, doc, berger) = essay_with_sources(&dir, "The gaze [[Ways of Seeing|p. 8]].");
    // In This Scene suggests it, from the text.
    harness.get_by_label("Ways of Seeing");
    harness.get_by_label("+");
    harness.state_mut().apply(BinderAction::FinishRename { id: berger, title: "Berger 1972".into() });
    harness.run_steps(2);
    let app = harness.state_mut();
    assert_eq!(app.tab_of(&doc).unwrap().doc.text, "The gaze [[Berger 1972|p. 8]].");
}

#[test]
fn a_folder_with_another_name_keeps_it() {
    let dir = TempDir::new("rename-title-only");
    let p = Project::create(&dir.0.join("my-novel"), "Working Title").unwrap();
    let mut harness = harness(p);
    harness.state_mut().start_renaming_project();
    harness.run_steps(2);
    // The folder isn't named after the title, so it's left alone by default.
    harness.get_by_label("Rename").click();
    harness.run_steps(2);
    harness.state_mut().rename_project("Snowbound", false);
    assert!(dir.0.join("my-novel/project.ron").is_file());
    assert_eq!(harness.state().project.as_ref().unwrap().title(), "Snowbound");
}

// ----- characters ------------------------------------------------------------------

#[test]
fn a_character_is_a_profile_with_characteristics() {
    let dir = TempDir::new("character");
    let mut p = project(&dir, "");
    let mara = p.add_document(&Place::Into("characters".into()), "Mara").unwrap();
    fs::write(p.file_path(&mara).unwrap(), "Eldest daughter.\n").unwrap();
    let mut harness = harness(p);
    harness.get_by_label(&format!("{} Mara", crate::icons::PERSON)).click();
    harness.run_steps(3);

    // The form shows the name and the description from the file.
    harness.get_all_by_value("Mara").next().unwrap();
    harness.get_all_by_value("Eldest daughter.").next().unwrap();

    // + Characteristic adds a section from the project's list.
    harness.get_by_label("+ Characteristic").click();
    harness.run_steps(2);
    harness.get_by_label("Motivations").click();
    harness.run_steps(2);
    assert_eq!(current_text(&mut harness).as_deref(), Some("Eldest daughter.\n\n## Motivations\n\n\n"));
    // Already there, so it isn't offered again.
    harness.get_by_label("+ Characteristic").click();
    harness.run_steps(2);
    assert!(harness.query_by_label("Motivations").is_none() || harness.get_all_by_label("Motivations").count() == 1);

    // Saved like any document.
    harness.state_mut().save_all();
    assert!(fs::read_to_string(dir.0.join("characters/mara.md")).unwrap().contains("## Motivations"));
}

#[test]
fn renaming_a_characteristic_renames_it_in_every_profile() {
    let dir = TempDir::new("characteristic-rename");
    let mut p = project(&dir, "");
    let a = p.add_document(&Place::Into("characters".into()), "Mara").unwrap();
    let b = p.add_document(&Place::Into("characters".into()), "Jonah").unwrap();
    fs::write(p.file_path(&a).unwrap(), "## Motivations\n\nTo leave.\n").unwrap();
    fs::write(p.file_path(&b).unwrap(), "## Motivations\n\nTo stay.\n").unwrap();
    let mut harness = harness(p);
    harness.state_mut().select(a.clone()); // one open, one not

    harness.state_mut().rename_section("characters", "Motivations", "Wants");
    let app = harness.state_mut();
    assert!(app.project.as_ref().unwrap().profile_kind("characters").unwrap().sections.contains(&"Wants".to_owned()));
    assert_eq!(app.current().unwrap().doc.text, "## Wants\n\nTo leave.\n");
    assert_eq!(fs::read_to_string(dir.0.join("characters/jonah.md")).unwrap(), "## Wants\n\nTo stay.\n");
}

#[test]
fn in_this_scene_suggests_whoever_the_text_names() {
    use crate::project::CHARACTERS;
    let dir = TempDir::new("named");
    let mut p = project(&dir, "Mara met Tom at the quay.");
    let scene = p.manifest.binder[0].children[0].id.clone();
    let mara = p.add_document(&Place::Into(CHARACTERS.into()), "Mara").unwrap();
    let tom = p.add_document(&Place::Into(CHARACTERS.into()), "Tom").unwrap();
    p.add_document(&Place::Into(CHARACTERS.into()), "Ann").unwrap();
    let mut harness = harness(p);
    harness.state_mut().show_inspector = true;
    harness.state_mut().select(scene.clone());
    harness.run_steps(3);
    let meta = |h: &Harness<'static, WriterApp>| h.state().project.as_ref().unwrap().node(&scene).unwrap().meta.clone();

    // Mara and Tom are named, so suggested (with Add All Named); Ann isn't.
    harness.get_by_label("Add All Named");
    let suggested = |h: &Harness<'static, WriterApp>| h.query_all_by_label("+").count();
    assert_eq!(suggested(&harness), 2);

    // + puts Tom in the scene.
    harness.get_all_by_label("+").nth(1).unwrap().click();
    harness.run_steps(2);
    assert_eq!(meta(&harness).links.get(CHARACTERS).cloned().unwrap_or_default(), std::slice::from_ref(&tom));
    assert_eq!(suggested(&harness), 1);

    // \u{d7} on Mara's suggestion: not suggested here again, and kept.
    harness.get_all_by_label("\u{d7}").last().unwrap().click();
    harness.run_steps(2);
    assert_eq!(meta(&harness).dismissed, std::slice::from_ref(&mara));
    assert_eq!(suggested(&harness), 0);

    // Putting her in by hand forgets that.
    harness.get_by_label("+ Character").click();
    harness.run_steps(2);
    harness.get_all_by_label("Mara").last().unwrap().click();
    harness.run_steps(2);
    assert!(meta(&harness).dismissed.is_empty());
    assert_eq!(meta(&harness).links.get(CHARACTERS).map(Vec::len), Some(2));
}

#[test]
fn scenes_list_their_characters_and_characters_their_scenes() {
    let dir = TempDir::new("appearances");
    let mut p = project(&dir, "scene text");
    let scene = p.manifest.binder[0].children[0].id.clone();
    let mara = p.add_document(&Place::Into("characters".into()), "Mara").unwrap();
    let mut harness = harness(p);

    // In the scene's inspector: + Character, then Mara.
    harness.get_by_label("+ Character").click();
    harness.run_steps(2);
    harness.get_all_by_label("Mara").last().unwrap().click();
    harness.run_steps(2);
    let linked = |h: &Harness<'static, WriterApp>| h.state().project.as_ref().unwrap().node(&scene).unwrap().meta.links.get("characters").cloned().unwrap_or_default();
    assert_eq!(linked(&harness), std::slice::from_ref(&mara));

    // Mara's profile lists the scene; clicking it opens the scene.
    harness.state_mut().select(mara.clone());
    harness.run_steps(3);
    harness.get_by_label_contains("Appears in");
    harness.get_all_by_label("Untitled").last().unwrap().click();
    harness.run_steps(3);
    assert_eq!(harness.state().selected.as_deref(), Some(scene.as_str()));

    // Her pill: the name opens her in the split, the \u{d7} takes her out.
    harness.get_all_by_label("Mara").last().unwrap().click();
    harness.run_steps(2);
    assert_eq!(harness.state().split.as_deref(), Some(mara.as_str()));
    assert!(!linked(&harness).is_empty());
    harness.state_mut().split_open = false;
    harness.run_steps(2);
    harness.get_by_label("\u{d7}").click();
    harness.run_steps(2);
    assert!(linked(&harness).is_empty());
}

// ----- settings ----------------------------------------------------------------------

#[test]
fn settings_change_the_editor_and_are_remembered() {
    let dir = TempDir::new("settings");
    let mut harness = harness(project(&dir, "text"));
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Comma);
    harness.run_steps(6);
    assert!(harness.state().settings_open);
    harness.get_by_label("Restore Defaults");

    // Smart dashes off: the editor follows straight away.
    harness.get_by_label_contains("make an em dash").click();
    harness.run_steps(2);
    assert!(!harness.state().settings.smart_dashes);
    assert!(!harness.state().editor.smart_dashes);

    // Full width.
    harness.get_by_label("Keep lines to a comfortable length").click();
    harness.run_steps(2);
    assert_eq!(harness.state().editor.max_text_width, None);

    // Restore Defaults puts them back.
    harness.get_by_label("Restore Defaults").click();
    harness.run_steps(2);
    // (All but who you are and this computer's name for syncing.)
    let device_id = harness.state().settings.device_id.clone();
    assert_eq!(harness.state().settings, crate::app::settings_ui::WriterSettings { device_id, ..Default::default() });
    assert!(harness.state().editor.smart_dashes);
}

#[test]
fn project_settings_are_kept_in_the_project() {
    let dir = TempDir::new("project-settings");
    let mut harness = harness(project(&dir, ""));
    harness.key_press_modifiers(sloth_core::keys::OPT_CMD, egui::Key::Comma);
    harness.run_steps(6);
    assert!(harness.state().project_settings_open);
    assert!(!harness.state().settings_open, "\u{2325}\u{2318}, isn't taken as App Settings");
    if let Ok(dir) = std::env::var("SHOT_DIR") {
        harness.render().unwrap().save(format!("{dir}/project-settings.png")).unwrap();
    }

    harness.get_by_label("New documents and folders go at the top of their folder").click();
    harness.run_steps(3);
    assert!(Project::open(&dir.0).unwrap().new_at_top());

    // The lists keep their own editors, opened from here (scrolled to).
    harness.get_all_by_label("Edit\u{2026}").nth(1).unwrap().scroll_to_me();
    harness.run_steps(3);
    harness.get_all_by_label("Edit\u{2026}").nth(1).unwrap().click();
    harness.run_steps(3);
    assert!(harness.state().editing_labels);
    harness.get_by_label("Rename\u{2026}").scroll_to_me();
    harness.run_steps(3);
    harness.get_by_label("Rename\u{2026}").click();
    harness.run_steps(3);
    assert!(harness.state().renaming_project.is_some());
}

#[test]
fn settings_open_from_the_start_screen() {
    let dir = TempDir::new("settings-start");
    let mut harness = harness(project(&dir, ""));
    harness.state_mut().close_project();
    harness.run_steps(2);
    harness.get_by_label("Settings\u{2026}").click();
    harness.run_steps(6);
    harness.get_by_label("Restore Defaults");
}

#[test]
fn spaces_typed_in_a_profile_are_kept() {
    let dir = TempDir::new("character-spaces");
    let mut p = project(&dir, "");
    let mara = p.add_document(&Place::Into("characters".into()), "Mara").unwrap();
    fs::write(p.file_path(&mara).unwrap(), "Eldest\n\n## Voice\n\nDry\n").unwrap();
    let mut harness = harness(p);
    harness.get_by_label(&format!("{} Mara", crate::icons::PERSON)).click();
    harness.run_steps(3);

    // Click at the end of the description and type a word, its space, and
    // the next word, each in its own frame, as a person types.
    let field = harness.get_all_by_value("Eldest").next().unwrap().rect();
    harness.event(egui::Event::PointerMoved(field.right_center()));
    harness.run_steps(1);
    for pressed in [true, false] {
        harness.event(egui::Event::PointerButton {
            pos: field.right_center() - egui::vec2(4.0, 0.0),
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
        harness.run_steps(1);
    }
    for typed in [" ", "daughter", ".", " ", "Left", " ", "first."] {
        harness.event(egui::Event::Text(typed.into()));
        harness.run_steps(1);
    }
    assert_eq!(
        current_text(&mut harness).as_deref(),
        Some("Eldest daughter. Left first.\n\n## Voice\n\nDry\n")
    );
}

// ----- syncing with the web helper ---------------------------------------------------

use crate::sync::{Action, Outcome, SyncState};

/// Hand the app a finished sync, as the background thread would.
fn finish(harness: &mut Harness<'static, WriterApp>, actions: Vec<Action>) {
    let root = harness.state().project.as_ref().unwrap().root.clone();
    let outcome = Outcome { actions, ..Outcome::default() };
    harness.state_mut().finish_sync(&root, Ok(outcome), 0.0);
    harness.run_steps(2);
}

#[test]
fn ipad_edits_come_into_open_and_closed_scenes() {
    let dir = TempDir::new("sync-in");
    let mut p = project(&dir, "Mac words");
    let other = p.add_document(&Place::Into("manuscript".into()), "Other").unwrap();
    fs::write(dir.0.join("manuscript/other.md"), "closed words").unwrap();
    let mut harness = harness(p);
    let open = harness.state().selected.clone().unwrap();

    finish(&mut harness, vec![
        Action::Replace { id: open.clone(), was: "Mac words".into(), text: "web words".into() },
        Action::Replace { id: other.clone(), was: "closed words".into(), text: "closed, from the web".into() },
    ]);
    assert_eq!(current_text(&mut harness).as_deref(), Some("web words"));
    assert_eq!(fs::read_to_string(dir.0.join("manuscript/untitled.md")).unwrap(), "web words", "saved straight away");
    assert_eq!(fs::read_to_string(dir.0.join("manuscript/other.md")).unwrap(), "closed, from the web");
}

#[test]
fn typing_during_a_sync_keeps_the_macs_words() {
    let dir = TempDir::new("sync-typing");
    let mut harness = harness(project(&dir, "Mac words"));
    let open = harness.state().selected.clone().unwrap();
    // Typed after the sync read the scene.
    harness.state_mut().current().unwrap().doc.text = "Mac words, and more".into();

    finish(&mut harness, vec![Action::Replace { id: open.clone(), was: "Mac words".into(), text: "web words".into() }]);
    assert_eq!(current_text(&mut harness).as_deref(), Some("Mac words, and more"));
    let kept = crate::snapshots::list(&dir.0, &open);
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].text().unwrap(), "web words");
}

#[test]
fn clashes_are_snapshotted_and_reported() {
    let dir = TempDir::new("sync-clash");
    let mut harness = harness(project(&dir, "Mac words"));
    let open = harness.state().selected.clone().unwrap();
    finish(&mut harness, vec![Action::Snapshot { id: open.clone(), text: "web words".into(), name: "from the web (both changed)".into() }]);
    assert_eq!(crate::snapshots::list(&dir.0, &open)[0].name, "from the web (both changed)");
    let status = harness.state().status.clone().unwrap().0;
    assert!(status.contains("\u{201c}Untitled\u{201d} changed on both"), "{status}");
}

#[test]
fn scenes_written_on_the_ipad_land_in_the_manuscript() {
    let dir = TempDir::new("sync-new");
    let mut harness = harness(project(&dir, ""));
    finish(&mut harness, vec![Action::NewScene { inbox_id: 7, title: "On the train".into(), text: "An idea.".into() }]);

    harness.get_by_label(&format!("{} On the train", crate::icons::DOCUMENT));
    let app = harness.state();
    let project = app.project.as_ref().unwrap();
    let node = project.manifest.binder[0].children.iter().find(|n| n.title == "On the train").unwrap();
    assert!(node.meta.on_ipad, "it stays on the web");
    assert_eq!(fs::read_to_string(project.file_path(&node.id).unwrap()).unwrap(), "An idea.");
    assert!(SyncState::load(&dir.0, &harness.state().settings.device_id).imported.contains(&7), "recorded, to be collected next time");
}

#[test]
fn slow_pages_from_the_web_go_under_their_day_while_the_journal_is_open() {
    let dir = TempDir::new("sync-slow");
    let mut harness = harness(project(&dir, ""));
    harness.state_mut().settings.slow_pages_root = Some(dir.0.to_string_lossy().into_owned());
    let day = chrono::NaiveDate::from_ymd_opt(2026, 12, 25).unwrap();
    finish(&mut harness, vec![Action::NewScene { inbox_id: 9, title: "Slow Pages 2026-12-25".into(), text: "Snow in Camrose.".into() }]);

    let app = harness.state();
    let project = app.project.as_ref().unwrap();
    let month = crate::slow_pages::find_month(project, day).expect("the month's document, made");
    let text = fs::read_to_string(project.file_path(&month).unwrap()).unwrap();
    assert_eq!(crate::slow_pages::day_words(&text, day), 3, "{text}");
    assert!(!project.manifest.binder[0].children.iter().any(|n| n.title.starts_with("Slow Pages")), "not a document of its own");
    assert_eq!(app.stats.written(day), 3, "counted on its own day");
    assert!(SyncState::load(&dir.0, &app.settings.device_id).imported.contains(&9));
}

#[test]
fn notes_written_on_the_ipad_come_in_and_both_sides_are_kept_in_a_clash() {
    let dir = TempDir::new("sync-notes");
    let mut harness = harness(project(&dir, "Words."));
    let id = harness.state().selected.clone().unwrap();
    let notes = |h: &Harness<'static, WriterApp>| h.state().project.as_ref().unwrap().node(&id).unwrap().meta.notes.clone();
    let notes_id = crate::sync::notes_id(&id);

    // Changed only on the web: taken as they are.
    finish(&mut harness, vec![Action::Replace { id: notes_id.clone(), was: String::new(), text: "Check the ferry times.".into() }]);
    assert_eq!(notes(&harness), "Check the ferry times.");
    assert!(harness.state().manifest_dirty);
    assert!(!dir.0.join("snapshots").exists() || fs::read_dir(dir.0.join("snapshots")).unwrap().count() == 0, "no snapshot for notes");

    // Changed on both: the Mac's, then the web editor's.
    finish(&mut harness, vec![Action::Snapshot { id: notes_id, text: "Rain, not snow?".into(), name: "x".into() }]);
    assert_eq!(notes(&harness), "Check the ferry times.\n\nFrom the web:\nRain, not snow?");
}

#[test]
fn the_inspector_marks_scenes_for_the_ipad() {
    let dir = TempDir::new("sync-mark");
    let mut harness = harness(project(&dir, ""));
    let id = harness.state().selected.clone().unwrap();
    harness.get_by_label("Available on the web").click();
    harness.run_steps(2);
    assert!(harness.state().project.as_ref().unwrap().on_ipad(&id));
    // Without a helper set up, nothing tries to sync, and it says so.
    assert!(!harness.state().sync_ready());
    harness.get_by_label_contains("Set up the web helper");
}

/// The whole app against the real helper (run by helper/tests/run.sh, which
/// sets HELPER_URL and HELPER_TOKEN).
#[test]
#[ignore]
fn app_syncs_with_the_real_helper() {
    let dir = TempDir::new("sync-real");
    let mut harness = harness(project(&dir, "Written on the Mac."));
    let id = harness.state().selected.clone().unwrap();
    {
        let app = harness.state_mut();
        app.settings.helper_url = std::env::var("HELPER_URL").unwrap();
        app.helper_token = std::env::var("HELPER_TOKEN").unwrap();
        let project = app.project.as_mut().unwrap();
        project.set_meta(&id, crate::project::Meta { on_ipad: true, notes: "Check the dates.".into(), ..Default::default() });
    }
    // Run frames until the background sync has come back.
    for _ in 0..600 {
        harness.run_steps(1);
        if harness.state().last_sync.is_some() && !harness.state().sync_running() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(harness.state().sync_message.starts_with("Synced"), "{}", harness.state().sync_message);
    let state = SyncState::load(&dir.0, &harness.state().settings.device_id);
    assert_eq!(state.scenes[&id].text, "Written on the Mac.");
    assert_eq!(state.scenes[&crate::sync::notes_id(&id)].text, "Check the dates.", "its notes go too");
    assert!(harness.state().project.as_ref().unwrap().manifest.sync_id.is_some());
}

// ----- profile folders -------------------------------------------------------------

#[test]
fn a_locations_folder_works_like_characters() {
    let dir = TempDir::new("locations");
    let mut harness = harness(project(&dir, "scene text"));
    let scene = harness.state().selected.clone().unwrap();

    // Right-click a top-level folder: New Profile Folder → Locations.
    harness.get_by_label(&format!("{} Notes", crate::icons::LIBRARY)).click_secondary();
    harness.run_steps(2);
    harness.get_by_label("New Profile Folder").hover();
    harness.run_steps(2);
    harness.get_by_label("Locations").click();
    harness.run_steps(3);
    harness.get_by_label(&format!("{} Locations", crate::icons::PROFILES));
    assert!(dir.0.join("locations").is_dir());

    // A location, with its form and its own sections.
    let harbour = harness
        .state_mut()
        .project
        .as_mut()
        .unwrap()
        .add_document(&Place::Into("locations".into()), "The Harbour")
        .unwrap();
    harness.state_mut().select(harbour.clone());
    harness.run_steps(3);
    harness.get_by_label("Location");
    harness.get_by_label("+ Section").click();
    harness.run_steps(2);
    harness.get_by_label("Sights and sounds").click();
    harness.run_steps(2);
    assert!(current_text(&mut harness).unwrap().contains("## Sights and sounds"));

    // The scene's inspector links it: + Location.
    harness.state_mut().select(scene.clone());
    harness.run_steps(3);
    harness.get_by_label("+ Location").click();
    harness.run_steps(2);
    harness.get_all_by_label("The Harbour").last().unwrap().click();
    harness.run_steps(2);
    let links = harness.state().project.as_ref().unwrap().node(&scene).unwrap().meta.links.clone();
    assert_eq!(links["locations"], [harbour]);
}

// ----- split view --------------------------------------------------------------------

/// Click at a point (press and release in their own frames).
fn click_at(harness: &mut Harness<'static, WriterApp>, pos: egui::Pos2) {
    harness.event(egui::Event::PointerMoved(pos));
    harness.run_steps(1);
    for pressed in [true, false] {
        harness.event(egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE });
        harness.run_steps(1);
    }
}

#[test]
fn option_click_opens_beside_the_main_editor() {
    let dir = TempDir::new("split");
    let mut p = project(&dir, "main scene");
    let other = p.add_document(&Place::Into("notes".into()), "Research note").unwrap();
    fs::write(p.file_path(&other).unwrap(), "a note").unwrap();
    let mut harness = harness(p);
    let main = harness.state().selected.clone();

    harness.get_by_label(&format!("{} Research note", crate::icons::DOCUMENT)).click_modifiers(egui::Modifiers::ALT);
    harness.run_steps(3);
    let app = harness.state();
    assert!(app.split_open);
    assert_eq!(app.split.as_deref(), Some(other.as_str()));
    assert_eq!(app.selected, main, "the main editor keeps its scene");
    harness.get_all_by_value("a note").next().unwrap();
    harness.get_all_by_value("main scene").next().unwrap();

    // Typing in the split pane edits that document.
    let field = harness.get_all_by_value("a note").next().unwrap().rect();
    click_at(&mut harness, field.right_center() - egui::vec2(4.0, 0.0));
    harness.event(egui::Event::Text(" and more".into()));
    harness.run_steps(2);
    harness.state_mut().save_all();
    assert_eq!(fs::read_to_string(dir.0.join("notes/research-note.md")).unwrap(), "a note and more");
    assert_eq!(fs::read_to_string(dir.0.join("manuscript/untitled.md")).unwrap(), "main scene");

    // ⌘\\ closes it.
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Backslash);
    harness.run_steps(2);
    assert!(!harness.state().split_open);
}

#[test]
fn two_profiles_side_by_side_keep_their_typing() {
    let dir = TempDir::new("split-profiles");
    let mut p = project(&dir, "");
    let mara = p.add_document(&Place::Into("characters".into()), "Mara").unwrap();
    let jonah = p.add_document(&Place::Into("characters".into()), "Jonah").unwrap();
    fs::write(p.file_path(&mara).unwrap(), "Eldest\n").unwrap();
    fs::write(p.file_path(&jonah).unwrap(), "Youngest\n").unwrap();
    let mut harness = harness(p);
    harness.state_mut().show_inspector = false;
    harness.state_mut().select(mara.clone());
    harness.state_mut().open_in_split(jonah.clone());
    harness.run_steps(3);

    // Type with spaces into the split pane's profile, word by word.
    let field = harness.get_all_by_value("Youngest").next().unwrap().rect();
    click_at(&mut harness, field.right_center() - egui::vec2(4.0, 0.0));
    for typed in [" ", "son", ",", " ", "stayed", " ", "home."] {
        harness.event(egui::Event::Text(typed.into()));
        harness.run_steps(1);
    }
    let text = |h: &mut Harness<'static, WriterApp>, id: &str| h.state_mut().tab_of(id).unwrap().doc.text.clone();
    assert_eq!(text(&mut harness, &jonah), "Youngest son, stayed home.\n");
    assert_eq!(text(&mut harness, &mara), "Eldest\n");
}

#[test]
fn the_split_pane_picks_from_its_menu_and_wont_double_up() {
    let dir = TempDir::new("split-menu");
    let mut p = project(&dir, "main");
    p.add_document(&Place::Into("notes".into()), "Note").unwrap();
    let mut harness = harness(p);
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Backslash);
    harness.run_steps(3);
    harness.get_by_label_contains("Choose what to show here");

    harness.get_by_label("Show\u{2026}").click();
    harness.run_steps(2);
    harness.get_all_by_label("Untitled").last().unwrap().click();
    harness.run_steps(2);
    // The scene that's already in the main editor.
    harness.get_by_label("This is open in the main editor.");
}

#[test]
fn compile_presets_in_the_window() {
    let dir = TempDir::new("compile-presets");
    let mut harness = harness(project(&dir, "words"));
    harness.state_mut().compile_open = true;
    harness.run_steps(6);
    if let Ok(dir) = std::env::var("SHOT_DIR") {
        harness.render().unwrap().save(format!("{dir}/compile.png")).unwrap();
    }

    // E-book, saved as "Beta readers".
    harness.get_by_label("E-book (.epub)").click();
    harness.run_steps(2);
    harness.get_by_label("Save as Preset\u{2026}").click();
    harness.run_steps(2);
    harness.event(egui::Event::Text("Beta readers".into()));
    harness.run_steps(1);
    harness.get_by_label("Save").click();
    harness.run_steps(2);
    let compile = |h: &Harness<'static, WriterApp>| h.state().project.as_ref().unwrap().manifest.compile.clone();
    assert_eq!(compile(&harness).presets.len(), 1);
    assert_eq!(compile(&harness).presets[0].format, crate::compile::Format::Epub);

    // Back to Word: the preset no longer matches ("Custom"); picking it restores.
    harness.get_by_label("Word manuscript (.docx)").click();
    harness.run_steps(2);
    harness.get_all_by_value("Custom").next().unwrap().click();
    harness.run_steps(2);
    harness.get_by_label("Beta readers").click();
    harness.run_steps(2);
    assert_eq!(compile(&harness).format, crate::compile::Format::Epub);
    assert!(harness.state().manifest_dirty, "kept with the project");
}

// ----- about and help ----------------------------------------------------------

#[test]
fn help_shows_the_shortcuts_the_release_notes_and_the_version() {
    let dir = TempDir::new("help");
    let mut harness = harness(project(&dir, ""));
    // In the toolbar's More… menu.
    harness.get_by_label("More\u{2026}").click();
    harness.run_steps(2);
    harness.get_by_label(&sloth_core::keys::shown("Help \u{2318}?")).click();
    harness.run_steps(2);
    // The Guide first, at the page for what's showing.
    assert_eq!(harness.state().help, Some(super::about_ui::HelpPage::Guide));
    harness.get_by_label("Keyboard Shortcuts").click();
    harness.run_steps(2);
    harness.get_by_label("Find in Project");
    harness.get_by_label("Release Notes").click();
    harness.run_steps(2);
    harness.get_by_label("1.12.1");
    harness.get_by_label("About").click();
    harness.run_steps(2);
    harness.get_by_label(&format!("Version {}", env!("CARGO_PKG_VERSION")));
    
}

// ----- writing statistics ------------------------------------------------------

/// Today's words as the log has them.
fn logged_today(dir: &TempDir) -> i64 {
    let stats = crate::stats::Stats::load(&dir.0);
    stats.days.get(&crate::stats::key(crate::stats::today())).copied().unwrap_or(0)
}

#[test]
fn words_written_in_the_manuscript_count_towards_today() {
    let dir = TempDir::new("stats");
    let mut p = project(&dir, "Already here before today.");
    let notes_id = p.add_document(&Place::Into("notes".into()), "Idea").unwrap();
    let mut harness = harness(p);
    harness.run_steps(2); // the editor takes focus
    harness.get_by_label("Today: 0 words");

    // Typing shows straight away, and is logged when saved.
    harness.event(egui::Event::Text(" Then the snow came.".into()));
    harness.run_steps(2);
    harness.get_by_label("Today: 4 words");
    harness.state_mut().save_all();
    assert_eq!(logged_today(&dir), 4);

    // Notes aren't the manuscript.
    let notes = harness.state_mut().ensure_open(&notes_id).unwrap();
    harness.state_mut().docs.get_mut(notes).unwrap().doc.text = "lots of words for later on".into();
    harness.state_mut().save_all();
    assert_eq!(logged_today(&dir), 4);

    // Trashing a scene isn't writing (or unwriting) it.
    let id = harness.state().selected.clone().unwrap();
    harness.state_mut().trash(&id);
    harness.state_mut().save_all();
    harness.run_steps(2);
    assert_eq!(logged_today(&dir), 4);
    harness.get_by_label("Today: 4 words");
}

#[test]
fn goals_set_in_the_statistics_window_show_in_the_status_bar() {
    let dir = TempDir::new("goals");
    let mut harness = harness(project(&dir, "One two three."));
    harness.get_by_label("Today: 0 words").click();
    harness.run_steps(2);
    harness.get_by_label("Manuscript length");
    harness.state_mut().project.as_mut().unwrap().manifest.goals.daily = Some(1000);
    harness.run_steps(2);
    harness.get_by_label("Today: 0 / 1,000");
    harness.get_by_label("words today, of 1,000");
}

#[test]
fn reaching_the_days_goal_is_celebrated_once() {
    let dir = TempDir::new("celebrate");
    let mut harness = harness(project(&dir, "Already here."));
    harness.state_mut().project.as_mut().unwrap().manifest.goals.daily = Some(4);
    harness.run_steps(2);
    assert!(harness.state().celebration.is_none());

    harness.event(egui::Event::Text(" Then the snow came.".into()));
    harness.run_steps(2);
    assert!(harness.state().celebration.is_some(), "the goal's reached");
    harness.get_by_label("Today's goal reached");
    harness.get_by_label("4 words. Well done.");
    let today = crate::stats::key(crate::stats::today());
    assert_eq!(harness.state().stats.celebrated.as_deref(), Some(today.as_str()));

    // Not again today, even after more writing (or reopening: it's saved).
    harness.state_mut().celebration = None;
    harness.event(egui::Event::Text(" And more.".into()));
    harness.run_steps(2);
    assert!(harness.state().celebration.is_none());
    harness.state_mut().save_all();
    assert_eq!(crate::stats::Stats::load(&dir.0).celebrated.as_deref(), Some(today.as_str()));
}

#[test]
fn celebrating_can_be_turned_off() {
    let dir = TempDir::new("celebrate-off");
    let mut harness = harness(project(&dir, ""));
    harness.state_mut().settings.celebrate_goals = false;
    harness.state_mut().project.as_mut().unwrap().manifest.goals.daily = Some(1);
    harness.run_steps(2);
    harness.event(egui::Event::Text("Snow.".into()));
    harness.run_steps(2);
    assert!(harness.state().celebration.is_none());
    harness.get_by_label("Today: 1 / 1");
}

#[test]
fn statistics_show_a_year_of_days() {
    let dir = TempDir::new("calendar");
    let mut harness = harness(project(&dir, "One two three."));
    let day = |back: u64| crate::stats::today() - chrono::Days::new(back);
    for back in [1, 2, 3, 10] {
        harness.state_mut().stats.add(day(back), 300);
    }
    harness.state_mut().open_stats();
    harness.run_steps(3);
    harness.get_by_label("This year");
    harness.get_by_label("Longest run writing: 3 days");
}

// ----- spelling ----------------------------------------------------------------

#[test]
fn right_clicking_a_misspelled_word_offers_its_spelling() {
    let dir = TempDir::new("spelling");
    let mut harness = harness(project(&dir, "Teh snow came early."));
    harness.run_steps(2);
    // Right-click on the first word, at the text's top left.
    let rect = harness.get_by_label("Document text").rect();
    let pos = rect.min + egui::vec2(14.0, 12.0);
    harness.event(egui::Event::PointerMoved(pos));
    for pressed in [true, false] {
        harness.event(egui::Event::PointerButton { pos, button: egui::PointerButton::Secondary, pressed, modifiers: egui::Modifiers::NONE });
        harness.run_steps(1);
    }
    harness.run_steps(2);
    harness.get_by_label("Learn Spelling");
    harness.get_by_label("Ignore Spelling");
    harness.get_by_label("The").click();
    harness.run_steps(3);
    assert_eq!(current_text(&mut harness).as_deref(), Some("The snow came early."));
}

// ----- splitting, selection counts, the binder, case ------------------------------------

#[test]
fn split_at_cursor_moves_the_rest_into_a_new_document() {
    let dir = TempDir::new("split-doc");
    let mut harness = harness(project(&dir, "The ferry had gone.\n\nNext morning she walked."));
    harness.run_steps(2);
    let first = harness.state().selected.clone().unwrap();
    // A discovery note on each side of the cut, and a planning state.
    let note = |at: usize, near: &str| crate::project::Discovery { words: near.into(), at, near: near.into(), ..Default::default() };
    harness.state_mut().change_meta_for_test(&first, |m| {
        m.discoveries = vec![note(3, "The ferry had gone."), note(25, "Next morning she walked.")];
        m.planning = Some(crate::project::Planning::Flexible);
    });
    let tab = harness.state_mut().current().unwrap().id;
    let ctx = harness.ctx.clone();
    sloth_core::editor::set_selection(&ctx, tab, 19..19);
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::K);
    harness.run_steps(3);

    let app = harness.state();
    let project = app.project.as_ref().unwrap();
    let titles = manuscript_titles(&harness);
    assert_eq!(titles, ["Untitled", "Untitled (continued)"]);
    let second = harness.state().selected.clone().unwrap();
    assert_ne!(second, first, "the new one is selected");
    let read = |id: &str| fs::read_to_string(project.file_path(id).unwrap()).unwrap();
    assert_eq!(read(&first), "The ferry had gone.");
    assert_eq!(read(&second), "Next morning she walked.");
    assert!(harness.state().renaming.is_some(), "ready to name it");
    // Each note goes with its words; the planning state with both.
    let meta = |id: &str| project.node(id).unwrap().meta.clone();
    assert_eq!(meta(&first).discoveries.iter().map(|d| d.near.as_str()).collect::<Vec<_>>(), ["The ferry had gone."]);
    assert_eq!(meta(&second).discoveries.iter().map(|d| d.near.as_str()).collect::<Vec<_>>(), ["Next morning she walked."]);
    assert_eq!(meta(&second).planning, Some(crate::project::Planning::Flexible));
    // Moved, not written.
    harness.get_by_label("Today: 0 words");
}

#[test]
fn the_status_bar_counts_the_selection_too() {
    let dir = TempDir::new("selection-count");
    let mut harness = harness(project(&dir, "One two three"));
    harness.run_steps(2);
    assert!(harness.query_all_by_label("3 words").count() >= 1, "in the status bar (and the inspector)");
    let tab = harness.state_mut().current().unwrap().id;
    let ctx = harness.ctx.clone();
    sloth_core::editor::set_selection(&ctx, tab, 0..7);
    harness.run_steps(2);
    harness.get_by_label("2 of 3 words");
}

#[test]
fn the_binder_can_be_hidden() {
    let dir = TempDir::new("hide-binder");
    let mut harness = harness(project(&dir, ""));
    assert_eq!(harness.query_all_by_label(&format!("{} Manuscript", crate::icons::LIBRARY)).count(), 1);
    harness.key_press_modifiers(sloth_core::keys::OPT_CMD, egui::Key::B);
    harness.run_steps(2);
    assert_eq!(harness.query_all_by_label(&format!("{} Manuscript", crate::icons::LIBRARY)).count(), 0);
    harness.get_by_label("Binder").click();
    harness.run_steps(2);
    assert_eq!(harness.query_all_by_label(&format!("{} Manuscript", crate::icons::LIBRARY)).count(), 1);
}

#[test]
fn change_case_from_the_right_click_menu() {
    let dir = TempDir::new("case");
    let mut harness = harness(project(&dir, "the long winter"));
    harness.run_steps(2);
    let tab = harness.state_mut().current().unwrap().id;
    let ctx = harness.ctx.clone();
    sloth_core::editor::set_selection(&ctx, tab, 0..15);
    harness.get_by_label("Document text").click_secondary();
    harness.run_steps(2);
    harness.get_by_label("Change Case").hover();
    harness.run_steps(2);
    harness.get_by_label("Title Case").click();
    harness.run_steps(3);
    assert_eq!(current_text(&mut harness).as_deref(), Some("The Long Winter"));
}

#[test]
fn remove_blank_lines_from_the_right_click_menu() {
    let dir = TempDir::new("blank-lines");
    let mut harness = harness(project(&dir, "One.\n\nTwo.\n   \nThree.\n\nFour."));
    harness.run_steps(2);
    let tab = harness.state_mut().current().unwrap().id;
    let ctx = harness.ctx.clone();
    sloth_core::editor::set_selection(&ctx, tab, 0..20);
    harness.get_by_label("Document text").click_secondary();
    harness.run_steps(2);
    harness.get_by_label(&sloth_core::keys::shown("Remove Blank Lines \u{21e7}\u{2318}L")).click();
    harness.run_steps(3);
    assert_eq!(current_text(&mut harness).as_deref(), Some("One.\nTwo.\nThree.\n\nFour."));
}

#[test]
fn remove_blank_lines_has_a_shortcut() {
    let dir = TempDir::new("blank-lines-key");
    let mut harness = harness(project(&dir, "One.\n\nTwo.\n\nThree."));
    harness.run_steps(2);
    harness.get_by_label("Document text").click();
    harness.run_steps(2);
    let tab = harness.state_mut().current().unwrap().id;
    sloth_core::editor::set_selection(&harness.ctx.clone(), tab, 0..9);
    harness.key_press_modifiers(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, egui::Key::L);
    harness.run_steps(3);
    assert_eq!(current_text(&mut harness).as_deref(), Some("One.\nTwo.\n\nThree."));
}

#[test]
fn back_up_saves_first_and_remembers_the_folder() {
    let dir = TempDir::new("backup");
    let out = TempDir::new("backup-out");
    fs::create_dir_all(&out.0).unwrap();
    let mut harness = harness(project(&dir, "Saved words."));
    harness.state_mut().current().unwrap().doc.text.push_str(" Unsaved ones.");
    harness.state_mut().back_up_to(&out.0, 0.0);
    harness.run_steps(2);

    let zips: Vec<_> = fs::read_dir(&out.0).unwrap().map(|e| e.unwrap().path()).collect();
    assert_eq!(zips.len(), 1);
    assert!(zips[0].file_name().unwrap().to_string_lossy().starts_with("Book 20"));
    let mut zip = zip::ZipArchive::new(fs::File::open(&zips[0]).unwrap()).unwrap();
    let top = dir.0.file_name().unwrap().to_string_lossy().into_owned();
    let mut text = String::new();
    std::io::Read::read_to_string(&mut zip.by_name(&format!("{top}/manuscript/untitled.md")).unwrap(), &mut text).unwrap();
    assert_eq!(text, "Saved words. Unsaved ones.");
    assert_eq!(harness.state().settings.backup_folder.as_deref(), Some(out.0.to_string_lossy().as_ref()));
    assert!(harness.state().status.as_ref().is_some_and(|(m, _)| m.starts_with("Backed up to")));
}

#[test]
fn a_documents_notes_are_above_its_text() {
    let dir = TempDir::new("doc-notes");
    let mut harness = harness(project(&dir, "The ferry had gone."));
    harness.run_steps(2);
    // Folded while there are none; open it and write some.
    harness.get_by_label("Notes").click();
    harness.run_steps(2);
    let field = harness.get_all_by_value("").find(|n| n.rect().left() > 240.0 && n.rect().right() < 730.0).unwrap();
    field.focus();
    field.type_text("Check the ferry times.");
    harness.run_steps(2);
    let id = harness.state().selected.clone().unwrap();
    let project = harness.state().project.as_ref().unwrap();
    assert_eq!(project.node(&id).unwrap().meta.notes, "Check the ferry times.");
    assert!(harness.state().manifest_dirty);
    assert_eq!(current_text(&mut harness).as_deref(), Some("The ferry had gone."), "not in the text");
}

#[test]
fn the_notes_panel_is_resized_by_its_bottom_edge() {
    let dir = TempDir::new("notes-resize");
    let mut p = project(&dir, "Text.");
    let scene = p.manifest.binder[0].children[0].id.clone();
    p.set_meta(&scene, crate::project::Meta { notes: "A note.".into(), ..Default::default() });
    let mut harness = harness(p);
    harness.run_steps(3);
    let before = harness.state().settings.notes_height;
    let handle = harness.get_by_label("Drag to make the notes taller or shorter").rect().center();
    drag_points(&mut harness, handle, handle + egui::vec2(0.0, 120.0));
    let after = harness.state().settings.notes_height;
    assert!(after > before + 80.0, "{before} → {after}");
}

#[test]
fn undo_takes_back_a_formatting_edit_on_its_own() {
    let dir = TempDir::new("undo-format");
    let mut harness = harness(project(&dir, "a word here"));
    harness.run_steps(2);
    // Typed, then made bold straight away (well inside a second).
    harness.event(egui::Event::Text("!".into()));
    harness.run_steps(3);
    let tab = harness.state_mut().current().unwrap().id;
    let ctx = harness.ctx.clone();
    sloth_core::editor::set_selection(&ctx, tab, 2..6);
    harness.run_steps(2);
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::B);
    harness.run_steps(3);
    assert_eq!(current_text(&mut harness).as_deref(), Some("a **word** here!"));
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
    harness.run_steps(3);
    assert_eq!(current_text(&mut harness).as_deref(), Some("a word here!"), "the bold goes, the typing stays");
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
    harness.run_steps(3);
    assert_eq!(current_text(&mut harness).as_deref(), Some("a word here"));
    // And redo brings them back in turn.
    harness.key_press_modifiers(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, egui::Key::Z);
    harness.run_steps(3);
    assert_eq!(current_text(&mut harness).as_deref(), Some("a word here!"));
}

#[test]
fn closing_a_project_backs_it_up_automatically() {
    let dir = TempDir::new("auto-backup");
    let out = TempDir::new("auto-backup-out");
    let mut harness = harness(project(&dir, "Words."));
    {
        let app = harness.state_mut();
        app.settings.auto_backup = true;
        app.settings.auto_backup_folder = Some(out.0.to_string_lossy().into_owned());
        app.current().unwrap().doc.text.push_str(" More.");
    }
    harness.state_mut().close_project();
    let folder = crate::backup::auto_folder(&out.0, &dir.0);
    let (zip_path, _) = crate::backup::newest(&folder).expect("a backup was made");
    let mut zip = zip::ZipArchive::new(fs::File::open(zip_path).unwrap()).unwrap();
    let top = dir.0.file_name().unwrap().to_string_lossy().into_owned();
    let mut text = String::new();
    std::io::Read::read_to_string(&mut zip.by_name(&format!("{top}/manuscript/untitled.md")).unwrap(), &mut text).unwrap();
    assert_eq!(text, "Words. More.", "saved first, then backed up");
}

// ----- one copy of Writer per project ------------------------------------------------

/// Mark a project as open in another copy of Writer, on "Studio iMac".
fn opened_elsewhere(root: &std::path::Path) {
    let now = chrono::Utc::now().timestamp();
    let lock = crate::lock::Lock { owner: "another-copy".into(), host: "Studio iMac".into(), since: now, beat: now };
    fs::create_dir_all(root.join(".sloth")).unwrap();
    fs::write(root.join(".sloth").join(crate::lock::FILE_NAME), ron::to_string(&lock).unwrap()).unwrap();
}

#[test]
fn opening_a_project_open_elsewhere_asks_first() {
    let dir = TempDir::new("lock-open");
    let other = TempDir::new("lock-open-other");
    let mut harness = harness(project(&dir, "Here."));
    drop(Project::create(&other.0, "Other").unwrap());
    opened_elsewhere(&other.0);

    harness.state_mut().open_project(&other.0);
    harness.run_steps(2);
    harness.get_by_label_contains("is open on Studio iMac");
    assert_eq!(harness.state().project.as_ref().unwrap().root, dir.0, "not opened yet");
    harness.get_by_label("Open Anyway").click();
    harness.run_steps(2);
    assert_eq!(harness.state().project.as_ref().unwrap().root, other.0);
    assert_eq!(crate::lock::holder(&other.0), crate::lock::Holder::Us);
    assert_eq!(crate::lock::holder(&dir.0), crate::lock::Holder::Nobody, "the first one was let go");
}

#[test]
fn when_another_copy_takes_the_project_nothing_is_saved_over_it() {
    let dir = TempDir::new("lock-lost");
    let mut harness = harness(project(&dir, "Words."));
    let id = harness.state().selected.clone().unwrap();
    opened_elsewhere(&dir.0);
    harness.state_mut().last_lock_beat = -100.0;
    harness.run_steps(2);
    harness.get_by_label_contains("This project was opened on Studio iMac");

    // Typing here isn't saved over the other copy's file…
    harness.state_mut().current().unwrap().doc.text.push_str(" Written here.");
    harness.state_mut().last_autosave = -100.0;
    harness.run_steps(2);
    assert_eq!(fs::read_to_string(dir.0.join("manuscript/untitled.md")).unwrap(), "Words.");
    // …and closing keeps it as a snapshot instead.
    harness.get_by_label("Close It Here").click();
    harness.run_steps(2);
    let kept = crate::snapshots::list(&dir.0, &id);
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].text().unwrap(), "Words. Written here.");
    assert!(kept[0].name.contains("Studio iMac"));
    assert!(matches!(crate::lock::holder(&dir.0), crate::lock::Holder::Other(_)), "their lock is left alone");
}

// ----- importing from Scrivener ------------------------------------------------------

#[test]
fn a_scrivener_project_is_imported_and_opened() {
    let dir = TempDir::new("import-here");
    let src = TempDir::new("import-src");
    fs::create_dir_all(&src.0).unwrap();
    let scriv = crate::scrivener::tests::make_scriv(&src.0);
    let mut harness = harness(project(&dir, "Before."));
    let dest = src.0.join("The Long Winter");
    harness.state_mut().import_scrivener(&scriv, &dest, 0.0);
    harness.run_steps(3);
    assert_eq!(harness.state().project.as_ref().unwrap().root, dest);
    // The first document in the Manuscript is open: the chapter's own text.
    let selected = harness.state().selected.clone().unwrap();
    let project = harness.state().project.as_ref().unwrap();
    assert_eq!(project.node(&selected).unwrap().title, "Chapter One");
    assert_eq!(current_text(&mut harness).as_deref(), Some("Words in the chapter folder itself."));
    assert!(harness.state().status.as_ref().is_some_and(|(m, _)| m.starts_with("Imported 6 documents and 1 file")));

    // A failed import leaves nothing behind.
    let bad = src.0.join("Empty.scriv");
    fs::create_dir_all(&bad).unwrap();
    let nowhere = src.0.join("Nothing");
    harness.state_mut().import_scrivener(&bad, &nowhere, 0.0);
    assert!(harness.state().error.as_ref().is_some_and(|e| e.contains("isn't a Scrivener project")));
    assert!(!nowhere.exists());
}

#[test]
fn statuses_are_edited_from_the_status_menu() {
    let dir = TempDir::new("edit-statuses-ui");
    let mut harness = harness(project(&dir, ""));
    let id = harness.state().selected.clone().unwrap();
    // The document is "First draft".
    harness.state_mut().project.as_mut().unwrap().set_meta(&id, crate::project::Meta { status: Some(2), ..Default::default() });
    harness.run_steps(2);

    // Status menu → Edit Statuses…
    harness.get_by_value("First draft").click();
    harness.run_steps(2);
    harness.get_by_label("Edit Statuses\u{2026}").click();
    harness.run_steps(2);
    harness.get_by_label("Add Status").click();
    harness.run_steps(2);
    let statuses = || harness.state().project.as_ref().unwrap().manifest.statuses.clone();
    assert_eq!(statuses().last().map(String::as_str), Some("New status"));

    // Move "First draft" up above "Ongoing": the document is still First draft.
    harness.get_all_by_label("\u{2191}").nth(2).unwrap().click();
    harness.run_steps(2);
    let app = harness.state();
    let project = app.project.as_ref().unwrap();
    assert_eq!(project.manifest.statuses[1..3], ["First draft", "Ongoing"]);
    let status = project.node(&id).unwrap().meta.status.unwrap();
    assert_eq!(project.manifest.statuses[status], "First draft");
    assert!(app.manifest_dirty);
}

// ----- focus mode --------------------------------------------------------------------

#[test]
fn focus_mode_is_just_the_text_until_escape() {
    let dir = TempDir::new("focus-mode");
    let mut harness = harness(project(&dir, "The ferry had gone."));
    harness.run_steps(2);
    harness.key_press_modifiers(sloth_core::keys::FOCUS.modifiers, sloth_core::keys::FOCUS.logical_key);
    harness.run_steps(3);
    assert!(harness.state().focus_mode);
    assert_eq!(harness.query_all_by_label("Inspector").count(), 0, "no toolbar");
    assert_eq!(harness.query_all_by_label(&format!("{} Manuscript", crate::icons::LIBRARY)).count(), 0, "no binder");
    harness.get_by_label("Esc to leave Focus");
    harness.get_by_label("4 words");

    // Typing goes into the document.
    harness.event(egui::Event::Text(" Again.".into()));
    harness.run_steps(2);
    assert_eq!(current_text(&mut harness).as_deref(), Some("The ferry had gone. Again."));

    harness.key_press(egui::Key::Escape);
    harness.run_steps(2);
    assert!(!harness.state().focus_mode);
    harness.get_by_label("Inspector");
}

#[test]
fn focus_mode_needs_a_document() {
    let dir = TempDir::new("focus-folder");
    let (p, chapter, _) = chapter_project(&dir);
    let mut harness = harness(p);
    harness.state_mut().select(chapter);
    harness.run_steps(2);
    harness.get_by_label("Focus").click();
    harness.run_steps(2);
    assert!(!harness.state().focus_mode);
    assert!(harness.state().status.as_ref().is_some_and(|(m, _)| m.contains("Choose a document")));
}

// ----- canvas --------------------------------------------------------------------------

/// A project with a scene that refers to Alice, a second scene, and the
/// canvas open with the binder and inspector out of the way.
fn canvas_harness(dir: &TempDir) -> (Harness<'static, WriterApp>, String, String, String) {
    let mut p = project(dir, "Then [[Alice]] arrived.");
    let first = p.documents().into_iter().find(|n| n.title == "Untitled").unwrap().id.clone();
    let alice = p.add_document(&Place::Into("characters".into()), "Alice").unwrap();
    let second = p.add_document(&Place::Into("manuscript".into()), "Harbour").unwrap();
    let mut harness = harness(p);
    harness.state_mut().show_inspector = false;
    harness.state_mut().show_binder = false;
    harness.run_steps(2);
    harness.get_by_label("Canvas").click();
    harness.run_steps(3);
    (harness, first, alice, second)
}

/// Where a point on the canvas is on screen.
fn on_screen(harness: &Harness<'static, WriterApp>, at: [f32; 2]) -> egui::Pos2 {
    harness.state().canvas.as_ref().unwrap().to_screen * egui::pos2(at[0], at[1])
}

fn canvas_place(harness: &Harness<'static, WriterApp>, id: &str) -> [f32; 2] {
    harness.state().canvas.as_ref().unwrap().data().places[id]
}

#[test]
fn the_canvas_shows_every_document_strung_to_what_it_refers_to() {
    let dir = TempDir::new("canvas");
    let (mut harness, first, alice, _) = canvas_harness(&dir);
    assert!(harness.state().canvas_open);
    for title in ["Untitled", "Harbour", "Alice"] {
        harness.get_by_label(title);
    }
    let edges = harness.state().canvas.as_ref().unwrap().edges().to_vec();
    assert_eq!(edges.len(), 1);
    assert_eq!((edges[0].from.as_str(), edges[0].to.as_str(), edges[0].references), (first.as_str(), alice.as_str(), 1));

    // ⌥⌘C puts it away, and the editor's back.
    harness.key_press_modifiers(sloth_core::keys::OPT_CMD, egui::Key::C);
    harness.run_steps(2);
    assert!(!harness.state().canvas_open);
    assert_eq!(harness.query_all_by_label("Harbour").count(), 0);
}

#[test]
fn the_canvas_can_show_each_chapter_as_one_card() {
    let dir = TempDir::new("canvas-depth");
    let mut p = project(&dir, "");
    let alice = p.add_document(&Place::Into("characters".into()), "Alice").unwrap();
    let chapter = p.add_folder(&Place::Into("manuscript".into()), "Chapter One").unwrap();
    for (title, text) in [("Walking", "With [[Alice]]."), ("The Long Way", "[[Alice]] again, [[Alice]].")] {
        let essay = p.add_document(&Place::Into(chapter.clone()), title).unwrap();
        fs::write(p.file_path(&essay).unwrap(), text).unwrap();
    }
    let mut harness = harness(p);
    harness.state_mut().show_inspector = false;
    harness.state_mut().show_binder = false;
    harness.run_steps(2);
    harness.get_by_label("Canvas").click();
    harness.run_steps(3);
    // All levels: each essay, outlined with its chapter's title.
    harness.get_by_label("Walking");
    harness.get_by_label("The Long Way");
    harness.get_by_label("Chapter One");

    harness.get_by_label("1").click();
    harness.run_steps(3);
    assert_eq!(harness.query_all_by_label("Walking").count(), 0, "inside the chapter's card");
    harness.get_by_label("Chapter One");
    let state = harness.state().canvas.as_ref().unwrap();
    assert_eq!(state.data().depth, Some(1));
    let drawn: Vec<_> = state.drawn_edges().iter().map(|e| (e.from.clone(), e.to.clone(), e.references)).collect();
    assert_eq!(drawn, [(chapter.clone(), alice.clone(), 3)], "both essays' strings, as one");
    // It sits where its first essay was.
    let first = harness.state().project.as_ref().unwrap().node(&chapter).unwrap().children[0].id.clone();
    assert_eq!(canvas_place(&harness, &chapter), canvas_place(&harness, &first));
}

#[test]
fn cards_move_freely_without_changing_the_binder() {
    let dir = TempDir::new("canvas-drag");
    let (mut harness, first, _, second) = canvas_harness(&dir);
    let order = |h: &Harness<'static, WriterApp>| h.state().project.as_ref().unwrap().manifest.binder[0].children.iter().map(|n| n.id.clone()).collect::<Vec<_>>();
    let before = order(&harness);
    let [x, y] = canvas_place(&harness, &first);

    let start = on_screen(&harness, [x + 100.0, y + 50.0]);
    drag_points(&mut harness, start, start + egui::vec2(0.0, 150.0));
    let [nx, ny] = canvas_place(&harness, &first);
    let scale = harness.state().canvas.as_ref().unwrap().to_screen.scaling;
    assert_eq!(nx, x);
    assert!((ny - (y + 150.0 / scale)).abs() <= 12.0, "moved down, snapped to the dots: {y} → {ny}");
    assert_eq!(ny % 24.0, 0.0);
    assert_eq!(order(&harness), before, "the binder's order is untouched");

    // Kept with the project.
    harness.state_mut().save_all();
    let saved = crate::canvas::Canvas::load(&dir.0);
    assert_eq!(saved.places[&first], [nx, ny]);
    assert!(saved.places.contains_key(&second));
}

#[test]
fn a_pin_dragged_to_another_card_ties_a_string() {
    let dir = TempDir::new("canvas-tie");
    let (mut harness, first, _, second) = canvas_harness(&dir);
    let [x, y] = canvas_place(&harness, &first);
    let [x2, y2] = canvas_place(&harness, &second);
    // The pin is at the middle of a card's top edge.
    let pin = on_screen(&harness, [x + 100.0, y]);
    let target = on_screen(&harness, [x2 + 100.0, y2 + 40.0]);
    drag_points(&mut harness, pin, target);
    let strings = harness.state().canvas.as_ref().unwrap().data().strings.clone();
    assert_eq!(strings.len(), 1);
    assert_eq!((strings[0].a.as_str(), strings[0].b.as_str()), (first.as_str(), second.as_str()));
    assert_eq!(canvas_place(&harness, &first), [x, y], "the card itself stayed put");

    // Tying it again unties it.
    drag_points(&mut harness, pin, target);
    assert!(harness.state().canvas.as_ref().unwrap().data().strings.is_empty());
}

#[test]
fn double_clicking_the_canvas_makes_a_note_that_can_become_a_document() {
    let dir = TempDir::new("canvas-note");
    let (mut harness, ..) = canvas_harness(&dir);
    // Long enough after clicking Canvas that this isn't a triple-click.
    harness.run_steps(30);
    // Well away from the cards: the bottom right of the canvas.
    let pos = egui::pos2(940.0, 620.0);
    harness.event(egui::Event::PointerMoved(pos));
    harness.run_steps(1);
    for _ in 0..2 {
        for pressed in [true, false] {
            harness.event(egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE });
            harness.run_steps(1);
        }
    }
    harness.run_steps(2);
    let notes = harness.state().canvas.as_ref().unwrap().data().notes.clone();
    assert_eq!(notes.len(), 1, "one note");
    let note = notes[0].id.clone();

    // It's ready to type in.
    harness.event(egui::Event::Text("The ferry\nShe never sent the letter.".into()));
    harness.run_steps(2);
    assert_eq!(harness.state().canvas.as_ref().unwrap().data().notes[0].text, "The ferry\nShe never sent the letter.");
    let place = canvas_place(&harness, &note);

    harness.state_mut().note_to_document(&note);
    harness.run_steps(2);
    let app = harness.state();
    let project = app.project.as_ref().unwrap();
    let doc = project.node("notes").unwrap().children.last().unwrap();
    assert_eq!(doc.title, "The ferry");
    assert_eq!(fs::read_to_string(project.file_path(&doc.id).unwrap()).unwrap(), "She never sent the letter.");
    let canvas = app.canvas.as_ref().unwrap().data();
    assert!(canvas.notes.is_empty());
    assert_eq!(canvas.places[&doc.id], place, "it stays where the note was");
}

/// Click at a point on screen: `times` in a row (2 for a double-click).
fn press_at(harness: &mut Harness<'static, WriterApp>, pos: egui::Pos2, button: egui::PointerButton, times: usize) {
    harness.event(egui::Event::PointerMoved(pos));
    harness.run_steps(1);
    for _ in 0..times {
        for pressed in [true, false] {
            harness.event(egui::Event::PointerButton { pos, button, pressed, modifiers: egui::Modifiers::NONE });
            harness.run_steps(1);
        }
    }
    harness.run_steps(2);
}

/// Where a string's middle is on screen (see `CanvasState::string_middle`).
fn string_middle(harness: &Harness<'static, WriterApp>, a: &str, b: &str) -> egui::Pos2 {
    let state = harness.state().canvas.as_ref().unwrap();
    state.to_screen * state.string_middle(a, b).expect("the string is drawn")
}

#[test]
fn double_clicking_any_string_says_what_it_means() {
    let dir = TempDir::new("canvas-labels");
    let (mut harness, first, alice, second) = canvas_harness(&dir);
    let mut tied = harness.state().canvas.as_ref().unwrap().data().clone();
    tied.toggle_tie(&first, &second);
    // Harbour below, out from under the string to Alice.
    let [x, y] = tied.places[&first];
    tied.places.insert(second.clone(), [x, y + 240.0]);
    harness.state_mut().canvas.as_mut().unwrap().replace(tied);
    harness.run_steps(30);

    // A string tied by hand.
    let middle = string_middle(&harness, &first, &second);
    press_at(&mut harness, middle, egui::PointerButton::Primary, 2);
    harness.event(egui::Event::Text("sets up".into()));
    harness.key_press(egui::Key::Enter);
    harness.run_steps(2);
    assert_eq!(harness.state().canvas.as_ref().unwrap().data().strings[0].label, "sets up");
    assert!(harness.state().canvas.as_ref().unwrap().data().notes.is_empty(), "not a new note");

    // The string the project draws, from the scene to Alice.
    harness.run_steps(30);
    let middle = string_middle(&harness, &first, &alice);
    press_at(&mut harness, middle, egui::PointerButton::Primary, 2);
    harness.event(egui::Event::Text("fears".into()));
    harness.key_press(egui::Key::Enter);
    harness.run_steps(2);
    assert_eq!(harness.state().canvas.as_ref().unwrap().data().edge_label(&first, &alice), "fears");

    // Kept with the project.
    harness.state_mut().save_all();
    let saved = crate::canvas::Canvas::load(&dir.0);
    assert_eq!((saved.strings[0].label.as_str(), saved.edge_label(&first, &alice)), ("sets up", "fears"));
    if let Ok(dir) = std::env::var("SHOT_DIR") {
        harness.render().unwrap().save(format!("{dir}/canvas-labels.png")).unwrap();
    }
}

#[test]
fn a_strings_menu_stays_open_to_type_in() {
    let dir = TempDir::new("canvas-label-menu");
    let (mut harness, first, _, second) = canvas_harness(&dir);
    let mut tied = harness.state().canvas.as_ref().unwrap().data().clone();
    tied.toggle_tie(&first, &second);
    harness.state_mut().canvas.as_mut().unwrap().replace(tied);
    harness.run_steps(3);
    let middle = string_middle(&harness, &first, &second);
    press_at(&mut harness, middle, egui::PointerButton::Secondary, 1);
    harness.get_by_label("What it means");
    // Clicking in its text box keeps it open, to type in.
    let field = harness.get_by_role(egui::accesskit::Role::TextInput).rect().center();
    press_at(&mut harness, field, egui::PointerButton::Primary, 1);
    harness.get_by_label("Untie String");
    harness.event(egui::Event::Text("echoes".into()));
    harness.run_steps(2);
    assert_eq!(harness.state().canvas.as_ref().unwrap().data().strings[0].label, "echoes");
}

#[test]
fn a_card_can_be_made_larger_or_smaller() {
    let dir = TempDir::new("canvas-size");
    let (mut harness, first, ..) = canvas_harness(&dir);
    let [x, y] = canvas_place(&harness, &first);
    let card = on_screen(&harness, [x + 100.0, y + 50.0]);
    press_at(&mut harness, card, egui::PointerButton::Secondary, 1);
    harness.get_by_label("Size").hover();
    harness.run_steps(3);
    harness.get_by_label("Large").click();
    harness.run_steps(3);
    assert_eq!(harness.state().canvas.as_ref().unwrap().data().size(&first), crate::canvas::Size::Large);
    assert_eq!(canvas_place(&harness, &first), [x, y], "it grows from where it is");
    if let Ok(dir) = std::env::var("SHOT_DIR") {
        harness.render().unwrap().save(format!("{dir}/canvas-sizes.png")).unwrap();
    }
}

// ----- the mobile notepad ------------------------------------------------------------

#[test]
fn mobile_notes_is_made_in_notes_once_and_opens_beside() {
    let dir = TempDir::new("notepad");
    let mut harness = harness(project(&dir, "The ferry had gone."));
    harness.get_by_label("More…").click();
    harness.run_steps(2);
    harness.get_by_label(&format!("{} Mobile Notes", crate::icons::NOTEPAD)).click();
    harness.run_steps(3);
    let app = harness.state();
    let project = app.project.as_ref().unwrap();
    let pad = project.notepad().unwrap();
    assert_eq!(pad.title, "Mobile Notes");
    assert_eq!(project.role_of(&pad.id), Some(crate::project::Role::Notes));
    assert_eq!(app.split.as_deref(), Some(pad.id.as_str()), "open beside what's being written");
    assert!(app.split_open);
    let pad = pad.id.clone();
    harness.get_by_label(&format!("{} Mobile Notes", crate::icons::NOTEPAD));

    // Asking again opens the same one.
    harness.state_mut().open_notepad();
    let project = harness.state().project.as_ref().unwrap();
    assert_eq!(project.notepad().unwrap().id, pad);
    assert_eq!(project.node("notes").unwrap().children.len(), 1);
}

#[test]
fn the_notepad_from_the_web_lands_in_its_document() {
    use crate::sync::{Action, NOTEPAD, Outcome};
    let dir = TempDir::new("notepad-sync");
    let mut harness = harness(project(&dir, ""));
    let root = dir.0.clone();

    // Started on the web, with none here: one is made, holding it.
    let outcome = Outcome { actions: vec![Action::NewNotepad { text: "Idea on the bus.".into() }], ..Default::default() };
    harness.state_mut().finish_sync(&root, Ok(outcome), 0.0);
    let pad = harness.state().project.as_ref().unwrap().notepad().unwrap().id.clone();
    let path = harness.state().project.as_ref().unwrap().file_path(&pad).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "Idea on the bus.");

    // Edits to `notepad` on the helper go to whichever document it is.
    let outcome = Outcome {
        actions: vec![Action::Replace { id: NOTEPAD.into(), was: "Idea on the bus.".into(), text: "Idea on the bus.\n\nAnother.".into() }],
        ..Default::default()
    };
    harness.state_mut().finish_sync(&root, Ok(outcome), 0.0);
    assert_eq!(fs::read_to_string(&path).unwrap(), "Idea on the bus.\n\nAnother.");
}

// ----- links between documents --------------------------------------------------------

/// A project whose first document links to a second, "The Letter".
fn linked_project(dir: &TempDir) -> (Project, String, String) {
    let mut p = project(dir, "She read [[the letter|again]] twice.");
    let first = p.documents().into_iter().find(|n| n.title == "Untitled").unwrap().id.clone();
    let letter = p.add_document(&Place::Into("manuscript".into()), "The Letter").unwrap();
    fs::write(p.file_path(&letter).unwrap(), "Dear Mara,").unwrap();
    (p, first, letter)
}

#[test]
fn a_documents_links_show_both_ways_in_the_inspector() {
    let dir = TempDir::new("doc-links");
    let (p, first, letter) = linked_project(&dir);
    let mut harness = harness(p);
    harness.run_steps(2);
    harness.get_by_label("Links");
    harness.get_all_by_label("The Letter").last().unwrap().click();
    harness.run_steps(3);
    assert_eq!(harness.state().split.as_deref(), Some(letter.as_str()), "opened beside");

    // From the letter: where it's linked from, which goes there.
    harness.state_mut().select(letter.clone());
    harness.run_steps(3);
    harness.get_by_label("Linked from");
    harness.get_by_label("Untitled").click();
    harness.run_steps(3);
    assert_eq!(harness.state().selected.as_deref(), Some(first.as_str()));

    // And on the Canvas, a string between them.
    harness.state_mut().canvas_open = true;
    harness.run_steps(3);
    let edges = harness.state().canvas.as_ref().unwrap().edges().to_vec();
    assert!(edges.iter().any(|e| e.from == first && e.to == letter && e.references == 1));
}

#[test]
fn renaming_a_document_renames_the_links_to_it() {
    let dir = TempDir::new("doc-links-rename");
    let (p, first, letter) = linked_project(&dir);
    let mut harness = harness(p);
    harness.state_mut().apply(BinderAction::FinishRename { id: letter, title: "The Unsent Letter".into() });
    harness.run_steps(2);
    assert_eq!(current_text(&mut harness).as_deref(), Some("She read [[The Unsent Letter|again]] twice."));
    harness.state_mut().save_all();
    let path = harness.state().project.as_ref().unwrap().file_path(&first).unwrap();
    assert_eq!(fs::read_to_string(path).unwrap(), "She read [[The Unsent Letter|again]] twice.");
}

// ----- the sloth ----------------------------------------------------------------------

#[test]
fn empty_places_say_so_kindly() {
    let dir = TempDir::new("empty-states");
    let mut p = project(&dir, "");
    let folder = p.add_folder(&Place::Into("manuscript".into()), "Part Two").unwrap();
    let mut harness = harness(p);
    harness.state_mut().select(folder);
    harness.run_steps(3);
    harness.get_by_label("This folder is empty");

    harness.state_mut().select("trash".into());
    harness.run_steps(3);
    harness.get_by_label("The Trash is empty");

    harness.state_mut().selected = None;
    harness.run_steps(3);
    harness.get_by_label("Nothing open");

    // A document with no snapshots yet.
    let id = harness.state().project.as_ref().unwrap().documents()[0].id.clone();
    harness.state_mut().select(id);
    harness.run_steps(3);
    harness.get_by_label("None yet");
}

#[test]
fn the_start_screen_greets_and_tiles_show_progress() {
    let dir = TempDir::new("start-screen");
    let mut p = project(&dir, &"word ".repeat(250));
    p.manifest.goals.total = Some(1000);
    p.save().unwrap();
    let mut log = crate::stats::Stats::default();
    for back in 0..3u64 {
        log.add(crate::stats::today() - chrono::Days::new(back), 100);
    }
    log.save(&dir.0).unwrap();
    let mut harness = harness(p);
    harness.state_mut().close_project();
    harness.run_steps(3);

    let hour = chrono::Timelike::hour(&chrono::Local::now());
    harness.get_by_label(super::sloth_ui::greeting(hour).0);
    let facts = harness.state().tile_facts.get(&dir.0).cloned().flatten().unwrap();
    assert_eq!(facts, super::projects_ui::TileFacts::for_test(250, Some(1000), Some(crate::stats::today()), 3));
    if let Ok(dir) = std::env::var("SHOT_DIR") {
        harness.run_steps(20);
        harness.render().unwrap().save(format!("{dir}/start-screen.png")).unwrap();
        // The pointer near the buttons brings them up.
        let new = harness.get_by_label("New Project\u{2026}").rect().center();
        harness.event(egui::Event::PointerMoved(new + egui::vec2(0.0, 30.0)));
        harness.run_steps(3);
        harness.render().unwrap().save(format!("{dir}/start-screen-near.png")).unwrap();
    }
}

#[test]
fn a_document_with_a_deadline_has_its_own_tile_and_opens_in_focus() {
    let dir = TempDir::new("deadline");
    let mut p = project(&dir, "The ferry was late again.");
    let manuscript = p.manifest.binder[0].id.clone();
    let id = p.add_document(&crate::project::Place::Into(manuscript), "Contest Entry").unwrap();
    fs::write(p.file_path(&id).unwrap(), "Snow on the ferry deck.").unwrap();
    let due = crate::stats::today() + chrono::Days::new(5);
    let mut meta = p.node(&id).unwrap().meta.clone();
    meta.deadline = Some(due.format("%Y-%m-%d").to_string());
    meta.target_words = Some(1500);
    p.set_meta(&id, meta);
    p.save().unwrap();
    let mut harness = harness(p);
    harness.state_mut().close_project();
    harness.run_steps(3);
    if let Ok(dir) = std::env::var("SHOT_DIR") {
        harness.render().unwrap().save(format!("{dir}/deadline-tiles.png")).unwrap();
    }

    // Its own tile, before the project's: click it to write in it, in Focus mode.
    harness.get_by_label_contains("Contest Entry, due").click();
    harness.run_steps(3);
    assert_eq!(harness.state().selected.as_deref(), Some(id.as_str()));
    assert!(harness.state().focus_mode);
    let ctx = harness.ctx.clone();
    harness.state_mut().set_focus_mode(&ctx, false);

    // In the Card File, it's in front of the projects; Return opens it.
    harness.state_mut().settings.start_view = crate::app::settings_ui::StartView::CardFile;
    harness.state_mut().close_project();
    harness.run_steps(3);
    if let Ok(dir) = std::env::var("SHOT_DIR") {
        harness.render().unwrap().save(format!("{dir}/deadline-card.png")).unwrap();
    }
    harness.get_by_label_contains("Contest Entry, due");
    harness.key_press(egui::Key::Enter);
    harness.run_steps(3);
    assert_eq!(harness.state().selected.as_deref(), Some(id.as_str()));
    assert!(harness.state().focus_mode);
    harness.state_mut().set_focus_mode(&ctx, false);

    // Done: Clear Deadline takes it off the document and the screen.
    harness.state_mut().close_project();
    harness.run_steps(3);
    let root = dir.0.clone();
    harness.state_mut().act_on(&ctx, Some((root.clone(), super::projects_ui::TileChoice::ClearDeadline(id.clone()))));
    harness.run_steps(3);
    assert!(harness.query_by_label_contains("Contest Entry, due").is_none());
    let reopened = Project::open(&root).unwrap();
    assert_eq!(reopened.node(&id).unwrap().meta.deadline, None);
}

// ----- writing sprints -------------------------------------------------------------------

#[test]
fn a_sprint_counts_its_words_and_says_how_it_went() {
    let dir = TempDir::new("sprint");
    let mut harness = harness(project(&dir, "Already here."));
    harness.run_steps(2);
    harness.get_by_label("Sprint").click();
    harness.run_steps(2);
    harness.get_by_label("25 minutes").click();
    harness.run_steps(2);
    assert!(harness.state().sprint.is_some());
    harness.get_by_label_contains("\u{b7} 0 words");

    harness.event(egui::Event::Text(" Then the snow came.".into()));
    harness.run_steps(2);
    assert_eq!(harness.state().sprint_words(), 4);
    harness.get_by_label_contains("\u{b7} 4 words");

    // Time's up.
    let now = harness.ctx.input(|i| i.time);
    harness.state_mut().sprint.as_mut().unwrap().start = now - 25.0 * 60.0 - 1.0;
    harness.run_steps(2);
    assert!(harness.state().sprint.is_none());
    harness.get_by_label("Sprint done");
    harness.get_by_label("4 words in 25 minutes.");
    let kept = &harness.state().stats.sprints;
    assert_eq!((kept.len(), kept[0].minutes, kept[0].words), (1, 25, 4));
}

#[test]
fn a_sprint_counts_even_on_a_day_with_more_cut_than_written() {
    let dir = TempDir::new("sprint-negative");
    let mut harness = harness(project(&dir, "Already here."));
    harness.run_steps(2);
    harness.state_mut().stats.add(crate::stats::today(), -239);
    let now = harness.ctx.input(|i| i.time);
    harness.state_mut().start_sprint(now, 25);
    harness.run_steps(2);
    harness.event(egui::Event::Text(" Then the snow came.".into()));
    harness.run_steps(2);
    assert_eq!(harness.state().sprint_words(), 4);
    harness.get_by_label("Today: 0 words");
}

#[test]
fn a_sprint_stopped_early_isnt_kept() {
    let dir = TempDir::new("sprint-stop");
    let mut harness = harness(project(&dir, ""));
    let now = harness.ctx.input(|i| i.time);
    harness.state_mut().start_sprint(now, 10);
    harness.run_steps(2);
    harness.get_by_label_contains("\u{b7} 0 words").click();
    harness.run_steps(2);
    harness.get_by_label("Stop Sprint").click();
    harness.run_steps(2);
    assert!(harness.state().sprint.is_none());
    assert!(harness.state().stats.sprints.is_empty());
    assert!(harness.state().celebration.is_none());
}

// ----- overused words ---------------------------------------------------------------------

#[test]
fn repeated_words_are_marked_and_the_most_used_listed() {
    let dir = TempDir::new("repeats");
    let mut harness = harness(project(&dir, "The lantern swung. She suddenly saw the lantern go out. Lantern light."));
    harness.run_steps(2);
    assert!(harness.query_by_label("Repeats shown").is_none());

    harness.key_press_modifiers(sloth_core::keys::OPT_CMD, egui::Key::R);
    harness.run_steps(2);
    harness.get_by_label("Repeats shown");
    let visuals = harness.ctx.global_style().visuals.clone();
    let marks = harness.state_mut().repetition_marks(&visuals);
    let text = current_text(&mut harness).unwrap();
    let marked: Vec<&str> = marks.iter().map(|m| &text[m.range.clone()]).collect();
    assert_eq!(marked, ["lantern", "suddenly", "lantern", "Lantern"]);
    assert!(marks[1].underline != egui::Color32::TRANSPARENT, "watched");

    // Statistics lists the most used; clicking one finds it in the project.
    harness.state_mut().open_stats();
    harness.run_steps(3);
    harness.get_by_label("lantern  3").click();
    harness.run_steps(3);
    assert_eq!(harness.state().find.query, "lantern");
    assert!(harness.state().show_results);

    // Click the reminder to put them away.
    harness.state_mut().stats_open = false;
    harness.run_steps(2);
    harness.get_by_label("Repeats shown").click();
    harness.run_steps(2);
    assert!(!harness.state().settings.show_repetition);
}

#[test]
fn a_most_used_word_can_be_left_out_and_brought_back() {
    let dir = TempDir::new("common-words");
    let mut harness = harness(project(&dir, "People said people were people. The harbour, the harbour."));
    harness.run_steps(2);
    harness.state_mut().open_stats();
    harness.run_steps(3);

    // Right-click → Leave Out.
    let pos = harness.get_by_label("people  3").rect().center();
    for pressed in [true, false] {
        harness.event(egui::Event::PointerButton { pos, button: egui::PointerButton::Secondary, pressed, modifiers: egui::Modifiers::NONE });
        harness.run_steps(1);
    }
    harness.run_steps(2);
    harness.get_by_label("Leave Out").click();
    harness.run_steps(3);
    assert_eq!(harness.state().settings.common_words, "people");
    assert!(harness.query_by_label("people  3").is_none());
    harness.get_by_label("harbour  2");
    harness.event(egui::Event::PointerMoved(egui::pos2(990.0, 690.0)));
    harness.run_steps(2);
    if let Ok(dir) = std::env::var("SHOT_DIR") {
        harness.render().unwrap().save(format!("{dir}/common.png")).unwrap();
    }

    // Listed as left out; click it to count it again.
    harness.get_by_label("people \u{d7}").click();
    harness.run_steps(3);
    assert_eq!(harness.state().settings.common_words, "");
    harness.get_by_label("people  3");
}

// ----- comments ------------------------------------------------------------------------------

#[test]
fn a_comment_on_a_passage_is_written_in_the_margin_and_resolved() {
    let dir = TempDir::new("comments");
    let mut harness = harness(project(&dir, "She left the lamp on."));
    harness.run_steps(2);
    let tab = harness.state_mut().current().unwrap().id;
    // "left the lamp", then ⌥⌘K.
    sloth_core::editor::set_selection(&harness.ctx, tab, 4..17);
    harness.key_press_modifiers(sloth_core::keys::OPT_CMD, egui::Key::K);
    harness.run_steps(3);
    assert_eq!(current_text(&mut harness).as_deref(), Some("She {==left the lamp==}{>><<} on."));

    // Its card has the keyboard: type the comment.
    harness.event(egui::Event::Text("Why would she?".into()));
    harness.run_steps(3);
    assert_eq!(current_text(&mut harness).as_deref(), Some("She {==left the lamp==}{>>Why would she?<<} on."));
    harness.get_by_label("\u{201c}left the lamp\u{201d}");
    // Not words of the document.
    assert_eq!(crate::app::inspector::count_words(&current_text(&mut harness).unwrap()), 5);

    // The status bar's chip puts the cards away and brings them back.
    harness.get_by_label("1 comment").click();
    harness.run_steps(3);
    assert!(harness.query_by_label("Resolve").is_none(), "cards away");
    harness.get_by_label("1 comment hidden").click();
    harness.run_steps(3);

    harness.get_by_label("Resolve").click();
    harness.run_steps(3);
    assert_eq!(current_text(&mut harness).as_deref(), Some("She left the lamp on."));

    // Kept with the document, and reopened from the inspector.
    let doc = harness.state().selected.clone().unwrap();
    let resolved = harness.state().project.as_ref().unwrap().node(&doc).unwrap().meta.resolved.clone();
    assert_eq!((resolved[0].passage.as_str(), resolved[0].words.as_str()), ("left the lamp", "Why would she?"));
    harness.get_by_label("Resolved Comments (1)").click();
    harness.run_steps(3);
    harness.get_by_label("Why would she?");
    if let Ok(dir) = std::env::var("SHOT_DIR") {
        harness.render().unwrap().save(format!("{dir}/resolved.png")).unwrap();
    }
    harness.get_by_label("Reopen").click();
    harness.run_steps(3);
    assert_eq!(current_text(&mut harness).as_deref(), Some("She {==left the lamp==}{>>Why would she?<<} on."));
    assert!(harness.state().project.as_ref().unwrap().node(&doc).unwrap().meta.resolved.is_empty());
}

#[test]
fn the_first_comment_near_the_end_keeps_the_place() {
    let dir = TempDir::new("comment-place");
    let text: String = (1..=80).map(|i| format!("Paragraph {i} goes on for a while about the harbour.\n\n")).collect::<String>() + "The lamp stayed on.";
    let mut harness = harness(project(&dir, &text));
    harness.state_mut().show_inspector = false;
    harness.run_steps(2);
    let tab = harness.state_mut().current().unwrap().id;
    // "lamp", in the last paragraph, scrolled to.
    let start = text.chars().count() - "lamp stayed on.".len();
    sloth_core::editor::set_selection(&harness.ctx, tab, start..start + 4);
    harness.state_mut().reveal = Some(start);
    harness.run_steps(10);
    harness.key_press_modifiers(sloth_core::keys::OPT_CMD, egui::Key::K);
    harness.run_steps(10);
    assert!(current_text(&mut harness).unwrap().ends_with("The {==lamp==}{>><<} stayed on."));
    // Still scrolled down to it: the text's top is far above the window.
    // (Not by looking for its card: where the last line lands, right at
    // the bottom edge or just inside it, depends on the fonts each
    // system has.)
    let top = harness.get_by_label("Document text").rect().top();
    assert!(top < -500.0, "the text starts at {top}: scrolled back to the top");
    if let Ok(dir) = std::env::var("SHOT_DIR") {
        harness.render().unwrap().save(format!("{dir}/comment.png")).unwrap();
    }
}

// ----- slothenings ------------------------------------------------------------------------

/// A chapter of three scenes with words in, and a subfolder with a fourth.
fn slothenings_project(dir: &TempDir) -> (Project, String, Vec<String>) {
    let (mut p, chapter, mut scenes) = chapter_project(dir);
    for (id, text) in scenes.iter().zip(["She arrived too late.", "The letter was never sent.", "The harbour froze."]) {
        fs::write(p.file_path(id).unwrap(), text).unwrap();
    }
    let part = p.add_folder(&Place::Into(chapter.clone()), "Later").unwrap();
    let last = p.add_document(&Place::Into(part), "Spring").unwrap();
    fs::write(p.file_path(&last).unwrap(), "By spring she had gone.").unwrap();
    scenes.push(last);
    (p, chapter, scenes)
}

#[test]
fn slothenings_shows_a_folders_documents_as_one_text() {
    let dir = TempDir::new("slothenings");
    let (p, chapter, scenes) = slothenings_project(&dir);
    let mut harness = harness(p);
    harness.state_mut().show_inspector = false;
    harness.state_mut().select(chapter);
    harness.run_steps(2);
    harness.get_by_label("Slothenings").click();
    harness.run_steps(3);
    // Each document under its title, the subfolder's too, in order.
    for title in ["Arrival", "Letter", "Harbour", "Spring"] {
        harness.get_all_by_label(title).last().unwrap();
    }
    let texts: Vec<String> = harness.get_all_by_label("Document text").map(|n| n.value().unwrap_or_default()).collect();
    assert_eq!(texts, ["She arrived too late.", "The letter was never sent.", "The harbour froze.", "By spring she had gone."]);

    // Typing goes into the document it's in, and saves to its own file.
    let letter = harness.state().open[&scenes[1]];
    let len = "The letter was never sent.".chars().count();
    harness.ctx.memory_mut(|m| m.request_focus(sloth_core::editor::editor_id(letter)));
    sloth_core::editor::set_selection(&harness.ctx, letter, len..len);
    harness.run_steps(2);
    harness.event(egui::Event::Text(" Not once.".into()));
    harness.run_steps(2);
    harness.state_mut().save_all();
    let path = harness.state().project.as_ref().unwrap().file_path(&scenes[1]).unwrap();
    assert_eq!(fs::read_to_string(path).unwrap(), "The letter was never sent. Not once.");

    // At its end, ↓ goes on into the next; at that one's start, ↑ comes back.
    harness.key_press(egui::Key::ArrowDown);
    harness.run_steps(3);
    let harbour = harness.state().open[&scenes[2]];
    assert!(harness.ctx.memory(|m| m.has_focus(sloth_core::editor::editor_id(harbour))), "into the next");
    assert_eq!(sloth_core::editor::selection(&harness.ctx, harbour), Some(0..0));
    harness.key_press(egui::Key::ArrowUp);
    harness.run_steps(3);
    assert!(harness.ctx.memory(|m| m.has_focus(sloth_core::editor::editor_id(letter))), "back again");
    let end = "The letter was never sent. Not once.".chars().count();
    assert_eq!(sloth_core::editor::selection(&harness.ctx, letter), Some(end..end));

    // A title opens its document on its own.
    harness.get_all_by_label("Harbour").last().unwrap().click();
    harness.run_steps(3);
    assert_eq!(harness.state().selected.as_deref(), Some(scenes[2].as_str()));
}

#[test]
fn command_1_shows_a_documents_folder_as_slothenings_where_it_was() {
    let dir = TempDir::new("slothenings-cmd1");
    let (p, chapter, scenes) = slothenings_project(&dir);
    let mut harness = harness(p);
    harness.state_mut().select(scenes[1].clone());
    harness.run_steps(2);
    let letter = harness.state().open[&scenes[1]];
    sloth_core::editor::set_selection(&harness.ctx, letter, 4..4);
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Num1);
    harness.run_steps(4);
    assert_eq!(harness.state().selected.as_deref(), Some(chapter.as_str()));
    assert_eq!(harness.state().folder_views.get(&chapter), Some(&super::views::FolderView::Slothenings));
    assert!(harness.ctx.memory(|m| m.has_focus(sloth_core::editor::editor_id(letter))));
    assert_eq!(sloth_core::editor::selection(&harness.ctx, letter), Some(4..4));
    // ⌘2: the corkboard.
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Num2);
    harness.run_steps(2);
    assert_eq!(harness.state().folder_views.get(&chapter), Some(&super::views::FolderView::Corkboard));
}

#[test]
fn the_split_pane_never_opens_a_second_editor_on_a_document() {
    let dir = TempDir::new("slothenings-split");
    let (p, chapter, scenes) = slothenings_project(&dir);
    let mut harness = harness(p);
    harness.state_mut().show_inspector = false;
    let editors = |h: &Harness<'static, WriterApp>| h.get_all_by_label("Document text").count();

    // The chapter as Slothenings, and one of its scenes in the split pane.
    harness.state_mut().folder_views.insert(chapter.clone(), super::views::FolderView::Slothenings);
    harness.state_mut().select(chapter.clone());
    harness.state_mut().open_in_split(scenes[1].clone());
    harness.run_steps(3);
    harness.get_by_label("This is open in the main editor.");
    assert_eq!(editors(&harness), 4, "one each, in the main area");

    // A scene open in the main editor, and its chapter as Slothenings beside it.
    harness.state_mut().select(scenes[0].clone());
    harness.state_mut().open_in_split(chapter);
    harness.run_steps(3);
    harness.get_by_label("Open in the main editor.");
    assert_eq!(editors(&harness), 4, "the main one, and the other three beside it");
}

// ----- Break Up and Combine ------------------------------------------------------------

const CHAPTER: &str = "Why these essays.\n\n# On Walking\n\nI walk.\n\n## A detour\n\nStill walking.\n\n# The Long Way\n\nIt was long.";

#[test]
fn break_up_makes_a_document_of_each_essay() {
    let dir = TempDir::new("break-up");
    let mut harness = harness(project(&dir, CHAPTER));
    let id = harness.state().selected.clone().unwrap();
    harness.state_mut().apply(BinderAction::BreakUp(id.clone()));
    harness.run_steps(2);
    // It starts at the top headings, and says what it'll make.
    harness.get_by_label("2 documents:");
    harness.get_by_label(&format!("{} On Walking", crate::icons::DOCUMENT));
    harness.get_by_label("The 3 words before the first break stay in “Untitled” itself.");
    harness.get_by_label("Break Up").click();
    harness.run_steps(3);

    let app = harness.state();
    let project = app.project.as_ref().unwrap();
    let node = project.node(&id).unwrap();
    let children: Vec<_> = node.children.iter().map(|n| n.title.as_str()).collect();
    assert_eq!(children, ["On Walking", "The Long Way"]);
    let read = |id: &str| fs::read_to_string(project.file_path(id).unwrap()).unwrap();
    assert_eq!(read(&id), "Why these essays.");
    assert_eq!(read(&node.children[0].id), "I walk.\n\n## A detour\n\nStill walking.");
    assert_eq!(read(&node.children[1].id), "It was long.");
    let snapshots = crate::snapshots::list(&project.root, &id);
    assert_eq!(snapshots[0].text().unwrap(), CHAPTER, "the whole text is kept");
    // Moved, not written: the headings that became titles too.
    assert_eq!(harness.state().today_net_and_total().0, 0);
}

#[test]
fn breaking_up_with_nothing_before_the_first_heading_leaves_a_folder() {
    let dir = TempDir::new("break-up-folder");
    let mut harness = harness(project(&dir, "## One\n\na\n\n## Two\n\nb"));
    let id = harness.state().selected.clone().unwrap();
    harness.state_mut().apply(BinderAction::BreakUp(id.clone()));
    harness.run_steps(2);
    harness.get_by_label("“Untitled” becomes a folder holding them.");
    harness.get_by_label("Break Up").click();
    harness.run_steps(3);
    let project = harness.state().project.as_ref().unwrap();
    let node = project.node(&id).unwrap();
    assert!(!node.is_document());
    assert!(!dir.0.join("manuscript/untitled.md").exists());
    assert_eq!(node.children.len(), 2);
}

#[test]
fn break_up_can_go_by_scene_breaks_instead() {
    let dir = TempDir::new("break-up-scenes");
    let mut harness = harness(project(&dir, "First bit.\n\n* * *\n\nSecond bit."));
    let id = harness.state().selected.clone().unwrap();
    harness.state_mut().apply(BinderAction::BreakUp(id.clone()));
    harness.run_steps(2);
    // No headings: scene breaks are chosen already.
    harness.get_by_label("1 document:");
    harness.get_by_label("Break Up").click();
    harness.run_steps(3);
    let project = harness.state().project.as_ref().unwrap();
    assert_eq!(project.node(&id).unwrap().children[0].title, "Second bit.");
}

#[test]
fn combine_puts_a_folder_back_together_under_headings() {
    let dir = TempDir::new("combine");
    let mut harness = harness(project(&dir, CHAPTER));
    let id = harness.state().selected.clone().unwrap();
    harness.state_mut().apply(BinderAction::BreakUp(id.clone()));
    harness.run_steps(2);
    harness.get_by_label("Break Up").click();
    harness.run_steps(3);

    harness.state_mut().apply(BinderAction::Combine(id.clone()));
    harness.run_steps(2);
    harness.get_by_label("2 documents:");
    harness.get_by_label("Combine").click();
    harness.run_steps(3);

    assert_eq!(current_text(&mut harness).as_deref(), Some(CHAPTER), "back as it was");
    let project = harness.state().project.as_ref().unwrap();
    assert!(project.node(&id).unwrap().children.is_empty());
    let trash = project.manifest.binder.iter().find(|n| n.role == Some(crate::project::Role::Trash)).unwrap();
    assert_eq!(trash.children.len(), 2, "the essays are in the Trash");
    // Moved both ways: nothing written, nothing cut.
    assert_eq!(harness.state().today_net_and_total().0, 0);
}

#[test]
fn combine_makes_a_folder_a_document() {
    let dir = TempDir::new("combine-folder");
    let mut p = project(&dir, "");
    let folder = p.add_folder(&Place::Into("manuscript".into()), "Chapter").unwrap();
    for (title, text) in [("One", "a"), ("Two", "b")] {
        let doc = p.add_document(&Place::Into(folder.clone()), title).unwrap();
        fs::write(p.file_path(&doc).unwrap(), text).unwrap();
    }
    let mut harness = harness(p);
    harness.state_mut().apply(BinderAction::Combine(folder.clone()));
    harness.run_steps(2);
    harness.get_by_label("With a scene break between each").click();
    harness.run_steps(1);
    harness.get_by_label("Combine").click();
    harness.run_steps(3);
    let project = harness.state().project.as_ref().unwrap();
    assert!(project.node(&folder).unwrap().is_document());
    assert_eq!(fs::read_to_string(project.file_path(&folder).unwrap()).unwrap(), "a\n\n#\n\nb");
}

#[test]
fn combine_with_next_joins_two_documents() {
    let dir = TempDir::new("combine-next");
    let mut p = project(&dir, "The ferry had gone.");
    let second = p.add_document(&Place::Into("manuscript".into()), "Later").unwrap();
    fs::write(p.file_path(&second).unwrap(), "Next morning she walked.").unwrap();
    // What's planned for the second comes along.
    let planned = crate::project::Meta {
        links: [("characters".to_owned(), vec!["mara".to_owned()])].into(),
        discoveries: vec![crate::project::Discovery { words: "A boat".into(), ..Default::default() }],
        ..Default::default()
    };
    p.set_meta(&second, planned);
    let mut harness = harness(p);
    let first = harness.state().selected.clone().unwrap();
    harness.state_mut().apply(BinderAction::CombineWithNext(first.clone()));
    harness.run_steps(2);
    harness.get_by_label("Combine").click();
    harness.run_steps(3);
    assert_eq!(current_text(&mut harness).as_deref(), Some("The ferry had gone.\n\nNext morning she walked."));
    assert_eq!(manuscript_titles(&harness), ["Untitled"]);
    let meta = harness.state().project.as_ref().unwrap().node(&first).unwrap().meta.clone();
    assert_eq!(meta.links["characters"], ["mara"]);
    assert_eq!(meta.discoveries.len(), 1);
}

#[test]
fn a_pill_moves_at_depth_two() {
    let dir = TempDir::new("canvas-depth-drag");
    let (mut harness, _, alice, _) = canvas_harness(&dir);
    harness.get_by_label("2").click();
    harness.run_steps(3);
    let [x, y] = canvas_place(&harness, &alice);
    let start = on_screen(&harness, [x + 85.0, y + 30.0]);
    drag_points(&mut harness, start, start + egui::vec2(0.0, 120.0));
    harness.run_steps(3);
    assert_ne!(canvas_place(&harness, &alice), [x, y]);
}

// ----- web addresses -----------------------------------------------------------------------

#[test]
fn a_document_has_a_web_address_to_open() {
    use egui_kittest::kittest::NodeT;
    let dir = TempDir::new("link");
    let mut harness = harness(project(&dir, "An essay."));
    let id = harness.state().selected.clone().unwrap();
    // No address yet: nothing to open.
    assert!(harness.get_by_label("Open").accesskit_node().is_disabled());

    let field = harness.get_all_by_value("").find(|n| n.rect().top() > harness.get_by_label("Web address").rect().top() - 4.0).unwrap();
    field.focus();
    field.type_text("blog.example.com/walking");
    harness.run_steps(3);
    let meta = harness.state().project.as_ref().unwrap().node(&id).unwrap().meta.clone();
    assert_eq!(meta.url, "blog.example.com/walking");
    let open = harness.get_by_label("Open");
    assert!(!open.accesskit_node().is_disabled());
    open.click();
    harness.run_steps(2);
    if let Ok(dir) = std::env::var("SHOT_DIR") {
        harness.render().unwrap().save(format!("{dir}/link.png")).unwrap();
    }
}

#[test]
fn the_split_views_close_button_closes_it() {
    let dir = TempDir::new("split-close");
    let mut harness = harness(project(&dir, "Words."));
    harness.state_mut().show_inspector = false;
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Backslash);
    harness.run_steps(3);
    assert!(harness.state().split_open);
    harness.get_by_label("\u{d7}").click();
    harness.run_steps(3);
    assert!(!harness.state().split_open, "closed by its ×");
}

#[test]
fn a_folders_menu_sets_the_status_and_label_of_whats_inside() {
    use egui_kittest::kittest::NodeT;
    let dir = TempDir::new("status-inside");
    let (mut p, chapter, scenes) = chapter_project(&dir);
    let later = p.add_folder(&Place::Into(chapter.clone()), "Later").unwrap();
    let spring = p.add_document(&Place::Into(later.clone()), "Spring").unwrap();
    p.set_meta(&scenes[0], crate::project::Meta { status: Some(1), ..Default::default() });
    let mut harness = harness(p);
    harness.state_mut().show_inspector = false;
    harness.run_steps(2);

    let open_menu = |harness: &mut Harness<'static, WriterApp>| {
        harness.get_by_label(&format!("{} Chapter", crate::icons::FOLDER)).click_secondary();
        harness.run_steps(2);
    };
    // To start with, only what's directly in it: the subfolder, not what's in that.
    open_menu(&mut harness);
    harness.get_by_label("Set Status for All Inside").click();
    harness.run_steps(2);
    harness.get_by_label("Done").click();
    harness.run_steps(3);
    let meta = |h: &Harness<'static, WriterApp>, id: &str| h.state().project.as_ref().unwrap().node(id).unwrap().meta.clone();
    for id in scenes.iter().chain([&later]) {
        assert_eq!(meta(&harness, id).status, Some(4));
    }
    assert_eq!(meta(&harness, &spring).status, None, "not inside the subfolder");
    assert_eq!(meta(&harness, &chapter).status, None, "nor the folder itself");
    harness.get_by_label("Changed 4 items in “Chapter”");

    // Include subfolders: Spring too, and it's remembered.
    open_menu(&mut harness);
    harness.get_by_label("Set Status for All Inside").click();
    harness.run_steps(2);
    harness.get_by_label("Include subfolders").click();
    harness.run_steps(2);
    harness.get_by_label("Done").click();
    harness.run_steps(3);
    assert_eq!(meta(&harness, &spring).status, Some(4));
    harness.get_by_label("Changed 1 item in “Chapter”");

    // Now they all have it: shown as chosen.
    open_menu(&mut harness);
    harness.get_by_label("Set Status for All Inside").click();
    harness.run_steps(2);
    assert_eq!(harness.get_by_label("Done").accesskit_node().toggled(), Some(egui::accesskit::Toggled::True));
    harness.key_press(egui::Key::Escape);
    harness.run_steps(2);

    open_menu(&mut harness);
    harness.get_by_label("Set Label for All Inside").click();
    harness.run_steps(2);
    harness.get_by_label("\u{25cf} Idea").click();
    harness.run_steps(3);
    assert!(scenes.iter().all(|id| meta(&harness, id).label == Some(2)));
    // Saved.
    let saved = Project::open(&dir.0).unwrap();
    assert_eq!(saved.node(&spring).unwrap().meta.status, Some(4));
}

#[test]
fn breaking_up_a_document_on_the_web_syncs_first() {
    use egui_kittest::kittest::NodeT;
    let dir = TempDir::new("break-up-web");
    let mut p = project(&dir, CHAPTER);
    let id = p.documents()[0].id.clone();
    p.set_meta(&id, crate::project::Meta { on_ipad: true, ..Default::default() });
    let mut harness = harness(p);
    // Syncing set up, with a helper that isn't there (a closed port here).
    harness.state_mut().settings.helper_url = "http://127.0.0.1:9".into();
    harness.state_mut().helper_token = "token".into();
    harness.state_mut().apply(BinderAction::BreakUp(id.clone()));
    harness.run_steps(2);
    harness.get_by_label("It\u{2019}s on the web: syncing first, so anything written there comes in\u{2026}");
    assert!(harness.get_by_label("Break Up").accesskit_node().is_disabled(), "not until it's synced");

    // The sync begun after it opened goes well: on it goes. (The real one,
    // to a closed port, is let finish first: finishing later, its message
    // would change the window under the test's clicks.)
    let started = harness.state().syncs_started;
    assert!(started >= 1, "a sync was started");
    for _ in 0..500 {
        if !harness.state().sync_running() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
        harness.run_steps(1);
    }
    assert!(!harness.state().sync_running(), "the real sync finished");
    assert_eq!(harness.state().syncs_started, started, "and no other began");
    harness.state_mut().sync_ok = started;
    harness.run_steps(2);
    harness.get_by_label("Synced with the web: anything written there is in.");
    assert!(!harness.get_by_label("Break Up").accesskit_node().is_disabled());

    // Had it failed instead: it says so, and can go ahead anyway.
    harness.state_mut().sync_ok = 0;
    harness.state_mut().sync_failed = started;
    harness.state_mut().sync_message = "Not synced: the helper couldn't be reached".into();
    harness.run_steps(2);
    harness.get_by_label_contains("Couldn\u{2019}t sync first (the helper couldn't be reached)");
    harness.get_by_label("Break Up Anyway").click();
    harness.run_steps(3);
    assert_eq!(harness.state().project.as_ref().unwrap().node(&id).unwrap().children.len(), 2);
}

#[test]
fn copy_in_the_inspector_puts_the_text_formatted_on_the_clipboard() {
    let dir = TempDir::new("copy-doc");
    let text = "# Walking\n\nI *walk* to the **harbour**.<!-- check this --> {==Slowly==}{>>too slow?<<}, with [[Alice]].\n\n> A quote.";
    let mut harness = harness(project(&dir, text));
    harness.run_steps(2);
    harness.get_by_label("Copy").click();
    harness.run_steps(2);
    let (html, plain) = super::inspector::copied_for_test(&harness.ctx).expect("copied");
    assert!(html.contains("<em>walk</em>") && html.contains("<strong>harbour</strong>"), "{html}");
    assert!(html.contains("<blockquote>") && html.contains("Walking"), "{html}");
    for left_out in ["check this", "too slow", "Alice", "**", "<!--"] {
        assert!(!html.contains(left_out) && !plain.contains(left_out), "{left_out} in {html} / {plain}");
    }
    assert!(plain.contains("I walk to the harbour."), "{plain}");
    harness.get_by_label_contains("Copied \u{201c}Untitled\u{201d}");
    if let Ok(dir) = std::env::var("SHOT_DIR") {
        harness.render().unwrap().save(format!("{dir}/copy.png")).unwrap();
    }
}

#[test]
fn a_folders_cards_can_be_filtered_by_keyword_and_show_where_theyre_published() {
    let dir = TempDir::new("keyword-filter");
    let mut p = project(&dir, "");
    let m = Place::Into("manuscript".into());
    let one = p.add_folder(&m, "Chapter One").unwrap();
    let two = p.add_folder(&m, "Chapter Two").unwrap();
    let mut add = |folder: &String, title: &str, keywords: &[&str], url: &str| {
        let id = p.add_document(&Place::Into(folder.clone()), title).unwrap();
        let meta = crate::project::Meta { keywords: keywords.iter().map(|k| k.to_string()).collect(), url: url.into(), ..Default::default() };
        p.set_meta(&id, meta);
        id
    };
    add(&one, "Walking", &["travel"], "myblog.example.com/walking");
    add(&one, "Weather", &["home"], "");
    add(&two, "Trains", &["Travel", "home"], "");
    add(&two, "Rain", &[], "");
    let mut harness = harness(p);
    harness.state_mut().show_inspector = false;
    harness.state_mut().select("manuscript".into());
    harness.run_steps(3);

    // The Manuscript's corkboard shows its chapters; the menu, its keywords.
    in_view(&harness, &format!("{} Chapter One", crate::icons::FOLDER));
    harness.get_by_label("All keywords").click();
    harness.run_steps(2);
    harness.get_by_label("home  (2)");
    harness.get_by_label("travel  (2)").click();
    harness.run_steps(3);
    // From both chapters, any case.
    let ids: Vec<String> = harness.state_mut().keyword_items("manuscript", "travel").into_iter().map(|i| i.title).collect();
    assert_eq!(ids, ["Walking", "Trains"]);
    // Each once in the binder, and once on a card.
    assert_eq!(harness.query_all_by_label(&format!("{} Walking", crate::icons::DOCUMENT)).count(), 2);
    assert_eq!(harness.query_all_by_label(&format!("{} Trains", crate::icons::DOCUMENT)).count(), 2);
    assert_eq!(harness.query_all_by_label(&format!("{} Weather", crate::icons::DOCUMENT)).count(), 1, "only in the binder: not tagged travel");
    harness.get_by_label("Keyword: travel");

    // Walking is published: its globe opens it.
    harness.get_by_label(crate::icons::WEB).click();
    harness.run_steps(2);
    assert!(super::inspector::opened_for_test().contains(&"https://myblog.example.com/walking".to_owned()));

    // Back to everything.
    harness.get_by_label("Keyword: travel").click();
    harness.run_steps(2);
    harness.get_by_label("All keywords").click();
    harness.run_steps(3);
    in_view(&harness, &format!("{} Chapter Two", crate::icons::FOLDER));
    if let Ok(dir) = std::env::var("SHOT_DIR") {
        harness.get_by_label("All keywords").click();
        harness.run_steps(2);
        harness.get_by_label("travel  (2)").click();
        harness.run_steps(3);
        harness.render().unwrap().save(format!("{dir}/keywords.png")).unwrap();
    }
}

#[test]
fn an_outline_row_is_dragged_by_its_grip() {
    let dir = TempDir::new("outline-grip");
    let (p, chapter, _) = chapter_project(&dir);
    let mut harness = harness(p);
    harness.state_mut().show_inspector = false;
    harness.state_mut().select(chapter.clone());
    harness.run_steps(3);
    harness.get_by_label("Outline").click();
    harness.run_steps(3);
    // The grip: in the strip left of the title.
    let harbour = in_view(&harness, &format!("{} Harbour", crate::icons::DOCUMENT)).rect();
    let grip = egui::pos2(harbour.left() - 12.0, harbour.center().y + 8.0);
    // To the top edge of Arrival's row: before it.
    let arrival = in_view(&harness, &format!("{} Arrival", crate::icons::DOCUMENT)).rect();
    drag_points(&mut harness, grip, egui::pos2(arrival.center().x, arrival.top() - 4.0));
    assert_eq!(chapter_titles(&harness, &chapter), ["Harbour", "Arrival", "Letter"]);
    if let Ok(dir) = std::env::var("SHOT_DIR") {
        harness.event(egui::Event::PointerMoved(egui::pos2(990.0, 690.0)));
        harness.run_steps(2);
        harness.render().unwrap().save(format!("{dir}/grip.png")).unwrap();
    }
}

#[test]
fn a_labels_colour_is_picked_from_the_swatches() {
    let dir = TempDir::new("label-colours");
    let mut harness = harness(project(&dir, ""));
    harness.state_mut().show_inspector = false;
    harness.state_mut().editing_labels = true;
    harness.run_steps(2);
    // The first label's dot opens the swatches; pick one of the new ones.
    let dot = harness.get_all_by_label("\u{25cf}").next().unwrap().rect().center();
    harness.event(egui::Event::PointerMoved(dot));
    harness.run_steps(1);
    for pressed in [true, false] {
        harness.event(egui::Event::PointerButton { pos: dot, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE });
        harness.run_steps(1);
    }
    harness.run_steps(2);
    if let Ok(dir) = std::env::var("SHOT_DIR") {
        harness.render().unwrap().save(format!("{dir}/swatches.png")).unwrap();
    }
    harness.get_by_label("Burgundy").click();
    harness.run_steps(2);
    let labels = &harness.state().project.as_ref().unwrap().manifest.labels;
    assert_eq!(labels[0].color, 12);
    assert_eq!(super::inspector::label_color(12), egui::Color32::from_rgb(0xA8, 0x32, 0x5E));
    assert!(harness.state().manifest_dirty);
}

// ----- the toolbar -------------------------------------------------------------------

/// Where the toolbar button named `name` is drawn.
fn button_rect(harness: &Harness<'static, WriterApp>, name: &str) -> egui::Rect {
    harness.get_by_label(name).rect()
}

#[test]
fn a_narrow_toolbar_shows_icons_only_and_nothing_overlaps() {
    let dir = TempDir::new("narrow-toolbar");
    let mut harness = harness(project(&dir, "The ferry had gone."));
    harness.set_size(egui::vec2(1400.0, 700.0));
    harness.run_steps(3);
    let wide = harness.state().toolbar_full_width;
    assert!(wide > 0.0 && wide < 1400.0, "names fit at 1400 ({wide})");
    let named = button_rect(&harness, "Compile\u{2026}").width();

    harness.set_size(egui::vec2(640.0, 700.0));
    harness.run_steps(3);
    let compile = button_rect(&harness, "Compile\u{2026}");
    assert!(compile.width() < named, "icon only ({} vs {named})", compile.width());
    let folder = button_rect(&harness, "New Folder");
    assert!(folder.right() < compile.left(), "new folder {folder:?} clear of compile {compile:?}");

    // Still the same buttons, by name.
    let before = harness.state().show_inspector;
    harness.get_by_label("Inspector").click();
    harness.run_steps(2);
    assert_ne!(harness.state().show_inspector, before, "the icon toggles the inspector");

    // Wide again: names come back.
    harness.set_size(egui::vec2(1400.0, 700.0));
    harness.run_steps(3);
    assert_eq!(button_rect(&harness, "Compile\u{2026}").width(), named);
}

#[test]
fn the_card_files_bottom_half_flips_back_one() {
    let dir = TempDir::new("card-file-bottom");
    let first = Project::create(&dir.0.join("Alder"), "Alder Street").unwrap();
    let mut harness = harness(first);
    let second = Project::create(&dir.0.join("Bellingham"), "Bellingham").unwrap();
    harness.state_mut().set_project(second);
    harness.state_mut().settings.start_view = crate::app::settings_ui::StartView::CardFile;
    harness.state_mut().close_project();
    harness.run_steps(3);
    // Nothing flipped past yet: the bottom half is just the file's back.
    assert_eq!(harness.query_all_by_label_contains("Back to").count(), 0);

    harness.key_press(egui::Key::ArrowRight);
    harness.run_steps(15);
    harness.get_by_label_contains("Bellingham,");
    harness.get_by_label("Back to Alder Street").click();
    harness.run_steps(15);
    harness.get_by_label_contains("Alder Street,");
    assert_eq!(harness.query_all_by_label_contains("Back to").count(), 0);
}

#[test]
fn move_to_trash_is_only_in_the_binders_menu() {
    let dir = TempDir::new("trash-in-binder");
    let mut harness = harness(project(&dir, "The ferry had gone."));
    assert_eq!(harness.query_all_by_label_contains("Move to Trash").count(), 0, "not on the toolbar");
    harness.get_by_label("More\u{2026}").click();
    harness.run_steps(2);
    assert_eq!(harness.query_all_by_label_contains("Move to Trash").count(), 0, "not in More\u{2026}");
    // Highlight Repeated Words is in App Settings (and \u{2325}\u{2318}R), not here.
    assert_eq!(harness.query_all_by_label_contains("Highlight Repeated Words").count(), 0);
}

#[test]
fn the_default_target_for_new_documents_is_a_project_setting() {
    let dir = TempDir::new("default-target-ui");
    let mut harness = harness(project(&dir, ""));
    harness.key_press_modifiers(sloth_core::keys::OPT_CMD, egui::Key::Comma);
    harness.run_steps(4);
    harness.get_by(|n| n.placeholder() == Some("e.g. 1500")).focus();
    harness.run_steps(1);
    harness.event(egui::Event::Text("1,200".into()));
    harness.run_steps(3);
    assert_eq!(harness.state().project.as_ref().unwrap().manifest.goals.document, Some(1200));
}

#[test]
fn targets_for_all_inside_and_from_the_web() {
    let dir = TempDir::new("targets-inside");
    let (mut p, chapter, scenes) = chapter_project(&dir);
    p.node_mut_for_test(&scenes[0]).meta.target_words = Some(900);
    p.manifest.goals.document = Some(1500);
    p.save().unwrap();
    let mut harness = harness(p);
    let target = |h: &Harness<'static, WriterApp>, id: &str| h.state().project.as_ref().unwrap().node(id).unwrap().meta.target_words;

    // Where there's none: the one with its own target keeps it.
    harness.state_mut().apply(BinderAction::TargetInside { id: chapter.clone(), target: Some(1500), only_missing: true, deep: false });
    harness.run_steps(2);
    assert_eq!(scenes.iter().map(|s| target(&harness, s)).collect::<Vec<_>>(), [Some(900), Some(1500), Some(1500)]);
    assert_eq!(target(&harness, &chapter), None, "not the folder itself");
    assert_eq!(harness.state().project.as_ref().unwrap().targets_inside(&chapter), Some(3900));

    // All, then none.
    harness.state_mut().apply(BinderAction::TargetInside { id: chapter.clone(), target: Some(1500), only_missing: false, deep: false });
    assert_eq!(target(&harness, &scenes[0]), Some(1500));
    harness.state_mut().apply(BinderAction::TargetInside { id: chapter.clone(), target: None, only_missing: false, deep: false });
    assert!(scenes.iter().all(|s| target(&harness, s).is_none()));

    // A document written on the web starts with the default too.
    assert!(harness.state_mut().add_ipad_scene("From the phone", "Written on the train."));
    let project = harness.state().project.as_ref().unwrap();
    let web = project.manifest.binder[0].children.iter().find(|n| n.title == "From the phone").unwrap();
    assert_eq!(web.meta.target_words, Some(1500));
    assert!(web.meta.on_ipad);
}

#[test]
fn a_folder_without_a_target_shows_its_documents_added_up() {
    let dir = TempDir::new("summed-target");
    let (mut p, chapter, scenes) = chapter_project(&dir);
    for s in &scenes {
        p.node_mut_for_test(s).meta.target_words = Some(1000);
    }
    p.save().unwrap();
    let mut harness = harness(p);
    harness.state_mut().select(chapter);
    harness.run_steps(3);
    harness.get_by_label("3,000 inside");
    if let Ok(dir) = std::env::var("SHOT_DIR") {
        harness.render().unwrap().save(format!("{dir}/summed-target.png")).unwrap();
    }
}

// ----- research files ----------------------------------------------------------

#[test]
fn research_files_show_where_the_editor_is() {
    let dir = TempDir::new("research-files");
    let outside = TempDir::new("research-files-outside");
    fs::create_dir_all(&outside.0).unwrap();
    // A picture: a small gradient.
    let png = outside.0.join("Harbour.png");
    image::RgbaImage::from_fn(120, 80, |x, y| image::Rgba([(x * 2) as u8, (y * 3) as u8, 160, 255])).save(&png).unwrap();
    // A PDF, made by compile (if there's a font to make one with).
    let pdf = outside.0.join("Timetable.pdf");
    let manuscript = crate::compile::Manuscript {
        title: "Timetable".into(),
        chapters: vec![crate::compile::Chapter { heading: "Sailings".into(), scenes: vec!["The ferry leaves at nine.".into()] }],
        ..Default::default()
    };
    let have_pdf = crate::compile_pdf::to_pdf(&manuscript, &Default::default()).map(|(b, _)| fs::write(&pdf, b).unwrap()).is_ok();

    let mut p = project(&dir, "words");
    let research = Place::Into("research".into());
    let picture = p.add_file(&research, &png, "").unwrap();
    let paper = have_pdf.then(|| p.add_file(&research, &pdf, "").unwrap());
    let mut harness = harness(p);

    // The picture, and the inspector says what it is.
    harness.state_mut().select(picture.clone());
    harness.run_steps(4);
    harness.get_by_label("Open in Its Own App");
    harness.get_by_label_contains("Picture \u{b7} ");
    assert!(harness.state_mut().current().is_none(), "nothing to edit");
    if let Ok(dir) = std::env::var("SHOT_DIR") {
        harness.render().unwrap().save(format!("{dir}/picture.png")).unwrap();
    }

    // The PDF: its pages, drawn as they come.
    if let Some(paper) = paper {
        harness.state_mut().select(paper);
        for _ in 0..40 {
            harness.run_steps(2);
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
        harness.get_by_label_contains("PDF \u{b7} ");
        if let Ok(dir) = std::env::var("SHOT_DIR") {
            harness.render().unwrap().save(format!("{dir}/pdf.png")).unwrap();
        }
    }

    // Not on this computer (synced from another): it says so.
    fs::remove_file(dir.0.join("Research Files/Harbour.png")).unwrap();
    harness.state_mut().select(picture);
    harness.run_steps(3);
    harness.get_by_label("Not on this computer");
    harness.get_by_label("Find the File\u{2026}");
}

// ----- card sizes ------------------------------------------------------------

#[test]
fn corkboard_cards_come_in_three_sizes() {
    let dir = TempDir::new("card-sizes");
    let mut p = project(&dir, "The ferry had gone.");
    for title in ["Arrival", "The Letter", "Storm", "Morning"] {
        p.add_document(&Place::Into("manuscript".into()), title).unwrap();
    }
    let mut harness = harness(p);
    harness.state_mut().show_inspector = false;
    harness.state_mut().project_settings_open = true;
    harness.run_steps(3);
    harness.get_by_label("Large").click();
    harness.run_steps(2);
    assert_eq!(harness.state().project.as_ref().unwrap().manifest.card_size, crate::project::CardSize::Large);
    assert!(harness.state().manifest_dirty, "kept with the project");
    harness.state_mut().project_settings_open = false;
    harness.state_mut().select("manuscript".into());
    harness.run_steps(3);
    if let Ok(dir) = std::env::var("SHOT_DIR") {
        harness.render().unwrap().save(format!("{dir}/cards-large.png")).unwrap();
        harness.state_mut().project.as_mut().unwrap().manifest.card_size = crate::project::CardSize::Small;
        harness.run_steps(3);
        harness.render().unwrap().save(format!("{dir}/cards-small.png")).unwrap();
    }
    // Saved, and back as it was when the project opens again.
    harness.state_mut().save_all();
    let again = Project::open(&dir.0).unwrap();
    assert_ne!(again.manifest.card_size, crate::project::CardSize::Medium);
}

// ----- lore ----------------------------------------------------------------------

#[test]
fn worldbuilding_profile_folders_for_lore() {
    let dir = TempDir::new("lore");
    let mut harness = harness(project(&dir, ""));
    harness.state_mut().project.as_mut().unwrap().set_kind(crate::project::Kind::Lore).unwrap();
    harness.get_by_label(&format!("{} Notes", crate::icons::LIBRARY)).click_secondary();
    harness.run_steps(2);
    harness.get_by_label("New Profile Folder").hover();
    harness.run_steps(2);
    harness.get_by_label("Lore");
    if let Ok(dir) = std::env::var("SHOT_DIR") {
        harness.render().unwrap().save(format!("{dir}/lore-menu.png")).unwrap();
    }
    harness.get_by_label("Realms").click();
    harness.run_steps(3);
    harness.get_by_label(&format!("{} Realms", crate::icons::PROFILES));
    let project = Project::open(&dir.0).unwrap();
    assert_eq!(project.kind(), crate::project::Kind::Lore);
    let realms = project.profile_kind("realms").unwrap();
    assert_eq!((realms.item.as_str(), realms.sections[0].as_str()), ("Realm", "Rulers"));
}

// ----- glossary --------------------------------------------------------------------

#[test]
fn add_to_glossary_then_see_the_terms_in_the_text() {
    let dir = TempDir::new("glossary-ui");
    let mut harness = harness(project(&dir, "The ansible hummed. Mara read the ansible's log."));
    harness.state_mut().show_inspector = true;
    harness.run_steps(2);
    let first = harness.state().selected.clone().unwrap();
    let tab = harness.state_mut().current().unwrap().id;
    let ctx = harness.ctx.clone();
    sloth_core::editor::set_selection(&ctx, tab, 4..11); // "ansible"

    // Right-click → Add to Glossary…: the box, with the term in it.
    harness.get_by_label("Document text").click_secondary();
    harness.run_steps(2);
    harness.get_by_label("Add to Glossary\u{2026}").click();
    harness.run_steps(3);
    assert_eq!(harness.state().glossary_edit.as_ref().map(|e| e.term.as_str()), Some("ansible"));
    harness.event(egui::Event::Text("A device that sends messages at once.".into()));
    harness.run_steps(1);
    if let Ok(dir) = std::env::var("SHOT_DIR") {
        harness.render().unwrap().save(format!("{dir}/glossary-add.png")).unwrap();
    }
    harness.get_by_label("Add").click();
    harness.run_steps(3);

    // A Glossary document in Notes, holding it.
    let (gid, glossary) = harness.state().read_glossary().expect("made");
    assert_eq!(glossary.find("Ansible").unwrap().definition, "A device that sends messages at once.");
    let project = harness.state().project.as_ref().unwrap();
    assert_eq!(project.role_of(&gid), Some(crate::project::Role::Notes));
    assert_eq!(project.node(&gid).unwrap().title, "Glossary");

    // Glossary Terms on: both places it comes up (not inside "ansible's").
    harness.get_by_label("Glossary Terms").click();
    harness.run_steps(3);
    assert_eq!(harness.state().glossary_terms_in.as_deref(), Some(first.as_str()));
    let found: Vec<std::ops::Range<usize>> = harness.state().glossary_marks_found();
    assert_eq!(found, vec![4..11], "whole words only");
    if let Ok(dir) = std::env::var("SHOT_DIR") {
        harness.render().unwrap().save(format!("{dir}/glossary-terms.png")).unwrap();
    }

    // To another document: off.
    harness.state_mut().select(gid.clone());
    harness.run_steps(2);
    assert!(harness.state().glossary_terms_in.is_none());
    // The glossary itself: its count, sorted already.
    harness.get_by_label("The glossary: 1 term");
}

// ----- build a plot ----------------------------------------------------------------

#[test]
fn build_a_plot_walks_the_beats_into_a_document_in_notes() {
    let dir = TempDir::new("plot-ui");
    let mut harness = harness(project(&dir, "Chapter one."));
    harness.state_mut().start_plot(None);
    harness.run_steps(3);
    if let Ok(dir) = std::env::var("SHOT_DIR") {
        harness.render().unwrap().save(format!("{dir}/plot-choose.png")).unwrap();
    }
    // Story Circle is picked to begin with.
    harness.get_by_label("Begin").click();
    harness.run_steps(3);
    assert_eq!(harness.state_mut().open_walk().unwrap().step, 0);
    harness.event(egui::Event::Text("Mara, who has never crossed the river.".into()));
    harness.run_steps(1);
    harness.get_by_label("Next").click();
    harness.run_steps(3);
    assert_eq!(harness.state_mut().open_walk().unwrap().step, 1);
    if let Ok(dir) = std::env::var("SHOT_DIR") {
        harness.render().unwrap().save(format!("{dir}/plot-beat.png")).unwrap();
    }

    // Closed part way: open again where it was, the answer kept.
    harness.state_mut().open_walk().unwrap().open = false;
    harness.run_steps(2);
    harness.state_mut().start_plot(None);
    harness.run_steps(3);
    assert_eq!(harness.state_mut().open_walk().unwrap().step, 1);
    harness.get_by_label("Back").click();
    harness.run_steps(3);
    assert_eq!(harness.state_mut().open_walk().unwrap().answers[0], "Mara, who has never crossed the river.");

    // Make It Now: a document in Notes, opened, the rest headings to fill.
    harness.get_by_label("Make It Now").click();
    harness.run_steps(3);
    assert!(harness.state().walks.is_empty());
    let id = harness.state().selected.clone().unwrap();
    let project = harness.state().project.as_ref().unwrap();
    assert_eq!(project.role_of(&id), Some(crate::project::Role::Notes));
    assert_eq!(project.node(&id).unwrap().title, "Plot: Story Circle");
    let text = current_text(&mut harness).unwrap();
    assert!(text.contains("# You\n<!-- "), "{text}");
    assert!(text.contains("-->\nMara, who has never crossed the river.\n"));
    assert!(text.contains("\n# Change\n"));
}

#[test]
fn snowflake_characters_become_profiles_and_break_up_gives_synopses() {
    let dir = TempDir::new("plot-snowflake");
    let mut harness = harness(project(&dir, "Chapter one."));
    // Mara has a profile already; Old Tam doesn't.
    let mara = {
        let project = harness.state_mut().project.as_mut().unwrap();
        project.add_document(&Place::Into(crate::project::CHARACTERS.into()), "Mara").unwrap()
    };
    harness.state_mut().start_plot(None);
    harness.run_steps(2);
    let snowflake = crate::plot::GUIDES.iter().position(|s| s.name == "The Snowflake Method").unwrap();
    {
        let plot = harness.state_mut().open_walk().unwrap();
        plot.picked = snowflake;
    }
    harness.run_steps(3);
    harness.get_by_label("Begin").click();
    harness.run_steps(3);
    {
        let plot = harness.state_mut().open_walk().unwrap();
        plot.answers[0] = "A ferryman's daughter crosses the river her family won't.".into();
        plot.headings[0] = "The Crossing".into();
        plot.step = 2;
    }
    harness.run_steps(2);
    harness.get_by_label("Each becomes a character profile (unless there's one already), linked from the plot.");
    harness.event(egui::Event::Text("Mara: wants to cross\nOld Tam: the ferryman who won't".into()));
    harness.run_steps(1);
    if let Ok(dir) = std::env::var("SHOT_DIR") {
        harness.render().unwrap().save(format!("{dir}/plot-characters.png")).unwrap();
    }
    harness.get_by_label("Make It Now").click();
    harness.run_steps(3);

    // One new profile (Old Tam, with his line); Mara's was there already.
    let id = harness.state().selected.clone().unwrap();
    let project = harness.state().project.as_ref().unwrap();
    let names: Vec<&str> = project.profile_items(crate::project::CHARACTERS).iter().map(|n| n.title.as_str()).collect();
    assert_eq!(names, ["Mara", "Old Tam"]);
    let tam = project.profile_items(crate::project::CHARACTERS)[1].id.clone();
    assert_eq!(fs::read_to_string(project.file_path(&tam).unwrap()).unwrap(), "the ferryman who won't\n");
    assert!(project.file_path(&mara).is_some());
    let text = current_text(&mut harness).unwrap();
    assert!(text.contains("\n# The Crossing\n<!-- Beat: One Sentence \u{2014} "), "{text}");
    assert!(text.contains("-->\n[[Mara]]: wants to cross\n[[Old Tam]]: the ferryman who won't\n"), "{text}");

    // Break Up: each beat a document, its note the synopsis.
    let ctx = harness.ctx.clone();
    harness.state_mut().break_up(&ctx, &id, crate::breakup::BreakAt::Headings(1), false, 0.0);
    harness.run_steps(3);
    let project = harness.state().project.as_ref().unwrap();
    let pieces = &project.node(&id).unwrap().children;
    assert_eq!(pieces[0].title, "The Crossing");
    assert!(pieces[0].meta.synopsis.starts_with("One Sentence \u{2014} The whole novel in a sentence"), "{}", pieces[0].meta.synopsis);
    let first = fs::read_to_string(project.file_path(&pieces[0].id).unwrap()).unwrap();
    assert_eq!(first.trim_end(), "A ferryman's daughter crosses the river her family won't.");
}

#[test]
fn a_plot_built_into_a_document_goes_on_its_end_and_tags_get_profiles() {
    let dir = TempDir::new("plot-into");
    let mut harness = harness(project(&dir, "My notes so far.\n\n"));
    let doc = harness.state().selected.clone().unwrap();
    // Mara has a profile already.
    harness.state_mut().project.as_mut().unwrap().add_document(&Place::Into(crate::project::CHARACTERS.into()), "Mara").unwrap();

    harness.state_mut().start_plot(Some(doc.clone()));
    harness.run_steps(3);
    harness.get_by_label("Added to the end of Untitled");
    harness.get_by_label("Begin").click();
    harness.run_steps(3);
    harness.get_by_label_contains("Tag anyone or anything [[like this]]");
    harness.state_mut().open_walk().unwrap().answers[0] =
        "[[Mara|-2]] and [[Old Tam]] at [[Location: The Harbour]], with the [[Spell: Firebind]].".into();
    harness.run_steps(1);
    harness.get_by_label("Make It Now").click();
    harness.run_steps(3);

    assert_eq!(harness.state().selected.as_deref(), Some(doc.as_str()));
    let text = current_text(&mut harness).unwrap();
    assert!(text.starts_with("My notes so far.\n\n<!-- Story Circle, "), "{text}");
    assert!(text.contains("-->\n[[Mara|-2]] and [[Old Tam]]"), "{text}");
    let project = harness.state().project.as_ref().unwrap();
    assert_eq!(project.role_of(&doc), Some(crate::project::Role::Manuscript), "no new plot document");
    let titles = |kind: &str| project.profile_items(kind).iter().map(|n| n.title.clone()).collect::<Vec<_>>();
    assert_eq!(titles(crate::project::CHARACTERS), ["Mara", "Old Tam"]);
    let locations = project.profile_kinds().iter().find(|k| k.item == "Location").unwrap().id.clone();
    assert_eq!(titles(&locations), ["The Harbour"]);
    // Not a kind: a note, which the tag links to.
    let spell = crate::references::resolve(project, "Spell: Firebind").unwrap();
    assert_eq!(project.role_of(&spell.id), Some(crate::project::Role::Notes));
    assert_eq!(
        harness.state().status.as_ref().map(|(m, _)| m.as_str()),
        Some("Story Circle added to the end of Untitled, with 2 new profiles and a new note")
    );
}

#[test]
fn build_a_character_fills_their_profile_and_comes_back_to_revise() {
    let dir = TempDir::new("character-walk");
    let mut harness = harness(project(&dir, "Chapter one."));
    // A new character, from the Characters folder's menu.
    harness.state_mut().start_character(None);
    harness.run_steps(3);
    if let Ok(dir) = std::env::var("SHOT_DIR") {
        harness.render().unwrap().save(format!("{dir}/character-choose.png")).unwrap();
    }
    harness.state_mut().open_walk().unwrap().title = "Mara".into();
    harness.run_steps(2);
    harness.get_by_label("Begin").click();
    harness.run_steps(3);
    {
        let walk = harness.state_mut().open_walk().unwrap();
        assert_eq!(walk.answers.len(), 5, "Quick Sketch");
        walk.answers[0] = "To cross the river".into();
        walk.answers[3] = "Short words; never says sorry.".into();
        walk.step = 4;
    }
    harness.run_steps(3);
    if let Ok(dir) = std::env::var("SHOT_DIR") {
        harness.render().unwrap().save(format!("{dir}/character-step.png")).unwrap();
    }
    harness.get_by_label("Save to Profile").click();
    harness.run_steps(3);
    assert!(harness.state().walks.is_empty());
    let id = harness.state().selected.clone().unwrap();
    let project = harness.state().project.as_ref().unwrap();
    assert_eq!(project.node(&id).unwrap().title, "Mara");
    assert_eq!(project.profile_of(&id).map(|k| k.id.as_str()), Some(crate::project::CHARACTERS));
    let text = fs::read_to_string(project.file_path(&id).unwrap()).unwrap();
    assert!(text.contains("## Motivations\n\n**Wants:** To cross the river"), "{text}");
    assert!(text.contains("## Voice\n\n**Voice:** Short words; never says sorry."), "{text}");

    // Again, from her own menu: a new walk, her answers back.
    harness.state_mut().start_character(Some(id.clone()));
    harness.run_steps(2);
    harness.get_by_label("For Mara");
    harness.get_by_label("Begin").click();
    harness.run_steps(3);
    assert_eq!(harness.state_mut().open_walk().unwrap().answers[0], "To cross the river");
}

#[test]
fn build_an_essay_makes_a_draft_beside_the_selection() {
    let dir = TempDir::new("essay-walk");
    let mut harness = harness(project(&dir, "An older essay."));
    let first = harness.state().selected.clone().unwrap();
    harness.state_mut().start_essay(Some(first.clone()));
    harness.run_steps(3);
    if let Ok(dir) = std::env::var("SHOT_DIR") {
        harness.render().unwrap().save(format!("{dir}/essay-choose.png")).unwrap();
    }
    harness.get_by_label("Begin").click();
    harness.run_steps(3);
    let n = {
        let walk = harness.state_mut().open_walk().unwrap();
        let n = walk.answers.len();
        walk.answers[0] = "Timetables are promises nobody keeps.".into();
        walk.answers[1] = "Every ferry timetable lies.".into();
        walk.answers[n - 3] = "The Timetable Lies\nNobody Keeps Time".into();
        walk.answers[n - 2] = "900".into();
        walk.answers[n - 1] = "ferries, time".into();
        walk.step = n - 3;
        n
    };
    harness.run_steps(3);
    // The titles to pick from.
    harness.get_by_label("Nobody Keeps Time").click();
    harness.run_steps(2);
    if let Ok(dir) = std::env::var("SHOT_DIR") {
        harness.render().unwrap().save(format!("{dir}/essay-title.png")).unwrap();
    }
    harness.state_mut().open_walk().unwrap().step = n - 1;
    harness.run_steps(2);
    harness.get_by_label("Make the Essay").click();
    harness.run_steps(3);

    let id = harness.state().selected.clone().unwrap();
    let project = harness.state().project.as_ref().unwrap();
    let node = project.node(&id).unwrap();
    assert_eq!(node.title, "Nobody Keeps Time");
    assert_eq!(node.meta.synopsis, "Timetables are promises nobody keeps.");
    assert_eq!(node.meta.target_words, Some(900));
    assert_eq!(node.meta.keywords, ["ferries", "time"]);
    assert_eq!(project.parent_of(&id).map(|p| p.id.clone()), project.parent_of(&first).map(|p| p.id.clone()));
    let text = current_text(&mut harness).unwrap();
    assert!(text.starts_with("<!-- Part: Hook \u{2014} "), "{text}");
    assert!(text.contains("-->\nEvery ferry timetable lies.\n"));
}

// ----- tracker ---------------------------------------------------------------------

#[test]
fn the_tracker_shows_whos_where_and_how_threads_open_and_close() {
    use crate::presence::{Cell, Issue};
    use crate::project::{CHARACTERS, THREADS, ThreadMark};
    let dir = TempDir::new("tracker");
    let mut harness = harness(project(&dir, "Mara waits at the quay."));
    let first = harness.state().selected.clone().unwrap();
    let (mara, tam, ferry, letter, scenes) = {
        let project = harness.state_mut().project.as_mut().unwrap();
        let mara = project.add_document(&Place::Into(CHARACTERS.into()), "Mara Tellin").unwrap();
        let tam = project.add_document(&Place::Into(CHARACTERS.into()), "Old Tam").unwrap();
        fs::write(project.file_path(&tam).unwrap(), "The ferryman.\n\n## Also known as\n\nthe ferryman\n").unwrap();
        let preset = crate::project::profile_presets().into_iter().map(|(k, _)| k).find(|k| k.id == THREADS).unwrap();
        project.add_profile_folder(preset).unwrap();
        let ferry = project.add_document(&Place::Into(THREADS.into()), "Who sank the ferry?").unwrap();
        let letter = project.add_document(&Place::Into(THREADS.into()), "What's in the letter?").unwrap();
        let chapter = project.add_folder(&Place::Into("manuscript".into()), "Chapter One").unwrap();
        let mut scenes = vec![first.clone()];
        project.move_node(&first, &Place::Into(chapter.clone())).unwrap();
        for (i, text) in ["The quay was empty.", "Rain.", "Mara found the letter.", "The ferryman laughed."].iter().enumerate() {
            let id = project.add_document(&Place::Into(chapter.clone()), &format!("Scene {}", i + 2)).unwrap();
            fs::write(project.file_path(&id).unwrap(), text).unwrap();
            scenes.push(id);
        }
        // Mara's in the first scene; the ferry opens there and closes in the last.
        let mut meta = project.node(&scenes[0]).unwrap().meta.clone();
        meta.links.insert(CHARACTERS.into(), vec![mara.clone()]);
        meta.links.insert(THREADS.into(), vec![ferry.clone(), letter.clone()]);
        meta.threads.insert(ferry.clone(), ThreadMark::Opens);
        meta.threads.insert(letter.clone(), ThreadMark::Opens);
        project.set_meta(&scenes[0], meta);
        let mut meta = project.node(&scenes[4]).unwrap().meta.clone();
        meta.links.insert(THREADS.into(), vec![ferry.clone()]);
        meta.threads.insert(ferry.clone(), ThreadMark::Closes);
        project.set_meta(&scenes[4], meta);
        project.save().unwrap();
        (mara, tam, ferry, letter, scenes)
    };
    let _ = (&ferry, &letter);

    // The Manuscript, ⌘4.
    harness.state_mut().select("manuscript".into());
    harness.run_steps(2);
    harness.state_mut().folder_views.insert("manuscript".into(), super::views::FolderView::Tracker);
    harness.run_steps(3);
    if let Ok(dir) = std::env::var("SHOT_DIR") {
        harness.render().unwrap().save(format!("{dir}/tracker-characters.png")).unwrap();
    }
    let rows = harness.state().tracker_rows();
    let (_, mara_cells, _) = rows.iter().find(|(t, ..)| t == "Mara Tellin").unwrap();
    assert_eq!(mara_cells, &[Cell::In, Cell::Empty, Cell::Empty, Cell::Mentioned, Cell::Empty]);
    let (_, tam_cells, _) = rows.iter().find(|(t, ..)| t == "Old Tam").unwrap();
    assert_eq!(tam_cells, &[Cell::Empty, Cell::Empty, Cell::Empty, Cell::Empty, Cell::Mentioned], "by Also known as");

    // ⌥-click Tam's square in the first scene: he's in it now.
    harness.state_mut().toggle_in_scene_for_test(&scenes[0], CHARACTERS, &tam);
    assert!(harness.state().project.as_ref().unwrap().node(&scenes[0]).unwrap().meta.links[CHARACTERS].contains(&tam));
    let _ = mara;

    // Threads: the letter's never closed.
    harness.state_mut().tracker_kind = Some(THREADS.into());
    harness.state_mut().tracker = None;
    harness.run_steps(3);
    if let Ok(dir) = std::env::var("SHOT_DIR") {
        harness.render().unwrap().save(format!("{dir}/tracker-threads.png")).unwrap();
    }
    let rows = harness.state().tracker_rows();
    let (_, cells, issues) = rows.iter().find(|(t, ..)| t == "Who sank the ferry?").unwrap();
    assert_eq!(cells, &[Cell::Opens, Cell::Empty, Cell::Empty, Cell::Empty, Cell::Closes]);
    assert!(issues.is_empty());
    let (_, _, issues) = rows.iter().find(|(t, ..)| t == "What's in the letter?").unwrap();
    assert_eq!(issues, &[Issue::NeverClosed]);

    // In the first scene's inspector: the threads, with what the scene does to them.
    harness.state_mut().show_inspector = true;
    harness.state_mut().select(scenes[0].clone());
    harness.run_steps(3);
    // Its pill's name; its \u{25bc} (the ferry's is first, in binder order) sets the mark.
    harness.get_by_label("Opens: Who sank the ferry?");
    harness.get_all_by_label("\u{25bc}").next().unwrap().click();
    harness.run_steps(2);
    harness.get_by_label("Closes here").click();
    harness.run_steps(3);
    let project = harness.state().project.as_ref().unwrap();
    assert_eq!(project.node(&scenes[0]).unwrap().meta.threads.get(&ferry), Some(&ThreadMark::Closes));
}

#[test]
fn the_tracker_plans_with_notes_and_new_scenes() {
    use crate::project::CHARACTERS;
    let dir = TempDir::new("tracker-plan");
    let mut harness = harness(project(&dir, "Mara waits at the quay."));
    let first = harness.state().selected.clone().unwrap();
    let (mara, second) = {
        let project = harness.state_mut().project.as_mut().unwrap();
        let mara = project.add_document(&Place::Into(CHARACTERS.into()), "Mara Tellin").unwrap();
        let second = project.add_document(&Place::After(first.clone()), "The Storm").unwrap();
        fs::write(project.file_path(&second).unwrap(), "Rain on the slates.").unwrap();
        project.save().unwrap();
        (mara, second)
    };
    harness.state_mut().select("manuscript".into());
    harness.run_steps(2);
    harness.state_mut().folder_views.insert("manuscript".into(), super::views::FolderView::Tracker);
    harness.run_steps(3);

    // A note where Mara isn't in the scene: planned, not in it.
    harness.state_mut().tracker_act(super::tracker_ui::Act::Note { scene: second.clone(), profile: mara.clone(), at: egui::Pos2::ZERO }, CHARACTERS);
    harness.run_steps(2);
    type_text(&mut harness, "Finds the forged letter");
    harness.get_by_label("Save").click();
    harness.run_steps(3);
    let meta = harness.state().project.as_ref().unwrap().node(&second).unwrap().meta.clone();
    assert_eq!(meta.plan.get(&mara).map(String::as_str), Some("Finds the forged letter"));
    assert!(!meta.links.contains_key(CHARACTERS), "a note doesn't put her in the scene");

    // The Storm's written, so the note there is a warning: she isn't in it.
    harness.run_steps(2);
    let rows = harness.state().tracker_rows();
    assert_eq!(rows[0].2, [crate::presence::Issue::NotIn(vec![1])]);
    if let Ok(dir) = std::env::var("SHOT_DIR") {
        harness.render().unwrap().save(format!("{dir}/tracker-not-in.png")).unwrap();
    }
    // Her row's rules: don't warn about notes. Then back on.
    let rules = crate::project::TrackRules { ignore_notes: true, ..Default::default() };
    harness.state_mut().tracker_act(super::tracker_ui::Act::Rules { profile: mara.clone(), rules: rules.clone() }, CHARACTERS);
    harness.run_steps(2);
    assert!(harness.state().tracker_rows()[0].2.is_empty());
    assert_eq!(harness.state().project.as_ref().unwrap().node(&mara).unwrap().meta.tracker, rules);
    harness.state_mut().tracker_act(super::tracker_ui::Act::Rules { profile: mara.clone(), rules: Default::default() }, CHARACTERS);
    harness.run_steps(2);

    // Notes shown: wide squares with the note in them.
    harness.state_mut().tracker_notes = true;
    harness.run_steps(3);
    if let Ok(dir) = std::env::var("SHOT_DIR") {
        harness.render().unwrap().save(format!("{dir}/tracker-notes.png")).unwrap();
    }

    // A planned scene at the end: no words, so a hollow column.
    harness.state_mut().tracker_act(super::tracker_ui::Act::NewScene { place: Place::After(second.clone()), at: egui::Pos2::ZERO }, CHARACTERS);
    harness.run_steps(2);
    type_text(&mut harness, "The Ferry");
    harness.get_by_label("Add Scene").click();
    harness.run_steps(3);
    let planned: Vec<bool> = harness.state().tracker_columns().into_iter().map(|(_, p)| p).collect();
    assert_eq!(planned, [false, false, true]);
    assert_eq!(harness.state().tracker_columns()[2].0, "The Ferry");

    // Drag the ferry to the front: before the first scene. To where it is: nothing.
    assert_eq!(harness.state().tracker_drop(2, 3), None);
    let place = harness.state().tracker_drop(2, 0).unwrap();
    assert!(matches!(&place, Place::Before(id) if *id == first));
    let ferry = harness.state().project.as_ref().unwrap().documents_under("manuscript").into_iter().find(|n| n.title == "The Ferry").unwrap().id.clone();
    harness.state_mut().tracker_act(super::tracker_ui::Act::Move { scene: ferry, place }, CHARACTERS);
    harness.run_steps(3);
    assert_eq!(harness.state().tracker_columns()[0], ("The Ferry".to_owned(), true));

    // In the scene's inspector: the note, and a way to put her in.
    harness.state_mut().show_inspector = true;
    harness.state_mut().select(second.clone());
    harness.run_steps(3);
    harness.get_by_label("Add").click();
    harness.run_steps(3);
    let meta = harness.state().project.as_ref().unwrap().node(&second).unwrap().meta.clone();
    assert_eq!(meta.links[CHARACTERS], vec![mara.clone()]);
}

// ----- short stories -------------------------------------------------------------

#[test]
fn a_short_story_shows_its_length_and_bookends() {
    let dir = TempDir::new("short-story");
    let story = "The quay was empty.\n\nRain on the slates.\n\nThe quay was full, at last.\n";
    let mut harness = harness(project(&dir, story));
    let id = harness.state().selected.clone().unwrap();
    harness.run_steps(3);
    // Not a short fiction project: no length.
    assert!(harness.query_by_label("Flash fiction").is_none());

    harness.state_mut().project.as_mut().unwrap().set_kind(crate::project::Kind::ShortFiction).unwrap();
    harness.run_steps(3);
    harness.get_by_label("Flash fiction");

    harness.state_mut().show_bookends = true;
    harness.run_steps(3);
    harness.get_by_label("The quay was empty.");
    harness.get_by_label("The quay was full, at last.");
    if let Ok(dir) = std::env::var("SHOT_DIR") {
        harness.render().unwrap().save(format!("{dir}/bookends.png")).unwrap();
    }
    let _ = id;
}

// ----- tools by kind --------------------------------------------------------------

#[test]
fn a_projects_kind_hides_tools_it_doesnt_need() {
    use crate::project::{Kind, ToolSet};
    let dir = TempDir::new("tools-by-kind");
    let mut harness = harness(project(&dir, "A post about walking."));
    let doc = harness.state().selected.clone().unwrap();
    harness.state_mut().show_inspector = true;
    harness.run_steps(3);
    // Writing: everything.
    harness.get_by_label("Web address");
    harness.get_by_label("Copy");

    // Poetry: no essay tools; the Tracker's gone from the folder views, and ⌘4 does nothing.
    harness.state_mut().project.as_mut().unwrap().set_kind(Kind::Poetry).unwrap();
    harness.run_steps(3);
    assert!(harness.query_by_label("Web address").is_none());
    assert!(harness.query_by_label("Copy").is_none());
    harness.state_mut().select("manuscript".into());
    harness.run_steps(3);
    harness.get_by_label("Corkboard");
    assert!(harness.query_by_label("Tracker").is_none());
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Num4);
    harness.run_steps(3);
    assert!(harness.query_by_label("Tracker").is_none());
    assert_ne!(harness.state().folder_views.get("manuscript"), Some(&super::views::FolderView::Tracker));

    // Ticked in Project Settings: back.
    harness.state_mut().project.as_mut().unwrap().set_tools(ToolSet::Story, true).unwrap();
    harness.run_steps(3);
    harness.get_by_label("Tracker");
    if let Ok(dir) = std::env::var("SHOT_DIR") {
        harness.state_mut().open_project_settings();
        harness.run_steps(4);
        harness.render().unwrap().save(format!("{dir}/project-settings-tools.png")).unwrap();
        harness.state_mut().project_settings_open = false;
        harness.run_steps(2);
    }

    // A web address already filled in stays shown.
    let p = harness.state_mut().project.as_mut().unwrap();
    p.set_meta(&doc, crate::project::Meta { url: "example.com/walking".into(), ..Default::default() });
    harness.state_mut().select(doc);
    harness.run_steps(3);
    harness.get_by_label("Web address");
}

// ----- style -----------------------------------------------------------------------

#[test]
fn style_marks_what_to_look_at_and_reports_it() {
    use crate::style::Category;
    let dir = TempDir::new("style");
    let text = "In order to leave, she walked to the quay. He waited there. They talked for an hour. It rained. She left at noon. He stayed. She walks home now.";
    let mut harness = harness(project(&dir, text));
    // (Grammar has its own test: Harper loads in the background.)
    harness.state_mut().settings.style_off.push("grammar".into());
    harness.run_steps(3);
    let visuals = egui::Visuals::dark();
    let ctx = harness.ctx.clone();
    // Off: no marks.
    assert!(harness.state_mut().with_style_marks(Vec::new(), &ctx, &visuals).is_empty());
    // ⌥⌘Y: the wordy phrase and the tense slip underlined.
    harness.key_press_modifiers(sloth_core::keys::OPT_CMD, egui::Key::Y);
    harness.run_steps(2);
    assert!(harness.state().settings.show_style);
    let marks = harness.state_mut().with_style_marks(Vec::new(), &ctx, &visuals);
    let marked: Vec<&str> = marks.iter().map(|m| &text[m.range.clone()]).collect();
    assert_eq!(marked, ["In order to", "walks"]);
    harness.get_by_label("Style shown");
    if let Ok(dir) = std::env::var("SHOT_DIR") {
        harness.render().unwrap().save(format!("{dir}/style-marks.png")).unwrap();
    }

    // The window: figures, and the kinds to look for, with counts.
    harness.state_mut().show_style_window = true;
    harness.run_steps(3);
    harness.get_by_label("Tense");
    if let Ok(dir) = std::env::var("SHOT_DIR") {
        harness.render().unwrap().save(format!("{dir}/style.png")).unwrap();
    }
    // Wordy phrases off: no longer marked.
    harness.get_by_label(Category::Wordy.name()).click();
    harness.run_steps(3);
    assert!(harness.state().settings.style_off.iter().any(|o| o == "wordy"));
    let marks = harness.state_mut().with_style_marks(Vec::new(), &ctx, &visuals);
    assert_eq!(marks.len(), 1);
}

#[test]
fn a_long_sentence_is_shaded_around_other_marks() {
    let dir = TempDir::new("style-long");
    let text = format!("{} in order to {}.", ["word"; 20].join(" "), ["more"; 12].join(" "));
    let mut harness = harness(project(&dir, &text));
    harness.state_mut().settings.show_style = true;
    harness.state_mut().settings.style_off.push("grammar".into());
    let ctx = harness.ctx.clone();
    harness.run_steps(2);
    let marks = harness.state_mut().with_style_marks(Vec::new(), &ctx, &egui::Visuals::dark());
    // Three pieces: shaded, the wordy phrase (shaded and underlined), shaded.
    assert_eq!(marks.len(), 3, "{marks:?}");
    assert_eq!(&text[marks[1].range.clone()], "in order to");
    assert!(marks.iter().all(|m| m.background != egui::Color32::TRANSPARENT));
    assert!(marks.windows(2).all(|w| w[0].range.end <= w[1].range.start), "no overlaps");
}

#[test]
fn grammar_marks_and_fixes_with_harper() {
    let dir = TempDir::new("grammar");
    let text = "Their was no ferry. She should of known better.";
    let mut harness = harness(project(&dir, text));
    harness.state_mut().settings.show_style = true;
    // Harper loads on a thread: wait for it, and for every paragraph.
    let ctx = harness.ctx.clone();
    let visuals = egui::Visuals::dark();
    let mut marks = Vec::new();
    for _ in 0..500 {
        harness.run_steps(1);
        marks = harness.state_mut().with_style_marks(Vec::new(), &ctx, &visuals);
        if marks.len() >= 2 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let marked: Vec<&str> = marks.iter().map(|m| &text[m.range.clone()]).collect();
    assert_eq!(marked, ["Their", "should of"]);
    let fixes = harness.state().style_fixes();
    assert!(fixes[1].options.contains(&"should have".to_owned()), "{fixes:?}");
    if let Ok(dir) = std::env::var("SHOT_DIR") {
        harness.render().unwrap().save(format!("{dir}/grammar.png")).unwrap();
    }

    // Right-click the first word: Harper's fixes first in the menu.
    let rect = harness.get_by_label("Document text").rect();
    let pos = rect.min + egui::vec2(14.0, 12.0);
    harness.event(egui::Event::PointerMoved(pos));
    for pressed in [true, false] {
        harness.event(egui::Event::PointerButton { pos, button: egui::PointerButton::Secondary, pressed, modifiers: egui::Modifiers::NONE });
        harness.run_steps(1);
    }
    harness.run_steps(2);
    harness.get_by_label("Ignore Suggestions Like This");
    harness.get_by_label("There").click();
    harness.run_steps(3);
    assert_eq!(current_text(&mut harness).as_deref(), Some("There was no ferry. She should of known better."));

    // Ignore Suggestions Like This (for "should of"): that rule's quiet from now on.
    let rule = fixes[1].key.clone();
    harness.state_mut().ignore_grammar_rule(rule.clone());
    let mut marks = Vec::new();
    for _ in 0..200 {
        harness.run_steps(1);
        marks = harness.state_mut().with_style_marks(Vec::new(), &ctx, &visuals);
        if marks.is_empty() {
            break;
        }
    }
    assert!(marks.is_empty(), "{marks:?}");
    assert_eq!(harness.state().settings.grammar_ignored, [rule]);
}

#[test]
fn the_projects_own_scene_break_goes_in_with_a_key_and_counts_as_one() {
    let dir = TempDir::new("scene-break");
    let mut p = project(&dir, "The ferry left.");
    p.manifest.scene_break = Some("+++".into());
    let mut harness = harness(p);
    harness.run_steps(2);
    harness.get_by_label("Document text").click();
    harness.run_steps(2);
    let tab = harness.state_mut().current().unwrap().id;
    let end = "The ferry left.".chars().count();
    sloth_core::editor::set_selection(&harness.ctx.clone(), tab, end..end);
    harness.run_steps(1);
    // ⇧⌘↩: the mark on a line of its own.
    harness.key_press_modifiers(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, egui::Key::Enter);
    harness.run_steps(2);
    harness.event(egui::Event::Text("Morning came.".into()));
    harness.run_steps(2);
    let text = current_text(&mut harness).unwrap();
    assert_eq!(text, "The ferry left.\n+++\nMorning came.");
    // Read as a scene break: Compile shows the compile mark, and Style
    // doesn't count it as a sentence.
    assert!(crate::compile::is_scene_break("+++"));
    assert_eq!(crate::style::report(&text).sentences.len(), 2);

    // Chosen in Project Settings.
    harness.state_mut().open_project_settings();
    harness.run_steps(3);
    harness.get_by_label("Scene break");
    if let Ok(dir) = std::env::var("SHOT_DIR") {
        harness.render().unwrap().save(format!("{dir}/scene-break-setting.png")).unwrap();
    }
}

#[test]
fn adverbs_offer_stronger_verbs_to_choose_keep_or_leave_alone() {
    let dir = TempDir::new("verbs");
    let text = "Walked wearily, she went home. He smiled sheepishly. She smiled slightly.";
    let mut harness = harness(project(&dir, text));
    {
        let s = harness.state_mut();
        s.settings.show_style = true;
        s.settings.style_off = vec!["grammar".into()];
        // As if Datamuse had been asked (tests never go online).
        s.verbs.store.add_looked_up("smile", "sheepishly", vec!["grin".into(), "simper".into()]);
    }
    let ctx = harness.ctx.clone();
    let visuals = egui::Visuals::dark();
    harness.run_steps(2);
    let marks = harness.state_mut().with_style_marks(Vec::new(), &ctx, &visuals);
    let marked: Vec<&str> = marks.iter().map(|m| &text[m.range.clone()]).collect();
    assert_eq!(marked, ["wearily", "sheepishly", "slightly"]);
    let fixes = harness.state().style_fixes();
    assert_eq!(&text[fixes[0].range.clone()], "Walked wearily");
    assert_eq!(fixes[0].options[0], "Trudged");
    assert_eq!(fixes[1].options, ["grinned", "simpered"]);

    // Right-click the first word: the verbs, in the text's tense.
    let rect = harness.get_by_label("Document text").rect();
    let pos = rect.min + egui::vec2(14.0, 12.0);
    harness.event(egui::Event::PointerMoved(pos));
    for pressed in [true, false] {
        harness.event(egui::Event::PointerButton { pos, button: egui::PointerButton::Secondary, pressed, modifiers: egui::Modifiers::NONE });
        harness.run_steps(1);
    }
    harness.run_steps(2);
    harness.get_by_label("Leave \u{201c}walk wearily\u{201d} Alone");
    harness.get_by_label("Edit These Suggestions\u{2026}");
    if let Ok(dir) = std::env::var("SHOT_DIR") {
        harness.render().unwrap().save(format!("{dir}/stronger-verbs-menu.png")).unwrap();
    }
    harness.get_by_label("Trudged").click();
    harness.run_steps(3);
    let now = "Trudged, she went home. He smiled sheepishly. She smiled slightly.";
    assert_eq!(current_text(&mut harness).as_deref(), Some(now));

    // Choosing a looked-up verb keeps the pair as yours, that verb first.
    harness.state_mut().verb_chosen("verbs:smile sheepishly", "simpered");
    let store = &harness.state().verbs.store;
    assert_eq!(store.yours.get("smile", "sheepishly").unwrap().options, ["simper", "grin"]);
    assert_eq!(store.looked_up.len(), 0);

    // Leave Alone: that pair isn't marked any more.
    harness.state_mut().verb_leave_alone("verbs:smile slightly");
    harness.run_steps(2);
    let marks = harness.state_mut().with_style_marks(Vec::new(), &ctx, &visuals);
    let marked: Vec<&str> = marks.iter().map(|m| &now[m.range.clone()]).collect();
    assert_eq!(marked, ["sheepishly"]);

    // The window lists yours.
    harness.state_mut().verb_action("verbs:smile sheepishly", 0);
    harness.run_steps(3);
    harness.get_by_label("Yours (2)");
    harness.get_by_label("left alone");
    if let Ok(dir) = std::env::var("SHOT_DIR") {
        harness.render().unwrap().save(format!("{dir}/stronger-verbs.png")).unwrap();
    }
}

#[test]
fn about_credits_its_maker_and_the_work_it_stands_on() {
    let dir = TempDir::new("acknowledgements");
    let mut harness = harness(project(&dir, "Text."));
    harness.state_mut().help = Some(super::about_ui::HelpPage::About);
    harness.run_steps(3);
    harness.get_by_label("Made by Brad Salomons.");
    harness.get_by_label("Acknowledgements").click();
    harness.run_steps(3);
    harness.get_by_label("Sloth Writer is made by Brad Salomons.");
    harness.get_by_label("Harper");
    harness.get_by_label("Lucide");
    if let Ok(dir) = std::env::var("SHOT_DIR") {
        harness.render().unwrap().save(format!("{dir}/acknowledgements.png")).unwrap();
    }
}

// ----- reopening a project ---------------------------------------------------------------

#[test]
fn a_project_opens_again_where_you_were() {
    let dir = TempDir::new("last-place");
    let (p, _, scenes) = chapter_project(&dir);
    fs::write(p.file_path(&scenes[1]).unwrap(), "Dear Mara, the ferry left without you.").unwrap();
    let mut harness = harness(p);
    harness.state_mut().select(scenes[1].clone());
    harness.run_steps(3);
    let tab = harness.state_mut().current().unwrap().id;
    sloth_core::editor::set_selection(&harness.ctx, tab, 11..11);
    harness.run_steps(3);

    // Closed and opened again: the letter, the cursor after "Dear Mara, ".
    harness.state_mut().set_project(Project::open(&dir.0).unwrap());
    harness.run_steps(3);
    assert_eq!(harness.state().selected.as_deref(), Some(scenes[1].as_str()));
    let tab = harness.state_mut().current().unwrap().id;
    assert_eq!(sloth_core::editor::selection(&harness.ctx, tab), Some(11..11));

    // Gone to the Trash since: the first document, as before.
    let mut p = Project::open(&dir.0).unwrap();
    p.trash(&scenes[1]).unwrap();
    harness.state_mut().set_project(p);
    harness.run_steps(3);
    assert_ne!(harness.state().selected.as_deref(), Some(scenes[1].as_str()));
    assert!(harness.state_mut().current().is_some(), "a document's open");
}

// ----- story map ------------------------------------------------------------------------

#[test]
fn a_story_map_follows_threads_and_tracked_words_through_one_document() {
    use crate::project::{CHARACTERS, THREADS};
    use crate::storymap::{Issue, Mark};
    let dir = TempDir::new("story-map");
    let text = "Mara owed the ferryman. [[The debt|opens]] She lit the brass lamp and counted coins. [[The debt]] By dawn the brass lamp was out.";
    let mut harness = harness(project(&dir, text));
    let doc = harness.state().selected.clone().unwrap();
    {
        let project = harness.state_mut().project.as_mut().unwrap();
        project.add_document(&Place::Into(CHARACTERS.into()), "Mara").unwrap();
        let preset = crate::project::profile_presets().into_iter().map(|(k, _)| k).find(|k| k.id == THREADS).unwrap();
        project.add_profile_folder(preset).unwrap();
        project.save().unwrap();
    }
    harness.state_mut().select(doc.clone());
    harness.run_steps(3);

    // ⌘4 on the document: its map. Mara by name; the debt opened, never closed.
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Num4);
    harness.run_steps(3);
    harness.get_by_label("Story Map");
    harness.get_by_label("Opened 21% of the way in and never closed");
    let map = &harness.state().story_map_cache.as_ref().unwrap().map;
    let titles: Vec<&str> = map.lines.iter().map(|l| l.title.as_str()).collect();
    assert_eq!(titles, ["Mara", "The debt"]);
    assert_eq!(map.lines[1].issues, [Issue::LeftOpen(4)]);
    if let Ok(dir) = std::env::var("SHOT_DIR") {
        harness.render().unwrap().save(format!("{dir}/story-map.png")).unwrap();
    }
    // Back to the text.
    harness.get_by_label("Back to the Text").click();
    harness.run_steps(3);
    assert!(harness.state().story_map.is_none());

    // Track This on "brass lamp": a thread, found by its words.
    harness.state_mut().start_track_this("brass lamp".into());
    harness.run_steps(2);
    harness.get_by_label("Track").click();
    harness.run_steps(3);
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Num4);
    harness.run_steps(3);
    let map = &harness.state().story_map_cache.as_ref().unwrap().map;
    let lamp = map.lines.iter().find(|l| l.title == "Brass lamp").expect("a row for the lamp");
    assert_eq!(lamp.hits.iter().map(|h| h.mark).collect::<Vec<_>>(), [Mark::Mention, Mark::Mention]);
    let thread = harness.state().project.as_ref().unwrap().profile_items(THREADS).into_iter().find(|n| n.title == "Brass lamp").map(|n| n.id.clone()).unwrap();
    let sheet = crate::character::Sheet::parse(&harness.state().document_text(&thread).unwrap());
    assert!(sheet.sections.iter().any(|s| s.heading == "Also known as" && s.text == "brass lamp"));

    // A mark goes to its place in the text, selected.
    let at = lamp.hits[1].at.clone();
    let ctx = harness.ctx.clone();
    harness.state_mut().story_map_go(&ctx, &doc, at);
    harness.run_steps(3);
    assert!(harness.state().story_map.is_none(), "back in the text");
    let tab = harness.state_mut().current().unwrap().id;
    let picked = sloth_core::editor::selection(&harness.ctx, tab).unwrap();
    let chosen: String = current_text(&mut harness).unwrap().chars().skip(picked.start).take(picked.len()).collect();
    assert_eq!(chosen, "brass lamp");
}

#[test]
fn copying_from_the_notepad_in_split_leaves_the_main_editor_clickable() {
    let dir = TempDir::new("cursor-notepad");
    let mut harness = harness(project(&dir, "The main story goes here."));
    let main = harness.state_mut().current().unwrap().id;
    harness.state_mut().open_notepad();
    harness.run_steps(5);
    let pad = harness.state().project.as_ref().unwrap().notepad().unwrap().id.clone();
    let pad_tab = harness.state_mut().tab_of(&pad).unwrap().id;
    harness.state_mut().tab_of(&pad).unwrap().doc.text = "A line to copy from the bus.".into();
    harness.run_steps(3);
    // In the notepad: select, copy, and a right-click whose release never arrives.
    harness.ctx.memory_mut(|m| m.request_focus(sloth_core::editor::editor_id(pad_tab)));
    harness.run_steps(2);
    sloth_core::editor::set_selection(&harness.ctx, pad_tab, 2..6);
    harness.run_steps(2);
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::C);
    harness.event(egui::Event::Copy);
    harness.run_steps(3);
    let editors = |h: &Harness<'static, WriterApp>| h.query_all_by_label("Document text").map(|n| n.rect()).collect::<Vec<_>>();
    let pad_rect = editors(&harness).into_iter().max_by(|a, b| a.left().total_cmp(&b.left())).unwrap();
    harness.hover_at(pad_rect.center());
    harness.event(egui::Event::PointerButton { pos: pad_rect.center(), button: egui::PointerButton::Secondary, pressed: true, modifiers: Default::default() });
    harness.run_steps(3);
    harness.key_press(egui::Key::Escape);
    harness.run_steps(3);
    // A click in the main editor: it has the keyboard again.
    let main_rect = editors(&harness).into_iter().min_by(|a, b| a.left().total_cmp(&b.left())).unwrap();
    harness.hover_at(main_rect.center());
    harness.run_steps(1);
    for pressed in [true, false] {
        harness.event(egui::Event::PointerButton { pos: main_rect.center(), button: egui::PointerButton::Primary, pressed, modifiers: Default::default() });
        harness.run_steps(1);
    }
    harness.run_steps(2);
    assert!(harness.ctx.memory(|m| m.has_focus(sloth_core::editor::editor_id(main))));
    assert!(sloth_core::editor::selection(&harness.ctx, main).is_some());
}

#[test]
fn the_right_click_menu_tags_threads_open_where_the_cursor_is() {
    use crate::project::THREADS;
    let dir = TempDir::new("thread-menu");
    let text = "[[The debt|opens]] She paid. Then she slept.";
    let mut harness = harness(project(&dir, text));
    let doc = harness.state().selected.clone().unwrap();
    {
        let project = harness.state_mut().project.as_mut().unwrap();
        let preset = crate::project::profile_presets().into_iter().map(|(k, _)| k).find(|k| k.id == THREADS).unwrap();
        project.add_profile_folder(preset).unwrap();
        project.add_document(&Place::Into(THREADS.into()), "The lamp").unwrap();
        project.save().unwrap();
    }
    harness.state_mut().select(doc);
    harness.run_steps(3);
    let tab = harness.state_mut().current().unwrap().id;
    // The cursor after "She paid."
    let after = text.find("paid.").unwrap() + "paid.".len();
    sloth_core::editor::set_selection(&harness.ctx, tab, after..after);
    harness.run_steps(2);

    harness.get_by_label("Document text").click_secondary();
    harness.run_steps(2);
    harness.get_by_label("Thread").click();
    harness.run_steps(2);
    // The debt is open here; the lamp isn't yet.
    harness.get_by_label("Open here");
    harness.get_by_label("Not open");
    harness.get_by_label("The debt").click();
    harness.run_steps(2);
    harness.get_by_label("Closes Here").click();
    harness.run_steps(3);
    assert_eq!(current_text(&mut harness).as_deref(), Some("[[The debt|opens]] She paid. [[The debt|closes]] Then she slept."));

    // Now closed: offered to open again, with the lamp.
    let now = current_text(&mut harness).unwrap();
    let menu = harness.state().thread_menu(&now, now.chars().count()).unwrap();
    assert!(menu.open.is_empty());
    assert_eq!(menu.others, ["The lamp", "The debt"]);
}

#[test]
fn the_right_click_menu_tags_a_feeling_and_the_story_map_charts_it() {
    use crate::project::CHARACTERS;
    let dir = TempDir::new("feeling-menu");
    let text = "Mara woke. [[Mara|+2]] The letter came. Then she slept.";
    let mut harness = harness(project(&dir, text));
    let doc = harness.state().selected.clone().unwrap();
    {
        let project = harness.state_mut().project.as_mut().unwrap();
        project.add_document(&Place::Into(CHARACTERS.into()), "Mara").unwrap();
        let tom = project.add_document(&Place::Into(CHARACTERS.into()), "Tom").unwrap();
        project.add_document(&Place::Into(CHARACTERS.into()), "Ann").unwrap();
        // Tom's in this scene by hand; Mara by her tag; Ann isn't in it.
        let mut meta = project.node(&doc).unwrap().meta.clone();
        meta.links.insert(CHARACTERS.into(), vec![tom]);
        project.set_meta(&doc, meta);
        project.save().unwrap();
    }
    harness.state_mut().select(doc.clone());
    harness.run_steps(3);
    let tab = harness.state_mut().current().unwrap().id;
    let after = text.find("came.").unwrap() + "came.".len();
    sloth_core::editor::set_selection(&harness.ctx, tab, after..after);
    harness.run_steps(2);

    harness.get_by_label("Document text").click_secondary();
    harness.run_steps(2);
    harness.get_by_label("Feeling").click();
    harness.run_steps(2);
    // Only those In This Scene: Mara stands at +2 here; Tom has no
    // feeling yet; Ann isn't offered.
    // (Tom twice: his pill in the inspector, and the menu's.)
    assert_eq!(harness.get_all_by_label("Tom").count(), 2);
    harness.get_by_label("Mara  (+2)").click();
    harness.run_steps(2);
    harness.get_by_label("\u{2212}3").click();
    harness.run_steps(3);
    let now = current_text(&mut harness).unwrap();
    assert_eq!(now, "Mara woke. [[Mara|+2]] The letter came. [[Mara|-3]] Then she slept.");
    let menu = harness.state().feeling_menu(&doc, &now, now.chars().count()).unwrap();
    assert_eq!(menu.characters, [("Tom".to_owned(), None), ("Mara".to_owned(), Some(-3))], "linked first, then tagged; not Ann");
    // Without the tags, only Tom (linked) is left.
    let menu = harness.state().feeling_menu(&doc, "Nobody tagged.", 0).unwrap();
    assert_eq!(menu.characters, [("Tom".to_owned(), None)]);

    // On the Story Map: her row, and her line in the Feelings.
    harness.state_mut().save_all();
    harness.state_mut().toggle_story_map();
    harness.run_steps(3);
    harness.get_by_label("Feelings");
    let map = &harness.state().story_map_cache.as_ref().unwrap().map;
    let mara = map.lines.iter().find(|l| l.title == "Mara").unwrap();
    assert_eq!(mara.feelings().iter().map(|f| f.value).collect::<Vec<_>>(), [2, -3]);
    // Hide her line, and show it again.
    harness.get_by_role_and_label(egui::accesskit::Role::CheckBox, "Mara").click();
    harness.run_steps(2);
    assert!(harness.state().feelings_hidden.contains("mara"));
}

/// A picture of the Story Map's Feelings, when SHOT_DIR says where.
#[test]
fn story_map_feelings_picture() {
    use crate::project::CHARACTERS;
    let Ok(shots) = std::env::var("SHOT_DIR") else { return };
    let dir = TempDir::new("feelings-picture");
    let filler = |n: usize| "and the tide came in ".repeat(n);
    let text = format!(
        "Mara woke early. [[Mara|+1]] [[Tom|0]] {} [[The debt|opens]] The letter came. [[Mara|-2]] {} Tom laughed. [[Tom|+3]] {} [[Mara|-4]] {} [[Mara|-4]] [[Tom|+3]] {} [[The debt|closes]] [[Mara|+3]] [[Tom|-3]] {}",
        filler(40), filler(30), filler(50), filler(10), filler(40), filler(20)
    );
    let mut harness = harness(project(&dir, &text));
    let doc = harness.state().selected.clone().unwrap();
    {
        let project = harness.state_mut().project.as_mut().unwrap();
        project.add_document(&Place::Into(CHARACTERS.into()), "Mara").unwrap();
        project.add_document(&Place::Into(CHARACTERS.into()), "Tom").unwrap();
        project.save().unwrap();
    }
    harness.state_mut().show_inspector = false;
    harness.state_mut().select(doc);
    harness.run_steps(3);
    harness.state_mut().toggle_story_map();
    harness.run_steps(4);
    harness.render().unwrap().save(format!("{shots}/feelings.png")).unwrap();
}

/// A picture of Slothenings with its notes and tags hidden, when SHOT_DIR
/// says where.
#[test]
fn slothenings_without_asides_picture() {
    let Ok(shots) = std::env::var("SHOT_DIR") else { return };
    let dir = TempDir::new("slothenings-picture");
    let (p, chapter, scenes) = chapter_project(&dir);
    fs::write(p.file_path(&scenes[0]).unwrap(), "Mara woke early [[Mara|+1]] and the ferry had gone.\n\n<!-- Plant the letter here? -->\n\n[[The debt|opens]] [[Mara|-2]]\n\nThe letter was under the door. She read it twice.").unwrap();
    fs::write(p.file_path(&scenes[1]).unwrap(), "[[Tom|0]] Tom laughed at the harbour wall.\n\nShe didn't.").unwrap();
    let mut harness = harness(p);
    harness.state_mut().show_inspector = false;
    harness.state_mut().folder_views.insert(chapter.clone(), super::views::FolderView::Slothenings);
    harness.state_mut().select(chapter);
    harness.run_steps(4);
    harness.render().unwrap().save(format!("{shots}/slothenings.png")).unwrap();
}

// ----- slow pages ------------------------------------------------------------------

#[test]
fn slow_pages_asks_until_todays_words_are_written() {
    let dir = TempDir::new("slow-pages");
    let mut harness = harness(project(&dir, "Chapter one."));
    harness.state_mut().close_project();
    harness.state_mut().settings.slow_pages = true;
    harness.state_mut().settings.slow_pages_goal = 6;
    harness.run_steps(3);
    // Not set up yet: the tile offers to start.
    harness.get_by_label("Start Slow Pages, A few words every day");

    let root = dir.0.join("Slow Pages");
    assert!(harness.state_mut().make_slow_pages(root.clone()));
    harness.run_steps(3);
    if let Ok(dir) = std::env::var("SHOT_DIR") {
        harness.render().unwrap().save(format!("{dir}/slow-pages-tile.png")).unwrap();
    }
    harness.get_by_label("Slow Pages, 6 words to go today").click();
    harness.run_steps(3);
    harness.event(egui::Event::Text("The river".into()));
    harness.run_steps(2);
    // Two minutes' thinking before the rest: writing time, for the log.
    let typed = harness.state().slow_popup.as_ref().unwrap().last_typing.unwrap();
    harness.state_mut().slow_popup.as_mut().unwrap().last_typing = Some(typed - 120.0);
    harness.event(egui::Event::Text(" was high.".into()));
    harness.run_steps(2);
    assert_eq!(harness.state().slow_popup.as_ref().map(|p| p.text.clone()), Some("The river was high.".into()));
    harness.get_by_label("4 of 6 words today");

    // Later: put away, the words kept for next time.
    harness.get_by_label("Later").click();
    harness.run_steps(3);
    assert!(harness.state().slow_popup.is_none());
    harness.get_by_label("Slow Pages, 6 words to go today").click();
    harness.run_steps(3);
    assert_eq!(harness.state().slow_popup.as_ref().unwrap().text, "The river was high.");

    harness.get_by_label("Done").click();
    harness.run_steps(3);
    assert!(harness.state().slow_popup.is_none());
    let today = crate::stats::today();
    let project = Project::open(&root).unwrap();
    assert_eq!(project.kind(), crate::project::Kind::Journal);
    let month = crate::slow_pages::find_month(&project, today).unwrap();
    let text = fs::read_to_string(project.file_path(&month).unwrap()).unwrap();
    assert_eq!(text, format!("{}\nThe river was high.\n", crate::slow_pages::day_heading(today)));
    // Its words and time are Slow Pages' day, as Log Today from it sends.
    let tally = crate::stats::Stats::load(&root);
    assert_eq!((tally.written(today), tally.minutes(today)), (4, 2));
    assert_eq!(harness.state().slow_seconds, 0.0, "added once");
    harness.get_by_label("Slow Pages, 4 of 6 words today").click();
    harness.run_steps(3);
    if let Ok(dir) = std::env::var("SHOT_DIR") {
        harness.render().unwrap().save(format!("{dir}/slow-pages.png")).unwrap();
    }

    // Two more words: the goal's met, and the tile's gone until tomorrow.
    harness.event(egui::Event::Text("Fog lifting.".into()));
    harness.run_steps(2);
    harness.get_by_label("Done").click();
    harness.run_steps(3);
    assert!(harness.query_by_label_contains("Slow Pages, ").is_none());
    let text = fs::read_to_string(project.file_path(&month).unwrap()).unwrap();
    assert!(text.ends_with("The river was high.\n\nFog lifting.\n"), "{text}");
}

#[test]
fn moss_takes_a_few_words_for_a_project_from_the_start_screen() {
    let dir = TempDir::new("moss");
    let mut harness = harness(project(&dir, "Chapter one."));
    let root = harness.state().project.as_ref().unwrap().root.clone();
    let title = harness.state().project.as_ref().unwrap().title().to_owned();
    harness.state_mut().close_project();
    harness.run_steps(3);

    // The sprig on the tile opens Moss for that project.
    harness.get_by_label(&format!("Moss for {title}")).click();
    harness.run_steps(3);
    harness.event(egui::Event::Text("The ferry".into()));
    harness.run_steps(2);
    // A minute's thinking before the rest: writing time, for the log.
    let typed = harness.state().moss_popup.as_ref().unwrap().last_typing.unwrap();
    harness.state_mut().moss_popup.as_mut().unwrap().last_typing = Some(typed - 60.0);
    harness.event(egui::Event::Text(", but at night.".into()));
    harness.run_steps(2);
    harness.get_by_label("5 words");
    if let Ok(dir) = std::env::var("SHOT_DIR") {
        harness.render().unwrap().save(format!("{dir}/moss.png")).unwrap();
    }

    // Later: put away for this project, and back when it's opened again.
    harness.get_by_label("Later").click();
    harness.run_steps(3);
    assert!(harness.state().moss_popup.is_none());
    assert_eq!(harness.state().moss_drafts_to_keep().get(&root).map(String::as_str), Some("The ferry, but at night."));
    harness.get_by_label(&format!("Moss for {title}")).click();
    harness.run_steps(3);
    assert_eq!(harness.state().moss_popup.as_ref().unwrap().text, "The ferry, but at night.");

    harness.get_by_label("Done").click();
    harness.run_steps(3);
    assert!(harness.state().moss_popup.is_none());
    assert!(harness.state().moss_drafts_to_keep().is_empty());
    let project = Project::open(&root).unwrap();
    let moss = project.moss().expect("made");
    assert_eq!(project.role_of(&moss.id), Some(crate::project::Role::Notes));
    let text = fs::read_to_string(project.file_path(&moss.id).unwrap()).unwrap();
    assert!(text.starts_with("## ") && text.ends_with("\n\nThe ferry, but at night.\n"), "{text}");
    assert_eq!(crate::stats::Stats::load(&root).minutes(crate::stats::today()), 1);
}

#[test]
fn slow_pages_is_a_card_in_the_card_file_and_its_draft_outlives_a_quit() {
    let dir = TempDir::new("slow-pages-card");
    let mut harness = harness(project(&dir, "Chapter one."));
    harness.state_mut().close_project();
    {
        let app = harness.state_mut();
        app.settings.slow_pages = true;
        app.settings.slow_pages_goal = 3;
        app.settings.start_view = crate::app::settings_ui::StartView::CardFile;
        assert!(app.make_slow_pages(dir.0.join("Slow Pages")));
    }
    // Yesterday's words met the goal: a run of one so far.
    let root = dir.0.join("Slow Pages");
    let yesterday = crate::stats::today().pred_opt().unwrap();
    crate::slow_pages::write_entry(&root, yesterday, "One two three.", 0).unwrap();
    harness.state_mut().slow_words = None;
    harness.run_steps(3);
    if let Ok(dir) = std::env::var("SHOT_DIR") {
        harness.render().unwrap().save(format!("{dir}/slow-pages-card.png")).unwrap();
    }
    // A card at the front, not a tile.
    assert_eq!(harness.get_all_by_label("Slow Pages, 3 words to go today").count(), 1);
    assert_eq!(harness.state_mut().slow_status().unwrap().streak, 1);
    harness.key_press(egui::Key::Enter);
    harness.run_steps(3);
    harness.event(egui::Event::Text("Half a thought".into()));
    harness.run_steps(2);

    // Quitting with words in the popup: they're kept with the app's state.
    struct Memory(std::collections::HashMap<String, String>);
    impl eframe::Storage for Memory {
        fn get_string(&self, key: &str) -> Option<String> {
            self.0.get(key).cloned()
        }
        fn set_string(&mut self, key: &str, value: String) {
            self.0.insert(key.to_owned(), value);
        }
        fn remove_string(&mut self, key: &str) {
            self.0.remove(key);
        }
        fn flush(&mut self) {}
    }
    let mut memory = Memory(Default::default());
    eframe::App::save(harness.state_mut(), &mut memory);
    let kept: String = eframe::get_value(&memory, crate::app::slow_pages_ui::DRAFT_KEY).unwrap();
    assert_eq!(kept, "Half a thought");

    // Done: the goal's met, the card's gone, and the run is two.
    harness.get_by_label("Done").click();
    harness.run_steps(3);
    assert!(harness.query_by_label_contains("Slow Pages, ").is_none());
    assert_eq!(harness.state().notice.as_deref(), Some("Today\u{2019}s Slow Pages are written. That\u{2019}s 2 days in a row. See you tomorrow."));
    assert_eq!(crate::stats::Stats::load(&root).written(crate::stats::today()), 3);
}

#[test]
fn slow_pages_sits_with_the_deadlines_in_the_tiles() {
    let dir = TempDir::new("slow-pages-row");
    let mut p = project(&dir, "The ferry was late again.");
    let manuscript = p.manifest.binder[0].id.clone();
    let id = p.add_document(&Place::Into(manuscript), "Contest Entry").unwrap();
    let mut meta = p.node(&id).unwrap().meta.clone();
    meta.deadline = Some((crate::stats::today() + chrono::Days::new(5)).format("%Y-%m-%d").to_string());
    p.set_meta(&id, meta);
    p.save().unwrap();
    let mut harness = harness(p);
    harness.state_mut().close_project();
    harness.state_mut().settings.slow_pages = true;
    assert!(harness.state_mut().make_slow_pages(dir.0.join("Slow Pages")));
    harness.run_steps(3);
    if let Ok(dir) = std::env::var("SHOT_DIR") {
        harness.render().unwrap().save(format!("{dir}/slow-pages-row.png")).unwrap();
    }
    let slow = harness.get_by_label("Slow Pages, 150 words to go today").rect();
    let due = harness.get_by_label_contains("Contest Entry, due").rect();
    assert_eq!(slow.top(), due.top(), "one row");
    assert!(slow.left() < due.left(), "Slow Pages first");
    assert_eq!(harness.get_all_by_label("Slow Pages, 150 words to go today").count(), 1, "not twice");
}

#[test]
fn mice_threads_become_profiles_with_their_kind() {
    let dir = TempDir::new("plot-mice");
    let mut harness = harness(project(&dir, "Chapter one."));
    harness.state_mut().start_plot(None);
    harness.run_steps(2);
    let mice = crate::plot::GUIDES.iter().position(|s| s.name == "MICE Quotient").unwrap();
    harness.state_mut().open_walk().unwrap().picked = mice;
    harness.run_steps(2);
    harness.get_by_label("Begin").click();
    harness.run_steps(3);
    harness.get_by_label_contains("Each becomes a Threads profile");
    harness.state_mut().open_walk().unwrap().answers[0] = "Milieu: The ferry crossing\nInquiry: Who took the boat?".into();
    harness.run_steps(1);
    harness.get_by_label("Make It Now").click();
    harness.run_steps(3);

    let project = harness.state().project.as_ref().unwrap();
    let threads = project.profile_items(crate::project::THREADS);
    let titles: Vec<&str> = threads.iter().map(|n| n.title.as_str()).collect();
    assert_eq!(titles, ["The ferry crossing", "Who took the boat?"]);
    let boat = fs::read_to_string(project.file_path(&threads[1].id).unwrap()).unwrap();
    assert!(boat.contains("## Kind\n\nInquiry"), "{boat}");
    let text = current_text(&mut harness).unwrap();
    assert!(text.contains("Milieu: [[The ferry crossing]]\nInquiry: [[Who took the boat?]]"), "{text}");
    assert!(text.contains("[[Who took the boat?|closes]]"), "{text}");
    assert_eq!(harness.state().status.as_ref().map(|(m, _)| m.contains("with 2 new profiles")), Some(true), "{:?}", harness.state().status);
}

#[test]
fn a_story_in_parts_shows_them_on_the_story_map_with_budgets() {
    let dir = TempDir::new("story-parts");
    let first = "Mara waited at the ferry. ".repeat(12);
    let text = format!("{first}\n<!-- part: The crossing -->\n{}\n#\n{}", "The river rose. ".repeat(40), "Dawn came. ".repeat(10));
    let mut p = project(&dir, &text);
    let doc = p.documents()[0].id.clone();
    let mut meta = p.node(&doc).unwrap().meta.clone();
    meta.target_words = Some(300);
    p.set_meta(&doc, meta);
    p.save().unwrap();
    let mut harness = harness(p);
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Num4);
    harness.run_steps(3);
    if let Ok(dir) = std::env::var("SHOT_DIR") {
        harness.render().unwrap().save(format!("{dir}/story-parts.png")).unwrap();
    }
    let map = &harness.state().story_map_cache.as_ref().unwrap().map;
    let parts: Vec<(&str, usize)> = map.parts.iter().map(|p| (p.name.as_str(), p.words())).collect();
    assert_eq!(parts, [("Part 1", 60), ("The crossing", 120), ("Part 3", 20)]);
    // Nothing else tagged: the map's there for the parts alone.
    harness.get_by_label("Back to the Text");
}

#[test]
fn new_short_story_from_the_start_screen() {
    let dir = TempDir::new("story-kit");
    let mut harness = harness(project(&dir, "Chapter one."));
    harness.state_mut().close_project();
    harness.run_steps(3);
    harness.get_by_label("New Short Story\u{2026}").click();
    harness.run_steps(3);
    harness.event(egui::Event::Text("The Ferryman".into()));
    harness.run_steps(1);
    harness.get_by_label("Flash fiction, 1,000 words").click();
    harness.run_steps(2);
    if let Ok(dir) = std::env::var("SHOT_DIR") {
        harness.render().unwrap().save(format!("{dir}/story-kit.png")).unwrap();
    }
    let kit = harness.state().story_kit.as_ref().unwrap();
    assert_eq!((kit.title.as_str(), kit.length), ("The Ferryman", 0));
    // Where it goes is the system's save dialog; from there:
    let story = crate::story::NewStory { title: "The Ferryman".into(), target: 1_000, deadline: None };
    harness.state_mut().make_new_story(&dir.0.join("The Ferryman"), &story);
    harness.run_steps(3);
    assert!(harness.state().story_kit.is_none());
    let project = harness.state().project.as_ref().unwrap();
    assert_eq!(project.kind(), crate::project::Kind::ShortFiction);
    let id = harness.state().selected.clone().unwrap();
    assert_eq!(project.node(&id).unwrap().title, "The Ferryman");
}

#[test]
fn a_storys_submissions_are_logged_in_the_inspector() {
    let dir = TempDir::new("submissions");
    let story = crate::story::NewStory { title: "The Ferryman".into(), target: 3_000, deadline: None };
    let (p, id) = crate::story::make_story(&dir.0.join("The Ferryman"), &story).unwrap();
    let mut harness = harness(p);
    harness.state_mut().select(id.clone());
    harness.state_mut().show_inspector = true;
    harness.run_steps(3);
    // Closed while there's nothing in it.
    harness.get_by_label("Submissions").click();
    harness.run_steps(3);
    harness.get_by_label("+ Sent Today").click();
    harness.run_steps(3);
    {
        let project = harness.state().project.as_ref().unwrap();
        let subs = &project.node(&id).unwrap().meta.submissions;
        assert_eq!(subs.len(), 1);
        assert_eq!(subs[0].sent, crate::stats::key(crate::stats::today()));
    }
    harness.get_by_label("Submissions (1, 1 out)");
    harness.get_by_label("out 0 days");
    // Its answer: the last drop-down in the inspector (after Status and Label).
    harness.get_all_by_role(egui::accesskit::Role::ComboBox).last().unwrap().click();
    harness.run_steps(2);
    harness.get_by_label("Rejected").click();
    harness.run_steps(3);
    if let Ok(dir) = std::env::var("SHOT_DIR") {
        harness.render().unwrap().save(format!("{dir}/submissions.png")).unwrap();
    }
    let project = harness.state().project.as_ref().unwrap();
    let sub = &project.node(&id).unwrap().meta.submissions[0];
    assert_eq!(sub.response, crate::project::Response::Rejected);
    assert_eq!(sub.answered, crate::stats::key(crate::stats::today()));
    harness.get_by_label("Submissions (1)");
}

// ----- the guide -------------------------------------------------------------------

#[test]
fn the_guide_opens_at_whats_showing_and_follows_its_links() {
    let dir = TempDir::new("guide");
    let mut harness = harness(project(&dir, "Mara owed the ferryman. [[The debt|opens]]"));
    // On the Story Map, ⇧⌘/ opens its page.
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Num4);
    harness.run_steps(3);
    harness.key_press_modifiers(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, egui::Key::Slash);
    harness.run_steps(3);
    assert_eq!(harness.state().help_topic, "story-map");
    if let Ok(dir) = std::env::var("SHOT_DIR") {
        harness.render().unwrap().save(format!("{dir}/guide.png")).unwrap();
    }
    // A link to another page, and back.
    // (The Guide's link, not the Story Map's Threads view behind it.)
    harness.get_all_by_role_and_label(egui::accesskit::Role::Link, "Threads").last().unwrap().click();
    harness.run_steps(3);
    assert_eq!(harness.state().help_topic, "threads");
    harness.get_by_label("\u{2190} Back").click();
    harness.run_steps(3);
    assert_eq!(harness.state().help_topic, "story-map");
    // Searching.
    harness.state_mut().help_search = "submissions".into();
    harness.run_steps(3);
    harness.get_by_label("Short Stories").click();
    harness.run_steps(3);
    assert_eq!(harness.state().help_topic, "short-stories");

    // The Story Map's own ?.
    harness.state_mut().help = None;
    harness.state_mut().help_topic = "getting-started".into();
    harness.run_steps(2);
    harness.get_by_label("?").click();
    harness.run_steps(3);
    assert_eq!(harness.state().help_topic, "story-map");
    assert_eq!(harness.state().help, Some(super::about_ui::HelpPage::Guide));
}

#[test]
#[cfg(target_os = "macos")]
fn the_keyboards_symbols_and_arrows_can_be_drawn() {
    let dir = TempDir::new("symbols");
    let mut harness = harness(project(&dir, "x"));
    harness.run_steps(1);
    let ctx = harness.ctx.clone();
    for c in ['\u{2318}', '\u{2325}', '\u{21e7}', '\u{2192}', '\u{2190}'] {
        assert!(ctx.fonts_mut(|f| f.has_glyph(&egui::FontId::proportional(14.0), c)), "no {c}");
    }
}

#[test]
fn a_builder_step_shows_its_example_and_its_guide_page() {
    let dir = TempDir::new("plot-example");
    let mut harness = harness(project(&dir, "Chapter one."));
    harness.state_mut().start_plot(None);
    harness.run_steps(3);
    harness.get_by_label("Begin").click();
    harness.run_steps(3);
    // Story Circle's first beat, answered for the sample story.
    harness.get_by_label("Show an example").click();
    harness.run_steps(3);
    harness.get_by_label_contains("Mara Vell, seventeen, the ferryman's daughter");
    if let Ok(dir) = std::env::var("SHOT_DIR") {
        harness.render().unwrap().save(format!("{dir}/plot-example.png")).unwrap();
    }
    // Still showing on the next beat.
    harness.get_by_label("Next").click();
    harness.run_steps(3);
    harness.get_by_label_contains("She wants to cross the Esk, just once.");
    // The builder's ?: its page of the Guide.
    harness.get_by_label("?").click();
    harness.run_steps(3);
    assert_eq!(harness.state().help_topic, "build-a-plot");
}

// ----- the Teleprompter -----------------------------------------------------------

#[test]
fn the_teleprompter_reads_the_document_and_esc_goes_back_where_it_stopped() {
    let dir = TempDir::new("teleprompter");
    let story = "The quay was empty. [[Mara]]\n\n<!-- slow down -->\n\nRain on the slates.\n\nThe quay was full, at last.\n";
    let mut harness = harness(project(&dir, story));
    harness.run_steps(3);
    harness.key_press_modifiers(sloth_core::keys::OPT_CMD, egui::Key::P);
    harness.run_steps(3);
    harness.get_by_label("Teleprompter");
    assert!(harness.state().prompter.is_some());
    if let Ok(dir) = std::env::var("SHOT_DIR") {
        harness.render().unwrap().save(format!("{dir}/teleprompter.png")).unwrap();
        harness.key_press(egui::Key::M);
        harness.run_steps(2);
        harness.render().unwrap().save(format!("{dir}/teleprompter-mirror.png")).unwrap();
        harness.key_press(egui::Key::M);
        harness.run_steps(2);
    }
    // On to the cue, the next paragraph, the last; then back one.
    for key in [egui::Key::ArrowRight, egui::Key::ArrowRight, egui::Key::ArrowRight, egui::Key::ArrowLeft] {
        harness.key_press(key);
        harness.run_steps(2);
    }
    // Faster, remembered.
    harness.key_press(egui::Key::ArrowUp);
    harness.run_steps(2);
    assert_eq!(harness.state().settings.prompter_wpm, crate::teleprompter::DEFAULT_WPM + 10);
    harness.key_press(egui::Key::Escape);
    harness.run_steps(3);
    assert!(harness.state().prompter.is_none());
    // The cursor is at "Rain on the slates."
    let at = story.find("Rain").unwrap();
    let tab = harness.state_mut().current().unwrap().id;
    let selection = sloth_core::editor::selection(&harness.ctx, tab);
    assert_eq!(selection, Some(at..at));
}

// ----- Canvas: Settle, Only This, a string's lines ---------------------------------

#[test]
fn settle_draws_strung_cards_together_and_can_be_undone() {
    let dir = TempDir::new("canvas-settle");
    let (mut harness, first, alice, second) = canvas_harness(&dir);
    // Alice far off; Harbour (no strings) where it is.
    let mut far = harness.state().canvas.as_ref().unwrap().data().clone();
    far.places.insert(alice.clone(), [4800.0, 3600.0]);
    harness.state_mut().canvas.as_mut().unwrap().replace(far);
    harness.run_steps(3);
    let harbour = canvas_place(&harness, &second);
    let gap = |a: [f32; 2], b: [f32; 2]| (a[0] - b[0]).hypot(a[1] - b[1]);
    let before = gap(canvas_place(&harness, &first), canvas_place(&harness, &alice));

    harness.get_by_label("Settle").click();
    harness.run_steps(4);
    let after = gap(canvas_place(&harness, &first), canvas_place(&harness, &alice));
    assert!(after < before / 4.0, "drawn together: {before} → {after}");
    assert_eq!(canvas_place(&harness, &second), harbour, "a card with no strings stays");
    if let Ok(dir) = std::env::var("SHOT_DIR") {
        harness.render().unwrap().save(format!("{dir}/canvas-settled.png")).unwrap();
    }

    harness.get_by_label("Undo Settle").click();
    harness.run_steps(3);
    assert_eq!(canvas_place(&harness, &alice), [4800.0, 3600.0]);
    assert!(harness.query_by_label("Undo Settle").is_none());
}

#[test]
fn only_this_shows_a_card_and_what_is_strung_to_it() {
    let dir = TempDir::new("canvas-only");
    let (mut harness, _first, alice, _second) = canvas_harness(&dir);
    let [x, y] = canvas_place(&harness, &alice);
    let card = on_screen(&harness, [x + 60.0, y + 30.0]);
    press_at(&mut harness, card, egui::PointerButton::Secondary, 1);
    harness.get_by_label("Only This and Its Strings").click();
    harness.run_steps(3);
    harness.get_by_label("Only Alice and what\u{2019}s strung to it");
    harness.get_by_label("Untitled");
    assert!(harness.query_by_label("Harbour").is_none(), "not strung to Alice");
    // Esc lets go of the card picked, then shows everything again.
    harness.key_press(egui::Key::Escape);
    harness.run_steps(2);
    harness.key_press(egui::Key::Escape);
    harness.run_steps(3);
    harness.get_by_label("Harbour");
}

#[test]
fn hovering_a_string_shows_the_lines_it_stands_for() {
    let dir = TempDir::new("canvas-lines");
    let (mut harness, first, alice, second) = canvas_harness(&dir);
    // Harbour out from under the string to Alice.
    let mut moved = harness.state().canvas.as_ref().unwrap().data().clone();
    let [x, y] = moved.places[&first];
    moved.places.insert(second, [x, y + 240.0]);
    harness.state_mut().canvas.as_mut().unwrap().replace(moved);
    harness.run_steps(30);
    let middle = string_middle(&harness, &first, &alice);
    harness.event(egui::Event::PointerMoved(middle));
    harness.run_steps(40);
    let lines = harness.state().canvas.as_ref().unwrap().lines.clone().expect("lines found for the string");
    assert_eq!(lines.1, vec![("Untitled".to_owned(), "Then arrived.".to_owned())]);
    harness.get_by_label("Then arrived.");
}

// ----- story shapes ---------------------------------------------------------------

#[test]
fn a_feelings_line_takes_a_story_shape_and_says_where_it_leaves_it() {
    use crate::project::CHARACTERS;
    let dir = TempDir::new("story-shapes");
    let filler = |n: usize| "and the tide came in ".repeat(n);
    let text = format!(
        "Mara woke early. [[Mara|+1]] [[Tom|0]] {} The letter came. [[Mara|-2]] {} Tom laughed. [[Tom|+3]] {} [[Mara|-4]] {} [[Tom|+3]] {} [[Mara|+3]] [[Tom|-3]] {}",
        filler(40), filler(30), filler(50), filler(10), filler(40), filler(20)
    );
    let mut harness = harness(project(&dir, &text));
    let doc = harness.state().selected.clone().unwrap();
    let mara = {
        let project = harness.state_mut().project.as_mut().unwrap();
        let mara = project.add_document(&Place::Into(CHARACTERS.into()), "Mara").unwrap();
        project.add_document(&Place::Into(CHARACTERS.into()), "Tom").unwrap();
        project.save().unwrap();
        mara
    };
    harness.state_mut().show_inspector = false;
    harness.state_mut().select(doc.clone());
    harness.run_steps(3);
    harness.state_mut().toggle_story_map();
    harness.run_steps(4);
    harness.get_by_label("Story shapes");
    harness.get_by_label("Reads like Man in a Hole: falls, then rises");

    // Mara's line: Man in a Hole, the closest.
    harness.get_by_label("Story shape for Mara").click();
    harness.run_steps(2);
    harness.get_by_label("Man in a Hole \u{b7} falls, then rises (closest)").click();
    harness.run_steps(3);
    let meta = harness.state().project.as_ref().unwrap().node(&doc).unwrap().meta.clone();
    assert_eq!(meta.shapes.get(&mara).map(String::as_str), Some("man-in-a-hole"));
    // It fits: nothing to look at.
    assert!(harness.query_by_label_contains("than Man in a Hole would have it").is_none());

    // Tom's: Rags to Riches, which he doesn't follow: it ends low.
    harness.get_by_label("Story shape for Tom").click();
    harness.run_steps(2);
    harness.get_by_label("Rags to Riches \u{b7} rises").click();
    harness.run_steps(3);
    harness.get_by_label_contains("Lower than Rags to Riches would have it");

    // The whole story: everyone together, a line and a shape of its own.
    harness.get_by_role_and_label(egui::accesskit::Role::CheckBox, "The story");
    harness.get_by_label("Story shape for the story").click();
    harness.run_steps(2);
    harness.get_by_label_contains("Cinderella \u{b7} rises, falls, rises").click();
    harness.run_steps(3);
    let meta = harness.state().project.as_ref().unwrap().node(&doc).unwrap().meta.clone();
    assert_eq!(meta.shapes.get(crate::storymap::STORY_KEY).map(String::as_str), Some("cinderella"));
    if let Ok(dir) = std::env::var("SHOT_DIR") {
        harness.render().unwrap().save(format!("{dir}/story-shapes.png")).unwrap();
    }
}

// ----- the Story Map by part --------------------------------------------------------

#[test]
fn the_story_map_by_part_shows_who_is_in_each_part_and_plans_go_in_the_text() {
    use crate::project::CHARACTERS;
    let dir = TempDir::new("story-by-part");
    let text = "<!-- part: The quay -->\nMara waited on the quay. [[The debt|opens]] Tom was late. [[Mara|-1]]\n\n<!-- part: The crossing -->\nThe ferry rolled. [[Mara]] Mara held on.\n\n<!-- Tom: owes the ferryman -->\n\n<!-- part: The storm -->\n\n<!-- part: Home -->\nShe paid what she owed. [[The debt|closes]] [[Mara|+3]]\n";
    let mut harness = harness(project(&dir, text));
    let doc = harness.state().selected.clone().unwrap();
    {
        let project = harness.state_mut().project.as_mut().unwrap();
        project.add_document(&Place::Into(CHARACTERS.into()), "Mara").unwrap();
        project.add_document(&Place::Into(CHARACTERS.into()), "Tom").unwrap();
        project.save().unwrap();
    }
    harness.state_mut().show_inspector = false;
    harness.state_mut().select(doc.clone());
    harness.run_steps(3);
    harness.state_mut().toggle_story_map();
    harness.run_steps(3);
    harness.get_by_label("By Part").click();
    harness.run_steps(3);
    assert_eq!(harness.state().story_map_mode, super::storymap_ui::MapView::ByPart);
    harness.get_by_label("Notes").click();
    harness.run_steps(3);
    // The planned part is there, unwritten.
    let map = harness.state().story_map_cache.as_ref().unwrap().map.clone();
    assert_eq!(map.parts.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["The quay", "The crossing", "The storm", "Home"]);
    assert_eq!(map.parts[2].words(), 0);
    harness.get_by_label("planned, not written");

    // A note for Mara in the storm, through the note box.
    let mara = map.lines.iter().position(|l| l.title == "Mara").unwrap();
    harness.state_mut().start_plan(&doc, &map, 2, mara);
    harness.run_steps(2);
    harness.get_by_label("Mara in The storm");
    harness.event(egui::Event::Text("nearly drowns".into()));
    harness.run_steps(1);
    harness.get_by_label("Save").click();
    harness.run_steps(3);
    let now = current_text(&mut harness).unwrap();
    assert!(now.contains("<!-- part: The storm -->\n\n<!-- Mara: nearly drowns -->\n\n<!-- part: Home -->"), "{now}");
    let map = harness.state_mut().work_out_story_map(&doc).unwrap();
    assert_eq!(map.notes.len(), 2);
    if let Ok(dir) = std::env::var("SHOT_DIR") {
        harness.render().unwrap().save(format!("{dir}/story-by-part.png")).unwrap();
    }
}

#[test]
fn the_story_map_holds_a_story_up_against_a_plot_and_draws_its_threads() {
    use crate::project::CHARACTERS;
    let dir = TempDir::new("story-plot-threads");
    let words = |n: usize| "the tide came in and ".repeat(n);
    let text = format!(
        "<!-- part: Opening Image -->\nMara on the quay. [[The debt|opens]] [[Mara|+1]] {}\n<!-- part: Catalyst -->\nThe letter. [[The lie|opens]] {}\n<!-- part: Fun and Games -->\nThe ferry. {}\n<!-- part: Midpoint -->\nThe storm breaks. [[The debt|closes]] [[Mara|-4]] {}\n<!-- part: Finale -->\nMara at home. [[The lie|closes]] [[Mara|+3]] {}\n",
        words(10), words(10), words(50), words(30), words(10)
    );
    let mut harness = harness(project(&dir, &text));
    let doc = harness.state().selected.clone().unwrap();
    {
        let project = harness.state_mut().project.as_mut().unwrap();
        project.add_document(&Place::Into(CHARACTERS.into()), "Mara").unwrap();
        let mut meta = project.node(&doc).unwrap().meta.clone();
        meta.structure = "Save the Cat!".into();
        project.set_meta(&doc, meta);
        project.save().unwrap();
    }
    harness.state_mut().show_inspector = false;
    harness.state_mut().show_binder = false;
    harness.state_mut().select(doc.clone());
    harness.run_steps(3);
    harness.state_mut().toggle_story_map();
    harness.run_steps(4);
    // Along the story: the beats, and the Midpoint part starting late.
    harness.get_by_label("Plot structure");
    harness.get_by_label_contains("Midpoint starts 63% of the way in; Midpoint usually falls near 50%: late?");
    // Away: Mara's gone from Catalyst to Fun and Games? (Two of five: half is three, so no.)
    assert!(harness.query_by_label_contains("Away for").is_none());
    // The plot's shape, offered for the story.
    harness.get_by_label_contains("Save the Cat! has the shape of Cinderella");
    let shots = std::env::var("SHOT_DIR").ok();
    if let Some(dir) = &shots {
        harness.render().unwrap().save(format!("{dir}/plot-along.png")).unwrap();
    }
    harness.get_by_label("By Part").click();
    harness.run_steps(3);
    if let Some(dir) = &shots {
        harness.render().unwrap().save(format!("{dir}/plot-by-part.png")).unwrap();
    }
    harness.get_by_label("Threads").click();
    harness.run_steps(3);
    assert_eq!(harness.state().story_map_mode, super::storymap_ui::MapView::Threads);
    let map = harness.state().story_map_cache.as_ref().unwrap().map.clone();
    let brackets = crate::storymap::brackets(&map);
    assert_eq!(brackets.len(), 2);
    assert!(brackets.iter().all(|b| b.crosses.len() == 1), "the lie opens inside the debt and closes after it");
    if let Some(dir) = &shots {
        harness.render().unwrap().save(format!("{dir}/plot-threads.png")).unwrap();
    }
}

#[test]
fn a_folder_has_a_story_map_from_the_tracker_each_scene_a_part() {
    use crate::project::CHARACTERS;
    let dir = TempDir::new("folder-story-map");
    let (mut p, chapter, scenes) = chapter_project(&dir);
    let filler = "and the tide came in ".repeat(5);
    let texts = [format!("Mara reached the quay {filler}. [[Mara|+2]]"), format!("The letter came {filler}. [[Mara|-3]]"), format!("# A heading inside\nShe sailed home {filler}. [[Mara|+4]]")];
    for (id, text) in scenes.iter().zip(&texts) {
        fs::write(p.file_path(id).unwrap(), text).unwrap();
    }
    p.add_document(&Place::Into(CHARACTERS.into()), "Mara").unwrap();
    p.save().unwrap();
    let mut harness = harness(p);
    harness.state_mut().show_inspector = false;
    harness.state_mut().folder_views.insert(chapter.clone(), super::views::FolderView::Tracker);
    harness.state_mut().select(chapter.clone());
    harness.run_steps(3);
    harness.get_by_label("Story Map").click();
    harness.run_steps(4);
    harness.get_by_label("Back to the Tracker");
    let map = harness.state().story_map_cache.as_ref().unwrap().map.clone();
    assert_eq!(map.parts.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["Arrival", "Letter", "Harbour"]);
    let mara = map.lines.iter().find(|l| l.title == "Mara").unwrap();
    assert_eq!(mara.feelings().iter().map(|f| f.value).collect::<Vec<_>>(), [2, -3, 4]);
    // Reads like Man in a Hole across the scenes.
    assert_eq!(crate::storymap::reads_like(&mara.feelings(), map.words), Some(crate::storymap::Shape::ManInAHole));
    if let Ok(dir) = std::env::var("SHOT_DIR") {
        harness.render().unwrap().save(format!("{dir}/folder-story-map.png")).unwrap();
    }

    // A plan for her in the Letter: at the end of that scene.
    let row = map.lines.iter().position(|l| l.title == "Mara").unwrap();
    harness.state_mut().start_plan(&chapter, &map, 1, row);
    harness.run_steps(2);
    harness.event(egui::Event::Text("burns it".into()));
    harness.run_steps(1);
    harness.get_by_label("Save").click();
    harness.run_steps(3);
    harness.state_mut().save_all();
    let letter = fs::read_to_string(harness.state().project.as_ref().unwrap().file_path(&scenes[1]).unwrap()).unwrap();
    assert_eq!(letter, format!("{}\n\n<!-- Mara: burns it -->\n", texts[1]));

    // From the map (as it is now, with the note) to a place in a scene: that scene, at its place.
    harness.run_steps(2);
    let map = harness.state().story_map_cache.as_ref().unwrap().map.clone();
    let feeling = map.lines[row].hits.iter().find(|h| h.mark == crate::storymap::Mark::Feels(4)).unwrap().at.clone();
    let ctx = harness.ctx.clone();
    harness.state_mut().story_map_go(&ctx, &chapter, feeling);
    harness.run_steps(2);
    assert_eq!(harness.state().selected.as_deref(), Some(scenes[2].as_str()));
    let tab = harness.state_mut().current().unwrap().id;
    let at = texts[2].find("[[Mara|+4]]").unwrap();
    let at = texts[2][..at].chars().count();
    assert_eq!(sloth_core::editor::selection(&harness.ctx, tab).map(|s| s.start), Some(at));
}

// ----- restoring a backup -------------------------------------------------------------

#[test]
fn restore_from_backup_puts_the_project_back_and_keeps_it_as_it_was() {
    let dir = TempDir::new("restore-backup");
    let mut harness = harness(project(&dir, "The good draft."));
    let doc = harness.state().selected.clone().unwrap();
    let backups_dir = TempDir::new("restore-backup-backups");
    let backups = backups_dir.0.clone();
    fs::create_dir_all(&backups).unwrap();
    harness.state_mut().settings.auto_backup_folder = Some(backups.to_string_lossy().into_owned());
    let root = harness.state().project.as_ref().unwrap().root.clone();
    let zip = crate::backup::back_up(&root, &backups, "Good.zip").unwrap();

    // It goes wrong.
    type_text(&mut harness, " Then an old copy came over it.");
    harness.state_mut().save_all();
    assert!(current_text(&mut harness).unwrap().ends_with("came over it."));

    harness.state_mut().choose_backup(zip);
    harness.run_steps(2);
    harness.get_by_label("Restore from the backup?");
    harness.get_by_label("Restore").click();
    harness.run_steps(3);
    assert_eq!(harness.state().selected.as_deref(), Some(doc.as_str()));
    assert_eq!(current_text(&mut harness).unwrap(), "The good draft.");
    let device = harness.state().settings.device_id.clone();
    assert!(root.join(crate::backup::restored_flag(&device)).exists(), "the next sync sends it as the newest");
    // The project as it was, kept.
    let folder = crate::backup::auto_folder(&backups, &root);
    let kept: Vec<_> = fs::read_dir(&folder).unwrap().filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    assert!(kept.iter().any(|n| n.ends_with("before restoring.zip")), "{kept:?}");
    harness.get_by_label_contains("Restored from the backup");
}

// ----- discovery notes ---------------------------------------------------------------

#[test]
fn command_d_jots_a_discovery_note_and_it_can_be_promoted() {
    let dir = TempDir::new("discoveries");
    let mut harness = harness(project(&dir, "Mara woke.\n\nThe letter came."));
    let doc = harness.state().selected.clone().unwrap();
    harness.state_mut().show_inspector = true;
    harness.get_by_label("Document text").click();
    harness.run_steps(2);
    let tab = harness.state_mut().current().unwrap().id;
    sloth_core::editor::set_selection(&harness.ctx.clone(), tab, 14..14);
    harness.run_steps(1);
    let notes = |h: &Harness<'static, WriterApp>| h.state().project.as_ref().unwrap().node(&doc).unwrap().meta.discoveries.clone();

    // ⌘D, a line, Return: kept with where it was, the text untouched.
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::D);
    harness.run_steps(3);
    assert!(harness.state().discovery.is_some());
    harness.event(egui::Event::Text("Tom saw the letter first. He kept quiet.".into()));
    harness.run_steps(1);
    harness.key_press(egui::Key::Enter);
    harness.run_steps(3);
    assert!(harness.state().discovery.is_none());
    let kept = notes(&harness);
    assert_eq!(kept.len(), 1);
    assert_eq!((kept[0].words.as_str(), kept[0].at, kept[0].near.as_str()), ("Tom saw the letter first. He kept quiet.", 14, "The letter came."));
    assert_eq!(current_text(&mut harness).unwrap(), "Mara woke.\n\nThe letter came.");

    // In the inspector, and in More → Discoveries…
    harness.get_by_label("Discoveries (1)");
    harness.state_mut().show_discoveries = true;
    harness.run_steps(2);
    assert_eq!(harness.get_all_by_label("Tom saw the letter first. He kept quiet.").count(), 2);
    harness.state_mut().show_discoveries = false;
    harness.run_steps(2);

    // Done, and back.
    harness.get_by_label("Done").click();
    harness.run_steps(2);
    assert!(notes(&harness)[0].done);
    harness.get_by_label("Not Done").click();
    harness.run_steps(2);
    assert!(!notes(&harness)[0].done);

    // Promoted to a new scene after this one: it leaves the list.
    let ctx = harness.ctx.clone();
    harness.state_mut().discovery_act(&ctx, &doc, 0, super::discoveries_ui::Act::ToScene);
    harness.run_steps(2);
    assert!(notes(&harness).is_empty());
    let project = harness.state().project.as_ref().unwrap();
    let scenes = &project.manifest.binder[0].children;
    let new = scenes.iter().position(|n| n.id == doc).map(|i| &scenes[i + 1]).unwrap();
    assert_eq!(new.title, "Tom saw the letter first");
    assert_eq!(new.meta.synopsis, "Tom saw the letter first. He kept quiet.");

    // Another, a paragraph moved down since: a part note above it, and Go There finds it.
    harness.state_mut().select(doc.clone());
    harness.run_steps(2);
    harness.state_mut().current().unwrap().doc.text = "A new start.\n\nMara woke.\n\nThe letter came.".into();
    let note = crate::project::Discovery { words: "The letter".into(), on: "2026-12-02".into(), at: 14, near: "The letter came.".into(), done: false };
    harness.state_mut().change_meta_for_test(&doc, |m| m.discoveries.push(note));
    harness.state_mut().discovery_act(&ctx, &doc, 0, super::discoveries_ui::Act::ToPart);
    harness.run_steps(2);
    assert_eq!(current_text(&mut harness).unwrap(), "A new start.\n\nMara woke.\n\n<!-- part: The letter -->\nThe letter came.");
    assert!(notes(&harness).is_empty());
}

// ----- the rolling outline -----------------------------------------------------------

#[test]
fn planning_marks_scenes_and_the_views_filter_by_it() {
    use crate::project::Planning;
    let dir = TempDir::new("planning");
    let mut p = project(&dir, "Mara woke.");
    let first = p.manifest.binder[0].children[0].id.clone();
    let second = p.add_document(&Place::After(first.clone()), "The crossing").unwrap();
    let third = p.add_document(&Place::After(second.clone()), "The storm").unwrap();
    let mut harness = harness(p);
    // The marks are in the font.
    let font = egui::FontId::proportional(14.0);
    for p in Planning::ALL {
        assert!(harness.ctx.fonts_mut(|f| f.has_glyphs(&font, p.mark())), "{p:?}");
    }

    // Set in the inspector's Details.
    harness.state_mut().show_inspector = true;
    harness.state_mut().select(second.clone());
    harness.run_steps(3);
    // (Its drop-down: the third in Details, after Status and Label.)
    harness.get_by_label("Planning");
    harness.get_all_by_role(egui::accesskit::Role::ComboBox).nth(2).unwrap().click();
    harness.run_steps(2);
    harness.get_by_label(&format!("{}  Undefined", Planning::Undefined.mark())).click();
    harness.run_steps(2);
    let planning = |h: &Harness<'static, WriterApp>, id: &str| h.state().project.as_ref().unwrap().node(id).unwrap().meta.planning;
    assert_eq!(planning(&harness, &second), Some(Planning::Undefined));
    {
        let project = harness.state_mut().project.as_mut().unwrap();
        let mut meta = project.node(&third).unwrap().meta.clone();
        meta.planning = Some(Planning::Fixed);
        project.set_meta(&third, meta);
    }

    // The manuscript's corkboard: the filter shows once something's planned.
    harness.state_mut().select("manuscript".into());
    harness.state_mut().folder_views.insert("manuscript".into(), super::views::FolderView::Corkboard);
    harness.run_steps(3);
    harness.get_by_label("Any planning").click();
    harness.run_steps(2);
    harness.get_by_label(&format!("{}  Undefined", Planning::Undefined.mark())).click();
    harness.run_steps(3);
    let titles = |h: &mut Harness<'static, WriterApp>, p| h.state_mut().filtered_items("manuscript", None, Some(p)).into_iter().map(|i| i.title).collect::<Vec<_>>();
    assert_eq!(harness.state().folder_planning.get("manuscript"), Some(&Some(Planning::Undefined)));
    assert_eq!(titles(&mut harness, Some(Planning::Undefined)), ["The crossing"]);
    assert_eq!(titles(&mut harness, None), ["Untitled"]);

    // Its card's mark moves it on: Undefined, then none.
    harness.get_by_label("Planning: Undefined").click();
    harness.run_steps(2);
    assert_eq!(planning(&harness, &second), None);
}

// ----- the Lore ----------------------------------------------------------------------

#[test]
fn gather_into_lore_brings_a_books_characters_in_and_links_them() {
    use crate::project::CHARACTERS;
    let dir = TempDir::new("gather-lore");
    let (lore_root, book_root, backups) = (dir.0.join("lore"), dir.0.join("book"), dir.0.join("backups"));
    let make = |root: &std::path::Path, title: &str, people: &[(&str, &str)]| {
        let mut p = Project::create(root, title).unwrap();
        for (name, text) in people {
            let id = p.add_document(&Place::Into(CHARACTERS.into()), name).unwrap();
            fs::write(p.file_path(&id).unwrap(), text).unwrap();
        }
        p.save().unwrap();
    };
    make(&lore_root, "Lore Bible", &[("Dina Rhoze", "Dina Rhoze is a political reporter.\n\nA long story."), ("Duke Wilcox", "A cook.\n\nHe runs the diner.")]);
    make(&book_root, "Underfoot", &[("Dina Rhoze", "A political columnist."), ("Duke Watanabe", "A cook."), ("Teah Clay", "A miner.")]);
    // The book is the one open.
    let mut harness = harness(Project::open(&book_root).unwrap());
    harness.state_mut().settings.auto_backup_folder = Some(backups.to_string_lossy().into_owned());
    harness.state_mut().gathering_for_test(lore_root.clone(), std::slice::from_ref(&book_root));
    harness.run_steps(2);
    harness.get_by_label("Look for What They Share").click();
    harness.run_steps(2);
    harness.get_by_label("In the Lore and in the books (1)");
    harness.get_by_label("New to the Lore (2)");
    harness.get_by_label("The Lore's text kept; Underfoot's line becomes its synopsis");

    // Watanabe is Wilcox, by that name.
    {
        let groups = harness.state_mut().gathered_groups().unwrap();
        let (wilcox, watanabe) = (groups.iter().position(|g| g.title == "Duke Wilcox").unwrap(), groups.iter().position(|g| g.title == "Duke Watanabe").unwrap());
        let into = crate::lore::join(groups, wilcox, watanabe);
        groups[into].title = "Duke Watanabe".into();
    }
    harness.run_steps(2);
    harness.get_by_label("Gather 3").click();
    harness.run_steps(4);
    harness.get_by_label_contains("Done. The Lore has 1 new and 2 brought up to date; 3 copies in 1 book replaced");

    // Backed up first; the book open again.
    let zips = fs::read_dir(&backups).unwrap().flatten().flat_map(|d| fs::read_dir(d.path()).unwrap().flatten());
    let before = zips.filter(|z| z.file_name().to_string_lossy().contains("before gathering into Lore")).count();
    assert_eq!(before, 2, "the Lore and the book");
    assert_eq!(harness.state().project.as_ref().unwrap().root, book_root);
    assert_eq!(harness.state().settings.lore_root.as_deref(), Some(lore_root.to_string_lossy().as_ref()));
    let lore = Project::open(&lore_root).unwrap();
    let names: Vec<&str> = lore.profile_items(CHARACTERS).into_iter().map(|n| n.title.as_str()).collect();
    assert_eq!(names, ["Dina Rhoze", "Duke Watanabe", "Teah Clay"]);
    let book = harness.state().project.as_ref().unwrap();
    assert!(book.profile_items(CHARACTERS).into_iter().all(|n| n.meta.lore.is_some()));
}

#[test]
fn a_scene_brings_characters_in_from_the_lore() {
    use crate::project::CHARACTERS;
    let (dir, lore_dir) = (TempDir::new("from-lore-book"), TempDir::new("from-lore-lore"));
    let lore_root = lore_dir.0.clone();
    let mut lore = Project::create(&lore_root, "Lore Bible").unwrap();
    for (name, text) in [("Cara Voss", "A detective."), ("Dina Rhoze", "A reporter.")] {
        let id = lore.add_document(&Place::Into(CHARACTERS.into()), name).unwrap();
        fs::write(lore.file_path(&id).unwrap(), text).unwrap();
    }
    lore.save().unwrap();
    let cara = lore.profile_items(CHARACTERS)[0].id.clone();
    let mut book = project(&dir, "Cara knocked.");
    book.add_document(&Place::Into(CHARACTERS.into()), "Dina Rhoze").unwrap();
    let scene = book.manifest.binder[0].children[0].id.clone();
    let mut harness = harness(book);
    harness.state_mut().settings.lore_root = Some(lore_root.to_string_lossy().into_owned());
    harness.state_mut().show_inspector = true;
    harness.state_mut().select(scene.clone());
    harness.run_steps(3);

    // + Character → From the Lore…: Dina's here already; Cara's not.
    harness.get_by_label("+ Character").click();
    harness.run_steps(2);
    harness.get_by_label("From the Lore\u{2026}").click();
    harness.run_steps(3);
    harness.get_by_label("in this book");
    harness.get_by_label("Cara Voss").click();
    harness.run_steps(2);
    harness.get_by_label("Bring In 1, into \u{201c}Untitled\u{201d} too").click();
    harness.run_steps(3);

    let project = harness.state().project.as_ref().unwrap();
    let copy = project.profile_items(CHARACTERS).into_iter().find(|n| n.title == "Cara Voss").unwrap();
    assert_eq!(copy.meta.lore.as_deref(), Some(cara.as_str()));
    assert_eq!(fs::read_to_string(project.file_path(&copy.id).unwrap()).unwrap(), "A detective.");
    assert!(project.node(&scene).unwrap().meta.links[CHARACTERS].contains(&copy.id));
    assert!(harness.state().lore_picker.is_none());
}

#[test]
fn a_books_linked_profiles_keep_in_step_with_the_lore() {
    use crate::project::CHARACTERS;
    let (dir, lore_dir) = (TempDir::new("in-step-book"), TempDir::new("in-step-lore"));
    let mut lore = Project::create(&lore_dir.0, "Lore Bible").unwrap();
    let dina_lore = lore.add_document(&Place::Into(CHARACTERS.into()), "Dina Rhoze").unwrap();
    let lore_file = lore.file_path(&dina_lore).unwrap();
    fs::write(&lore_file, "A reporter.\n\nShe keeps time.").unwrap();
    lore.save().unwrap();
    let mut book = project(&dir, "Dina wrote.");
    let copies = crate::lore::read(&lore_dir.0).unwrap();
    let dina = crate::lore::bring_in(&mut book, &copies).unwrap().remove(0);
    let teah = book.add_document(&Place::Into(CHARACTERS.into()), "Teah Clay").unwrap();
    fs::write(book.file_path(&teah).unwrap(), "A miner.").unwrap();
    book.save().unwrap();
    let book_file = book.file_path(&dina).unwrap();
    let mut harness = harness(book);
    harness.state_mut().settings.lore_root = Some(lore_dir.0.to_string_lossy().into_owned());
    let step = |h: &mut Harness<'static, WriterApp>| {
        h.state_mut().keep_in_step(0.0, true);
        h.state_mut().save_all();
        h.run_steps(2);
    };
    let read = |p: &std::path::Path| fs::read_to_string(p).unwrap();

    // Changed in the Lore: into the book.
    fs::write(&lore_file, "A political reporter.\n\nShe keeps time.").unwrap();
    step(&mut harness);
    assert_eq!(read(&book_file), "A political reporter.\n\nShe keeps time.");

    // Changed in the book (open, typed into): to the Lore.
    harness.state_mut().select(dina.clone());
    harness.run_steps(3);
    harness.get_by_label_contains("From the Lore \u{b7} in step");
    harness.state_mut().current().unwrap().doc.text = "A political reporter.\n\nShe keeps time, always.".into();
    step(&mut harness);
    assert_eq!(read(&lore_file), "A political reporter.\n\nShe keeps time, always.");

    // Both, in different paragraphs: merged, to both.
    harness.state_mut().current().unwrap().doc.text = "A political columnist.\n\nShe keeps time, always.".into();
    fs::write(&lore_file, "A political reporter.\n\nShe keeps time, always.\n\nShe lives on Edmond Avenue.").unwrap();
    step(&mut harness);
    let merged = "A political columnist.\n\nShe keeps time, always.\n\nShe lives on Edmond Avenue.";
    assert_eq!((read(&lore_file).as_str(), read(&book_file).as_str()), (merged, merged));

    // Both, the same paragraph: asked; the book's kept, here and there.
    harness.state_mut().current().unwrap().doc.text = merged.replace("columnist", "columnist, first").to_string();
    fs::write(&lore_file, merged.replace("columnist", "columnist, ten years")).unwrap();
    step(&mut harness);
    harness.get_by_label("Choose\u{2026}").click();
    harness.run_steps(3);
    harness.get_by_label("This book").click();
    harness.run_steps(1);
    harness.get_by_label("Keep These, Here and in the Lore").click();
    harness.run_steps(2);
    harness.state_mut().save_all();
    let kept = merged.replace("columnist", "columnist, first");
    assert_eq!((read(&lore_file), read(&book_file)), (kept.clone(), kept));

    // A profile the Lore hasn't got: added, and linked.
    harness.state_mut().select(teah.clone());
    harness.run_steps(3);
    harness.get_by_label("Add to the Lore").click();
    harness.run_steps(2);
    let lore = Project::open(&lore_dir.0).unwrap();
    let in_lore = lore.profile_items(CHARACTERS).into_iter().find(|n| n.title == "Teah Clay").unwrap().id.clone();
    assert_eq!(harness.state().project.as_ref().unwrap().node(&teah).unwrap().meta.lore.as_deref(), Some(in_lore.as_str()));
}

#[test]
fn names_and_synopses_keep_in_step_with_the_lore_too() {
    use crate::project::CHARACTERS;
    let (dir, lore_dir) = (TempDir::new("in-step-names-book"), TempDir::new("in-step-names-lore"));
    let mut lore = Project::create(&lore_dir.0, "Lore Bible").unwrap();
    let wilcox = lore.add_document(&Place::Into(CHARACTERS.into()), "Duke Wilcox").unwrap();
    fs::write(lore.file_path(&wilcox).unwrap(), "A cook.").unwrap();
    lore.save().unwrap();
    let mut book = project(&dir, "[[Duke Wilcox]] waved.");
    let scene = book.manifest.binder[0].children[0].id.clone();
    let duke = crate::lore::bring_in(&mut book, &crate::lore::read(&lore_dir.0).unwrap()).unwrap().remove(0);
    let mut harness = harness(book);
    harness.state_mut().settings.lore_root = Some(lore_dir.0.to_string_lossy().into_owned());
    let step = |h: &mut Harness<'static, WriterApp>| {
        h.state_mut().keep_in_step(0.0, true);
        h.state_mut().save_all();
        h.run_steps(2);
    };
    let in_lore = || Project::open(&lore_dir.0).unwrap().node(&wilcox).cloned().unwrap();
    let here = |h: &Harness<'static, WriterApp>| h.state().project.as_ref().unwrap().node(&duke).cloned().unwrap();

    // Renamed in the Lore: renamed here, references and all.
    let mut lore = Project::open(&lore_dir.0).unwrap();
    crate::lore::rename(&mut lore, CHARACTERS, &wilcox, "Duke Watanabe").unwrap();
    lore.save().unwrap();
    step(&mut harness);
    assert_eq!(here(&harness).title, "Duke Watanabe");
    assert_eq!(harness.state().document_text(&scene).unwrap(), "[[Duke Watanabe]] waved.");

    // A synopsis written here: into the Lore.
    harness.state_mut().change_meta_for_test(&duke, |m| m.synopsis = "Runs the diner.".into());
    step(&mut harness);
    assert_eq!(in_lore().meta.synopsis, "Runs the diner.");

    // Renamed differently on both sides: asked; the Lore's kept.
    let mut lore = Project::open(&lore_dir.0).unwrap();
    crate::lore::rename(&mut lore, CHARACTERS, &wilcox, "Duke T. Watanabe").unwrap();
    lore.save().unwrap();
    harness.state_mut().apply(BinderAction::FinishRename { id: duke.clone(), title: "Old Duke".into() });
    step(&mut harness);
    harness.state_mut().select(duke.clone());
    harness.run_steps(3);
    harness.get_by_label("Choose\u{2026}").click();
    harness.run_steps(3);
    harness.get_by_label("The Lore: Duke T. Watanabe");
    harness.get_by_label("Keep These, Here and in the Lore").click();
    harness.run_steps(3);
    assert_eq!((here(&harness).title, in_lore().title), ("Duke T. Watanabe".to_owned(), "Duke T. Watanabe".to_owned()));
    // And in step after.
    step(&mut harness);
    harness.get_by_label_contains("From the Lore \u{b7} in step");
}

#[test]
fn in_this_scenes_pills_wrap_inside_the_inspector() {
    use crate::project::{CHARACTERS, THREADS};
    let dir = TempDir::new("pills-wrap");
    let mut p = project(&dir, "Skyla read.");
    let scene = p.manifest.binder[0].children[0].id.clone();
    let kind = crate::project::profile_presets().into_iter().map(|(k, _)| k).find(|k| k.id == THREADS).unwrap();
    p.add_profile_folder(kind).unwrap();
    let mut meta = p.node(&scene).unwrap().meta.clone();
    for name in ["Animals of the Sparking", "Dead kids", "Paranormal Weirdness", "Who sank the ferry?", "The letter nobody sent"] {
        let id = p.add_document(&Place::Into(THREADS.into()), name).unwrap();
        meta.links.entry(THREADS.into()).or_default().push(id);
    }
    for name in ["Skyla Eaton", "Dark", "Ciya Raybeck", "Johla Raybeck"] {
        let id = p.add_document(&Place::Into(CHARACTERS.into()), name).unwrap();
        meta.links.entry(CHARACTERS.into()).or_default().push(id);
    }
    p.set_meta(&scene, meta);
    let mut harness = harness(p);
    harness.state_mut().show_inspector = true;
    harness.state_mut().select(scene);
    harness.run_steps(4);
    // Every pill inside the window: they wrap, rather than pushing the
    // inspector (and everything with it) wider than the window.
    for name in ["Paranormal Weirdness", "The letter nobody sent", "Johla Raybeck"] {
        let rect = harness.get_by_label(name).rect();
        assert!(rect.right() <= 1000.0 && rect.left() >= 0.0, "{name} at {rect:?}");
    }
    let doc = harness.get_by_label("Document text").rect();
    assert!(doc.left() >= 0.0, "the editor's still on screen: {doc:?}");
    // Nor the inspector made wider than it was (about 280 of the 1,000).
    let inspector = harness.get_by_label("Synopsis").rect();
    assert!(inspector.left() > 650.0, "the inspector's widened: {inspector:?}");
}

#[test]
fn a_big_sync_waits_to_be_told_and_backs_up_first() {
    let dir = TempDir::new("big-sync");
    let backups = TempDir::new("big-sync-backups");
    let p = project(&dir, "The draft.");
    let id = p.documents()[0].id.clone();
    let root = p.root.clone();
    let mut harness = harness(p);
    harness.state_mut().settings.auto_backup_folder = Some(backups.0.to_string_lossy().into_owned());
    let held = crate::sync::Held { incoming: vec![id.clone()], outgoing: vec![id.clone()], gone: vec![id], documents: 3 };
    harness.state_mut().sync_held = Some((root.clone(), held.clone()));
    harness.run_steps(2);
    harness.get_by_label("Look before it syncs");
    harness.get_by_label_contains("would replace 3 of the project's 3 documents");
    assert_eq!(harness.state().context_help(), "syncing");

    // Not now: put away, and no automatic syncs meanwhile.
    harness.get_by_label("Not Now").click();
    harness.run_steps(2);
    assert!(harness.state().sync_held.is_none());
    assert!(harness.state().sync_paused);
    assert!(harness.query_by_label("Look before it syncs").is_none());

    // Asked again, and gone ahead with: backed up, then synced unguarded.
    harness.state_mut().sync_held = Some((root, held));
    harness.run_steps(2);
    harness.get_by_label("Back Up and Sync").click();
    harness.run_steps(1);
    assert!(harness.state().sync_held.is_none());
    assert!(harness.state().sync_go_ahead && harness.state().sync_now);
    let zips: Vec<_> = walk_files(&backups.0).into_iter().filter(|p| p.to_string_lossy().ends_with("before a big sync.zip")).collect();
    assert_eq!(zips.len(), 1, "backed up first");
}

fn walk_files(dir: &std::path::Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            out.extend(walk_files(&path));
        } else {
            out.push(path);
        }
    }
    out
}

#[test]
fn a_reckoning_works_out_each_line_beside_it() {
    let dir = TempDir::new("reckoning");
    let mut harness = harness(project(&dir, "A chapter."));
    let selected = harness.state().selected.clone().unwrap();
    harness.state_mut().apply(BinderAction::NewReckoning(selected));
    harness.run_steps(3);
    harness.event(egui::Event::Text("Timeline".into()));
    harness.key_press(egui::Key::Enter);
    harness.run_steps(3);
    let app = harness.state();
    let p = app.project.as_ref().unwrap();
    let node = p.documents().into_iter().find(|n| n.title == "Timeline").expect("made");
    assert!(node.meta.reckoner && node.meta.exclude_from_compile, "a Reckoning, left out of compiling");
    assert!(current_text(&mut harness).unwrap().starts_with("<!-- A sum on each line"), "started with a note");

    // (The inspector's ? for help is one already.)
    let helps = harness.query_all_by_label("?").count();
    harness.state_mut().current().unwrap().doc.text = "Day 1 = 3 March 1887\nthe trial = Day 1 + 9 days\nx = 3 + flurb".into();
    harness.run_steps(3);
    harness.get_by_label("Thu 3 Mar 1887 \u{b7} Day 1");
    harness.get_by_label("Sat 12 Mar 1887 \u{b7} Day 10");
    assert_eq!(harness.query_all_by_label("?").count(), helps + 1, "the line that can't be worked out");
    assert_eq!(harness.state().context_help(), "reckoner");
    // Its sums aren't the book's words.
    assert_eq!(harness.state().today_and_total().1, 2);

    if let Ok(dir) = std::env::var("SHOT_DIR") {
        harness.state_mut().current().unwrap().doc.text = "# The trial\n\nDay 1 = 3 March 1887\nthe trial = Day 1 + 9 days\nMara born = 2 June 1871\nMara's age at the trial\n\n## Getting there\nferry = 40 km at 12 km/h\narrive = the trial at dusk + ferry\n\n## Money\n1 crown = 12 shillings\npurse = 3 crowns - 20 shillings\n\n## Words\nstory = 5,000 words\npart 3 = story × 15%\nx = 3 + flurb".into();
        harness.run_steps(3);
        harness.render().unwrap().save(format!("{dir}/reckoning.png")).unwrap();
        harness.state_mut().show_inspector = false;
        harness.run_steps(3);
        harness.render().unwrap().save(format!("{dir}/reckoning-wide.png")).unwrap();
        harness.state_mut().show_inspector = true;
    }

    // Not a Reckoning any more: no answers.
    let id = harness.state().selected.clone().unwrap();
    let p = harness.state_mut().project.as_mut().unwrap();
    let meta = p.node(&id).unwrap().meta.clone();
    p.set_meta(&id, crate::project::Meta { reckoner: false, ..meta });
    harness.run_steps(3);
    assert!(harness.query_by_label("Sat 12 Mar 1887 \u{b7} Day 10").is_none());
}

// ----- the Writing Log -------------------------------------------------------

/// A tracker that answers one request with `message`, and hands back the
/// JSON it was sent.
fn one_tracker(message: &'static str) -> (String, std::thread::JoinHandle<serde_json::Value>) {
    use std::io::{BufRead, BufReader, Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/log", listener.local_addr().unwrap());
    let handle = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let mut length = 0;
        loop {
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            if let Some(n) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                length = n.trim().parse().unwrap();
            }
            if line == "\r\n" {
                break;
            }
        }
        let mut body = vec![0; length];
        reader.read_exact(&mut body).unwrap();
        let reply = serde_json::json!({ "message": message }).to_string();
        let head = format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", reply.len());
        stream.write_all(format!("{head}{reply}").as_bytes()).unwrap();
        serde_json::from_slice(&body).unwrap()
    });
    (url, handle)
}

#[test]
fn log_today_sends_the_days_minutes_and_words() {
    let dir = TempDir::new("log-today");
    let mut harness = harness(project(&dir, "Already here."));
    harness.run_steps(2);

    // Typing, then two minutes reading it over, not a key pressed, then a
    // little more: two minutes' writing, the reading and all.
    harness.event(egui::Event::Text(" Then the snow came.".into()));
    harness.run_steps(2);
    harness.state_mut().clock.wind_back(120.0);
    harness.event(egui::Event::Text(" More.".into()));
    harness.run_steps(2);
    harness.state_mut().save_all();
    assert_eq!(harness.state().stats.minutes(crate::stats::today()), 2);

    // Statistics says so; without a Writing Log, there's nothing to log to.
    harness.state_mut().open_stats();
    harness.run_steps(2);
    harness.get_by_label("2 minutes writing today");
    assert!(harness.query_by_label("Log Today").is_none());

    let (url, sent) = one_tracker("Logged 2 minutes of writing in your codex.");
    harness.state_mut().settings.log_url = url;
    harness.state_mut().log_key = "the-key".into();
    harness.run_steps(2);
    harness.get_by_label("Log Today").click();
    for _ in 0..200 {
        harness.run_steps(1);
        if harness.state().log_running.is_none() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    harness.run_steps(2);
    assert_eq!(harness.state().error, None);
    harness.get_by_label_contains("Logged 2 minutes of writing in your codex.");
    let sent = sent.join().unwrap();
    assert_eq!(sent["minutes"], 2);
    assert_eq!(sent["words"], 5);
    assert_eq!(sent["day"], crate::stats::key(crate::stats::today()));
    let id = harness.state().project.as_ref().unwrap().manifest.sync_id.clone().unwrap();
    assert_eq!(sent["id"], format!("sloth-{id}-{}", crate::stats::today().format("%Y%m%d")));
    assert_eq!(sent["project"], harness.state().project.as_ref().unwrap().manifest.title);
    assert_eq!(sent["kind"], harness.state().project.as_ref().unwrap().manifest.kind.name());
}

/// The little sloth visits in each of its ways, only in the empty space
/// below the rows; `SHOT_DIR=/some/dir` to look at them.
#[test]
fn the_sloth_visits_below_the_rows() {
    use crate::visits::{Kind, Spot, Visit};
    let dir = TempDir::new("visits");
    let mut harness = harness(project(&dir, "Rain again on the bay."));
    harness.set_size(egui::vec2(1000.0, 900.0));
    harness.state_mut().show_inspector = true;
    harness.run_steps(3);
    let ways = [
        (Kind::Hanging, Spot::Binder, "hanging-binder", (6, 15)),
        (Kind::Hanging, Spot::Inspector, "hanging-inspector", (1, 15)),
        (Kind::Climbing, Spot::Binder, "climbing", (10, 15)),
        (Kind::Asleep, Spot::Binder, "asleep", (6, 23)),
        (Kind::Hanging, Spot::Binder, "hanging-autumn", (10, 15)),
        (Kind::Peeking, Spot::Binder, "peeking", (6, 15)),
    ];
    for (kind, spot, name, when) in ways {
        harness.state_mut().visit_when = Some(when);
        let now = harness.ctx.input(|i| i.time);
        harness.state_mut().visits.visit = Some(Visit { kind, spot, start: now - 20.0, end: now + 600.0, along: 0.5, leaving: None });
        harness.run_steps(3);
        let visit = harness.state().visits.visit.expect("still here");
        assert!(visit.leaving.is_none(), "{name}: it went straight away");
        if let Ok(shots) = std::env::var("SHOT_DIR") {
            harness.render().unwrap().save(format!("{shots}/sloth-{name}.png")).unwrap();
            // And in a light theme.
            let ctx = harness.ctx.clone();
            harness.state_mut().settings.theme = sloth_core::theme::ThemeChoice::Light;
            harness.state_mut().apply_settings(&ctx);
            harness.run_steps(3);
            harness.render().unwrap().save(format!("{shots}/sloth-{name}-light.png")).unwrap();
            harness.state_mut().settings.theme = sloth_core::theme::ThemeChoice::default();
            harness.state_mut().apply_settings(&ctx);
            harness.run_steps(3);
        }
    }
    // Focus mode: it goes.
    harness.state_mut().focus_mode = true;
    harness.run_steps(2);
    assert!(harness.state().visits.visit.is_none_or(|v| v.leaving.is_some()));
}

// ----- generators ----------------------------------------------------------------

#[test]
fn generators_roll_hold_keep_and_make_a_profile() {
    use egui_kittest::kittest::NodeT;
    let dir = TempDir::new("generators");
    let mut p = project(&dir, "The ferry had gone.");
    for name in ["Thorvald", "Ragnhild", "Sigrun"] {
        p.add_document(&Place::Into("characters".into()), name).unwrap();
    }
    p.save().unwrap();
    let mut harness = harness(p);
    harness.state_mut().open_generators();
    harness.run_steps(3);
    // Ten names to start, Classic: three characters aren't enough to learn from.
    let words = |h: &Harness<'static, WriterApp>| h.state().generators.as_ref().unwrap().made_words();
    let first = words(&harness);
    assert_eq!(first.len(), 10);
    assert!(first.iter().all(|w| w.len() == 2));
    assert!(harness.get_by_label("Your world").accesskit_node().is_disabled());

    // Hold the first name's first word, and roll: it stays, the rest change.
    harness.get_by_label(&first[0][0]).click();
    harness.run_steps(2);
    harness.get_by_label("Roll").click();
    harness.run_steps(2);
    let second = words(&harness);
    assert_eq!(second[0][0], first[0][0]);
    assert_ne!(second[1..], first[1..]);

    // Keep one: it's with the project, and can be trimmed.
    harness.get_all_by_label("Keep").next().unwrap().click();
    harness.run_steps(2);
    let kept = harness.state().project.as_ref().unwrap().manifest.kept.clone();
    assert_eq!(kept, [second[0].join(" ")]);
    assert!(harness.state().manifest_dirty);

    // Places, and back.
    harness.get_by_label("Places").click();
    harness.run_steps(2);
    assert!(words(&harness).iter().all(|w| (1..=4).contains(&w.len())));
    if let Ok(dir) = std::env::var("SHOT_DIR") {
        harness.render().unwrap().save(format!("{dir}/generators.png")).unwrap();
    }

    // A new character from a kept name: made, and never made again.
    let name = kept[0].clone();
    harness.state_mut().make_generated_profile("characters", &name);
    harness.run_steps(2);
    let project = harness.state().project.as_ref().unwrap();
    assert!(project.profile_items("characters").iter().any(|n| n.title == name));
    assert_eq!(harness.state().context_help(), "generators");
}

#[test]
fn generators_learn_your_world_from_its_names() {
    let dir = TempDir::new("generators-world");
    let mut p = project(&dir, "");
    for name in ["Thorvald", "Ragnhild", "Sigrun", "Halvard", "Torstein", "Ingrid"] {
        p.add_document(&Place::Into("characters".into()), name).unwrap();
    }
    p.save().unwrap();
    let mut harness = harness(p);
    harness.state_mut().open_generators();
    harness.run_steps(3);
    harness.get_by_label("Your world").click();
    harness.run_steps(2);
    let g = harness.state().generators.as_ref().unwrap();
    assert_eq!(g.made_words().len(), 10);
    let taken = ["thorvald", "ragnhild", "sigrun", "halvard", "torstein", "ingrid"];
    assert!(g.made_words().iter().flatten().all(|w| !taken.contains(&w.to_lowercase().as_str())));
}
