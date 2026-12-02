//! The Story Map by part (see storymap_ui.rs): a story in one document as
//! the Tracker shows a folder of scenes. A row for each character, thread
//! or tracked thing, a column for each part of the story (from part notes,
//! headings and scene breaks), and in each square who's in that part:
//! tagged, only named, opening or closing a thread, how they feel.
//!
//! Planning: a note about someone in a part is written into the text, at
//! the end of that part, as `<!-- Mara: lies about the letter -->`, so it
//! moves with the part. A note where they aren't in the text yet is a
//! hollow square: planned, not written. Parts can be planned before
//! they're written too: a part note with nothing under it is a part.

use eframe::egui::{self, Color32, Pos2, Rect, RichText, Sense, Stroke, Vec2};

use super::WriterApp;
use super::storymap_ui::{AMBER, budget, snippet};
use crate::storymap::{Line, Map, Mark, PlanNote, StoryPart};

/// The names' column.
const NAMES: f32 = 200.0;
/// A part's column, without and with the notes shown.
const COLUMN: f32 = 104.0;
const COLUMN_NOTES: f32 = 180.0;
/// A row, without and with the notes shown.
const ROW: f32 = 34.0;
const ROW_NOTES: f32 = 66.0;
/// The parts' heads.
const HEAD: f32 = 46.0;

/// The note being written for someone in a part.
pub(super) struct PlanEdit {
    doc: String,
    part: usize,
    /// The profile's id, and its title (as the note names it).
    id: String,
    name: String,
    part_name: String,
    text: String,
    /// Whether there's a note already (so Remove is offered).
    existing: bool,
    focus: bool,
}

/// What was done in the grid.
pub(super) enum GridAction {
    Go(std::ops::Range<usize>),
    Plan { part: usize, line: usize },
}

/// What someone is in a part.
#[derive(Default)]
struct Cell {
    tagged: usize,
    named: usize,
    opens: bool,
    closes: bool,
    feels: Option<i8>,
    first: Option<std::ops::Range<usize>>,
}

use crate::storymap::part_at as part_of;

fn cell(line: &Line, parts: &[StoryPart], part: usize) -> Cell {
    let mut c = Cell::default();
    for hit in line.hits.iter().filter(|h| part_of(parts, h.at.start) == Some(part)) {
        c.first.get_or_insert(hit.at.clone());
        match hit.mark {
            Mark::Mention => c.named += 1,
            Mark::Tag => c.tagged += 1,
            Mark::Opens => {
                c.tagged += 1;
                c.opens = true;
            }
            Mark::Closes => {
                c.tagged += 1;
                c.closes = true;
            }
            Mark::Feels(v) => {
                c.tagged += 1;
                c.feels = Some(v);
            }
        }
    }
    c
}

/// The note for a row in a part, if there is one.
pub(super) fn note_in<'a>(map: &'a Map, id: &str, part: usize) -> Option<&'a PlanNote> {
    map.notes.iter().find(|n| n.id == id && part_of(&map.parts, n.at.start) == Some(part))
}

/// Whether a thread's open over a part (by its words).
fn open_over(line: &Line, map: &Map, part: &StoryPart) -> bool {
    // A part not written yet is a point in the story: open if it's inside a stretch.
    let (start, end) = if part.to > part.from { (part.from, part.to) } else { (part.from, part.from + 1) };
    line.thread && line.open_stretches(map.words).iter().any(|&(from, to, _)| from < end && to > start)
}

