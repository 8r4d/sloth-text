//! The Story Map of a document (⌘4 on a document; see storymap.rs): a row
//! for each profile that turns up in it, along the document from its
//! first word to its last, with threads' open stretches and what wants
//! looking at. Click a mark to go to it in the text. Under the rows, the
//! Feelings: each one's numbers (`[[Mara|-3]]`) as a line along the same
//! story, their emotional journey.
//!
//! Also Track This (right-click on selected words): the words become a
//! profile, with them under Also known as, so the Story Map and the
//! Tracker follow them.

use eframe::egui::{self, Color32, Pos2, Rect, RichText, Sense, Stroke, Vec2};

use super::WriterApp;
use crate::character::{Section, Sheet};
use crate::presence;
use crate::project::{CHARACTERS, Place, THREADS};
use crate::storymap::{self, Beat, FEELING_MAX, Issue, Line, Map, Mark, Shape};

/// Seconds a worked-out map is kept (the text changes as you write).
const REFRESH: f64 = 2.0;
/// The names' column.
const NAMES: f32 = 200.0;
/// The ruler over the rows.
const RULER: f32 = 26.0;
/// A row, without its issues; and each issue's line.
const ROW: f32 = 34.0;
/// The parts strip's height.
const PARTS: f32 = 34.0;
const ISSUE: f32 = 16.0;
/// What wants looking at.
pub(super) const AMBER: Color32 = Color32::from_rgb(0xc9, 0x8a, 0x22);
/// The Feelings chart: the height of one step of the scale.
const FEELING_STEP: f32 = 13.0;

/// A line's colour in the Feelings chart (and its dot by its row's name):
/// the first label colours, taken so neighbours differ most (red, blue,
/// yellow, purple, green, orange, teal, pink).
fn feeling_color(n: usize) -> Color32 {
    const ORDER: [u8; 8] = [0, 5, 2, 6, 3, 1, 4, 7];
    crate::app::inspector::label_color(ORDER[n % ORDER.len()])
}

/// A feeling as it's written: +2, −3, 0.
pub(super) fn signed(value: i8) -> String {
    match value {
        v if v > 0 => format!("+{v}"),
        v if v < 0 => format!("\u{2212}{}", -v),
        _ => "0".to_owned(),
    }
}

/// How the Story Map is shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum MapView {
    #[default]
    Along,
    ByPart,
    Threads,
}

/// A bracket's row, and the room for its name above it.
const BRACKET_ROW: f32 = 30.0;

