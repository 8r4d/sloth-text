//! The little sloth's visits (see visits.rs), drawn: the sloth from the app
//! icon, small, in parts (its shapes, as scripts/make-writer-sloth.swift
//! draws them) so it can sway, blink, climb and breathe, and as a
//! silhouette in the theme's colours. It goes only in the empty space below the binder's or the
//! inspector's rows, under any window, and leaves when clicked.

use eframe::egui::{self, Color32, Pos2, Rect, Shape, Stroke, Vec2, pos2, vec2};

use super::WriterApp;
use crate::visits::{self, Kind, Room, Spot, Visit};

/// The empty space below each panel's rows this frame (screen
/// coordinates), measured as they're drawn.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Gaps {
    pub binder: Option<Rect>,
    pub inspector: Option<Rect>,
}

impl Gaps {
    /// What's below the rows in a panel's scroll area, if there's any:
    /// call after the last row.
    pub(super) fn below(ui: &egui::Ui) -> Option<Rect> {
        let clip = ui.clip_rect();
        let top = ui.cursor().top().max(clip.top());
        (clip.bottom() - top > 1.0).then(|| Rect::from_min_max(pos2(clip.left(), top), clip.max))
    }

    fn room(&self) -> Room {
        let fits = |gap: Option<Rect>, height: f32| gap.is_some_and(|g| g.height() >= height * SCALE && g.width() >= 90.0);
        Room { binder_hang: fits(self.binder, 64.0), binder_climb: fits(self.binder, 130.0), inspector_hang: fits(self.inspector, 64.0) }
    }
}

/// Its size: one unit of the drawing is this many points (about 70 tall).
const SCALE: f32 = 0.8;
/// How fast it climbs, in points a second: a couple a minute.
const CLIMB: f32 = 1.0 / 25.0;
/// Frames a second while it's here: a sloth needs few.
const FPS: f64 = 12.0;

// It's a silhouette in the theme's colours (see `Ink`): everything in one
// ink, but for its eyes, cut out in the panel's colour.
const INK: Color32 = Color32::BLACK;
const HOLE: Color32 = Color32::WHITE;

/// The silhouette's two colours, from the theme: a mix of the text and the
/// panel, so it sits back in every theme; nearer the text in a dark one,
/// where a soft grey all but vanishes.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Ink {
    ink: Color32,
    hole: Color32,
}

impl Ink {
    fn from(visuals: &egui::Visuals) -> Self {
        let (text, panel) = (visuals.text_color(), visuals.panel_fill);
        Ink { ink: lerp(panel, text, if visuals.dark_mode { 0.62 } else { 0.42 }), hole: panel }
    }
}

fn lerp(a: Color32, b: Color32, t: f32) -> Color32 {
    let mix = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(mix(a.r(), b.r()), mix(a.g(), b.g()), mix(a.b(), b.b()))
}

/// What the season's put on it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Extras {
    /// September to November: a leaf caught on its head.
    leaf: bool,
}

impl Extras {
    fn at(month: u32) -> Self {
        Extras { leaf: matches!(month, 9..=11) }
    }
}

/// A drawing in the sloth's own units, placed (and turned) on the screen.
struct Pen {
    shapes: Vec<Shape>,
    origin: Pos2,
    scale: f32,
    /// Turned this much (radians) about the origin: the sway.
    turn: f32,
    alpha: f32,
    colors: Ink,
    extras: Extras,
    /// Where it's looking: -1 (left) to 1 (right).
    look: f32,
}

impl Pen {
    fn at(&self, p: Vec2) -> Pos2 {
        let (sin, cos) = self.turn.sin_cos();
        self.origin + vec2(p.x * cos - p.y * sin, p.x * sin + p.y * cos) * self.scale
    }

    fn color(&self, c: Color32) -> Color32 {
        let c = if c == HOLE { self.colors.hole } else { self.colors.ink };
        c.gamma_multiply(self.alpha)
    }

