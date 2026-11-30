//! Comments on passages, in the margin. In the text a comment is
//! CriticMarkup: `{==the passage==}{>>the comment<<}` (or `{>>just a
//! comment<<}` at a point), so it stays with its words through edits,
//! splits and syncing, and compile leaves it out. The editor tints the
//! passage and keeps the marks out of sight except in the paragraph you're
//! writing; here each comment gets a card in a column beside the text,
//! level with its passage: the passage quoted (click to go to it), the
//! comment to read and write, and Resolve, which takes the comment out of
//! the text (the words stay) and keeps it in the document's `Meta`, where
//! the inspector lists it to reopen. The status bar's count of comments
//! puts the cards away and brings them back.

use eframe::egui::{self, Color32, Pos2, Rect, RichText, Sense, Stroke, UiBuilder, Vec2};
use sloth_core::editor;
use sloth_core::markdown::{self, Comment};

use super::WriterApp;
use crate::project::ResolvedComment;

/// The comments column's width, and the gap before it.
pub(super) const COLUMN: f32 = 230.0;
pub(super) const GAP: f32 = 16.0;
/// The comments' colour (as the editor draws them).
const AMBER: Color32 = Color32::from_rgb(0xc9, 0x8a, 0x22);
/// Longest a passage is quoted on its card, in characters.
const QUOTE: usize = 70;

/// What was done on a card.
enum CardAction {
    Edit(usize, String),
    Resolve(usize),
    Show(usize),
}

impl WriterApp {
    /// ⌥⌘K: a comment on the selected words (or at the cursor) in the open
    /// document, its card ready to write in.
    pub(super) fn add_comment(&mut self, ctx: &egui::Context) {
        let Some(tab) = self.current() else { return };
        let id = tab.id;
        editor::add_comment(ctx, id, &mut tab.doc.text);
        // Its card is where it's written.
        self.settings.hide_comments = false;
    }

    /// The cards, in `column`, each level with its passage (`tops`, as the
    /// editor placed them), pushed down where they'd overlap.
    pub(super) fn comment_cards(&mut self, ui: &mut egui::Ui, column: Rect, tops: &[f32]) {
        let ctx = ui.ctx().clone();
        let Some(tab) = self.current() else { return };
        let (tab_id, text) = (tab.id, tab.doc.text.clone());
        // A comment just added: its card takes the keyboard.
        if let Some(at) = editor::take_added_comment(&ctx, tab_id) {
            self.comment_focus = Some(at);
        }
        let list = markdown::comments(&text);
        // Typed into this frame: line up again next frame.
        if list.len() != tops.len() {
            ctx.request_repaint();
            return;
        }
        let mut action = None;
        let clip = column.intersect(ui.clip_rect());
        // Each card's height, as last drawn (a guess the first time).
        let heights_id = egui::Id::unique(("comment-heights", tab_id));
        let mut heights: Vec<f32> = ctx.data(|d| d.get_temp(heights_id)).unwrap_or_default();
        heights.resize(list.len(), 80.0);
        let ys = card_tops(tops, &heights, column.top(), clip.bottom());
        for (i, c) in list.iter().enumerate() {
            let y = ys[i];
            if y > column.bottom() {
                break;
            }
            let mut card = ui.new_child(
                UiBuilder::new()
                    .max_rect(Rect::from_min_size(Pos2::new(column.left(), y), Vec2::new(COLUMN, 2000.0)))
                    .layout(egui::Layout::top_down(egui::Align::Min)),
            );
            card.set_clip_rect(clip);
            let focus = self.comment_focus == Some(c.words.start);
            if focus {
                self.comment_focus = None;
            }
            let shown = comment_card(&mut card, &text, c, i, focus, &mut action);
            if (shown.height() - heights[i]).abs() > 0.5 {
                heights[i] = shown.height();
                ctx.request_repaint();
            }
        }
        ctx.data_mut(|d| d.insert_temp(heights_id, heights));
        let Some(action) = action else { return };
        let Some(tab) = self.current() else { return };
        match action {
            CardAction::Edit(i, words) => {
                let c = &list[i];
                // The comment's words can't hold its closing mark.
                tab.doc.text.replace_range(c.words.clone(), &words.replace("<<}", "<< }"));
            }
            CardAction::Resolve(i) => {
                let c = &list[i];
                let keep = c.passage.as_ref().map_or("", |p| &text[p.clone()]);
                tab.doc.text.replace_range(c.whole.clone(), keep);
                // Kept with the document, to look back on or reopen (an
                // empty one isn't worth keeping).
                let words = text[c.words.clone()].trim();
                if !words.is_empty()
                    && let Some(doc) = self.selected.clone()
                    && let Some(project) = self.project.as_mut()
                    && let Some(node) = project.node(&doc)
                {
                    let mut meta = node.meta.clone();
                    meta.resolved.push(ResolvedComment { passage: keep.to_owned(), words: words.to_owned(), on: crate::stats::today().to_string() });
                    if project.set_meta(&doc, meta) {
                        self.manifest_dirty = true;
                    }
                }
            }
            CardAction::Show(i) => {
                let p = list[i].passage.clone().unwrap_or(list[i].whole.clone());
                let (start, end) = (text[..p.start].chars().count(), text[..p.end].chars().count());
                editor::set_selection(&ctx, tab_id, start..end);
                self.reveal = Some(start);
                self.focus_editor = true;
            }
        }
    }
}