/// The threads as brackets along the story (see `storymap::brackets`):
/// each from where it opens to where it closes, nested ones on rows under
/// what holds them, crossing ones in amber. Returns a place clicked.
fn draw_threads(ui: &mut egui::Ui, map: &Map) -> Option<std::ops::Range<usize>> {
    let brackets = storymap::brackets(map);
    if brackets.is_empty() {
        return None;
    }
    let visuals = ui.visuals().clone();
    let accent = visuals.hyperlink_color;
    let full = ui.available_width();
    let (ruler, _) = ui.allocate_exact_size(Vec2::new(full, RULER), Sense::hover());
    let (x0, x1) = (ruler.left() + 12.0, ruler.right() - 12.0);
    let x_of = |word: usize| x0 + (x1 - x0) * (word as f32 / map.words.max(1) as f32).min(1.0);
    draw_ruler(ui, ruler, map, x0, x1, &x_of);
    let rows = brackets.iter().map(|b| b.row).max().unwrap_or(0) + 1;
    let (area, _) = ui.allocate_exact_size(Vec2::new(full, rows as f32 * BRACKET_ROW + 12.0), Sense::hover());
    let painter = ui.painter().clone();
    let mut clicked = None;
    for (k, b) in brackets.iter().enumerate() {
        let line = &map.lines[b.line];
        let crossed = !b.crosses.is_empty();
        let color = if crossed { AMBER } else { accent.gamma_multiply(0.55 + 0.45 / (b.depth as f32 + 1.0)) };
        let y = area.top() + 18.0 + b.row as f32 * BRACKET_ROW;
        let (xa, xb) = (x_of(b.from), x_of(b.to).max(x_of(b.from) + 6.0));
        let stroke = Stroke::new(2.0, color);
        // ┌──┐: a bar with its ends turned down; open at the end, a dashed tail and a ?
        painter.line_segment([Pos2::new(xa, y + 7.0), Pos2::new(xa, y)], stroke);
        if b.closed {
            painter.line_segment([Pos2::new(xa, y), Pos2::new(xb, y)], stroke);
            painter.line_segment([Pos2::new(xb, y), Pos2::new(xb, y + 7.0)], stroke);
        } else {
            painter.extend(egui::Shape::dashed_line(&[Pos2::new(xa, y), Pos2::new(xb, y)], stroke, 6.0, 4.0));
            painter.text(Pos2::new(xb + 4.0, y), egui::Align2::LEFT_CENTER, "?", egui::FontId::proportional(12.0), AMBER);
        }
        // Its name, above the bar at its start.
        let galley = painter.layout_no_wrap(line.title.clone(), egui::FontId::proportional(11.5), visuals.text_color());
        let name_at = Pos2::new(xa + 3.0, y - 15.0);
        let hot = Rect::from_min_size(name_at, galley.size()).union(Rect::from_min_max(Pos2::new(xa, y - 2.0), Pos2::new(xb, y + 8.0)));
        painter.galley(name_at, galley, visuals.text_color());
        let response = ui.interact(hot, ui.scope_id().with(("bracket", k)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        if response.clicked() {
            clicked = line.hits.iter().find(|h| h.word >= b.from).map(|h| h.at.clone());
        }
        if response.hovered() {
            let pct = |w: usize| (w * 100) / map.words.max(1);
            let mut hover = format!("{}: opens {}% of the way in", line.title, pct(b.from));
            hover.push_str(&if b.closed { format!(", closes at {}%", pct(b.to)) } else { ", and never closes".to_owned() });
            let inside: Vec<&str> = brackets.iter().filter(|a| a.from >= b.from && a.to <= b.to && a.depth > b.depth && !std::ptr::eq(*a, b)).map(|a| map.lines[a.line].title.as_str()).collect();
            if !inside.is_empty() {
                hover.push_str(&format!("\nOpened inside it: {}", inside.join(", ")));
            }
            for j in &b.crosses {
                let other = &map.lines[brackets[*j].line].title;
                hover.push_str(&format!("\nCrosses {other}: one opens inside the other but closes after it"));
            }
            response.on_hover_text(hover);
        }
    }
    clicked
}

/// A map worked out, for a document, when.
pub(super) struct Cached {
    doc: String,
    at: f64,
    pub(super) map: Map,
    /// The text mapped: the document's, or a folder's documents joined.
    text: String,
    /// For a folder, where each document is in `text`.
    segments: Vec<storymap::Segment>,
}

/// The Track This box.
pub(super) struct TrackThis {
    /// The words, as selected.
    phrase: String,
    /// The profile's name.
    name: String,
    /// The kind (its id) to make it.
    kind: String,
}

impl WriterApp {
    /// Whether this project has the Story Map (and Track This): with the
    /// story or short story tools, or the Tracker, and some kind of profile.
    pub(super) fn shows_story_map(&self) -> bool {
        self.project.as_ref().is_some_and(|p| !p.profile_kinds().is_empty())
            && (self.shows_tracker() || self.tools_on(crate::project::ToolSet::ShortStory))
    }

    /// The right-click menu's Thread submenu for a document, with the
    /// cursor at `cursor` (characters): the threads open there, then the
    /// rest (the Threads folder's, and any tagged in the text).
    pub(super) fn thread_menu(&self, text: &str, cursor: usize) -> Option<sloth_core::editor::ThreadMenu> {
        let project = self.project.as_ref()?;
        let profiles: Vec<String> = project.profile_items(THREADS).into_iter().map(|n| n.title.clone()).collect();
        let at = text.char_indices().nth(cursor).map_or(text.len(), |(i, _)| i);
        let (tagged, open_here) = storymap::threads_at(text, at, &profiles);
        // A profile's own name where there is one.
        let canonical = |name: &String| profiles.iter().find(|p| p.eq_ignore_ascii_case(name)).cloned().unwrap_or_else(|| name.clone());
        let open: Vec<String> = open_here.iter().map(canonical).collect();
        let mut others: Vec<String> = Vec::new();
        for name in profiles.iter().cloned().chain(tagged.iter().map(canonical)) {
            if !open.iter().chain(&others).any(|o| o.eq_ignore_ascii_case(&name)) {
                others.push(name);
            }
        }
        (!open.is_empty() || !others.is_empty()).then_some(sloth_core::editor::ThreadMenu { open, others })
    }

    /// The right-click menu's Feeling submenu for document `doc`, with the
    /// cursor at `cursor` (characters): the characters its In This Scene
    /// has (linked by hand, then tagged in the text, as the inspector
    /// lists them), each with the last feeling marked for them before the
    /// cursor. A feeling tagged for a name with no profile is offered too.
    /// Empty (the menu then says how to add some) when there are none.
    pub(super) fn feeling_menu(&self, doc: &str, text: &str, cursor: usize) -> Option<sloth_core::editor::FeelingMenu> {
        let project = self.project.as_ref()?;
        project.profile_kind(CHARACTERS)?;
        let at = text.char_indices().nth(cursor).map_or(text.len(), |(i, _)| i);
        let who = |name: &str| crate::references::resolve(project, name).filter(|t| !t.is_document());
        let mut characters: Vec<(String, Option<i8>)> = Vec::new();
        let add = |title: String, characters: &mut Vec<(String, Option<i8>)>| -> usize {
            match characters.iter().position(|(t, _)| t.eq_ignore_ascii_case(&title)) {
                Some(i) => i,
                None => {
                    characters.push((title, None));
                    characters.len() - 1
                }
            }
        };
        // Linked by hand, as the Characters folder has them.
        let linked = project.node(doc).and_then(|n| n.meta.links.get(CHARACTERS).cloned()).unwrap_or_default();
        for node in project.profile_items(CHARACTERS).into_iter().filter(|n| linked.contains(&n.id)) {
            add(node.title.clone(), &mut characters);
        }
        // Tagged in the text, with their feelings so far.
        for (range, inner) in sloth_core::markdown::references(text) {
            let (name, pin) = crate::references::split(inner);
            let feeling = pin.and_then(storymap::feeling);
            let title = match who(inner) {
                Some(t) if t.kind == CHARACTERS => project.node(&t.id).map_or_else(|| name.to_owned(), |n| n.title.clone()),
                // Another kind of profile: not a character.
                Some(_) => continue,
                // No profile of this name: only if it's given a feeling.
                None if feeling.is_some() => name.to_owned(),
                None => continue,
            };
            let i = add(title, &mut characters);
            if let Some(value) = feeling
                && range.start < at
            {
                characters[i].1 = Some(value);
            }
        }
        Some(sloth_core::editor::FeelingMenu { characters })
    }

    /// Whether `id` is a document that can have a Story Map: not a folder,
    /// a profile or a research file.
    fn mappable(&self, id: &str) -> bool {
        self.project.as_ref().and_then(|p| p.node(id)).is_some_and(|n| n.is_document() && !n.is_file()) && self.profile_kind_of(id).is_none()
    }

    /// ⌘4 on a document: its Story Map, or back to its text.
    pub(super) fn toggle_story_map(&mut self) {
        if self.story_map.take().is_some() {
            self.focus_editor = true;
            return;
        }
        if let Some(id) = self.selected.clone().filter(|id| self.mappable(id)) {
            self.story_map = Some(id);
        }
    }

    /// Whether ⌘4 means the Story Map just now (a document's selected).
    pub(super) fn story_map_key(&self) -> bool {
        self.shows_story_map() && self.selected.as_deref().is_some_and(|id| self.mappable(id))
    }

    #[cfg(test)]
    pub(super) fn work_out_story_map(&self, doc: &str) -> Option<Map> {
        self.work_out(doc).map(|(map, _, _)| map)
    }

    /// The map of a document, or of a folder's documents read as one story
    /// (each a part), with the text mapped and where each document is in it.
    pub(super) fn work_out(&self, doc: &str) -> Option<(Map, String, Vec<storymap::Segment>)> {
        let project = self.project.as_ref()?;
        let folder = project.node(doc).is_some_and(|n| n.is_folder());
        let (text, segments) = if folder {
            let docs: Vec<(String, String, String)> = project
                .documents_under(doc)
                .into_iter()
                .filter(|n| !n.is_file())
                .map(|n| (n.id.clone(), n.title.clone(), self.document_text(&n.id).unwrap_or_default()))
                .collect();
            storymap::joined(&docs)
        } else {
            (self.document_text(doc)?, Vec::new())
        };
        let mut profiles = Vec::new();
        for kind in project.profile_kinds() {
            for node in project.profile_items(&kind.id) {
                let sheet = Sheet::parse(&self.document_text(&node.id).unwrap_or_default());
                let aliases = sheet.sections.iter().find(|s| s.heading.trim().eq_ignore_ascii_case("Also known as")).map(|s| s.text.clone()).unwrap_or_default();
                // A thread's title is a description, not a name: only its
                // Also known as is looked for.
                let names = if kind.id == THREADS { presence::names("", &aliases) } else { presence::names(&node.title, &aliases) };
                profiles.push(storymap::Profile { id: node.id.clone(), title: node.title.clone(), kind: kind.id.clone(), item: kind.item.clone(), names, away: node.meta.tracker.away });
            }
        }
        let resolve = |inner: &str| crate::references::resolve(project, inner).filter(|t| !t.is_document()).map(|t| t.id);
        let marks: Vec<usize> = segments.iter().map(|s| s.mark).collect();
        let mut map = storymap::map_with(&text, &profiles, resolve, folder.then_some(marks.as_slice()));
        if let Some(node) = project.node(doc) {
            storymap::check_shapes(&mut map, &node.meta.shapes);
        }
        Some((map, text, segments))
    }

    /// The Story Map, in place of the document's text.
    pub(super) fn story_map_view(&mut self, ui: &mut egui::Ui, doc: &str) {
        if let Some(structure) = self.story_map_plot_pick.take() {
            self.set_story_structure(doc, &structure);
        }
        let now = ui.input(|i| i.time);
        if self.story_map_cache.as_ref().is_none_or(|c| c.doc != doc || now - c.at > REFRESH) {
            let Some((map, text, segments)) = self.work_out(doc) else { return };
            self.story_map_cache = Some(Cached { doc: doc.to_owned(), at: now, map, text, segments });
        }
        ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(REFRESH));
        let Some(cached) = self.story_map_cache.as_ref() else { return };
        let map = &cached.map;
        let title = self.project.as_ref().and_then(|p| p.node(doc)).map(|n| n.title.clone()).unwrap_or_default();
        let text = cached.text.clone();
        let folder = !cached.segments.is_empty() || self.project.as_ref().and_then(|p| p.node(doc)).is_some_and(|n| n.is_folder());
        // The document's target, shared among its parts as their budgets.
        let target = self.project.as_ref().and_then(|p| p.node(doc)).and_then(|n| n.meta.target_words).filter(|t| *t > 0);

        let mut back = false;
        ui.horizontal(|ui| {
            ui.label(RichText::new("Story Map").strong().size(18.0));
            ui.label(RichText::new(format!("{title} \u{b7} {} words", crate::stats::thousands(map.words as u32))).weak());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                super::about_ui::help_button(ui, "story-map");
                let back_to = if folder { "Back to the Tracker" } else { "Back to the Text" };
                if ui.button(back_to).on_hover_text(sloth_core::keys::shown("\u{2318}4")).clicked() {
                    back = true;
                }
            });
        });
        // Along the story, by part (the Tracker's grid, for a story in one
        // document), or its threads as nested brackets.
        let mut view = self.story_map_mode;
        let structure = self.project.as_ref().and_then(|p| p.node(doc)).map(|n| n.meta.structure.clone()).unwrap_or_default();
        let mut picked = structure.clone();
        ui.horizontal(|ui| {
            ui.label("Plot");
            egui::ComboBox::from_id_salt("story-map-plot")
                .selected_text(if picked.is_empty() { "None" } else { picked.as_str() })
                .width(170.0)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut picked, String::new(), "None");
                    for guide in storymap::structures() {
                        ui.selectable_value(&mut picked, guide.name.to_owned(), guide.name);
                    }
                })
                .response
                .on_hover_text("Hold the story up against a plot structure: where its beats fall, and whether parts named for them start near there")
                // Named for VoiceOver (and tests).
                .widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, true, "Plot structure"));
            ui.add_space(16.0);
            ui.selectable_value(&mut view, MapView::Along, "Along the Story");
            let parts = !map.parts.is_empty();
            let by = ui.selectable_value(&mut view, MapView::ByPart, "By Part");
            by.on_hover_text(if parts { "A column for each part: who's in it, and your notes for it" } else { "A column for each part. Mark the parts first: right-click \u{2192} Start a Part Here" });
            ui.selectable_value(&mut view, MapView::Threads, "Threads")
                .on_hover_text("Each thread as a bracket from where it opens to where it closes, those opened inside others nested under them");
            if view == MapView::ByPart {
                ui.add_space(12.0);
                ui.checkbox(&mut self.story_map_notes, "Notes").on_hover_text("Each note's words in its square, to read the grid as a plan");
            }
        });
        self.story_map_mode = view;
        let by_part = view == MapView::ByPart;
        if picked != structure {
            // Kept now, the map's worked out again next frame.
            self.story_map_plot_pick = Some(picked.clone());
        }
        let beats = storymap::beats(&picked);
        ui.add_space(4.0);
        match view {
            MapView::ByPart => super::parts_grid_ui::grid_legend(ui),
            MapView::Threads => {
                ui.label(RichText::new("Threads close in the reverse order they open, like brackets: the last opened closes first. Amber where two cross. Click a thread's name to go to where it opens.").small().weak());
            }
            MapView::Along => legend(ui),
        }
        ui.add_space(8.0);

        if map.lines.is_empty() && map.parts.is_empty() {
            let hint = "Tag a thread where it starts with [[The debt|opens]], where it moves along with [[The debt]], and where it's answered with [[The debt|closes]]. Characters show wherever their names are, and how things stand for them with a number, \u{2212}5 to +5: [[Mara|-3]]. Or select words in the text, right-click and choose Track This\u{2026} or Feeling. Right-click \u{2192} Start a Part Here marks where each part of the story begins.";
            self.empty_state(ui, super::sloth_ui::Pose::Reading, "Nothing to map yet", hint);
            if back {
                self.toggle_story_map();
            }
            return;
        }

        if view == MapView::Threads {
            let map = &self.story_map_cache.as_ref().expect("worked out above").map;
            let jump = egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| draw_threads(ui, map)).inner;
            let none = !map.lines.iter().any(|l| l.thread);
            if none {
                let hint = "Tag where a thread opens with [[The debt|opens]] and where it's answered with [[The debt|closes]] (or make a Threads profile). Here each shows as a bracket, the ones opened inside others nested under them.";
                self.empty_state(ui, super::sloth_ui::Pose::Reading, "No threads yet", hint);
            }
            if let Some(at) = jump {
                self.story_map_go(ui.ctx(), doc, at);
            }
            if back {
                self.toggle_story_map();
            }
            return;
        }

        if by_part {
            let map = &self.story_map_cache.as_ref().expect("worked out above").map;
            if map.parts.is_empty() {
                let hint = "A story in parts shows here as a grid: a column for each part, a row for each character and thread. Right-click at the start of a paragraph \u{2192} Start a Part Here to mark where each part begins (headings and scene breaks count too). A part note with nothing under it yet is a part too, to plan before you write.";
                self.empty_state(ui, super::sloth_ui::Pose::Reading, "No parts yet", hint);
            } else {
                let notes = self.story_map_notes;
                let action = egui::ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| super::parts_grid_ui::draw_grid(ui, map, &text, target, notes, &beats)).inner;
                match action {
                    Some(super::parts_grid_ui::GridAction::Go(at)) => self.story_map_go(ui.ctx(), doc, at),
                    Some(super::parts_grid_ui::GridAction::Plan { part, line }) => {
                        let map = self.story_map_cache.as_ref().expect("worked out above").map.clone();
                        self.start_plan(doc, &map, part, line);
                    }
                    None => {}
                }
            }
            if back {
                self.toggle_story_map();
            }
            return;
        }

        let mut jump = None;
        let mut toggled: Option<String> = None;
        let mut reshaped: Option<(String, Option<Shape>)> = None;
        let hidden = &self.feelings_hidden;
        let chosen = self.project.as_ref().and_then(|p| p.node(doc)).map(|n| n.meta.shapes.clone()).unwrap_or_default();
        let map = &self.story_map_cache.as_ref().expect("worked out above").map;
        // Those with feelings, each with its colour.
        let feeling_lines: Vec<(usize, Color32)> =
            map.lines.iter().enumerate().filter(|(_, l)| l.hits.iter().any(|h| matches!(h.mark, Mark::Feels(_)))).enumerate().map(|(n, (i, _))| (i, feeling_color(n))).collect();
        let color_of = |i: usize| feeling_lines.iter().find(|(j, _)| *j == i).map(|(_, c)| *c);
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            let full = ui.available_width();
            let (ruler, _) = ui.allocate_exact_size(Vec2::new(full, RULER), Sense::hover());
            let (x0, x1) = (ruler.left() + NAMES, ruler.right() - 12.0);
            let x_of = |word: usize| x0 + (x1 - x0) * (word as f32 / map.words.max(1) as f32).min(1.0);
            draw_ruler(ui, ruler, map, x0, x1, &x_of);
            if !map.parts.is_empty() {
                let (strip, _) = ui.allocate_exact_size(Vec2::new(full, PARTS), Sense::hover());
                draw_parts(ui, strip, map, target, &x_of);
                ui.add_space(6.0);
            }
            if !beats.is_empty() {
                let (strip, _) = ui.allocate_exact_size(Vec2::new(full, BEATS), Sense::hover());
                draw_beats(ui, strip, &beats, &picked, map.words, &x_of);
                for p in storymap::pacing(map, &beats) {
                    ui.horizontal(|ui| {
                        ui.add_space(NAMES);
                        ui.label(RichText::new(pacing_text(&p, map)).size(12.0).color(AMBER));
                    });
                }
                ui.add_space(6.0);
            }
            for (i, line) in map.lines.iter().enumerate() {
                let height = ROW + ISSUE * line.issues.len() as f32 + 6.0;
                let (row, _) = ui.allocate_exact_size(Vec2::new(full, height), Sense::hover());
                if i % 2 == 1 {
                    ui.painter().rect_filled(row, 2.0, ui.visuals().faint_bg_color);
                }
                if let Some(at) = draw_line(ui, row, line, map, &text, i, color_of(i), x0, x1, &x_of) {
                    jump = Some(at);
                }
            }
            if !feeling_lines.is_empty() {
                ui.add_space(14.0);
                let story = map.story_line();
                let (at, toggle) = draw_feelings(ui, map, &feeling_lines, &story, &beats, hidden, &chosen, &text, full, x0, x1, &x_of);
                if at.is_some() {
                    jump = at;
                }
                toggled = toggle;
                ui.add_space(10.0);
                reshaped = shape_rows(ui, map, &feeling_lines, &story, &chosen, &picked);
            }
        });
        if let Some(key) = toggled
            && !self.feelings_hidden.remove(&key)
        {
            self.feelings_hidden.insert(key);
        }

        if let Some((key, shape)) = reshaped {
            self.set_story_shape(doc, &key, shape);
        }

        if back {
            self.toggle_story_map();
        }
        if let Some(at) = jump {
            self.story_map_go(ui.ctx(), doc, at);
        }
    }

    /// A story shape chosen for a line of the document's Feelings (or none):
    /// kept in its details, and the map worked out again.
    fn set_story_shape(&mut self, doc: &str, key: &str, shape: Option<Shape>) {
        let Some(project) = self.project.as_mut() else { return };
        let Some(mut meta) = project.node(doc).map(|n| n.meta.clone()) else { return };
        match shape {
            Some(shape) => meta.shapes.insert(key.to_owned(), shape.id().to_owned()),
            None => meta.shapes.remove(key),
        };
        if project.set_meta(doc, meta) {
            self.manifest_dirty = true;
            self.save_all();
        }
        self.story_map_cache = None;
    }

    /// The plot structure the story's held up against (or none).
    fn set_story_structure(&mut self, doc: &str, structure: &str) {
        let Some(project) = self.project.as_mut() else { return };
        let Some(mut meta) = project.node(doc).map(|n| n.meta.clone()) else { return };
        meta.structure = structure.to_owned();
        if project.set_meta(doc, meta) {
            self.manifest_dirty = true;
            self.save_all();
        }
        self.story_map_cache = None;
    }

    /// From the map to a place in the text (bytes), selected.
    pub(super) fn story_map_go(&mut self, ctx: &egui::Context, doc: &str, at: std::ops::Range<usize>) {
        // A folder's map: to the document the place is in, at its own place.
        let segments = self.story_map_cache.as_ref().filter(|c| c.doc == doc).map(|c| c.segments.clone()).unwrap_or_default();
        if !segments.is_empty() {
            let Some((id, local)) = storymap::place_in(&segments, &at) else { return };
            self.story_map = None;
            self.select(id.clone());
            self.ensure_open(&id);
            return self.story_map_go(ctx, &id, local);
        }
        self.ensure_open(doc);
        let Some(tab) = self.tab_of(doc) else { return };
        let text = &tab.doc.text;
        let floor = |mut i: usize| {
            i = i.min(text.len());
            while !text.is_char_boundary(i) {
                i -= 1;
            }
            i
        };
        let (start, end) = (text[..floor(at.start)].chars().count(), text[..floor(at.end)].chars().count());
        sloth_core::editor::set_selection(ctx, tab.id, start..end);
        self.reveal = Some(start);
        self.story_map = None;
        self.focus_editor = true;
    }

    /// Track This… was chosen on these words: the box to name it and say
    /// what kind of profile it is.
    pub(super) fn start_track_this(&mut self, words: String) {
        let phrase = words.trim().trim_matches(|c: char| c.is_ascii_punctuation() && c != '\'').to_owned();
        let Some(project) = &self.project else { return };
        if phrase.is_empty() {
            return;
        }
        let kinds = project.profile_kinds();
        let kind = kinds.iter().find(|k| k.id == THREADS).or_else(|| kinds.iter().find(|k| k.id != CHARACTERS)).or(kinds.first());
        let Some(kind) = kind.map(|k| k.id.clone()) else { return };
        let mut name = phrase.clone();
        if let Some(first) = name.chars().next() {
            name.replace_range(..first.len_utf8(), &first.to_uppercase().to_string());
        }
        self.tracking = Some(TrackThis { phrase, name, kind });
    }

    pub(super) fn track_this_window(&mut self, ctx: &egui::Context) {
        let Some(project) = &self.project else {
            self.tracking = None;
            return;
        };
        let Some(t) = &mut self.tracking else { return };
        let kinds: Vec<(String, String)> = project.profile_kinds().iter().map(|k| (k.id.clone(), k.item.clone())).collect();
        let existing = project.profile_items(&t.kind).into_iter().find(|n| n.title.trim().eq_ignore_ascii_case(t.name.trim())).map(|n| n.id.clone());
        let item = kinds.iter().find(|(id, _)| *id == t.kind).map_or(String::new(), |(_, item)| item.clone());
        let (mut track, mut cancel) = (false, false);
        let mut open = true;
        egui::Window::new("Track This")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(360.0)
            .pivot(egui::Align2::CENTER_CENTER)
            .default_pos(ctx.content_rect().center())
            .show(ctx, |ui| {
                ui.label(RichText::new(format!("\u{201c}{}\u{201d}, followed through the story: on the Story Map, and in the Tracker.", t.phrase)).weak());
                ui.add_space(6.0);
                egui::Grid::new("track-this").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                    ui.label("Name");
                    ui.add(egui::TextEdit::singleline(&mut t.name).desired_width(240.0));
                    ui.end_row();
                    ui.label("As a");
                    egui::ComboBox::from_id_salt("track-this-kind").selected_text(&item).show_ui(ui, |ui| {
                        for (id, item) in &kinds {
                            ui.selectable_value(&mut t.kind, id.clone(), item);
                        }
                    });
                    ui.end_row();
                });
                if existing.is_some() {
                    ui.add_space(4.0);
                    ui.label(RichText::new(format!("There's a {} called that already: the words go in its Also known as.", item.to_lowercase())).small().weak());
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    track = ui.add_enabled(!t.name.trim().is_empty(), egui::Button::new("Track")).clicked() || ui.input(|i| i.key_pressed(egui::Key::Enter));
                    cancel = ui.button("Cancel").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape));
                });
            });
        if !open || cancel {
            self.tracking = None;
            return;
        }
        if !track || t.name.trim().is_empty() {
            return;
        }
        let Some(t) = self.tracking.take() else { return };
        let id = match existing {
            Some(id) => id,
            None => match self.project.as_mut().map(|p| p.add_document(&Place::Into(t.kind.clone()), t.name.trim())) {
                Some(Ok(id)) => id,
                Some(Err(e)) => {
                    self.error = Some(format!("Couldn't make the profile: {e}"));
                    return;
                }
                None => return,
            },
        };
        // The words under Also known as (where they aren't already).
        let mut sheet = Sheet::parse(&self.document_text(&id).unwrap_or_default());
        let known = |s: &Section| s.heading.trim().eq_ignore_ascii_case("Also known as");
        match sheet.sections.iter_mut().find(|s| known(s)) {
            Some(s) if presence::names("", &s.text).iter().any(|n| n.eq_ignore_ascii_case(&t.phrase)) => {}
            Some(s) if s.text.trim().is_empty() => s.text = t.phrase.clone(),
            Some(s) => s.text = format!("{}, {}", s.text.trim_end(), t.phrase),
            None => sheet.sections.insert(0, Section { heading: "Also known as".into(), text: t.phrase.clone() }),
        }
        self.set_document_text(&id, sheet.to_text());
        self.story_map_cache = None;
        self.tracker = None;
        let now = ctx.input(|i| i.time);
        self.set_status(format!("Tracking \u{201c}{}\u{201d} as a {}: \u{2318}4 shows the Story Map", t.phrase, item.to_lowercase()), now);
    }
}

