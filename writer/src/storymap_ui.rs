//! The Story Map of a document (⌘4 on a document; see storymap.rs): a row
//! for each profile that turns up in it, along the document from its
//! first word to its last, with threads' open stretches and what wants
//! looking at. Click a mark to go to it in the text.
//!
//! Also Track This (right-click on selected words): the words become a
//! profile, with them under Also known as, so the Story Map and the
//! Tracker follow them.

use eframe::egui::{self, Color32, Pos2, Rect, RichText, Sense, Stroke, Vec2};

use super::WriterApp;
use crate::character::{Section, Sheet};
use crate::presence;
use crate::project::{CHARACTERS, Place, THREADS};
use crate::storymap::{self, Issue, Line, Map, Mark};

/// Seconds a worked-out map is kept (the text changes as you write).
const REFRESH: f64 = 2.0;
/// The names' column.
const NAMES: f32 = 200.0;
/// The ruler over the rows.
const RULER: f32 = 26.0;
/// A row, without its issues; and each issue's line.
const ROW: f32 = 34.0;
const ISSUE: f32 = 16.0;
/// What wants looking at.
const AMBER: Color32 = Color32::from_rgb(0xc9, 0x8a, 0x22);

/// A map worked out, for a document, when.
pub(super) struct Cached {
    doc: String,
    at: f64,
    pub(super) map: Map,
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

    fn work_out_story_map(&self, doc: &str) -> Option<Map> {
        let project = self.project.as_ref()?;
        let text = self.document_text(doc)?;
        let mut profiles = Vec::new();
        for kind in project.profile_kinds() {
            for node in project.profile_items(&kind.id) {
                let sheet = Sheet::parse(&self.document_text(&node.id).unwrap_or_default());
                let aliases = sheet.sections.iter().find(|s| s.heading.trim().eq_ignore_ascii_case("Also known as")).map(|s| s.text.clone()).unwrap_or_default();
                // A thread's title is a description, not a name: only its
                // Also known as is looked for.
                let names = if kind.id == THREADS { presence::names("", &aliases) } else { presence::names(&node.title, &aliases) };
                profiles.push(storymap::Profile { id: node.id.clone(), title: node.title.clone(), kind: kind.id.clone(), item: kind.item.clone(), names });
            }
        }
        let resolve = |inner: &str| crate::references::resolve(project, inner).filter(|t| !t.is_document()).map(|t| t.id);
        Some(storymap::map(&text, &profiles, resolve))
    }

    /// The Story Map, in place of the document's text.
    pub(super) fn story_map_view(&mut self, ui: &mut egui::Ui, doc: &str) {
        let now = ui.input(|i| i.time);
        if self.story_map_cache.as_ref().is_none_or(|c| c.doc != doc || now - c.at > REFRESH) {
            let Some(map) = self.work_out_story_map(doc) else { return };
            self.story_map_cache = Some(Cached { doc: doc.to_owned(), at: now, map });
        }
        ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(REFRESH));
        let Some(cached) = self.story_map_cache.as_ref() else { return };
        let map = &cached.map;
        let title = self.project.as_ref().and_then(|p| p.node(doc)).map(|n| n.title.clone()).unwrap_or_default();
        let text = self.document_text(doc).unwrap_or_default();

        let mut back = false;
        ui.horizontal(|ui| {
            ui.label(RichText::new("Story Map").strong().size(18.0));
            ui.label(RichText::new(format!("{title} \u{b7} {} words", crate::stats::thousands(map.words as u32))).weak());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Back to the Text").on_hover_text(sloth_core::keys::shown("\u{2318}4")).clicked() {
                    back = true;
                }
            });
        });
        legend(ui);
        ui.add_space(8.0);

        if map.lines.is_empty() {
            let hint = "Tag a thread where it starts with [[The debt|opens]], where it moves along with [[The debt]], and where it's answered with [[The debt|closes]]. Characters show wherever their names are. Or select words in the text, right-click and choose Track This\u{2026}";
            self.empty_state(ui, super::sloth_ui::Pose::Reading, "Nothing to map yet", hint);
            if back {
                self.toggle_story_map();
            }
            return;
        }

        let mut jump = None;
        let map = &self.story_map_cache.as_ref().expect("worked out above").map;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            let full = ui.available_width();
            let (ruler, _) = ui.allocate_exact_size(Vec2::new(full, RULER), Sense::hover());
            let (x0, x1) = (ruler.left() + NAMES, ruler.right() - 12.0);
            let x_of = |word: usize| x0 + (x1 - x0) * (word as f32 / map.words.max(1) as f32).min(1.0);
            draw_ruler(ui, ruler, map, x0, x1, &x_of);
            for (i, line) in map.lines.iter().enumerate() {
                let height = ROW + ISSUE * line.issues.len() as f32 + 6.0;
                let (row, _) = ui.allocate_exact_size(Vec2::new(full, height), Sense::hover());
                if i % 2 == 1 {
                    ui.painter().rect_filled(row, 2.0, ui.visuals().faint_bg_color);
                }
                if let Some(at) = draw_line(ui, row, line, map, &text, i, x0, x1, &x_of) {
                    jump = Some(at);
                }
            }
        });

        if back {
            self.toggle_story_map();
        }
        if let Some(at) = jump {
            self.story_map_go(ui.ctx(), doc, at);
        }
    }

    /// From the map to a place in the text (bytes), selected.
    pub(super) fn story_map_go(&mut self, ctx: &egui::Context, doc: &str, at: std::ops::Range<usize>) {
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
        for (mark, label) in [(Some(Mark::Mention), "named in the text"), (Some(Mark::Tag), "[[tagged]]"), (Some(Mark::Opens), "|opens"), (Some(Mark::Closes), "|closes"), (None, "open")] {
            let (rect, _) = ui.allocate_exact_size(Vec2::new(18.0, 14.0), Sense::hover());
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
fn draw_mark(painter: &egui::Painter, c: Pos2, mark: Mark, accent: Color32, weak: Color32) {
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

/// One row: its name, its issues, its open stretches and its marks.
/// Returns the place clicked, if one was.
#[allow(clippy::too_many_arguments)]
fn draw_line(ui: &mut egui::Ui, row: Rect, line: &Line, map: &Map, text: &str, index: usize, x0: f32, x1: f32, x_of: &impl Fn(usize) -> f32) -> Option<std::ops::Range<usize>> {
    let visuals = ui.visuals().clone();
    let accent = visuals.hyperlink_color;
    let weak = visuals.weak_text_color();
    let y = row.top() + 14.0;

    // The name, and what kind it is.
    let names = Rect::from_min_size(Pos2::new(row.left() + 4.0, row.top() + 3.0), Vec2::new(NAMES - 16.0, ROW - 4.0));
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
fn snippet(text: &str, at: &std::ops::Range<usize>) -> String {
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
    format!("{}% of the way in", (word * 100) / map.words.max(1))
}

fn issue_text(issue: &Issue, line: &Line, map: &Map) -> String {
    match issue {
        Issue::LeftOpen(w) => format!("Opened {} and never closed", how_far(*w, map)),
        Issue::NotOpened(w) => format!("Closed {}, but it wasn't open", how_far(*w, map)),
        Issue::NeverOpened => format!("Never opened: tag where it starts [[{}|opens]]", line.title),
        Issue::Quiet { from, words } => format!("Quiet for {} words while open, from {}", crate::stats::thousands(*words as u32), how_far(*from, map)),
        Issue::Once => "Turns up only once: set up and never paid off?".to_owned(),
    }
}
