//! The day's goal, made visible: a ring in the status bar that fills as
//! the words come, and, once a day when the goal's reached, a small moment:
//! the ring pulses and the sloth says so, then goes. (App Settings → Writing →
//! Celebrate reaching the day's goal; animation follows Reduce Motion.)

use std::f32::consts::{PI, TAU};

use eframe::egui::{self, Color32, Pos2, RichText, Sense, Stroke, Vec2};
use sloth_core::motion;

use super::WriterApp;
use crate::stats::{self, thousands};

/// How long the moment lasts, in seconds: in, held, out.
const FADE_IN: f64 = 0.35;
const HOLD: f64 = 4.0;
const FADE_OUT: f64 = 0.8;
/// How long the ring pulses.
const PULSE: f64 = 0.9;

/// The open document's (or folder's) own target, for the status bar.
pub(super) struct DocumentGoal {
    words: u32,
    target: u32,
    /// With a deadline: when, today's words in it, and today's share.
    due: Option<(chrono::NaiveDate, u32, u32)>,
}

/// A moment being celebrated (the day's goal reached, a sprint done):
/// since when, and what to say.
pub(super) struct Celebration {
    start: f64,
    title: String,
    detail: String,
    /// Where the ring is on screen, for the moment to rise from.
    ring: Option<egui::Rect>,
    /// A reward's prize, shown beside the title (see rewards.rs).
    prize: Option<String>,
    /// The manuscript's target reached: leaves fall across the window.
    finale: bool,
}

impl WriterApp {
    /// Today's words (to the last keystroke) and today's goal, if there is one.
    pub(super) fn today_goal(&self) -> (u32, Option<u32>) {
        let (written, total) = self.today_and_total();
        let goals = self.project.as_ref().map(|p| p.manifest.goals.clone()).unwrap_or_default();
        (written, goals.today(total, written, stats::today()).filter(|&g| g > 0))
    }

    /// The selected document's (or folder's) target, if it has one: from
    /// the inspector, or a folder's documents' added up. `words` is its
    /// length now.
    pub(super) fn document_goal(&mut self, words: u32) -> Option<DocumentGoal> {
        let id = self.selected.clone()?;
        let project = self.project.as_ref()?;
        let meta = &project.node(&id)?.meta;
        let target = meta.target_words.or_else(|| project.targets_inside(&id)).filter(|&t| t > 0)?;
        let date = meta.deadline.as_deref().and_then(stats::parse_date);
        let today = stats::today();
        // Its words when first seen today, so the day's share holds steady.
        let start = self.day_start_words.entry(id).or_insert((today, words));
        if start.0 != today {
            *start = (today, words);
        }
        let at_start = start.1;
        let due = date.map(|d| (d, words.saturating_sub(at_start), crate::deadline::per_day(target, at_start, d, today)));
        Some(DocumentGoal { words, target, due })
    }

    /// A small ring and "1,260 to go" beside the word count; with a
    /// deadline, "85 / 252 today". Clicking shows the inspector.
    pub(super) fn document_ring(&mut self, ui: &mut egui::Ui, goal: &DocumentGoal) {
        let to_go = goal.target.saturating_sub(goal.words);
        let (fraction, label, hint) = match goal.due {
            _ if to_go == 0 => (1.0, "Target reached".to_owned(), format!("{} words, the target set in the inspector", thousands(goal.target))),
            Some((date, today_words, share)) => {
                let today = stats::today();
                let label = if today_words >= share { "Done today".to_owned() } else { format!("{} / {} today", thousands(today_words), thousands(share)) };
                let when = crate::deadline::written(date, today);
                let soon = crate::deadline::how_soon(date, today);
                let hint = format!("Due {when} ({soon}): {} words a day finishes it on time. {} to go to {}.", thousands(share), thousands(to_go), thousands(goal.target));
                ((today_words as f32 / share.max(1) as f32).min(1.0), label, hint)
            }
            None => {
                let hint = format!("{} of {} words: {} to go to the target set in the inspector. Give it a deadline there, and this shows what today needs.", thousands(goal.words), thousands(goal.target), thousands(to_go));
                ((goal.words as f32 / goal.target as f32).min(1.0), format!("{} to go", thousands(to_go)), hint)
            }
        };
        let size = 12.0;
        let (rect, ring) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
        let visuals = ui.visuals();
        let (accent, track) = (visuals.hyperlink_color, visuals.weak_text_color().gamma_multiply(0.35));
        ring_shape(ui.painter(), rect.center(), size / 2.0 - 1.5, fraction, accent, track, 1.5);
        if fraction >= 1.0 {
            ui.painter().circle_filled(rect.center(), 1.5, accent);
        }
        let text = ui.add(egui::Button::new(RichText::new(label).small().weak()).frame(false));
        if (ring | text).on_hover_text(hint).clicked() {
            self.show_inspector = true;
        }
    }