/// The grid. `notes`: the notes' words in their squares.
pub(super) fn draw_grid(ui: &mut egui::Ui, map: &Map, text: &str, target: Option<u32>, notes: bool, beats: &[crate::storymap::Beat]) -> Option<GridAction> {
    let visuals = ui.visuals().clone();
    let (accent, weak, strong) = (visuals.hyperlink_color, visuals.weak_text_color(), visuals.strong_text_color());
    let column = if notes { COLUMN_NOTES } else { COLUMN };
    let row_height = if notes { ROW_NOTES } else { ROW };
    let budget = budget(target, map.parts.len());
    let mut action = None;
    let width = NAMES + column * map.parts.len() as f32;
    let x_at = |left: f32, j: usize| left + NAMES + column * j as f32;

    // The plot's beats over the parts they fall in, and any part named
    // for a beat that starts far from it.
    if !beats.is_empty() {
        let (row, _) = ui.allocate_exact_size(Vec2::new(width, 20.0), Sense::hover());
        let painter = ui.painter();
        painter.text(Pos2::new(row.left() + 4.0, row.center().y), egui::Align2::LEFT_CENTER, "Beats", egui::FontId::proportional(12.0), weak);
        let pacing = crate::storymap::pacing(map, beats);
        for (j, part) in map.parts.iter().enumerate() {
            let here: Vec<&str> = beats
                .iter()
                .filter(|b| {
                    let w = (b.share * map.words as f32).round() as usize;
                    part.to > part.from && w >= part.from && (w < part.to || j + 1 == map.parts.len())
                })
                .map(|b| b.name)
                .collect();
            let off = pacing.iter().find(|p| p.part == j);
            let cell = Rect::from_min_size(Pos2::new(x_at(row.left(), j) + 4.0, row.top()), Vec2::new(column - 8.0, row.height()));
            let color = if off.is_some() { AMBER } else { weak };
            let label = if off.is_some() { format!("\u{26a0} {}", here.join(", ")) } else { here.join(", ") };
            let mut job = egui::text::LayoutJob::simple_singleline(label, egui::FontId::proportional(10.5), color);
            job.wrap = egui::text::TextWrapping::truncate_at_width(cell.width());
            painter.galley(Pos2::new(cell.left(), cell.center().y - 6.0), ui.fonts_mut(|f| f.layout_job(job)), color);
            let mut hover = if here.is_empty() { "No beats fall in this part".to_owned() } else { format!("Beats that fall here: {}", here.join(", ")) };
            if let Some(off) = off {
                hover.push_str(&format!("\n{}", super::storymap_ui::pacing_text(off, map)));
            }
            ui.interact(cell, ui.scope_id().with(("grid-beats", j)), Sense::hover()).on_hover_text(hover);
        }
    }
    let (head, _) = ui.allocate_exact_size(Vec2::new(width, HEAD), Sense::hover());
    let painter = ui.painter().clone();
    let x_of = |j: usize| head.left() + NAMES + column * j as f32;

    // The parts: name, words (against the budget), a bar of how full.
    let label = if target.is_some() { "Parts (words / budget)" } else { "Parts" };
    painter.text(Pos2::new(head.left() + 4.0, head.bottom() - 8.0), egui::Align2::LEFT_BOTTOM, label, egui::FontId::proportional(12.0), weak);
    for (j, part) in map.parts.iter().enumerate() {
        let rect = Rect::from_min_size(Pos2::new(x_of(j) + 3.0, head.top() + 2.0), Vec2::new(column - 6.0, HEAD - 6.0));
        let off = budget.is_some_and(|b| b > 0 && (part.words() as f32 / b as f32 - 1.0).abs() > 0.10);
        painter.rect_filled(rect, 3.0, accent.gamma_multiply(if j % 2 == 0 { 0.16 } else { 0.08 }));
        let fit = |text: &str, size: f32, color: Color32| {
            let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), egui::FontId::proportional(size), color);
            job.wrap = egui::text::TextWrapping::truncate_at_width(rect.width() - 8.0);
            ui.fonts_mut(|f| f.layout_job(job))
        };
        painter.galley(rect.min + Vec2::new(4.0, 3.0), fit(&part.name, 12.0, strong), strong);
        let words = crate::stats::thousands(part.words() as u32);
        let (count, color) = match (part.words(), budget) {
            (0, _) => ("Not written yet".to_owned(), weak),
            (_, Some(b)) => (format!("{words} / {}", crate::stats::thousands(b as u32)), if off { AMBER } else { weak }),
            (_, None) => (words, weak),
        };
        painter.galley(rect.min + Vec2::new(4.0, 19.0), fit(&count, 10.5, color), color);
        if let Some(b) = budget.filter(|&b| b > 0) {
            let full = (part.words() as f32 / b as f32).min(1.0);
            let bar = Rect::from_min_size(Pos2::new(rect.left() + 4.0, rect.bottom() - 5.0), Vec2::new((rect.width() - 8.0) * full, 2.0));
            painter.rect_filled(bar, 1.0, if off { AMBER } else { accent.gamma_multiply(0.7) });
        }
        let share = part.words() as f32 * 100.0 / map.words.max(1) as f32;
        let hover = format!("{}: {} words, {share:.0}% of the story. Click to go there.", part.name, crate::stats::thousands(part.words() as u32));
        let response = ui.interact(rect, ui.scope_id().with(("grid-part", j)), Sense::click()).on_hover_text(hover);
        if response.clicked() {
            action = Some(GridAction::Go(part.at.start..part.at.start));
        }
    }

    // The rows.
    for (i, line) in map.lines.iter().enumerate() {
        let (row, _) = ui.allocate_exact_size(Vec2::new(width, row_height), Sense::hover());
        if i % 2 == 1 {
            painter.rect_filled(row, 2.0, visuals.faint_bg_color);
        }
        let names = Rect::from_min_size(Pos2::new(row.left() + 4.0, row.top() + 3.0), Vec2::new(NAMES - 16.0, ROW - 4.0));
        let mut names_ui = ui.new_child(egui::UiBuilder::new().max_rect(names).layout(egui::Layout::top_down(egui::Align::Min)));
        names_ui.spacing_mut().item_spacing.y = 0.0;
        names_ui.add(egui::Label::new(RichText::new(&line.title).strong()).truncate());
        let kind = if line.id.is_empty() { "No profile of this name" } else { line.item.as_str() };
        names_ui.add(egui::Label::new(RichText::new(kind).small().weak()).truncate());

        for (j, part) in map.parts.iter().enumerate() {
            let square = Rect::from_min_size(Pos2::new(x_of(j) + 3.0, row.top() + 2.0), Vec2::new(column - 6.0, row_height - 4.0));
            let c = cell(line, &map.parts, j);
            let note = if line.id.is_empty() { None } else { note_in(map, &line.id, j) };
            let mid = Pos2::new(square.left() + 14.0, row.top() + ROW / 2.0);
            // A thread open over the part: a band through it.
            if open_over(line, map, part) {
                painter.line_segment([Pos2::new(square.left(), mid.y), Pos2::new(square.right(), mid.y)], Stroke::new(3.0, accent.gamma_multiply(0.25)));
            }
            let mut x = mid.x;
            let present = c.tagged + c.named > 0;
            if c.tagged > 0 {
                painter.circle_filled(Pos2::new(x, mid.y), 5.0, accent);
            } else if c.named > 0 {
                // Named, not tagged: half filled, as in the Tracker.
                painter.circle_stroke(Pos2::new(x, mid.y), 5.0, Stroke::new(1.3, accent));
                painter.add(egui::Shape::convex_polygon(half_disc(Pos2::new(x, mid.y), 5.0), accent, Stroke::NONE));
            } else if note.is_some() {
                // Planned, not written: a hollow square.
                painter.rect_stroke(Rect::from_center_size(Pos2::new(x, mid.y), Vec2::splat(10.0)), 1.0, Stroke::new(1.3, accent), egui::StrokeKind::Inside);
            }
            let count = c.tagged + c.named;
            if count > 1 {
                painter.text(Pos2::new(x + 8.0, mid.y), egui::Align2::LEFT_CENTER, count.to_string(), egui::FontId::proportional(10.0), weak);
                x += 8.0 + 7.0 * count.to_string().len() as f32;
            }
            for (on, mark) in [(c.opens, Mark::Opens), (c.closes, Mark::Closes)] {
                if on {
                    x += 16.0;
                    super::storymap_ui::draw_mark(&painter, Pos2::new(x, mid.y), mark, accent, weak);
                }
            }
            if let Some(v) = c.feels {
                x += 20.0;
                super::storymap_ui::draw_mark(&painter, Pos2::new(x, mid.y), Mark::Feels(v), accent, weak);
            }
            // A note with them in the part: a folded corner.
            if note.is_some() && present {
                let corner = square.right_top();
                let points = vec![corner, corner + Vec2::new(-9.0, 0.0), corner + Vec2::new(0.0, 9.0)];
                painter.add(egui::Shape::convex_polygon(points, accent.gamma_multiply(0.8), Stroke::NONE));
            }
            if let (true, Some(note)) = (notes, note) {
                let area = Rect::from_min_max(Pos2::new(square.left() + 4.0, row.top() + ROW - 6.0), square.max - Vec2::new(4.0, 2.0));
                let mut job = egui::text::LayoutJob::simple(note.text.clone(), egui::FontId::proportional(11.0), visuals.text_color(), area.width());
                job.wrap.max_rows = 2;
                job.wrap.overflow_character = Some('\u{2026}');
                painter.galley(area.min, ui.fonts_mut(|f| f.layout_job(job)), visuals.text_color());
            }

            let response = ui.interact(square, ui.scope_id().with(("grid-cell", i, j)), Sense::click());
            // Inside a stretch they're away for: say so.
            let away = line.issues.iter().find(|issue| matches!(issue, crate::storymap::Issue::Away { from, to } if (*from..=*to).contains(&j)));
            if response.clicked()
                && let Some(at) = c.first.clone().or_else(|| note.map(|n| n.at.clone()))
            {
                action = Some(GridAction::Go(at));
            }
            if response.double_clicked() && !line.id.is_empty() {
                action = Some(GridAction::Plan { part: j, line: i });
            }
            let response = if present || note.is_some() { response.on_hover_cursor(egui::CursorIcon::PointingHand) } else { response };
            if let (Some(issue), true) = (away, !present && note.is_none()) {
                response.clone().on_hover_text(super::storymap_ui::issue_text(issue, line, map));
            }
            if response.hovered() && (present || note.is_some()) {
                let mut hover = format!("{} in {}", line.title, part.name);
                let mut said = Vec::new();
                if c.tagged > 0 {
                    said.push(format!("tagged {}", times(c.tagged)));
                }
                if c.named > 0 {
                    said.push(format!("named {}", times(c.named)));
                }
                if c.opens {
                    said.push("opens".to_owned());
                }
                if c.closes {
                    said.push("closes".to_owned());
                }
                if let Some(v) = c.feels {
                    said.push(format!("feels {}", super::storymap_ui::signed(v)));
                }
                if !said.is_empty() {
                    hover.push_str(&format!(": {}", said.join(", ")));
                }
                if let Some(at) = &c.first {
                    hover.push_str(&format!("\n{}", snippet(text, at)));
                }
                if let Some(note) = note {
                    hover.push_str(&format!("\nNote: {}", note.text));
                    if !present {
                        hover.push_str("\n(Planned: not in the text of this part yet.)");
                    }
                }
                response.clone().on_hover_text(hover);
            }
            if !line.id.is_empty() {
                response.context_menu(|ui| {
                    let label = if note.is_some() { "Change the Note\u{2026}" } else { "Write a Note\u{2026}" };
                    if ui.button(label).on_hover_text("What they do in this part, or are meant to: kept in the text at the end of the part").clicked() {
                        action = Some(GridAction::Plan { part: j, line: i });
                        ui.close();
                    }
                    if ui.button("Go to This Part").clicked() {
                        action = Some(GridAction::Go(part.at.start..part.at.start));
                        ui.close();
                    }
                });
            }
        }
        // Away for a stretch of parts: an amber frame round it.
        for issue in &line.issues {
            if let crate::storymap::Issue::Away { from, to } = issue {
                let frame = Rect::from_min_max(Pos2::new(x_of(*from) + 1.0, row.top() + 1.0), Pos2::new(x_of(*to + 1) - 1.0, row.bottom() - 1.0));
                painter.rect_stroke(frame, 4.0, Stroke::new(1.2, AMBER), egui::StrokeKind::Inside);
            }
        }
    }
    action
}

