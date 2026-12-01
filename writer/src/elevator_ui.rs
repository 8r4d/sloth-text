//! The elevator: opening a project (or going back to the start screen), a
//! door in the window's colour comes down over the screen you're leaving,
//! carrying where you're going like a floor's name; behind it the project
//! opens (or closes); then it rises on the new screen. About 1.7 s in all;
//! none with reduced motion, or with App Settings → Appearance → "Slide
//! between the start screen and a project" off. See SEVERANCE-UI.md,
//! part 4.
//!
//! A project opened some other way (when Writer starts, say) only gets the
//! second half: the door rises on it.
//!
//! It's only drawn over the window, so clicks and keys reach what's
//! underneath straight away.

use std::path::PathBuf;

use eframe::egui::{self, FontId, Stroke, pos2, vec2};
use sloth_core::motion;

use super::WriterApp;

/// The door rising on the new screen.
const SECONDS: f64 = 1.45;
/// The door coming down over the old one.
const DOWN_SECONDS: f64 = 0.45;

/// A ride under way: since when (from its first frame), and the floor's
/// name. While `going` is set the door is coming down, and that's done
/// once it's shut.
pub(super) struct Ride {
    start: Option<f64>,
    floor: String,
    going: Option<Trip>,
    /// It came down first: it's already been seen shut, so it doesn't
    /// hold as long before rising.
    came_down: bool,
}

/// Where the elevator's going: what happens behind the shut door.
pub(super) enum Trip {
    /// Open a project.
    Open(PathBuf),
    /// Open a project at a document that's due, in Focus mode.
    Focus(PathBuf, String),
    /// Back to the start screen.
    Close,
}

impl WriterApp {
    /// Start a ride to `floor` (a project's title, or the start screen):
    /// the door rising on a screen that's already there.
    pub(super) fn ride_to(&mut self, floor: &str) {
        if self.settings.elevator && motion::animate() {
            let came_down = self.elevator.as_ref().is_some_and(|r| r.came_down);
            self.elevator = Some(Ride { start: None, floor: floor.to_owned(), going: None, came_down });
        }
    }

    /// Go somewhere by elevator: the door comes down over this screen, the
    /// trip's made behind it, and it rises on the next. Straight there if
    /// the elevator's off (or motion's reduced), or still rising.
    pub(super) fn take_elevator(&mut self, ctx: &egui::Context, trip: Trip) {
        // A second click while the door's coming down: it's already going.
        if self.elevator.as_ref().is_some_and(|r| r.going.is_some()) {
            return;
        }
        if !self.settings.elevator || !motion::animate() || self.elevator.is_some() {
            self.make_trip(ctx, trip);
            return;
        }
        let floor = match &trip {
            Trip::Open(root) | Trip::Focus(root, _) => super::projects_ui::title_of(root)
                .map(|(title, _)| title)
                .unwrap_or_else(|| root.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()),
            Trip::Close => "Sloth Writer".to_owned(),
        };
        self.elevator = Some(Ride { start: None, floor, going: Some(trip), came_down: false });
    }

    fn make_trip(&mut self, ctx: &egui::Context, trip: Trip) {
        match trip {
            Trip::Open(root) => self.open_project(&root),
            Trip::Focus(root, id) => self.open_at_due(ctx, &root, id),
            Trip::Close => self.close_project(),
        }
    }

    pub(super) fn elevator_ui(&mut self, ctx: &egui::Context) {
        let Some(ride) = &mut self.elevator else { return };
        let now = ctx.input(|i| i.time);
        let start = *ride.start.get_or_insert(now);
        let window = ctx.content_rect();
        let shown = if ride.going.is_some() {
            // Coming down, gathering speed, then settling shut.
            let t = ((now - start) / DOWN_SECONDS) as f32;
            if t >= 1.0 {
                // Shut: make the trip behind it. If that doesn't start a ride
                // of its own (the project couldn't be opened, or is open
                // elsewhere and Writer asks first), the door rises again here.
                let trip = ride.going.take().expect("checked above");
                ride.start = Some(now);
                ride.came_down = true;
                self.make_trip(ctx, trip);
                if let Some(ride) = &mut self.elevator {
                    ride.start = Some(now);
                    ride.came_down = true;
                }
                ctx.request_repaint();
                1.0
            } else {
                let t = t.clamp(0.0, 1.0);
                // Ease in and out: a door, not a dropped weight.
                t * t * (3.0 - 2.0 * t)
            }
        } else {
            let t = ((now - start) / SECONDS) as f32;
            if t >= 1.0 {
                self.elevator = None;
                return;
            }
            // Holds a moment, then rises, slowing as it goes.
            let hold = if ride.came_down { 0.12 } else { 0.25 };
            let rise = ((t - hold) / (1.0 - hold)).clamp(0.0, 1.0);
            1.0 - (1.0 - (1.0 - rise).powi(3))
        };
        let Some(ride) = &self.elevator else { return };
        let panel = window.translate(vec2(0.0, -(1.0 - shown) * window.height()));
        let visuals = ctx.global_style().visuals.clone();
        let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("elevator")));
        painter.rect_filled(panel, 0.0, visuals.window_fill);
        // The panel's leading edge, and the floor's name.
        let accent = visuals.hyperlink_color;
        painter.line_segment([pos2(panel.left(), panel.bottom()), pos2(panel.right(), panel.bottom())], Stroke::new(2.0, accent));
        painter.text(panel.center(), egui::Align2::CENTER_CENTER, &ride.floor, FontId::proportional(26.0), visuals.weak_text_color());
        ctx.request_repaint();
    }
}

impl WriterApp {
    /// The old screen's glow, with a Severance theme and App Settings →
    /// Appearance → "Old screen glow" on: faint scanlines across the window
    /// and a soft darkening towards its edges. See SEVERANCE-UI.md, part 5.
    pub(super) fn screen_glow_ui(&self, ctx: &egui::Context) {
        if !self.settings.screen_glow || !self.settings.theme.has_glow() {
            return;
        }
        let window = ctx.content_rect();
        let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("screen-glow")));
        let dark = ctx.global_style().visuals.dark_mode;
        // Scanlines: one line in three, darkened a few percent.
        let line = egui::Color32::from_black_alpha(if dark { 34 } else { 12 });
        let mut y = window.top() + 1.5;
        while y < window.bottom() {
            painter.line_segment([pos2(window.left(), y), pos2(window.right(), y)], Stroke::new(1.0, line));
            y += 3.0;
        }
        // The vignette: clear in the middle, darker at the edges.
        let edge = egui::Color32::from_black_alpha(if dark { 70 } else { 28 });
        let clear = egui::Color32::TRANSPARENT;
        let inner = window.shrink2(vec2(window.width() * 0.22, window.height() * 0.22));
        let mut mesh = egui::Mesh::default();
        let corners = |r: egui::Rect| [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()];
        for p in corners(window) {
            mesh.colored_vertex(p, edge);
        }
        for p in corners(inner) {
            mesh.colored_vertex(p, clear);
        }
        for i in 0..4u32 {
            let j = (i + 1) % 4;
            mesh.add_triangle(i, j, 4 + i);
            mesh.add_triangle(j, 4 + j, 4 + i);
        }
        painter.add(egui::Shape::mesh(mesh));
    }
}