impl WriterApp {
    /// Replace a document's text: in its tab if it's open (to be saved
    /// with the rest), or else in its file.
    fn set_document_text(&mut self, id: &str, text: String) {
        if let Some(tab) = self.tab_of(id) {
            tab.doc.text = text;
            return;
        }
        let Some(path) = self.project.as_ref().and_then(|p| p.file_path(id)) else { return };
        if let Err(e) = sloth_core::document::write_atomically(&path, text.as_bytes()) {
            self.error = Some(format!("Couldn't write the profile: {e}"));
        }
    }
}

/// What the marks mean, drawn as the map draws them.
fn legend(ui: &mut egui::Ui) {
    let (accent, weak) = (ui.visuals().hyperlink_color, ui.visuals().weak_text_color());
    ui.horizontal_wrapped(|ui| {
        let text = |s: &str| RichText::new(s).small().weak();
        for (mark, label) in [(Some(Mark::Mention), "named in the text"), (Some(Mark::Tag), "[[tagged]]"), (Some(Mark::Opens), "|opens"), (Some(Mark::Closes), "|closes"), (None, "open"), (Some(Mark::Feels(-3)), "a feeling, \u{2212}5 to +5")] {
            let width = if matches!(mark, Some(Mark::Feels(_))) { 24.0 } else { 18.0 };
            let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 14.0), Sense::hover());
            match mark {
                Some(mark) => draw_mark(ui.painter(), rect.center(), mark, accent, weak),
                None => {
                    ui.painter().line_segment([rect.left_center(), rect.right_center()], Stroke::new(3.0, accent.gamma_multiply(0.7)));
                }
            }
            ui.label(text(label));
            ui.add_space(6.0);
        }
        ui.label(text("\u{b7} Click a mark to go to it"));
    });
}