fn times(n: usize) -> String {
    if n == 1 { "once".to_owned() } else { format!("{n} times") }
}

/// The left half of a disc, as a polygon.
fn half_disc(c: Pos2, r: f32) -> Vec<Pos2> {
    (0..=12).map(|k| std::f32::consts::FRAC_PI_2 + std::f32::consts::PI * k as f32 / 12.0).map(|a| Pos2::new(c.x + r * a.cos(), c.y - r * a.sin())).collect()
}

/// Over the grid: what the marks mean.
pub(super) fn grid_legend(ui: &mut egui::Ui) {
    let accent = ui.visuals().hyperlink_color;
    let weak = ui.visuals().weak_text_color();
    ui.horizontal_wrapped(|ui| {
        let text = |s: &str| RichText::new(s).small().weak();
        let swatch = |ui: &mut egui::Ui, draw: &dyn Fn(&egui::Painter, Pos2), label: &str| {
            let (rect, _) = ui.allocate_exact_size(Vec2::new(16.0, 14.0), Sense::hover());
            draw(ui.painter(), rect.center());
            ui.label(text(label));
            ui.add_space(6.0);
        };
        swatch(ui, &|p, c| { p.circle_filled(c, 5.0, accent); }, "tagged");
        swatch(
            ui,
            &|p, c| {
                p.circle_stroke(c, 5.0, Stroke::new(1.3, accent));
                p.add(egui::Shape::convex_polygon(half_disc(c, 5.0), accent, Stroke::NONE));
            },
            "only named",
        );
        swatch(ui, &|p, c| super::storymap_ui::draw_mark(p, c, Mark::Opens, accent, weak), "opens");
        swatch(ui, &|p, c| super::storymap_ui::draw_mark(p, c, Mark::Closes, accent, weak), "closes");
        swatch(ui, &|p, c| { p.rect_stroke(Rect::from_center_size(c, Vec2::splat(10.0)), 1.0, Stroke::new(1.3, accent), egui::StrokeKind::Inside); }, "planned, not written");
        ui.label(text("\u{b7} Click a square to go there \u{b7} double-click or right-click it to write a note"));
    });
}

