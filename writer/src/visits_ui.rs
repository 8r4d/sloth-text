//! The little sloth's visits (see visits.rs), drawn: the sloth from the app
//! icon, small and in parts (its colours and shapes, as
//! scripts/make-writer-sloth.swift draws it), so it can sway, blink, climb
//! and breathe. It goes only in the empty space below the binder's or the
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
        Room { binder_hang: fits(self.binder, 84.0), binder_climb: fits(self.binder, 130.0), inspector_hang: fits(self.inspector, 84.0) }
    }
}

/// Its size: one unit of the drawing is this many points (about 70 tall).
const SCALE: f32 = 1.05;
/// How fast it climbs, in points a second: a couple a minute.
const CLIMB: f32 = 1.0 / 25.0;
/// Frames a second while it's here: a sloth needs few.
const FPS: f64 = 12.0;

// The icon's colours.
const FUR: Color32 = Color32::from_rgb(0x8a, 0x6a, 0x4a);
const FACE: Color32 = Color32::from_rgb(0xe9, 0xd6, 0xb8);
const PATCH: Color32 = Color32::from_rgb(0x4a, 0x34, 0x24);
const EYE: Color32 = Color32::from_rgb(0x1a, 0x12, 0x0c);
const NOSE: Color32 = Color32::from_rgb(0x3a, 0x28, 0x1b);
const PAW: Color32 = Color32::from_rgb(0x7a, 0x5b, 0x3e);
const BELLY: Color32 = Color32::from_rgb(0xa3, 0x82, 0x5f);
const ZEDS: Color32 = Color32::from_rgb(0x6f, 0x87, 0xb8);
// The book cover's red, for the scarf and the mug; an autumn leaf.
const SCARF: Color32 = Color32::from_rgb(0x8c, 0x3b, 0x2f);
const SCARF_END: Color32 = Color32::from_rgb(0xa8, 0x4b, 0x3c);
const LEAF: Color32 = Color32::from_rgb(0xd0, 0x84, 0x30);
const STEAM: Color32 = Color32::from_rgb(0xc8, 0xc0, 0xb4);

/// What it's wearing, by the season, and whether it's brought tea.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Extras {
    /// December to February.
    scarf: bool,
    /// September to November: a leaf caught on its head.
    leaf: bool,
    /// In the morning, sitting: a cup of tea.
    tea: bool,
}

impl Extras {
    fn at(month: u32, hour: u32) -> Self {
        Extras { scarf: matches!(month, 12 | 1 | 2), leaf: matches!(month, 9..=11), tea: (6..11).contains(&hour) }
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
        self.ellipse(c, vec2(15.0, 13.5), FUR, 0.0);
        self.ellipse(c + vec2(0.0, 0.7), vec2(12.2, 10.2), FACE, 0.0);
        for side in [-1.0f32, 1.0] {
            self.ellipse(c + vec2(side * 5.6, -0.7), vec2(4.8, 2.6), PATCH, side * 0.42);
            let eye = c + vec2(side * 5.0, -1.0);
            if shut {
                self.line(&[eye + vec2(-1.5, -0.3), eye + vec2(0.0, 0.6), eye + vec2(1.5, -0.3)], 0.6, EYE);
            } else {
                let eye = eye + vec2(self.look * 1.1, 0.0);
                self.ellipse(eye, vec2(1.35, 1.35), EYE, 0.0);
                self.ellipse(eye + vec2(0.45, -0.55), vec2(0.45, 0.45), Color32::from_white_alpha(230), 0.0);
            }
        }
        self.ellipse(c + vec2(0.0, 2.5), vec2(2.3, 1.5), NOSE, 0.0);
        if self.extras.scarf {
            // Round its neck, one end hanging down.
            self.limb(c + vec2(5.0, 12.5), c + vec2(7.0, 21.0), 3.6, SCARF_END);
            self.ellipse(c + vec2(0.0, 12.8), vec2(11.0, 3.0), SCARF, 0.0);
        }
        if self.extras.leaf {
            self.ellipse(c + vec2(7.0, -11.5), vec2(4.2, 2.0), LEAF, -0.6);
            self.line(&[c + vec2(4.0, -9.5), c + vec2(10.0, -13.5)], 0.4, PAW);
        }
    }