    /// An ellipse at `c`, radii `r`, turned `rotate` (as the script's).
    fn ellipse(&mut self, c: Vec2, r: Vec2, fill: Color32, rotate: f32) {
        let (sin, cos) = rotate.sin_cos();
        let points = (0..28)
            .map(|i| {
                let a = i as f32 / 28.0 * std::f32::consts::TAU;
                let (x, y) = (r.x * a.cos(), r.y * a.sin());
                self.at(c + vec2(x * cos - y * sin, x * sin + y * cos))
            })
            .collect();
        self.shapes.push(Shape::convex_polygon(points, self.color(fill), Stroke::NONE));
    }

    /// A limb: a thick line with round ends.
    fn limb(&mut self, from: Vec2, to: Vec2, width: f32, fill: Color32) {
        let (a, b) = (self.at(from), self.at(to));
        let w = width * self.scale;
        let fill = self.color(fill);
        self.shapes.push(Shape::line_segment([a, b], Stroke::new(w, fill)));
        self.shapes.push(Shape::circle_filled(a, w / 2.0, fill));
        self.shapes.push(Shape::circle_filled(b, w / 2.0, fill));
    }

    fn line(&mut self, points: &[Vec2], width: f32, color: Color32) {
        let points = points.iter().map(|&p| self.at(p)).collect();
        self.shapes.push(Shape::line(points, Stroke::new(width * self.scale, self.color(color))));
    }

    /// The head, centred at `c`: eyes open, or shut (blinking, asleep).
    fn head(&mut self, c: Vec2, shut: bool) {
        self.ellipse(c, vec2(15.0, 13.5), INK, 0.0);
        // The sloth's face: a pale mask cut out of the head, with the dark
        // stripes round its eyes, a glint of each eye in them, and its nose.
        self.ellipse(c + vec2(0.0, 1.0), vec2(11.5, 9.8), HOLE, 0.0);
        for side in [-1.0f32, 1.0] {
            self.ellipse(c + vec2(side * 5.4, 0.8), vec2(5.0, 2.5), INK, side * 0.42);
            if !shut {
                self.ellipse(c + vec2(side * 4.6 + self.look, 0.3), vec2(1.0, 1.0), HOLE, 0.0);
            }
        }
        self.ellipse(c + vec2(0.0, 4.4), vec2(2.2, 1.4), INK, 0.0);
        if self.extras.leaf {
            self.ellipse(c + vec2(7.5, -13.0), vec2(4.6, 2.2), INK, -0.6);
            self.line(&[c + vec2(4.0, -10.5), c + vec2(10.5, -15.0)], 0.5, HOLE);
        }
    }

    /// A body bent like a banana: along the curve from `a` through (towards)
    /// `bend` to `b`, `thick` at the middle and `ends` at either end. Made of
    /// overlapping discs, as no curved outline is convex.
    fn banana(&mut self, (a, bend, b): (Vec2, Vec2, Vec2), thick: f32, ends: f32) {
        const STEPS: usize = 28;
        let fill = self.color(INK);
        for i in 0..=STEPS {
            let t = i as f32 / STEPS as f32;
            let r = ends + (thick - ends) * (t * std::f32::consts::PI).sin();
            let centre = self.at(curve((a, bend, b), t));
            self.shapes.push(Shape::circle_filled(centre, r * self.scale, fill));
        }
    }

    /// A twig, through `points`, with a leaf sprouting from it at `sprout`
    /// towards `toward`: something to hold on to, as the panel's own lines
    /// barely show in a dark theme.
    fn twig(&mut self, points: &[Vec2], sprout: Vec2, toward: Vec2) {
        self.line(points, 1.8, INK);
        let tip = sprout + toward * 6.0;
        self.line(&[sprout, tip], 1.0, INK);
        let angle = toward.y.atan2(toward.x);
        self.ellipse(tip + toward * 2.2, vec2(2.8, 1.3), INK, angle);
    }

    /// Three claws from `at`, pointing `toward` (a direction).
    fn claws(&mut self, at: Vec2, toward: Vec2) {
        let side = vec2(-toward.y, toward.x);
        for spread in [-1.0f32, 0.0, 1.0] {
            let base = at + side * spread * 1.4;
            self.line(&[base, base + toward * 2.6 + side * spread * 0.5], 0.8, INK);
        }
    }
}

/// A point along a curve (quadratic Bézier) at `t`, 0 to 1.
fn curve((a, bend, b): (Vec2, Vec2, Vec2), t: f32) -> Vec2 {
    a * (1.0 - t) * (1.0 - t) + bend * 2.0 * t * (1.0 - t) + b * t * t
}

