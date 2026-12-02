//! The Teleprompter (More → Teleprompter, ⌥⌘P): what's selected, full
//! screen in big text on black, scrolling up past a reading line a third
//! of the way down at a speed in words per minute. The script is in
//! teleprompter.rs.
//!
//! Space plays and pauses; ↑↓ change the speed, ←→ go a paragraph back or
//! on, + and − change the size, M mirrors it for a glass prompter, C shows
//! or hides the cues. Esc goes back to the editor, at the paragraph it
//! stopped on. Speed, size, mirror and cues are remembered.

use std::sync::Arc;

use eframe::egui::{self, Color32, FontFamily, FontId, Galley, Key, Modifiers, Pos2, Rect, Stroke, TextFormat, pos2, vec2};

use super::WriterApp;
use crate::teleprompter::{self, Block, Line, Piece};

/// The reading line, as a share of the screen's height from the top.
const READING_LINE: f32 = 1.0 / 3.0;
/// The help line at the bottom shows this long after a key while playing.
const HUD_SECONDS: f64 = 3.0;
/// The column's width, in multiples of the text size (about ten words).
const COLUMN_EMS: f32 = 16.0;

/// The Teleprompter, while it's showing.
pub(super) struct Prompter {
    lines: Vec<Line>,
    /// How far it's read, in beats (words, plus the pauses; see teleprompter.rs).
    at: f64,
    playing: bool,
    /// The time of the last frame while playing.
    last: Option<f64>,
    /// Until when the help line shows while playing.
    hud_until: f64,
    laid: Option<Laid>,
    was_fullscreen: bool,
    /// The selected item's title.
    title: String,
}

/// The script laid out for one width and size.
struct Laid {
    key: (u32, u32, bool, u32),
    blocks: Vec<LaidBlock>,
    /// Stretches of height, each with the beats it takes to read past.
    track: Vec<Stretch>,
    height: f32,
}

struct LaidBlock {
    top: f32,
    shape: Shape,
}

enum Shape {
    Text(Arc<Galley>),
    /// A scene break, as a small mark this tall.
    Break(f32),
}

#[derive(Clone, Copy)]
struct Stretch {
    top: f32,
    height: f32,
    start: f64,
    beats: f64,
    line: usize,
}

impl Laid {
    fn total(&self) -> f64 {
        self.track.last().map_or(0.0, |s| s.start + s.beats)
    }

    /// Where `at` beats is, down the script.
    fn y_at(&self, at: f64) -> f32 {
        for s in &self.track {
            if s.beats > 0.0 && at < s.start + s.beats {
                let into = ((at - s.start) / s.beats).clamp(0.0, 1.0) as f32;
                return s.top + s.height * into;
            }
        }
        self.height
    }

    /// The beats at `y` down the script (as `y_at` the other way).
    fn at_y(&self, y: f32) -> f64 {
        for s in &self.track {
            if y < s.top + s.height {
                let into = ((y - s.top) / s.height.max(1.0)).clamp(0.0, 1.0) as f64;
                return s.start + s.beats * into;
            }
        }
        self.total()
    }

    /// The script's line at `at` beats.
    fn line_at(&self, at: f64) -> Option<usize> {
        self.track.iter().find(|s| s.beats > 0.0 && at < s.start + s.beats).or(self.track.last()).map(|s| s.line)
    }

    /// Where each shown line starts, in beats.
    fn starts(&self) -> Vec<f64> {
        let mut out: Vec<f64> = Vec::new();
        let mut last = None;
        for s in &self.track {
            if last != Some(s.line) {
                out.push(s.start);
                last = Some(s.line);
            }
        }
        out
    }
}