/// A mark on the map.
pub(super) fn draw_mark(painter: &egui::Painter, c: Pos2, mark: Mark, accent: Color32, weak: Color32) {
    match mark {
        Mark::Mention => {
            painter.circle_stroke(c, 3.0, Stroke::new(1.2, weak));
        }
        Mark::Tag => {
            painter.circle_filled(c, 3.5, accent);
        }
        Mark::Opens => {
            painter.circle_filled(c, 4.0, accent);
            painter.circle_stroke(c, 6.5, Stroke::new(1.0, accent));
        }
        Mark::Closes => {
            let r = 5.5;
            let points = vec![Pos2::new(c.x, c.y - r), Pos2::new(c.x + r, c.y), Pos2::new(c.x, c.y + r), Pos2::new(c.x - r, c.y)];
            painter.add(egui::Shape::convex_polygon(points, accent, Stroke::NONE));
        }
        // The number, in a small badge.
        Mark::Feels(value) => {
            let font = egui::FontId::proportional(10.0);
            let text = signed(value);
            let galley = painter.layout_no_wrap(text, font, Color32::WHITE);
            let rect = Rect::from_center_size(c, galley.size() + Vec2::new(6.0, 2.0));
            painter.rect_filled(rect, 3.0, accent);
            painter.galley(rect.center() - galley.size() / 2.0, galley, Color32::WHITE);
        }
    }
}