/// `text` with a resolved comment back in: on the first place its words
/// are (and not already commented on), or else at `cursor` (a byte
/// offset), on its own.
pub(super) fn reopen(text: &str, r: &ResolvedComment, cursor: usize) -> String {
    let words = r.words.replace("<<}", "<< }");
    let taken = markdown::comments(text);
    let free = |at: usize| !taken.iter().any(|c| c.whole.start < at + r.passage.len() && at < c.whole.end);
    let mut out = text.to_owned();
    match text.match_indices(r.passage.as_str()).map(|(at, _)| at).find(|&at| !r.passage.is_empty() && free(at)) {
        Some(at) => out.replace_range(at..at + r.passage.len(), &format!("{{=={}==}}{{>>{words}<<}}", r.passage)),
        None => {
            let mut at = cursor.min(text.len());
            while !text.is_char_boundary(at) {
                at -= 1;
            }
            out.insert_str(at, &format!("{{>>{words}<<}}"));
        }
    }
    out
}

/// Space between cards.
const BETWEEN: f32 = 8.0;

/// Where each card goes: level with its passage (`tops`), pushed down
/// where it would overlap the one above, and pulled up where it would run
/// past `bottom` (a comment on the last lines), but never above `top`.
fn card_tops(tops: &[f32], heights: &[f32], top: f32, bottom: f32) -> Vec<f32> {
    let mut ys = Vec::with_capacity(tops.len());
    let mut below = top;
    for (&t, &h) in tops.iter().zip(heights) {
        let y = t.max(below);
        ys.push(y);
        below = y + h + BETWEEN;
    }
    // From the bottom up: only cards level with something in view move, so
    // a card for a passage scrolled far below stays out of sight.
    let mut limit = bottom;
    for i in (0..ys.len()).rev() {
        if tops[i] > bottom {
            continue;
        }
        ys[i] = ys[i].min(limit - heights[i]).max(top);
        limit = ys[i] - BETWEEN;
    }
    ys
}