/// Blinking now and then: shut a moment every few seconds.
fn blinking(t: f64) -> bool {
    (t % 6.3) < 0.16 || ((t + 2.1) % 9.7) < 0.14
}

/// Slung by all four limbs under a twig across the top of the gap (the
/// origin's line), its body bent like a banana, its head at the low end
/// turned to look out, swaying a little.
fn hanging(pen: &mut Pen, t: f64, moving: bool) {
    pen.twig(&[vec2(-40.0, 0.9), vec2(-8.0, 0.0), vec2(30.0, 0.9)], vec2(22.0, 0.5), vec2(0.8, -0.6).normalized());
    // The body sways; the hands stay hooked over the twig.
    let sway = if moving { vec2(2.2 * (t * std::f64::consts::TAU / 7.0).sin() as f32, 0.0) } else { Vec2::ZERO };
    let body = (vec2(-27.0, 9.0) + sway, vec2(-8.0, 32.0) + sway, vec2(12.0, 24.0) + sway);
    pen.banana(body, 10.0, 4.5);
    // Hind legs reaching back, arms forward, from along its back.
    for (along, hand) in [(0.12f32, -31.0f32), (0.32, -22.0), (0.72, 8.0), (0.9, 18.0)] {
        pen.limb(curve(body, along) - vec2(0.0, 4.0), vec2(hand, 2.0), 5.0, INK);
        pen.claws(vec2(hand, 0.5), vec2(0.0, -1.0));
    }
    pen.head(vec2(17.0, 30.0) + sway, moving && blinking(t));
}

/// Holding a stem up the divider (a line through the origin, going up), to
/// its left, reaching one arm then the other; its body bent like a banana.
fn climbing(pen: &mut Pen, t: f64, moving: bool) {
    pen.twig(&[vec2(1.2, -24.0), vec2(0.3, 28.0), vec2(1.2, 80.0)], vec2(1.0, 36.0), vec2(-0.7, 0.7).normalized());
    let reach = if moving { 3.5 * (t * std::f64::consts::TAU / 16.0).sin() as f32 } else { 0.0 };
    // Feet gripping lower down, the body, the arms, the head.
    pen.limb(vec2(-6.0, 54.0), vec2(-1.0, 60.0 - reach), 5.0, INK);
    pen.limb(vec2(-10.0, 57.0), vec2(-1.5, 67.0 + reach), 5.0, INK);
    pen.banana((vec2(-13.0, 26.0), vec2(-21.0, 42.0), vec2(-7.0, 57.0)), 9.0, 4.5);
    pen.limb(vec2(-17.0, 30.0), vec2(-1.0, 4.0 + reach), 5.0, INK);
    pen.limb(vec2(-6.0, 31.0), vec2(-1.0, -10.0 - reach), 5.0, INK);
    pen.claws(vec2(0.0, 4.0 + reach), vec2(1.0, 0.0));
    pen.claws(vec2(0.0, -10.0 - reach), vec2(1.0, 0.0));
    pen.head(vec2(-13.0, 20.0), moving && blinking(t));
}

/// Curled up asleep, on the floor at the origin, breathing; z's floating up.
fn asleep(pen: &mut Pen, t: f64, moving: bool) {
    let breath = if moving { 1.0 + 0.04 * (t * std::f64::consts::TAU / 4.5).sin() as f32 } else { 1.0 };
    pen.ellipse(vec2(4.0, -9.5 * breath), vec2(22.0, 9.5 * breath), INK, 0.0);
    // The head on its paws, tipped over.
    let head = vec2(-11.0, -15.0);
    pen.ellipse(vec2(-6.0, -4.0), vec2(5.0, 3.0), INK, 0.1);
    let turn = pen.turn;
    pen.turn = 0.0;
    pen.head(head, true);
    pen.turn = turn;
    pen.ellipse(vec2(10.0, -3.0), vec2(5.0, 3.0), INK, -0.1);
    // A z at a time, drifting up and fading.
    if moving {
        for offset in [0.0f64, 3.0] {
            let phase = ((t + offset) % 6.0) / 6.0;
            let alpha = pen.alpha;
            pen.alpha = alpha * (1.0 - phase as f32) * 0.9;
            let (x, y, s) = (10.0 + 10.0 * phase as f32, -24.0 - 22.0 * phase as f32, 1.8 + 1.6 * phase as f32);
            pen.line(&[vec2(x - s, y - s), vec2(x + s, y - s), vec2(x - s, y + s), vec2(x + s, y + s)], 0.8, INK);
            pen.alpha = alpha;
        }
    } else {
        pen.line(&[vec2(10.0, -32.0), vec2(15.0, -32.0), vec2(10.0, -27.0), vec2(15.0, -27.0)], 0.8, INK);
    }
}