    /// Three claws from `at`, pointing `toward` (a direction).
    fn claws(&mut self, at: Vec2, toward: Vec2) {
        let side = vec2(-toward.y, toward.x);
        for spread in [-1.0f32, 0.0, 1.0] {
            let base = at + side * spread * 1.4;
            self.line(&[base, base + toward * 2.6 + side * spread * 0.5], 0.8, FACE);
        }
    }
}

/// Blinking now and then: shut a moment every few seconds.
fn blinking(t: f64) -> bool {
    (t % 6.3) < 0.16 || ((t + 2.1) % 9.7) < 0.14
}

/// Hanging from its claws at the origin (the row's bottom edge), swaying.
fn hanging(pen: &mut Pen, t: f64, moving: bool) {
    if moving {
        pen.turn = 0.06 * (t * std::f64::consts::TAU / 7.0).sin() as f32;
    }
    // Legs dangling, the body, then the arms up to the claws, the head last.
    for side in [-1.0f32, 1.0] {
        pen.limb(vec2(side * 7.0, 50.0), vec2(side * 8.5, 61.0), 6.0, FUR);
        pen.ellipse(vec2(side * 8.5, 62.0), vec2(3.0, 2.0), PAW, 0.0);
    }
    pen.ellipse(vec2(0.0, 40.0), vec2(13.5, 16.5), FUR, 0.0);
    pen.ellipse(vec2(0.0, 42.0), vec2(8.5, 10.5), BELLY, 0.0);
    for side in [-1.0f32, 1.0] {
        pen.limb(vec2(side * 11.0, 27.0), vec2(side * 8.0, 2.5), 6.5, FUR);
        pen.claws(vec2(side * 8.0, 1.0), vec2(0.0, -1.0));
    }
    pen.head(vec2(0.0, 20.0), moving && blinking(t));
}

/// Holding the divider (a line through the origin, going up), to its left,
/// reaching one arm then the other.
fn climbing(pen: &mut Pen, t: f64, moving: bool) {
    let reach = if moving { 3.5 * (t * std::f64::consts::TAU / 16.0).sin() as f32 } else { 0.0 };
    // Feet gripping lower down, the body, the arms, the head.
    pen.limb(vec2(-8.0, 44.0), vec2(-1.0, 48.0 - reach), 5.5, FUR);
    pen.limb(vec2(-16.0, 44.0), vec2(-1.5, 54.0 + reach), 5.5, FUR);
    pen.ellipse(vec2(-12.0, 34.0), vec2(12.0, 15.0), FUR, -0.12);
    pen.ellipse(vec2(-12.5, 36.0), vec2(7.5, 9.5), BELLY, -0.12);
    pen.limb(vec2(-18.0, 22.0), vec2(-1.0, 6.0 + reach), 6.0, FUR);
    pen.limb(vec2(-6.0, 24.0), vec2(-1.0, 0.0 - reach), 6.0, FUR);
    pen.claws(vec2(0.0, 6.0 + reach), vec2(1.0, 0.0));
    pen.claws(vec2(0.0, -reach), vec2(1.0, 0.0));
    pen.head(vec2(-14.0, 14.0), moving && blinking(t));
}