/// One card. Returns where it was drawn.
fn comment_card(ui: &mut egui::Ui, text: &str, c: &Comment, i: usize, focus: bool, action: &mut Option<CardAction>) -> Rect {
    let visuals = ui.visuals().clone();
    let fill = visuals.extreme_bg_color.lerp_to_gamma(AMBER, if visuals.dark_mode { 0.08 } else { 0.06 });
    egui::Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0, AMBER.gamma_multiply(0.45)))
        .corner_radius(6)
        .inner_margin(egui::Margin::symmetric(10, 8))
        .show(ui, |ui| {
            // Inside the margins (10 a side) and the border (1 a side).
            ui.set_width(COLUMN - 22.0);
            if let Some(p) = &c.passage {
                let quoted: String = text[p.clone()].chars().take(QUOTE).collect();
                let more = if text[p.clone()].chars().count() > QUOTE { "\u{2026}" } else { "" };
                let quote = egui::Label::new(RichText::new(format!("\u{201c}{quoted}{more}\u{201d}")).small().italics().color(AMBER)).sense(Sense::click());
                if ui.add(quote).on_hover_text("Show it in the text").clicked() {
                    *action = Some(CardAction::Show(i));
                }
            }
            let mut words = text[c.words.clone()].to_owned();
            let field = ui.add(
                egui::TextEdit::multiline(&mut words)
                    .id(egui::Id::unique(("comment-card", i)))
                    .hint_text("Comment\u{2026}")
                    .frame(egui::Frame::NONE)
                    .desired_rows(1)
                    .desired_width(f32::INFINITY),
            );
            if focus {
                field.request_focus();
            }
            if field.changed() {
                *action = Some(CardAction::Edit(i, words));
            }
            ui.horizontal(|ui| {
                let resolve = egui::Button::new(RichText::new("Resolve").small()).frame(false);
                if ui.add(resolve).on_hover_text("Take it out of the text (the words stay); it's kept under Resolved Comments in the inspector").clicked() {
                    *action = Some(CardAction::Resolve(i));
                }
                if c.passage.is_none() {
                    let go = egui::Button::new(RichText::new("Show").small()).frame(false);
                    if ui.add(go).on_hover_text("Show where it is in the text").clicked() {
                        *action = Some(CardAction::Show(i));
                    }
                }
            });
        })
        .response
        .rect
}

#[cfg(test)]
mod tests {
    use super::{card_tops, reopen};
    use crate::project::ResolvedComment;

    #[test]
    fn a_resolved_comment_reopens_on_its_words_or_at_the_cursor() {
        let r = |passage: &str| ResolvedComment { passage: passage.into(), words: "Why?".into(), on: "2026-11-30".into() };
        let text = "The {==lamp==}{>>On?<<} and the lamp.";
        // The first lamp has a comment already: the second.
        assert_eq!(reopen(text, &r("lamp"), 0), "The {==lamp==}{>>On?<<} and the {==lamp==}{>>Why?<<}.");
        // Words that are gone, or none: at the cursor.
        assert_eq!(reopen("Rain.", &r("the lamp"), 4), "Rain{>>Why?<<}.");
        assert_eq!(reopen("Rain.", &r(""), 99), "Rain.{>>Why?<<}");
    }

    #[test]
    fn cards_stay_level_pushed_down_and_pulled_up_at_the_bottom() {
        // Level with their passages, the second pushed below the first.
        assert_eq!(card_tops(&[0.0, 50.0], &[80.0, 80.0], 0.0, 1000.0), [0.0, 88.0]);
        // The last line's card fits above the bottom.
        assert_eq!(card_tops(&[950.0], &[80.0], 0.0, 1000.0), [920.0]);
        // And takes the one above it up with it.
        assert_eq!(card_tops(&[850.0, 950.0], &[80.0, 80.0], 0.0, 1000.0), [832.0, 920.0]);
        // Never above the top, even if it can't all fit.
        assert_eq!(card_tops(&[10.0], &[2000.0], 0.0, 1000.0), [0.0]);
        // A passage below the view: its card isn't pulled into it.
        assert_eq!(card_tops(&[1200.0], &[80.0], 0.0, 1000.0), [1200.0]);
    }
}