/// Over the rows: the start and end, and the headings and scene breaks.
fn draw_ruler(ui: &egui::Ui, rect: Rect, map: &Map, x0: f32, x1: f32, x_of: &impl Fn(usize) -> f32) {
    let painter = ui.painter();
    let weak = ui.visuals().weak_text_color();
    let font = egui::FontId::proportional(11.0);
    let y = rect.bottom() - 4.0;
    painter.line_segment([Pos2::new(x0, y), Pos2::new(x1, y)], Stroke::new(1.0, weak.gamma_multiply(0.5)));
    painter.text(Pos2::new(x0, y - 6.0), egui::Align2::LEFT_BOTTOM, "Start", font.clone(), weak);
    painter.text(Pos2::new(x1, y - 6.0), egui::Align2::RIGHT_BOTTOM, "End", font.clone(), weak);
    for tick in &map.ticks {
        let x = x_of(tick.word);
        painter.line_segment([Pos2::new(x, y - 6.0), Pos2::new(x, y)], Stroke::new(1.0, weak));
        if !tick.label.is_empty() {
            let label: String = tick.label.chars().take(18).collect();
            painter.text(Pos2::new(x + 2.0, y - 6.0), egui::Align2::LEFT_BOTTOM, label, font.clone(), weak);
        }
    }
}

/// The beats' strip.
const BEATS: f32 = 30.0;

/// A part named for a beat, starting far from where the beat falls.
pub(super) fn pacing_text(p: &storymap::Pacing, map: &Map) -> String {
    let part = map.parts.get(p.part).map_or("", |x| x.name.as_str());
    let pct = |share: f32| (share * 100.0).round() as u32;
    let way = if p.at > p.meant { "late" } else { "early" };
    format!("{part} starts {}% of the way in; {} usually falls near {}%: {way}?", pct(p.at), p.beat, pct(p.meant))
}

/// Under the parts: the plot's beats, where each falls, a diamond each,
/// named where there's room. Hover for what happens there.
fn draw_beats(ui: &egui::Ui, rect: Rect, beats: &[Beat], structure: &str, words: usize, x_of: &impl Fn(usize) -> f32) {
    let painter = ui.painter();
    let visuals = ui.visuals();
    let weak = visuals.weak_text_color();
    let accent = visuals.hyperlink_color;
    painter.text(Pos2::new(rect.left() + 4.0, rect.center().y), egui::Align2::LEFT_CENTER, "Beats", egui::FontId::proportional(12.0), weak);
    let y = rect.top() + 8.0;
    let at = |b: &Beat| x_of((b.share * words as f32).round() as usize);
    for (i, beat) in beats.iter().enumerate() {
        let x = at(beat);
        let r = 4.0;
        let points = vec![Pos2::new(x, y - r), Pos2::new(x + r, y), Pos2::new(x, y + r), Pos2::new(x - r, y)];
        painter.add(egui::Shape::convex_polygon(points, accent.gamma_multiply(0.8), Stroke::NONE));
        // Its name, as far as the next beat allows.
        let room = beats.get(i + 1).map_or(rect.right() - x, |n| at(n) - x) - 6.0;
        if room > 24.0 {
            let mut job = egui::text::LayoutJob::simple_singleline(beat.name.to_owned(), egui::FontId::proportional(10.5), weak);
            job.wrap = egui::text::TextWrapping::truncate_at_width(room);
            painter.galley(Pos2::new(x + 2.0, y + 5.0), ui.fonts_mut(|f| f.layout_job(job)), weak);
        }
        let place = if beat.paced { format!("about {}% of the way in", (beat.share * 100.0).round() as u32) } else { format!("spread evenly ({structure} doesn't say where)") };
        let hover = format!("{}: {place}\n{}", beat.name, beat.about);
        ui.interact(Rect::from_center_size(Pos2::new(x, y), Vec2::splat(12.0)), ui.scope_id().with(("beat", i)), Sense::hover()).on_hover_text(hover);
    }
}

/// A part's budget: an even share of the target (if there is one).
pub(super) fn budget(target: Option<u32>, parts: usize) -> Option<usize> {
    target.map(|t| (t as usize).div_ceil(parts.max(1)))
}