/// Curled up asleep, on the floor at the origin, breathing; z's floating up.
fn asleep(pen: &mut Pen, t: f64, moving: bool) {
    let breath = if moving { 1.0 + 0.04 * (t * std::f64::consts::TAU / 4.5).sin() as f32 } else { 1.0 };
    pen.ellipse(vec2(3.0, -11.0 * breath), vec2(19.0, 11.0 * breath), FUR, 0.0);
    pen.ellipse(vec2(6.0, -10.0 * breath), vec2(11.0, 7.0 * breath), BELLY, 0.0);
    // The head on its paws, tipped over.
    let head = vec2(-11.0, -15.0);
    pen.ellipse(vec2(-6.0, -4.0), vec2(5.0, 3.0), PAW, 0.1);
    let turn = pen.turn;
    pen.turn = 0.0;
    pen.head(head, true);
    pen.turn = turn;
    pen.ellipse(vec2(10.0, -3.0), vec2(5.0, 3.0), PAW, -0.1);
    // A z at a time, drifting up and fading.
    if moving {
        for offset in [0.0f64, 3.0] {
            let phase = ((t + offset) % 6.0) / 6.0;
            let alpha = pen.alpha;
            pen.alpha = alpha * (1.0 - phase as f32) * 0.9;
            let (x, y, s) = (10.0 + 10.0 * phase as f32, -24.0 - 22.0 * phase as f32, 1.8 + 1.6 * phase as f32);
            pen.line(&[vec2(x - s, y - s), vec2(x + s, y - s), vec2(x - s, y + s), vec2(x + s, y + s)], 0.8, ZEDS);
            pen.alpha = alpha;
        }
    } else {
        pen.line(&[vec2(10.0, -32.0), vec2(15.0, -32.0), vec2(10.0, -27.0), vec2(15.0, -27.0)], 0.8, ZEDS);
    }
}

/// Sat on the floor at the origin, looking about now and then; with a cup
/// of tea in the morning, steaming.
fn sitting(pen: &mut Pen, t: f64, moving: bool) {
    if moving {
        // A slow look one way, a while ahead, then the other.
        pen.look = ((t * std::f64::consts::TAU / 23.0).sin() * 1.6).clamp(-1.0, 1.0) as f32;
    }
    for side in [-1.0f32, 1.0] {
        pen.limb(vec2(side * 7.0, -7.0), vec2(side * 11.0, -2.5), 6.0, FUR);
        pen.ellipse(vec2(side * 12.5, -2.5), vec2(3.0, 2.2), PAW, 0.0);
    }
    pen.ellipse(vec2(0.0, -17.0), vec2(13.5, 15.0), FUR, 0.0);
    pen.ellipse(vec2(0.0, -15.0), vec2(8.5, 9.5), BELLY, 0.0);
    if pen.extras.tea {
        // Both paws round the cup, steam curling up beside its head.
        let cup = Rect::from_min_size(pos2(-4.5, -19.0), vec2(9.0, 8.0));
        let corners = [cup.left_top(), cup.right_top(), cup.right_bottom() - vec2(1.0, 0.0), cup.left_bottom() + vec2(1.0, 0.0)].map(|p| p.to_vec2());
        let points = corners.iter().map(|&p| pen.at(p)).collect();
        pen.shapes.push(Shape::convex_polygon(points, pen.color(SCARF), Stroke::NONE));
        pen.line(&[vec2(-3.5, -18.2), vec2(3.5, -18.2)], 0.9, FACE);
        for side in [-1.0f32, 1.0] {
            pen.limb(vec2(side * 11.0, -24.0), vec2(side * 5.5, -15.0), 5.5, FUR);
        }
        if moving {
            for offset in [0.0f64, 2.5] {
                let phase = ((t + offset) % 5.0) / 5.0;
                let alpha = pen.alpha;
                pen.alpha = alpha * (1.0 - phase as f32);
                let (x, y) = (14.0 + 2.0 * (phase * 9.0).sin() as f32, -24.0 - 14.0 * phase as f32);
                pen.line(&[vec2(x, y + 3.0), vec2(x + 1.2, y + 1.5), vec2(x, y), vec2(x - 1.2, y - 1.5)], 0.9, STEAM);
                pen.alpha = alpha;
            }
        }
    } else {
        // Paws in its lap.
        for side in [-1.0f32, 1.0] {
            pen.limb(vec2(side * 11.0, -24.0), vec2(side * 6.0, -11.0), 5.5, FUR);
        }
    }
    pen.head(vec2(0.0, -38.0), moving && blinking(t));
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
        pen.ellipse(vec2(-1.5, y), vec2(3.4, 2.6), PAW, 0.0);
        pen.claws(vec2(-4.0, y), vec2(-1.0, 0.0));
    }
}