impl WriterApp {
    /// Start writing (or changing) the note for a row in a part.
    pub(super) fn start_plan(&mut self, doc: &str, map: &Map, part: usize, line: usize) {
        let Some(line) = map.lines.get(line) else { return };
        let Some(p) = map.parts.get(part) else { return };
        let existing = note_in(map, &line.id, part);
        self.plan_edit = Some(PlanEdit {
            doc: doc.to_owned(),
            part,
            id: line.id.clone(),
            name: line.title.clone(),
            part_name: p.name.clone(),
            text: existing.map(|n| n.text.clone()).unwrap_or_default(),
            existing: existing.is_some(),
            focus: true,
        });
    }

    /// The note's box: what they do in this part.
    pub(super) fn plan_window(&mut self, ctx: &egui::Context) {
        let Some(edit) = self.plan_edit.as_mut() else { return };
        let mut done: Option<Option<String>> = None;
        let mut open = true;
        egui::Window::new(format!("{} in {}", edit.name, edit.part_name))
            .id(egui::Id::unique("plan-note"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(360.0)
            .show(ctx, |ui| {
                ui.label(RichText::new("What they do in this part, or are meant to. It's kept in the text, at the end of the part, as a note.").small().weak());
                let field = ui.add(egui::TextEdit::multiline(&mut edit.text).desired_rows(3).desired_width(f32::INFINITY).hint_text("Lies about the letter"));
                if std::mem::take(&mut edit.focus) {
                    field.request_focus();
                }
                ui.horizontal(|ui| {
                    let enter = field.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter) && i.modifiers.command);
                    if ui.button("Save").on_hover_text(sloth_core::keys::shown("\u{2318}Return")).clicked() || enter {
                        done = Some(Some(edit.text.clone()));
                    }
                    if edit.existing && ui.button("Remove").clicked() {
                        done = Some(Some(String::new()));
                    }
                    if ui.button("Cancel").clicked() {
                        done = Some(None);
                    }
                });
            });
        if !open {
            done = Some(None);
        }
        let Some(result) = done else { return };
        let Some(edit) = self.plan_edit.take() else { return };
        let Some(said) = result else { return };
        // Against the text as it is now.
        let Some((map, _, segments)) = self.work_out(&edit.doc) else { return };
        let Some(part) = map.parts.get(edit.part) else { return };
        let existing = note_in(&map, &edit.id, edit.part).cloned();
        // A folder's map: the part is a document, the note goes at its end.
        let (doc, part, existing) = match segments.get(edit.part).filter(|_| !segments.is_empty()) {
            Some(seg) => {
                let local = |b: usize| b.saturating_sub(seg.at.start).min(seg.at.len());
                let part = StoryPart { at: 0..seg.at.len(), ..part.clone() };
                let existing = existing.map(|n| PlanNote { at: local(n.at.start)..local(n.at.end), ..n });
                (seg.id.clone(), part, existing)
            }
            None => (edit.doc.clone(), part.clone(), existing),
        };
        let Some(tab_id) = self.ensure_open(&doc) else { return };
        let Some(tab) = self.docs.get_mut(tab_id) else { return };
        let new = crate::storymap::set_plan_note(&tab.doc.text, &part, existing.as_ref(), &edit.name, &said);
        sloth_core::editor::apply_edit(ctx, tab_id, &mut tab.doc.text, |_, selection| sloth_core::editing::Edit { text: new, selection });
        self.story_map_cache = None;
    }
}