/// Lay the script out in a column `width` wide.
fn lay_out(ctx: &egui::Context, lines: &[Line], width: f32, size: f32, cues: bool) -> Laid {
    let families = ctx.fonts(|f| f.families());
    let family = |bold: bool, italic: bool| {
        sloth_core::fonts::prose_variant(bold, italic).filter(|f| families.contains(f)).unwrap_or_else(sloth_core::fonts::prose_family)
    };
    let ink = Color32::from_gray(238);
    let dim = Color32::from_gray(130);
    let accent = Color32::from_rgb(232, 176, 92);
    let cue_size = size * 0.55;
    let gap = size * 0.7;
    let mut blocks = Vec::new();
    let mut track = Vec::new();
    let mut y = 0.0;
    let mut start = 0.0;
    for (i, line) in lines.iter().enumerate() {
        if !line.block.shown(cues) {
            continue;
        }
        let beats = line.block.beats(cues);
        let mut job = egui::text::LayoutJob { wrap: egui::text::TextWrapping { max_width: width, ..Default::default() }, ..Default::default() };
        let text_format = |size: f32, color: Color32, bold: bool, italic: bool| TextFormat {
            font_id: FontId::new(size, family(bold, italic)),
            color,
            italics: italic && !families.contains(&sloth_core::fonts::prose_variant(bold, true).unwrap_or(FontFamily::Proportional)),
            line_height: Some(size * 1.4),
            ..Default::default()
        };
        let shape = match &line.block {
            Block::Paragraph(pieces) => {
                let mut after_cue = false;
                for piece in pieces {
                    let spaced = !job.text.is_empty() && !job.text.ends_with(char::is_whitespace);
                    match piece {
                        Piece::Text { text, italic, bold } => {
                            let text = if after_cue && spaced { format!(" {text}") } else { text.clone() };
                            job.append(&text, 0.0, text_format(size, ink, *bold, *italic));
                            after_cue = false;
                        }
                        Piece::Cue(cue) => {
                            if cues {
                                let text = format!("{}[{cue}]", if spaced { " " } else { "" });
                                let mut format = text_format(cue_size, dim, false, true);
                                format.valign = egui::Align::Center;
                                format.line_height = Some(size * 1.4);
                                job.append(&text, 0.0, format);
                            }
                            after_cue = true;
                        }
                    }
                }
                Shape::Text(ctx.fonts_mut(|f| f.layout_job(job)))
            }
            Block::Marker(title) => {
                job.halign = egui::Align::Center;
                job.append(&title.to_uppercase(), 0.0, text_format(size * 0.42, accent, false, false));
                Shape::Text(ctx.fonts_mut(|f| f.layout_job(job)))
            }
            Block::Cue(cue) => {
                job.append(&format!("[{cue}]"), 0.0, text_format(cue_size, dim, false, true));
                Shape::Text(ctx.fonts_mut(|f| f.layout_job(job)))
            }
            Block::Break => Shape::Break(size * 0.8),
        };
        // The track: a paragraph row by row (beats shared by characters),
        // anything else as one stretch.
        match &shape {
            Shape::Text(galley) if matches!(line.block, Block::Paragraph(_)) && !galley.rows.is_empty() => {
                let chars: usize = galley.rows.iter().map(|r| r.row.glyphs.len().max(1)).sum();
                let last = galley.rows.len() - 1;
                for (r, row) in galley.rows.iter().enumerate() {
                    let share = beats * row.row.glyphs.len().max(1) as f64 / chars as f64;
                    let rect = row.rect();
                    let height = rect.height() + if r == last { gap + galley.rect.height() - rect.bottom() } else { 0.0 };
                    track.push(Stretch { top: y + rect.top(), height, start, beats: share, line: i });
                    start += share;
                }
            }
            _ => {
                let height = match &shape {
                    Shape::Text(g) => g.rect.height(),
                    Shape::Break(h) => *h,
                };
                track.push(Stretch { top: y, height: height + gap, start, beats, line: i });
                start += beats;
            }
        }
        let height = match &shape {
            Shape::Text(g) => g.rect.height(),
            Shape::Break(h) => *h,
        };
        blocks.push(LaidBlock { top: y, shape });
        y += height + gap;
    }
    Laid { key: (0, 0, cues, 0), blocks, track, height: y }
}