/// The story in its parts: a band each, as long as it is, with its name
/// and words (against its budget, with a target: amber when it runs more
/// than a tenth over or under). Hover for its share.
fn draw_parts(ui: &egui::Ui, rect: Rect, map: &Map, target: Option<u32>, x_of: &impl Fn(usize) -> f32) {
    let painter = ui.painter();
    let visuals = ui.visuals();
    let weak = visuals.weak_text_color();
    let strong = visuals.strong_text_color();
    let accent = visuals.hyperlink_color;
    let label = if target.is_some() { "Parts (words / budget)" } else { "Parts" };
    painter.text(Pos2::new(rect.left() + 4.0, rect.center().y), egui::Align2::LEFT_CENTER, label, egui::FontId::proportional(12.0), weak);
    let budget = budget(target, map.parts.len());
    for (i, part) in map.parts.iter().enumerate() {
        let band = Rect::from_min_max(Pos2::new(x_of(part.from) + 1.0, rect.top() + 2.0), Pos2::new(x_of(part.to) - 1.0, rect.bottom() - 2.0));
        let off = budget.is_some_and(|b| b > 0 && (part.words() as f32 / b as f32 - 1.0).abs() > 0.10);
        let fill = accent.gamma_multiply(if i % 2 == 0 { 0.22 } else { 0.12 });
        painter.rect_filled(band, 3.0, fill);
        if off {
            painter.rect_stroke(band, 3.0, Stroke::new(1.0, AMBER), egui::StrokeKind::Inside);
        }
        let words = crate::stats::thousands(part.words() as u32);
        let count = match budget {
            Some(b) => format!("{words} / {}", crate::stats::thousands(b as u32)),
            None => words,
        };
        let width = band.width() - 8.0;
        if width > 24.0 {
            let fit = |text: &str, size: f32, color: Color32| {
                let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), egui::FontId::proportional(size), color);
                job.wrap = egui::text::TextWrapping::truncate_at_width(width);
                ui.fonts_mut(|f| f.layout_job(job))
            };
            painter.galley(Pos2::new(band.left() + 4.0, band.top() + 2.0), fit(&part.name, 11.5, strong), strong);
            let color = if off { AMBER } else { weak };
            painter.galley(Pos2::new(band.left() + 4.0, band.top() + 17.0), fit(&count, 10.5, color), color);
        }
        let share = part.words() as f32 * 100.0 / map.words.max(1) as f32;
        let mut hover = format!("{}: {} words, {share:.0}% of the story", part.name, crate::stats::thousands(part.words() as u32));
        if let Some(b) = budget {
            hover.push_str(&format!("\nIts budget: {} words (the target shared among {} parts)", crate::stats::thousands(b as u32), map.parts.len()));
        }
        ui.interact(band, ui.scope_id().with(("part", i)), Sense::hover()).on_hover_text(hover);
    }
}

/// One row: its name, its issues, its open stretches and its marks.
/// Returns the place clicked, if one was.
#[allow(clippy::too_many_arguments)]
/// `feels`: the colour of its line in the Feelings chart, if it has one.
fn draw_line(ui: &mut egui::Ui, row: Rect, line: &Line, map: &Map, text: &str, index: usize, feels: Option<Color32>, x0: f32, x1: f32, x_of: &impl Fn(usize) -> f32) -> Option<std::ops::Range<usize>> {
    let visuals = ui.visuals().clone();
    let accent = visuals.hyperlink_color;
    let weak = visuals.weak_text_color();
    let y = row.top() + 14.0;

    // The name, and what kind it is.
    let indent = if feels.is_some() { 14.0 } else { 0.0 };
    if let Some(color) = feels {
        ui.painter().circle_filled(Pos2::new(row.left() + 9.0, row.top() + 11.0), 4.0, color);
    }
    let names = Rect::from_min_size(Pos2::new(row.left() + 4.0 + indent, row.top() + 3.0), Vec2::new(NAMES - 16.0 - indent, ROW - 4.0));
    ui.scope_builder(egui::UiBuilder::new().max_rect(names), |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.add(egui::Label::new(RichText::new(&line.title).strong()).truncate());
        let kind = if line.id.is_empty() { "No profile of this name" } else { line.item.as_str() };
        ui.add(egui::Label::new(RichText::new(kind).small().weak()).truncate());
    });

    // The track, and where it's open.
    let painter = ui.painter().clone();
    painter.line_segment([Pos2::new(x0, y), Pos2::new(x1, y)], Stroke::new(1.0, weak.gamma_multiply(0.35)));
    for (from, to, closed) in line.open_stretches(map.words) {
        let color = if closed { accent.gamma_multiply(0.7) } else { accent.gamma_multiply(0.3) };
        painter.line_segment([Pos2::new(x_of(from), y), Pos2::new(x_of(to), y)], Stroke::new(3.0, color));
        if !closed {
            painter.text(Pos2::new(x_of(to) + 4.0, y), egui::Align2::LEFT_CENTER, "?", egui::FontId::proportional(12.0), AMBER);
        }
    }

    // The marks, each a place to go.
    let mut clicked = None;
    for (j, hit) in line.hits.iter().enumerate() {
        let c = Pos2::new(x_of(hit.word), y);
        draw_mark(&painter, c, hit.mark, accent, weak);
        let hot = Rect::from_center_size(c, Vec2::splat(12.0));
        let response = ui.interact(hot, ui.scope_id().with(("story-map-hit", index, j)), Sense::click());
        if response.clicked() {
            clicked = Some(hit.at.clone());
        }
        let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
        if response.hovered() {
            response.on_hover_text(snippet(text, &hit.at));
        }
    }

    // Notes about them (plans): small hollow squares, each a place to go.
    for (j, note) in map.notes.iter().filter(|n| !line.id.is_empty() && n.id == line.id).enumerate() {
        let c = Pos2::new(x_of(note.word), y - 9.0);
        painter.rect_stroke(Rect::from_center_size(c, Vec2::splat(7.0)), 1.0, Stroke::new(1.2, accent), egui::StrokeKind::Inside);
        let response = ui.interact(Rect::from_center_size(c, Vec2::splat(11.0)), ui.scope_id().with(("story-map-note", index, j)), Sense::click());
        if response.clicked() {
            clicked = Some(note.at.clone());
        }
        response.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(format!("Note: {}", note.text));
    }

    // What wants looking at, under the track (as labels, for VoiceOver).
    if !line.issues.is_empty() {
        let area = Rect::from_min_max(Pos2::new(row.left() + 4.0, row.top() + ROW), Pos2::new(x1, row.bottom()));
        ui.scope_builder(egui::UiBuilder::new().max_rect(area), |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for issue in &line.issues {
                ui.add(egui::Label::new(RichText::new(issue_text(issue, line, map)).size(12.0).color(AMBER)).truncate());
            }
        });
    }
    clicked
}

/// A few words either side of a place, on one line.
pub(super) fn snippet(text: &str, at: &std::ops::Range<usize>) -> String {
    let floor = |mut i: usize| {
        while !text.is_char_boundary(i) {
            i -= 1;
        }
        i
    };
    let start = floor(at.start.saturating_sub(70));
    let end = floor((at.end + 70).min(text.len()));
    let mut s = text[start..end].split_whitespace().collect::<Vec<_>>().join(" ");
    if start > 0 {
        s.insert(0, '\u{2026}');
    }
    if end < text.len() {
        s.push('\u{2026}');
    }
    s
}

/// How far in a word is, as people say it.
fn how_far(word: usize, map: &Map) -> String {
    match (word * 100) / map.words.max(1) {
        0 => "at the start".to_owned(),
        99.. => "at the end".to_owned(),
        n => format!("{n}% of the way in"),
    }
}