    /// The ring and "Today: 412 / 1,000", in the status bar. Clicking
    /// either opens the Statistics window.
    pub(super) fn goal_ring(&mut self, ui: &mut egui::Ui, summary: &str, written: u32, goal: Option<u32>) {
        let now = ui.input(|i| i.time);
        let size = 14.0;
        let (rect, ring) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
        if let Some(c) = &mut self.celebration {
            c.ring = Some(rect);
        }
        let fraction = goal.map_or(0.0, |g| (written as f32 / g as f32).min(1.0));
        // A pulse while celebrating: the ring swells and settles.
        let pulse = match &self.celebration {
            Some(c) if motion::animate() && now - c.start < PULSE => ((now - c.start) / PULSE) as f32,
            _ => 1.0,
        };
        let swell = 1.0 + 0.35 * (pulse * PI).sin();
        let visuals = ui.visuals();
        let accent = visuals.hyperlink_color;
        let track = visuals.weak_text_color().gamma_multiply(0.35);
        let painter = ui.painter();
        let radius = size / 2.0 - 1.5;
        if pulse < 1.0 {
            painter.circle_filled(rect.center(), radius * swell + 2.0, accent.gamma_multiply(0.25 * (1.0 - pulse)));
        }
        ring_shape(painter, rect.center(), radius * swell, fraction, accent, track, 2.0);
        if goal.is_some() && fraction >= 1.0 {
            // Done: a small dot in the middle.
            painter.circle_filled(rect.center(), 1.8 * swell, accent);
        }
        if pulse < 1.0 {
            ui.ctx().request_repaint();
        }
        let label = ui.add(egui::Button::new(summary).frame(false));
        let hint = match goal {
            Some(g) if written >= g => "Today's goal reached. Statistics and goals".to_owned(),
            Some(g) => format!("{} to go today. Statistics and goals", thousands(g - written)),
            None => "Writing statistics and goals".to_owned(),
        };
        let response = (ring | label).on_hover_text(hint);
        if response.clicked() {
            self.open_stats();
        }
        // A right-click: Log Today, if there's a Writing Log.
        if self.can_log() {
            let mut log_now = false;
            response.context_menu(|ui| {
                if ui.button("Log Today").on_hover_text(self.log_hint()).clicked() {
                    log_now = true;
                    ui.close();
                }
            });
            if log_now {
                self.log_today(ui.input(|i| i.time));
            }
        }
    }

    /// Once a day, when the goal's reached (and celebrating is on), start
    /// the moment. Remembered in the statistics, so it's not repeated.
    pub(super) fn check_goal(&mut self, now: f64) {
        if !self.settings.celebrate_goals || self.project.is_none() {
            return;
        }
        let (written, goal) = self.today_goal();
        let Some(goal) = goal.filter(|&g| written >= g) else { return };
        let today = stats::key(stats::today());
        if self.stats.celebrated.as_deref() == Some(today.as_str()) {
            return;
        }
        self.stats.celebrated = Some(today);
        self.stats_dirty = true;
        self.celebrate(now, "Today's goal reached", &format!("{} words. Well done.", thousands(goal)));
    }

    /// Show the moment: the cheering sloth, a title and a line.
    pub(super) fn celebrate(&mut self, now: f64, title: &str, detail: &str) {
        self.celebration = Some(Celebration { start: now, title: title.to_owned(), detail: detail.to_owned(), ring: None, prize: None, finale: false });
    }

    /// Rewards newly earned (see rewards.rs): recorded, and the highest
    /// shown, once nothing else is being celebrated.
    pub(super) fn check_rewards(&mut self, now: f64) {
        if !self.settings.celebrate_goals || self.project.is_none() || self.celebration.is_some() {
            return;
        }
        let goal = self.project.as_ref().and_then(|p| p.manifest.goals.daily);
        let streak = self.stats.streak(stats::today(), goal);
        let (_, total, target) = self.bins();
        let percent = target.map(|t| (total as u64 * 100 / t.max(1) as u64) as u32);
        let (show, new) = crate::rewards::due(streak, percent, &self.stats.rewards);
        if new.is_empty() {
            return;
        }
        let day = stats::key(stats::today());
        self.stats.rewards.extend(new.iter().map(|k| crate::rewards::Earned { key: (*k).to_owned(), day: day.clone() }));
        self.stats_dirty = true;
        if let Some(reward) = show {
            self.celebration = Some(Celebration {
                start: now,
                title: reward.title.to_owned(),
                detail: reward.line.to_owned(),
                ring: None,
                prize: Some(reward.prize.to_owned()),
                finale: crate::rewards::is_finale(reward.key),
            });
        }
    }