/// Round the edge at the origin (the divider, on its right), its head and
/// paws coming out into the binder, then now and then ducking back.
fn peeking(pen: &mut Pen, t: f64, moving: bool) {
    // How far out: coming slowly, staying, ducking back a moment each minute.
    let out = if moving {
        let coming = (t / 12.0).clamp(0.0, 1.0);
        let cycle = t % 60.0;
        let duck = if (40.0..52.0).contains(&cycle) { (1.0 - ((cycle - 46.0).abs() / 6.0)).clamp(0.0, 1.0) } else { 0.0 };
        (coming * (1.0 - 0.75 * duck)) as f32
    } else {
        1.0
    };
    let x = 15.0 - 21.0 * out;
    pen.look = -1.0;
    pen.head(vec2(x, 0.0), moving && blinking(t));
    // Paws round the edge of the page, above and below its face.
    for y in [-13.5f32, 12.5] {
        pen.ellipse(vec2(-1.5, y), vec2(3.4, 2.6), INK, 0.0);
        pen.claws(vec2(-4.0, y), vec2(-1.0, 0.0));
    }
}

/// Where it goes in `gap`, and what's its own: the origin it's drawn from,
/// and the box it takes up (for clicks), for the visit at `now`.
fn place(visit: &Visit, gap: Rect, now: f64) -> (Pos2, Rect) {
    let along = |w: f32| gap.left() + w / 2.0 + (gap.width() - w) * visit.along;
    match visit.kind {
        Kind::Hanging => {
            // The twig just below the last row; the head's end lower.
            let origin = pos2(along(74.0 * SCALE) + 5.0 * SCALE, gap.top() + 2.0);
            (origin, Rect::from_min_size(origin - vec2(42.0, 2.0) * SCALE, vec2(74.0, 46.0) * SCALE))
        }
        Kind::Climbing => {
            // From partway up, a couple of points a minute; never above the rows.
            let start = gap.top() + 18.0 * SCALE + (gap.height() - 94.0 * SCALE).max(0.0) * visit.along;
            let climbed = ((now - visit.start) as f32 * CLIMB).max(0.0);
            let origin = pos2(gap.right() - 3.0, (start - climbed).max(gap.top() + 18.0 * SCALE));
            (origin, Rect::from_min_size(origin - vec2(32.0, 16.0) * SCALE, vec2(34.0, 92.0) * SCALE))
        }
        Kind::Asleep => {
            let origin = pos2(along(44.0 * SCALE), gap.bottom() - 6.0);
            (origin, Rect::from_min_size(origin - vec2(28.0, 46.0) * SCALE, vec2(52.0, 46.0) * SCALE))
        }
        Kind::Peeking => {
            // Partway down the gap, out from behind the page.
            let y = gap.top() + 20.0 * SCALE + (gap.height() - 40.0 * SCALE).max(0.0) * visit.along;
            let origin = pos2(gap.right(), y);
            (origin, Rect::from_min_size(origin - vec2(24.0, 15.0) * SCALE, vec2(24.0, 30.0) * SCALE))
        }
    }
}

/// The shapes for a visit, drawn from `origin`.
fn drawing(kind: Kind, origin: Pos2, t: f64, alpha: f32, moving: bool, colors: Ink, extras: Extras) -> Vec<Shape> {
    let mut pen = Pen { shapes: Vec::new(), origin, scale: SCALE, turn: 0.0, alpha, colors, extras, look: 0.0 };
    match kind {
        Kind::Hanging => hanging(&mut pen, t, moving),
        Kind::Climbing => climbing(&mut pen, t, moving),
        Kind::Asleep => asleep(&mut pen, t, moving),
        Kind::Peeking => peeking(&mut pen, t, moving),
    }
    pen.shapes
}