pub(super) fn issue_text(issue: &Issue, line: &Line, map: &Map) -> String {
    match issue {
        Issue::LeftOpen(w) => format!("Opened {} and never closed", how_far(*w, map)),
        Issue::NotOpened(w) => format!("Closed {}, but it wasn't open", how_far(*w, map)),
        Issue::NeverOpened => format!("Never opened: tag where it starts [[{}|opens]]", line.title),
        Issue::Quiet { from, words } => format!("Quiet for {} words while open, from {}", crate::stats::thousands(*words as u32), how_far(*from, map)),
        Issue::Once => "Turns up only once: set up and never paid off?".to_owned(),
        Issue::NeverMoves(v) => format!("Feels {} all the way through: does nothing change for them?", signed(*v)),
        Issue::NoTurn { rising: true, from, to } => format!("Only rises, {} to {}: no setback on the way?", signed(*from), signed(*to)),
        Issue::NoTurn { rising: false, from, to } => format!("Only falls, {} to {}: no relief on the way?", signed(*from), signed(*to)),
        Issue::EndsWhereItBegan(v) => format!("Ends at {}, where it began: has anything changed for them?", signed(*v)),
        Issue::Swing { word, from, to } => format!("From {} to {} in a few words, {}: meant?", signed(*from), signed(*to), how_far(*word, map)),
        Issue::OffShape { word, shape, above } => format!(
            "{} than {} would have it, {}: meant?",
            if *above { "Higher" } else { "Lower" },
            shape.name(),
            how_far(*word, map)
        ),
        Issue::Away { from, to } => {
            let name = |j: usize| map.parts.get(j).map_or(String::new(), |p| p.name.clone());
            let parts = to - from + 1;
            if from == to {
                format!("Away for a part, {}: still in the story?", name(*from))
            } else {
                format!("Away for {parts} parts, {} to {}: still in the story?", name(*from), name(*to))
            }
        }
        Issue::ClosesFirst { word, inner } => format!("Closes {} while {inner}, opened inside it, is still open: threads close last-opened first", how_far(*word, map)),
    }
}

/// Under the Feelings chart: the whole story's shape and each line's, to
/// choose, and the classic shape each reads like. Returns a line's key and
/// a shape chosen (or `None` for none).
fn shape_rows(
    ui: &mut egui::Ui,
    map: &Map,
    lines: &[(usize, Color32)],
    story: &[storymap::Feeling],
    chosen: &std::collections::BTreeMap<String, String>,
    structure: &str,
) -> Option<(String, Option<Shape>)> {
    let mut changed = None;
    let suggested = storymap::structure_shape(structure).map(|shape| (shape, structure));
    ui.horizontal(|ui| {
        ui.label(RichText::new("Story shapes").strong());
        ui.label(RichText::new("Hold a line up against a classic shape: it\u{2019}s drawn faintly behind it, and the map says where the line leaves it").small().weak());
    });
    if !story.is_empty() {
        let color = story_color(ui);
        // The story's own line has no row above to show where it strays: it's said here.
        let off = chosen.get(storymap::STORY_KEY).and_then(|id| Shape::from_id(id)).and_then(|shape| {
            let (word, above) = storymap::off_shape(story, map.words, shape)?;
            Some(issue_text(&Issue::OffShape { word, shape, above }, &map.lines[0], map))
        });
        if let Some(c) = shape_row(ui, storymap::STORY_KEY, "The story", "the story", color, story, map.words, chosen, off, suggested, true) {
            changed = Some(c);
        }
    }
    for (n, &(i, color)) in lines.iter().enumerate() {
        let line = &map.lines[i];
        // With no line for the story as a whole, the first line stands for it.
        let say = story.is_empty() && n == 0;
        if let Some(c) = shape_row(ui, &storymap::shape_key(line), &line.title, &line.title, color, &line.feelings(), map.words, chosen, None, suggested, say) {
            changed = Some(c);
        }
    }
    changed
}

/// One line's row under Story shapes: its name, a shape to choose, what it
/// reads like (or, `off`, where it strays from the shape chosen).
#[allow(clippy::too_many_arguments)]
fn shape_row(
    ui: &mut egui::Ui,
    key: &str,
    title: &str,
    named: &str,
    color: Color32,
    feelings: &[storymap::Feeling],
    words: usize,
    chosen: &std::collections::BTreeMap<String, String>,
    off: Option<String>,
    suggested: Option<(Shape, &str)>,
    say_suggested: bool,
) -> Option<(String, Option<Shape>)> {
    let current = chosen.get(key).and_then(|id| Shape::from_id(id));
    let like = storymap::reads_like(feelings, words);
    let mut changed = None;
    ui.horizontal(|ui| {
        ui.add_space(4.0);
        let (dot, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
        ui.painter().circle_filled(dot.center(), 4.0, color);
        ui.allocate_ui_with_layout(Vec2::new(NAMES - 40.0, 18.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.set_min_width(NAMES - 40.0);
            ui.add(egui::Label::new(title).truncate());
        });
        let mut pick = current;
        let picker = egui::ComboBox::from_id_salt(("story-shape", key))
            .width(150.0)
            .selected_text(current.map_or("No shape", Shape::name))
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut pick, None, "No shape");
                for shape in Shape::ALL {
                    let text = format!("{} \u{b7} {}", shape.name(), shape.movement());
                    let text = if like == Some(shape) { format!("{text} (closest)") } else { text };
                    let text = match suggested {
                        Some((s, structure)) if s == shape => format!("{text} ({structure})"),
                        _ => text,
                    };
                    ui.selectable_value(&mut pick, Some(shape), text);
                }
            });
        // Named for VoiceOver (and tests).
        let name = format!("Story shape for {named}");
        picker.response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, true, &name));
        if pick != current {
            changed = Some((key.to_owned(), pick));
        }
        // The plot's shape, for the story as a whole, until one's chosen.
        let plot = suggested.filter(|_| say_suggested && current.is_none()).map(|(shape, structure)| format!(" \u{b7} {structure} has the shape of {}", shape.name())).unwrap_or_default();
        match (off, like) {
            (Some(off), _) => ui.label(RichText::new(off).small().color(AMBER)),
            (None, Some(shape)) if !plot.is_empty() => ui.label(RichText::new(format!("Reads like {}: {}{plot}", shape.name(), shape.movement())).small().weak()),
            (None, None) if !plot.is_empty() => ui.label(RichText::new(plot.trim_start_matches(" \u{b7} ").to_owned()).small().weak()),
            (None, Some(shape)) => ui.label(RichText::new(format!("Reads like {}: {}", shape.name(), shape.movement())).small().weak()),
            (None, None) if feelings.len() < 3 => ui.label(RichText::new("Three feelings or more to see a shape").small().weak()),
            (None, None) => ui.label(RichText::new("Not near a classic shape").small().weak()),
        };
    });
    changed
}

/// The whole story's line: the text's own colour, so it stands apart from
/// the characters'.
fn story_color(ui: &egui::Ui) -> Color32 {
    ui.visuals().text_color().gamma_multiply(0.85)
}

/// A story shape, faintly behind a line: from its first feeling to the
/// end, between its lowest and highest.
fn shape_band(painter: &egui::Painter, feelings: &[storymap::Feeling], shape: Shape, color: Color32, x_of: &impl Fn(usize) -> f32, x1: f32, y_of: &impl Fn(i8) -> f32) {
    let Some(first) = feelings.first() else { return };
    let (lo, hi) = feelings.iter().fold((i8::MAX, i8::MIN), |(lo, hi), f| (lo.min(f.value), hi.max(f.value)));
    if lo >= hi {
        return;
    }
    let (from, to) = (x_of(first.word), x1);
    let points: Vec<Pos2> = (0..=48)
        .map(|k| {
            let t = k as f32 / 48.0;
            let y = y_of(lo) + (y_of(hi) - y_of(lo)) * shape.at(t);
            Pos2::new(from + (to - from) * t, y)
        })
        .collect();
    painter.add(egui::Shape::line(points, Stroke::new(9.0, color.gamma_multiply(0.18))));
}