/// Where it goes in `gap`, and what's its own: the origin it's drawn from,
/// and the box it takes up (for clicks), for the visit at `now`.
fn place(visit: &Visit, gap: Rect, now: f64) -> (Pos2, Rect) {
    let along = |w: f32| gap.left() + w / 2.0 + (gap.width() - w) * visit.along;
    match visit.kind {
        Kind::Hanging => {
            let origin = pos2(along(36.0 * SCALE), gap.top());
            (origin, Rect::from_min_size(origin - vec2(16.0, 0.0) * SCALE, vec2(32.0, 66.0) * SCALE))
        }
        Kind::Climbing => {
            // From partway up, a couple of points a minute; never above the rows.
            let start = gap.top() + 8.0 * SCALE + (gap.height() - 70.0 * SCALE).max(0.0) * visit.along;
            let climbed = ((now - visit.start) as f32 * CLIMB).max(0.0);
            let origin = pos2(gap.right() - 3.0, (start - climbed).max(gap.top() + 8.0 * SCALE));
            (origin, Rect::from_min_size(origin - vec2(32.0, 6.0) * SCALE, vec2(34.0, 64.0) * SCALE))
        }
        Kind::Asleep => {
            let origin = pos2(along(44.0 * SCALE), gap.bottom() - 6.0);
            (origin, Rect::from_min_size(origin - vec2(28.0, 46.0) * SCALE, vec2(52.0, 46.0) * SCALE))
        }
        Kind::Sitting => {
            let origin = pos2(along(36.0 * SCALE), gap.bottom() - 6.0);
            (origin, Rect::from_min_size(origin - vec2(16.0, 54.0) * SCALE, vec2(32.0, 54.0) * SCALE))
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
fn drawing(kind: Kind, origin: Pos2, t: f64, alpha: f32, moving: bool, extras: Extras) -> Vec<Shape> {
    let mut pen = Pen { shapes: Vec::new(), origin, scale: SCALE, turn: 0.0, alpha, extras, look: 0.0 };
    match kind {
        Kind::Hanging => hanging(&mut pen, t, moving),
        Kind::Climbing => climbing(&mut pen, t, moving),
        Kind::Asleep => asleep(&mut pen, t, moving),
        Kind::Sitting => sitting(&mut pen, t, moving),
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
                ui.painter().extend(drawing(visit.kind, origin, now - visit.start, alpha, moving, Extras::at(month, hour)));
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
        let all = Extras { scarf: true, leaf: true, tea: true };
        for kind in [Kind::Hanging, Kind::Climbing, Kind::Asleep, Kind::Sitting, Kind::Peeking] {
            for now in [0.0, 47.0, 120.0, 10_000.0] {
                let (origin, rect) = place(&visit(kind), gap, now);
                assert!(gap.expand(1.0).contains_rect(rect), "{kind:?} at {now}: {rect:?}");
                // Peeking, the rest of it is behind the page (clipped).
                let room = if kind == Kind::Peeking { gap.with_max_x(gap.right() + 40.0) } else { gap };
                for extras in [Extras::default(), all] {
                    for shape in drawing(kind, origin, now, 1.0, true, extras) {
                        let r = shape.visual_bounding_rect();
                        assert!(room.expand(6.0).contains_rect(r), "{kind:?} drawn outside: {r:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn dressed_for_the_season_and_tea_in_the_morning() {
        assert_eq!(Extras::at(1, 15), Extras { scarf: true, ..Extras::default() });
        assert_eq!(Extras::at(10, 8), Extras { leaf: true, tea: true, ..Extras::default() });
        assert_eq!(Extras::at(6, 15), Extras::default());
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