    /// The moment itself: the sloth and a line, just above the ring (or the
    /// window's bottom left, in Focus mode), fading in and out.
    pub(super) fn celebration_ui(&mut self, ctx: &egui::Context) {
        let Some(c) = &self.celebration else { return };
        let now = ctx.input(|i| i.time);
        let elapsed = now - c.start;
        if elapsed > FADE_IN + HOLD + FADE_OUT {
            self.celebration = None;
            return;
        }
        let animate = motion::animate();
        let opacity = if !animate {
            1.0
        } else if elapsed < FADE_IN {
            (elapsed / FADE_IN) as f32
        } else if elapsed > FADE_IN + HOLD {
            1.0 - ((elapsed - FADE_IN - HOLD) / FADE_OUT) as f32
        } else {
            1.0
        };
        // Rises a little as it comes in.
        let rise = if animate { (1.0 - motion::ease(now, c.start, FADE_IN)) * 10.0 } else { 0.0 };
        let (title, detail, prize, finale) = (c.title.clone(), c.detail.clone(), c.prize.clone(), c.finale);
        let window = ctx.content_rect();
        let anchor = c.ring.map_or(Pos2::new(window.left() + 12.0, window.bottom() - 36.0), |r| Pos2::new(r.left() - 8.0, r.top() - 10.0));
        let icon = self.sloth(ctx, super::sloth_ui::Pose::Cheering);
        egui::Area::new(egui::Id::unique("goal-celebration"))
            .order(egui::Order::Foreground)
            .interactable(false)
            .pivot(egui::Align2::LEFT_BOTTOM)
            .fixed_pos(anchor + Vec2::new(0.0, rise))
            .show(ctx, |ui| {
                ui.set_opacity(opacity.clamp(0.0, 1.0));
                egui::Frame::popup(ui.style()).inner_margin(egui::Margin::symmetric(12, 8)).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.add(egui::Image::new(&icon).fit_to_exact_size(Vec2::splat(44.0)));
                        ui.vertical(|ui| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(&title).strong());
                                if let Some(prize) = &prize {
                                    ui.label(RichText::new(prize).size(18.0));
                                }
                            });
                            ui.label(RichText::new(&detail).weak());
                        });
                    });
                });
            });
        if finale && animate {
            falling_leaves(ctx, window, elapsed as f32, opacity.clamp(0.0, 1.0));
        }
        ctx.request_repaint();
    }
}

/// The finale: leaves drifting down across the whole window, swaying, in
/// the theme's accent.
fn falling_leaves(ctx: &egui::Context, window: egui::Rect, t: f32, opacity: f32) {
    let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("falling-leaves")));
    let accent = ctx.global_style().visuals.hyperlink_color;
    let leaves = [crate::icons::LEAF, crate::icons::SPRIG, crate::icons::SEEDLING];
    for k in 0..36u32 {
        // A well-spread number from 0 to 1 for each leaf and purpose.
        let h = |salt: u32| ((k as f32 * 12.9898 + salt as f32 * 78.233).sin() * 43_758.547).rem_euclid(1.0);
        let speed = 60.0 + 80.0 * h(1);
        let y = window.top() - 30.0 + ((t * speed + h(2) * window.height()) % (window.height() + 60.0));
        let x = window.left() + h(3) * window.width() + (t * (0.8 + h(4)) + h(5) * TAU).sin() * 24.0;
        let size = 14.0 + 10.0 * h(6);
        let color = accent.gamma_multiply(opacity * (0.55 + 0.45 * h(7)));
        painter.text(Pos2::new(x, y), egui::Align2::CENTER_CENTER, leaves[(k % 3) as usize], egui::FontId::proportional(size), color);
    }
}

/// A ring `fraction` of the way round (from the top, clockwise) over its
/// faint track.
pub(super) fn ring_shape(painter: &egui::Painter, center: Pos2, radius: f32, fraction: f32, color: Color32, track: Color32, width: f32) {
    painter.circle_stroke(center, radius, Stroke::new(width, track));
    if fraction <= 0.0 {
        return;
    }
    let steps = ((fraction * 48.0).ceil() as usize).max(2);
    let points: Vec<Pos2> = (0..=steps)
        .map(|i| {
            let angle = -PI / 2.0 + TAU * fraction * i as f32 / steps as f32;
            center + Vec2::new(angle.cos(), angle.sin()) * radius
        })
        .collect();
    painter.add(egui::Shape::line(points, Stroke::new(width, color)));
}