/// The Feelings chart: each line's numbers along the story, stepping where
/// a new one's marked (a feeling holds until the next), on a scale from −5
/// to +5. Names on the left, ticked to show. Returns a place clicked, and
/// the name (lower case) of one ticked or unticked.
#[allow(clippy::too_many_arguments)]
fn draw_feelings(
    ui: &mut egui::Ui,
    map: &Map,
    lines: &[(usize, Color32)],
    story: &[storymap::Feeling],
    beats: &[Beat],
    hidden: &std::collections::HashSet<String>,
    shapes: &std::collections::BTreeMap<String, String>,
    text: &str,
    full: f32,
    x0: f32,
    x1: f32,
    x_of: &impl Fn(usize) -> f32,
) -> (Option<std::ops::Range<usize>>, Option<String>) {
    let visuals = ui.visuals().clone();
    let weak = visuals.weak_text_color();
    ui.horizontal(|ui| {
        ui.label(RichText::new("Feelings").strong());
        ui.label(RichText::new("How things stand for each, \u{2212}5 to +5: tag [[Mara|-3]], or right-click and choose Feeling").small().weak());
    });
    let steps = f32::from(FEELING_MAX) * 2.0;
    let rows = lines.len() + usize::from(!story.is_empty());
    let height = (steps * FEELING_STEP + 24.0).max(rows as f32 * 22.0 + 8.0);
    let (area, _) = ui.allocate_exact_size(Vec2::new(full, height), Sense::hover());
    let mid = area.top() + 12.0 + f32::from(FEELING_MAX) * FEELING_STEP;
    let y_of = |v: i8| mid - f32::from(v) * FEELING_STEP;
    let painter = ui.painter().clone();
    let font = egui::FontId::proportional(10.0);

    // The scale.
    for v in [FEELING_MAX, 0, -FEELING_MAX] {
        let stroke = if v == 0 { Stroke::new(1.0, weak.gamma_multiply(0.6)) } else { Stroke::new(1.0, weak.gamma_multiply(0.25)) };
        painter.line_segment([Pos2::new(x0, y_of(v)), Pos2::new(x1, y_of(v))], stroke);
        painter.text(Pos2::new(x0 - 6.0, y_of(v)), egui::Align2::RIGHT_CENTER, signed(v), font.clone(), weak);
    }
    for tick in &map.ticks {
        let x = x_of(tick.word);
        painter.line_segment([Pos2::new(x, y_of(FEELING_MAX)), Pos2::new(x, y_of(-FEELING_MAX))], Stroke::new(1.0, weak.gamma_multiply(0.15)));
    }
    // The plot's beats: faint dashes, to see whether the turns land on them.
    for beat in beats {
        let x = x_of((beat.share * map.words as f32).round() as usize);
        let dashes = egui::Shape::dashed_line(&[Pos2::new(x, y_of(FEELING_MAX)), Pos2::new(x, y_of(-FEELING_MAX))], Stroke::new(1.0, visuals.hyperlink_color.gamma_multiply(0.35)), 3.0, 4.0);
        painter.extend(dashes);
    }

    // The names, to show or hide.
    let mut toggled = None;
    let names = Rect::from_min_size(Pos2::new(area.left() + 4.0, area.top() + 4.0), Vec2::new(NAMES - 40.0, height - 8.0));
    // A child that doesn't move the chart's cursor (what comes after goes below the chart).
    {
        let ui = &mut ui.new_child(egui::UiBuilder::new().max_rect(names).layout(egui::Layout::top_down(egui::Align::Min)));
        ui.spacing_mut().item_spacing.y = 2.0;
        if !story.is_empty() {
            let mut shown = !hidden.contains(storymap::STORY_KEY);
            ui.horizontal(|ui| {
                let (dot, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                ui.painter().circle_filled(dot.center(), 4.0, if shown { story_color(ui) } else { weak.gamma_multiply(0.4) });
                if ui.checkbox(&mut shown, RichText::new("The story")).on_hover_text("Everyone together: where they stand on average, dashed").changed() {
                    toggled = Some(storymap::STORY_KEY.to_owned());
                }
            });
        }
        for &(i, color) in lines {
            let line = &map.lines[i];
            let key = line.title.to_lowercase();
            let mut shown = !hidden.contains(&key);
            ui.horizontal(|ui| {
                let (dot, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                ui.painter().circle_filled(dot.center(), 4.0, if shown { color } else { weak.gamma_multiply(0.4) });
                if ui.checkbox(&mut shown, RichText::new(&line.title)).on_hover_text("Show or hide their line").changed() {
                    toggled = Some(key.clone());
                }
            });
        }
    }

    // The whole story's line first, under the rest: dashed.
    if !story.is_empty() && !hidden.contains(storymap::STORY_KEY) {
        let color = story_color(ui);
        if let Some(shape) = shapes.get(storymap::STORY_KEY).and_then(|id| Shape::from_id(id)) {
            shape_band(&painter, story, shape, color, x_of, x1, &y_of);
        }
        let mut points: Vec<Pos2> = Vec::new();
        for (j, f) in story.iter().enumerate() {
            if j > 0 {
                points.push(Pos2::new(x_of(f.word), y_of(story[j - 1].value)));
            }
            points.push(Pos2::new(x_of(f.word), y_of(f.value)));
        }
        if let Some(last) = story.last() {
            points.push(Pos2::new(x1, y_of(last.value)));
        }
        painter.extend(egui::Shape::dashed_line(&points, Stroke::new(2.0, color), 6.0, 4.0));
    }

    // The lines, then their points (on top), each a place to go.
    let mut clicked = None;
    for &(i, color) in lines {
        let line = &map.lines[i];
        if hidden.contains(&line.title.to_lowercase()) {
            continue;
        }
        let feelings = line.feelings();
        // Its story shape, if one's chosen: a faint band from its first
        // feeling to the end, between its lowest and highest.
        if let Some(shape) = shapes.get(&storymap::shape_key(line)).and_then(|id| Shape::from_id(id)) {
            shape_band(&painter, &feelings, shape, color, x_of, x1, &y_of);
        }
        let stroke = Stroke::new(2.0, color);
        for w in feelings.windows(2) {
            let (a, b) = (&w[0], &w[1]);
            let (xa, xb) = (x_of(a.word), x_of(b.word));
            painter.line_segment([Pos2::new(xa, y_of(a.value)), Pos2::new(xb, y_of(a.value))], stroke);
            painter.line_segment([Pos2::new(xb, y_of(a.value)), Pos2::new(xb, y_of(b.value))], stroke);
        }
        // After the last, it holds to the end, faintly.
        if let Some(last) = feelings.last() {
            painter.line_segment([Pos2::new(x_of(last.word), y_of(last.value)), Pos2::new(x1, y_of(last.value))], Stroke::new(2.0, color.gamma_multiply(0.35)));
        }
        for (j, f) in feelings.iter().enumerate() {
            let c = Pos2::new(x_of(f.word), y_of(f.value));
            painter.circle_filled(c, 4.0, color);
            let hot = Rect::from_center_size(c, Vec2::splat(12.0));
            let response = ui.interact(hot, ui.scope_id().with(("story-map-feeling", i, j)), Sense::click());
            if response.clicked() {
                clicked = Some(f.at.clone());
            }
            let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
            if response.hovered() {
                response.on_hover_text(format!("{} {}: {}", line.title, signed(f.value), snippet(text, &f.at)));
            }
        }
    }
    (clicked, toggled)
}