impl WriterApp {
    /// Each frame with a project open, after its panels are drawn: comes,
    /// stays a while, goes (see visits.rs).
    pub(super) fn visit_ui(&mut self, ctx: &egui::Context, now: f64, busy: bool) {
        let gaps = std::mem::take(&mut self.visit_gaps);
        let focused = ctx.input(|i| i.viewport().focused.unwrap_or(true));
        let quiet = busy || !self.settings.sloth_visits || !focused;
        let local = chrono::Local::now();
        // Tests can say when it is, to see the seasons.
        let (month, hour) = self.visit_when.unwrap_or((chrono::Datelike::month(&local), chrono::Timelike::hour(&local)));
        let visit = self.visits.tick(now, quiet, gaps.room(), hour);
        let Some(visit) = visit else {
            if let Some(at) = self.visits.next_change() {
                ctx.request_repaint_after(std::time::Duration::from_secs_f64((at - now).max(0.5)));
            }
            return;
        };
        let gap = match visit.spot {
            Spot::Binder => gaps.binder,
            Spot::Inspector => gaps.inspector,
        };
        let Some(gap) = gap else { return };
        let moving = sloth_core::motion::animate();
        let alpha = visit.opacity(now, if moving { visits::FADE } else { 0.0 });
        let (origin, rect) = place(&visit, gap, now);
        // Under any window or menu, over the panel; clipped to its gap.
        let area = egui::Area::new(egui::Id::unique("sloth-visit")).order(egui::Order::Background).fixed_pos(rect.min).interactable(true);
        let clicked = area
            .show(ctx, |ui| {
                // The claws hook over the row above.
                ui.set_clip_rect(gap.with_min_y(gap.top() - 4.0));
                let (_, response) = ui.allocate_exact_size(rect.size(), egui::Sense::click());
                ui.painter().extend(drawing(visit.kind, origin, now - visit.start, alpha, moving, Ink::from(&ctx.global_style().visuals), Extras::at(month)));
                response.on_hover_text("Just visiting. Click and it\u{2019}ll go on its way.").clicked()
            })
            .inner;
        if clicked {
            self.visits.leave(now);
        }
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(if moving { 1.0 / FPS } else { 1.0 }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn visit(kind: Kind) -> Visit {
        Visit { kind, spot: Spot::Binder, start: 0.0, end: 240.0, along: 0.5, leaving: None }
    }

    #[test]
    fn it_stays_in_its_gap() {
        let gap = Rect::from_min_size(pos2(0.0, 300.0), vec2(240.0, 200.0));
        let all = Extras { leaf: true };
        for kind in [Kind::Hanging, Kind::Climbing, Kind::Asleep, Kind::Peeking] {
            for now in [0.0, 47.0, 120.0, 10_000.0] {
                let (origin, rect) = place(&visit(kind), gap, now);
                assert!(gap.expand(1.0).contains_rect(rect), "{kind:?} at {now}: {rect:?}");
                // Peeking, the rest of it is behind the page (clipped).
                let room = if kind == Kind::Peeking { gap.with_max_x(gap.right() + 40.0) } else { gap };
                for extras in [Extras::default(), all] {
                    for shape in drawing(kind, origin, now, 1.0, true, Ink::from(&egui::Visuals::dark()), extras) {
                        let r = shape.visual_bounding_rect();
                        assert!(room.expand(6.0).contains_rect(r), "{kind:?} drawn outside: {r:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn dressed_for_the_season() {
        assert_eq!(Extras::at(10), Extras { leaf: true });
        assert_eq!(Extras::at(1), Extras::default());
    }

    #[test]
    fn it_climbs_slowly_and_stops_below_the_rows() {
        let gap = Rect::from_min_size(pos2(0.0, 300.0), vec2(240.0, 200.0));
        let at = |now| place(&visit(Kind::Climbing), gap, now).0.y;
        let a_minute = at(0.0) - at(60.0);
        assert!((1.0..4.0).contains(&a_minute), "{a_minute} points a minute");
        assert!(at(1e6) >= gap.top());
    }
}