impl WriterApp {
    /// Open the Teleprompter on what's selected.
    pub(super) fn open_teleprompter(&mut self, ctx: &egui::Context) {
        let now = ctx.input(|i| i.time);
        let Some(id) = self.selected.clone() else {
            self.set_status("Choose a document, or a folder of them, to read from.".to_owned(), now);
            return;
        };
        let Some(project) = &self.project else { return };
        let Some(node) = project.node(&id) else { return };
        let title = node.title.clone();
        let (nodes, titles) = if node.is_folder() {
            (project.documents_under(&id).into_iter().map(|n| (n.id.clone(), n.title.clone())).collect::<Vec<_>>(), true)
        } else if node.is_document() {
            (vec![(id.clone(), title.clone())], false)
        } else {
            self.set_status("The Teleprompter reads documents: choose one, or a folder of them.".to_owned(), now);
            return;
        };
        let docs: Vec<(String, String, String)> = nodes.into_iter().filter_map(|(id, title)| Some((id.clone(), title, self.document_text(&id)?))).collect();
        let lines = teleprompter::script(&docs, titles && docs.len() > 1);
        if !lines.iter().any(|l| l.block.words() > 0) {
            self.set_status("There's nothing to read in it yet.".to_owned(), now);
            return;
        }
        self.save_all();
        if self.focus_mode {
            self.set_focus_mode(ctx, false);
        }
        let was_fullscreen = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(true));
        ctx.memory_mut(|m| {
            if let Some(focused) = m.focused() {
                m.surrender_focus(focused);
            }
        });
        self.prompter = Some(Prompter { lines, at: 0.0, playing: false, last: None, hud_until: 0.0, laid: None, was_fullscreen, title });
    }

    /// Back to the editor, at the paragraph it stopped on.
    fn close_teleprompter(&mut self, ctx: &egui::Context) {
        let Some(p) = self.prompter.take() else { return };
        if !p.was_fullscreen {
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
        }
        let line = p.laid.as_ref().and_then(|l| l.line_at(p.at)).and_then(|i| p.lines.get(i));
        if let Some(line) = line {
            if self.selected.as_deref() != Some(line.doc.as_str()) {
                self.select(line.doc.clone());
            }
            self.restore_cursor = Some(line.at);
        }
    }

    /// The Teleprompter, filling the window.
    pub(super) fn teleprompter_view(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let now = ctx.input(|i| i.time);
        let s = &mut self.settings;
        let mut close = false;
        let Some(p) = self.prompter.as_mut() else { return };

        // Keys first, so the frame shows what they did.
        let (mut back, mut on) = (false, false);
        ctx.input_mut(|i| {
            let mut key = |k| i.consume_key(Modifiers::NONE, k);
            let mut touched = false;
            if key(Key::Space) {
                p.playing = !p.playing;
                touched = true;
            }
            if key(Key::ArrowUp) {
                s.prompter_wpm = (s.prompter_wpm + 10).min(*teleprompter::WPM_RANGE.end());
                touched = true;
            }
            if key(Key::ArrowDown) {
                s.prompter_wpm = s.prompter_wpm.saturating_sub(10).max(*teleprompter::WPM_RANGE.start());
                touched = true;
            }
            if key(Key::ArrowLeft) {
                back = true;
            }
            if key(Key::ArrowRight) {
                on = true;
            }
            if key(Key::Plus) || key(Key::Equals) {
                s.prompter_size = (s.prompter_size + 4.0).min(*teleprompter::SIZE_RANGE.end());
                touched = true;
            }
            if key(Key::Minus) {
                s.prompter_size = (s.prompter_size - 4.0).max(*teleprompter::SIZE_RANGE.start());
                touched = true;
            }
            if key(Key::M) {
                s.prompter_mirror = !s.prompter_mirror;
                touched = true;
            }
            if key(Key::C) {
                s.prompter_cues = !s.prompter_cues;
                touched = true;
            }
            if key(Key::Home) {
                p.at = 0.0;
                touched = true;
            }
            if key(Key::Escape) {
                close = true;
            }
            if touched || back || on {
                p.hud_until = now + HUD_SECONDS;
            }
        });
        if close {
            self.close_teleprompter(&ctx);
            return;
        }

        let screen = ui.max_rect();
        let size = s.prompter_size;
        let width = (size * COLUMN_EMS).min(screen.width() - 96.0).max(120.0);
        let ppp = ctx.pixels_per_point();
        let key = (width.to_bits(), size.to_bits(), s.prompter_cues, ppp.to_bits());
        if p.laid.as_ref().is_none_or(|l| l.key != key) {
            // Laid out again (a new size, say): keep the place by its line.
            let line = p.laid.as_ref().and_then(|l| l.line_at(p.at));
            let mut laid = lay_out(&ctx, &p.lines, width, size, s.prompter_cues);
            laid.key = key;
            if let Some(line) = line {
                p.at = laid.track.iter().find(|t| t.line >= line).map_or(p.at, |t| t.start);
            }
            p.laid = Some(laid);
        }
        let Some(laid) = p.laid.as_ref() else { return };
        let total = laid.total();

        if back || on {
            let starts = laid.starts();
            // Back: to the start of this paragraph, or the one before if
            // already there (as a music player's back).
            let here = starts.iter().rposition(|&b| b <= p.at + 1e-6).unwrap_or(0);
            let to = if on {
                starts.get(here + 1).copied().unwrap_or(total)
            } else if p.at - starts[here] > 1.0 || here == 0 {
                starts[here]
            } else {
                starts[here - 1]
            };
            p.at = to;
        }

        // The wheel, or a drag, moves it by hand.
        let response = ui.allocate_rect(screen, egui::Sense::click_and_drag());
        let scrolled = ctx.input(|i| i.smooth_scroll_delta.y) + response.drag_delta().y;
        if scrolled != 0.0 {
            let y = laid.y_at(p.at) - scrolled;
            p.at = laid.at_y(y.clamp(0.0, laid.height));
        }
        if response.clicked() {
            p.playing = !p.playing;
            p.hud_until = now + HUD_SECONDS;
        }

        // Onward, at the speed.
        if p.playing {
            let dt = p.last.map_or(0.0, |t| now - t).min(0.25);
            p.at += dt * s.prompter_wpm as f64 / 60.0;
            p.last = Some(now);
            if p.at >= total {
                p.at = total;
                p.playing = false;
            }
            ctx.request_repaint();
        } else {
            p.last = None;
        }
        p.at = p.at.clamp(0.0, total);

        // Drawing: black, the text past the reading line, the line's marks.
        let painter = ui.painter_at(screen);
        painter.rect_filled(screen, 0.0, Color32::BLACK);
        let reading = screen.top() + screen.height() * READING_LINE;
        let left = screen.center().x - width / 2.0;
        let offset = reading - laid.y_at(p.at);
        let mirror = s.prompter_mirror;
        let font_size = ctx.fonts(|f| f.font_image_size());
        for block in &laid.blocks {
            let top = offset + block.top;
            match &block.shape {
                Shape::Text(galley) => {
                    if top > screen.bottom() || top + galley.rect.height() < screen.top() {
                        continue;
                    }
                    let pos = pos2(if galley.job.halign == egui::Align::Center { screen.center().x } else { left }, top);
                    if mirror {
                        paint_mirrored(&painter, galley, pos, screen.center().x, ppp, font_size);
                    } else {
                        painter.galley(pos, galley.clone(), Color32::WHITE);
                    }
                }
                Shape::Break(h) => {
                    let y = top + h / 2.0;
                    for dx in [-1.0, 0.0, 1.0] {
                        painter.circle_filled(pos2(screen.center().x + dx * size * 0.5, y), (size * 0.06).max(2.0), Color32::from_gray(110));
                    }
                }
            }
        }
        // What's been read fades a little above the line.
        let above = Rect::from_min_max(screen.min, pos2(screen.right(), reading - size * 0.75));
        painter.rect_filled(above, 0.0, Color32::from_black_alpha(110));
        // The reading line: a mark at each side of the column.
        let mark = Color32::from_rgb(232, 176, 92);
        for (x, dir) in [(left - 36.0, 1.0), (left + width + 36.0, -1.0)] {
            let tip = pos2(x + dir * 18.0, reading + size * 0.7);
            let points = vec![pos2(x, tip.y - 12.0), tip, pos2(x, tip.y + 12.0)];
            painter.add(egui::Shape::convex_polygon(points, mark, Stroke::NONE));
        }

        // The help line, while paused or just after a key.
        if !p.playing || now < p.hud_until {
            let wpm = s.prompter_wpm;
            let left_time = teleprompter::time_left(total - p.at, wpm);
            let state = if p.playing { "Playing" } else if p.at >= total && total > 0.0 { "The end" } else { "Paused" };
            let help = sloth_core::keys::shown(&format!(
                "{state} \u{b7} {wpm} words a minute \u{b7} {left_time} left    Space play \u{b7} \u{2191}\u{2193} speed \u{b7} \u{2190}\u{2192} paragraph \u{b7} + \u{2212} size \u{b7} M mirror \u{b7} C cues {} \u{b7} Esc back to {}",
                if s.prompter_cues { "on" } else { "off" },
                p.title,
            ));
            let color = Color32::from_gray(140);
            let galley = painter.layout(help, FontId::proportional(13.0), color, screen.width() - 48.0);
            let at = pos2(screen.center().x - galley.size().x / 2.0, screen.bottom() - galley.size().y - 18.0);
            painter.rect_filled(Rect::from_min_size(at - vec2(12.0, 6.0), galley.size() + vec2(24.0, 12.0)), 6.0, Color32::from_black_alpha(200));
            painter.galley(at, galley, color);
            if p.playing {
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(HUD_SECONDS));
            }
        }
        // Named for VoiceOver (and tests).
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Document, true, "Teleprompter"));
    }
}

/// A galley drawn back to front, mirrored about `axis`, for a glass
/// prompter that reflects the screen.
fn paint_mirrored(painter: &egui::Painter, galley: &Arc<Galley>, pos: Pos2, axis: f32, ppp: f32, font_tex_size: [usize; 2]) {
    let shape = egui::epaint::TextShape::new(pos, galley.clone(), Color32::WHITE);
    let mut tessellator = egui::epaint::Tessellator::new(ppp, Default::default(), font_tex_size, Vec::new());
    let mut mesh = egui::epaint::Mesh::default();
    tessellator.tessellate_text(&shape, &mut mesh);
    for v in &mut mesh.vertices {
        v.pos.x = 2.0 * axis - v.pos.x;
    }
    painter.add(egui::Shape::mesh(mesh));
}
