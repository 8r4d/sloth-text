//! A little sloth who visits now and then while a project's open: hanging
//! under the last row of the binder or the inspector, sitting at the
//! bottom of one (with tea in the morning), climbing the divider beside the
//! binder or peeking round it, or asleep at the bottom of the binder at
//! night. Rare
//! and slow, and only ever in the empty space below what's listed. This
//! decides when it comes and what it does; visits_ui.rs finds the room and
//! draws it.

/// What it's doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Claws hooked under the last row, swaying a little.
    Hanging,
    /// Up the divider between the binder and the page, very slowly.
    Climbing,
    /// Curled up at the bottom of the binder (at night).
    Asleep,
    /// Sat at the bottom of the binder or the inspector, looking about
    /// (with a cup of tea in the morning).
    Sitting,
    /// Round the edge of the page into the binder, now and then ducking back.
    Peeking,
}

/// Where.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spot {
    Binder,
    Inspector,
}

/// Which places have room for it this frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Room {
    /// Below the binder's rows: tall enough to hang in.
    pub binder_hang: bool,
    /// Below the binder's rows: tall enough to climb (and to sleep in).
    pub binder_climb: bool,
    pub inspector_hang: bool,
}

impl Room {
    pub fn fits(&self, kind: Kind, spot: Spot) -> bool {
        match (kind, spot) {
            (Kind::Hanging, Spot::Binder) => self.binder_hang,
            (Kind::Hanging | Kind::Sitting, Spot::Inspector) => self.inspector_hang,
            (Kind::Sitting | Kind::Peeking, Spot::Binder) => self.binder_hang,
            (Kind::Climbing | Kind::Asleep, Spot::Binder) => self.binder_climb,
            _ => false,
        }
    }
}

/// One visit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Visit {
    pub kind: Kind,
    pub spot: Spot,
    /// When it came, and when it'll go (seconds, the app's clock).
    pub start: f64,
    pub end: f64,
    /// Across the room, 0 to 1: where along the row it hangs or sleeps.
    pub along: f32,
    /// When it began to go, if it has (its time was up, or it was clicked).
    pub leaving: Option<f64>,
}

impl Visit {
    /// How there it is, 0 to 1: fading in as it comes, out as it goes.
    pub fn opacity(&self, now: f64, fade: f64) -> f32 {
        let fade = fade.max(1e-3);
        let coming = ((now - self.start) / fade).clamp(0.0, 1.0);
        let going = self.leaving.map_or(1.0, |at| (1.0 - (now - at) / fade).clamp(0.0, 1.0));
        coming.min(going) as f32
    }

    pub fn gone(&self, now: f64, fade: f64) -> bool {
        self.leaving.is_some_and(|at| now - at >= fade)
    }
}

/// The first visit comes this long (seconds) after a project opens.
const FIRST: (f64, f64) = (20.0 * 60.0, 40.0 * 60.0);
/// Then this long between visits…
const BETWEEN: (f64, f64) = (45.0 * 60.0, 90.0 * 60.0);
/// …and after the second, longer still: once or twice a session, mostly.
const LATER: (f64, f64) = (2.0 * 3600.0, 3.0 * 3600.0);
/// How long it stays.
const STAY: (f64, f64) = (3.0 * 60.0, 5.0 * 60.0);
/// Due but with no room (or Writer busy): look again this much later.
const RETRY: f64 = 5.0 * 60.0;
/// Fading in and out, in seconds.
pub const FADE: f64 = 3.0;

/// Night, when it sleeps instead.
pub fn is_night(hour: u32) -> bool {
    !(6..22).contains(&hour)
}

/// When it comes and what it does.
#[derive(Debug)]
pub struct Visits {
    next: Option<f64>,
    pub visit: Option<Visit>,
    came: u32,
    seed: u64,
}

impl Default for Visits {
    fn default() -> Self {
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64);
        Self::new(nanos)
    }
}

impl Visits {
    pub fn new(seed: u64) -> Self {
        // Mixed (splitmix64), so close seeds start far apart.
        let mut z = seed.wrapping_add(0x9e37_79b9_7f4a_7c15);
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        Self { next: None, visit: None, came: 0, seed: (z ^ (z >> 31)) | 1 }
    }

    /// 0 to 1, a little differently each time (xorshift).
    fn random(&mut self) -> f64 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        (self.seed >> 11) as f64 / (1u64 << 53) as f64
    }

    fn between(&mut self, (low, high): (f64, f64)) -> f64 {
        low + (high - low) * self.random()
    }

    /// A project's opened (or closed): the next visit is a while off.
    pub fn reset(&mut self, now: f64) {
        self.visit = None;
        self.came = 0;
        self.next = Some(now + self.between(FIRST));
    }

    /// Come in a moment (Settings' Show Me).
    pub fn summon(&mut self, now: f64) {
        self.visit = None;
        self.next = Some(now + 1.0);
    }

    /// When it'll next need a look (to come, or to go), if ever.
    pub fn next_change(&self) -> Option<f64> {
        match &self.visit {
            Some(v) => Some(v.leaving.map_or(v.end, |at| at + FADE)),
            None => self.next,
        }
    }

    /// Clicked: off it goes.
    pub fn leave(&mut self, now: f64) {
        if let Some(v) = &mut self.visit
            && v.leaving.is_none()
        {
            v.leaving = Some(now);
        }
    }

    /// Each frame. `quiet`: it shouldn't be here now (it's off, Writer's
    /// behind another app, Focus mode, a sprint). `room`: where it would
    /// fit. `hour`: the local hour, for sleeping at night.
    pub fn tick(&mut self, now: f64, quiet: bool, room: Room, hour: u32) -> Option<Visit> {
        if self.next.is_none() && self.visit.is_none() {
            self.reset(now);
        }
        if let Some(v) = self.visit {
            // Its time's up, or its place went (a folder opened, the panel
            // closed), or Writer's busy: it goes.
            if v.leaving.is_none() && (now >= v.end || quiet || !room.fits(v.kind, v.spot)) {
                self.leave(now);
            }
            if self.visit.is_some_and(|v| v.gone(now, FADE)) {
                self.visit = None;
                self.came += 1;
                let wait = if self.came >= 2 { LATER } else { BETWEEN };
                self.next = Some(now + self.between(wait));
            }
            return self.visit;
        }
        let due = self.next.is_some_and(|at| now >= at);
        if !due {
            return None;
        }
        if quiet {
            self.next = Some(now + RETRY);
            return None;
        }
        let choices: Vec<(Kind, Spot)> = if is_night(hour) {
            vec![(Kind::Asleep, Spot::Binder)]
        } else {
            vec![
                (Kind::Hanging, Spot::Binder),
                (Kind::Hanging, Spot::Inspector),
                (Kind::Climbing, Spot::Binder),
                (Kind::Sitting, Spot::Binder),
                (Kind::Sitting, Spot::Inspector),
                (Kind::Peeking, Spot::Binder),
            ]
        };
        let fitting: Vec<(Kind, Spot)> = choices.into_iter().filter(|&(k, s)| room.fits(k, s)).collect();
        if fitting.is_empty() {
            self.next = Some(now + RETRY);
            return None;
        }
        let (kind, spot) = fitting[((self.random() * fitting.len() as f64) as usize).min(fitting.len() - 1)];
        let stay = self.between(STAY);
        let along = (0.25 + 0.5 * self.random()) as f32;
        self.next = None;
        self.visit = Some(Visit { kind, spot, start: now, end: now + stay, along, leaving: None });
        self.visit
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: Room = Room { binder_hang: true, binder_climb: true, inspector_hang: true };
    const NOON: u32 = 12;

    fn arrived(v: &mut Visits, from: f64, room: Room, hour: u32) -> (f64, Visit) {
        let mut now = from;
        loop {
            if let Some(visit) = v.tick(now, false, room, hour) {
                return (now, visit);
            }
            now += 30.0;
            assert!(now < from + 6.0 * 3600.0, "it never came");
        }
    }

    #[test]
    fn it_takes_a_while_to_come_then_stays_a_few_minutes_and_goes() {
        let mut v = Visits::new(7);
        let (came, visit) = arrived(&mut v, 0.0, ALL, NOON);
        assert!((FIRST.0..=FIRST.1 + 30.0).contains(&came), "came at {came}");
        let stay = visit.end - visit.start;
        assert!((STAY.0..=STAY.1).contains(&stay));
        assert_eq!(visit.opacity(came, FADE), 0.0);
        assert_eq!(visit.opacity(came + FADE, FADE), 1.0);
        // Still there near the end, fading after it, then gone.
        assert!(v.tick(visit.end - 1.0, false, ALL, NOON).is_some_and(|v| v.leaving.is_none()));
        assert!(v.tick(visit.end, false, ALL, NOON).is_some_and(|v| v.leaving.is_some()));
        assert!(v.tick(visit.end + FADE, false, ALL, NOON).is_none());
        // The next is well off.
        assert!(v.next_change().unwrap() >= visit.end + FADE + BETWEEN.0);
    }

    #[test]
    fn after_two_visits_it_comes_less_often() {
        let mut v = Visits::new(3);
        let mut now = 0.0;
        for _ in 0..2 {
            let (_, visit) = arrived(&mut v, now, ALL, NOON);
            now = visit.end + FADE;
            v.tick(visit.end, false, ALL, NOON);
            v.tick(now, false, ALL, NOON);
        }
        assert!(v.next_change().unwrap() >= now + LATER.0);
    }

    #[test]
    fn clicked_it_goes_and_busy_it_waits() {
        let mut v = Visits::new(11);
        v.summon(0.0);
        // Writer's busy when it's due: it waits.
        assert!(v.tick(2.0, true, ALL, NOON).is_none());
        assert_eq!(v.next_change(), Some(2.0 + RETRY));
        v.summon(10.0);
        let visit = v.tick(12.0, false, ALL, NOON).expect("summoned");
        v.leave(20.0);
        assert!(v.tick(20.0 + FADE / 2.0, false, ALL, NOON).is_some_and(|v| v.opacity(20.0 + FADE / 2.0, FADE) < 1.0));
        assert!(v.tick(20.0 + FADE, false, ALL, NOON).is_none());
        assert!(visit.end > 20.0, "went before its time");
    }

    #[test]
    fn only_where_theres_room_and_asleep_at_night() {
        let none = Room::default();
        let mut v = Visits::new(5);
        v.summon(0.0);
        assert!(v.tick(2.0, false, none, NOON).is_none(), "no room, no visit");
        let only_inspector = Room { inspector_hang: true, ..Room::default() };
        for seed in 1..20 {
            let mut v = Visits::new(seed);
            v.summon(0.0);
            let (kind, spot) = v.tick(2.0, false, only_inspector, NOON).map(|v| (v.kind, v.spot)).unwrap();
            assert!(spot == Spot::Inspector && matches!(kind, Kind::Hanging | Kind::Sitting), "{kind:?} {spot:?}");
            let mut v = Visits::new(seed);
            v.summon(0.0);
            assert_eq!(v.tick(2.0, false, ALL, 23).map(|v| v.kind), Some(Kind::Asleep));
        }
        // Its place goes: so does it.
        let mut v = Visits::new(2);
        v.summon(0.0);
        let visit = v.tick(2.0, false, only_inspector, NOON).unwrap();
        assert!(v.tick(3.0, false, none, NOON).is_some_and(|v| v.leaving == Some(3.0)));
        assert_eq!(visit.spot, Spot::Inspector);
    }

    #[test]
    fn every_kind_turns_up() {
        let mut seen = std::collections::HashSet::new();
        for seed in 1..200 {
            let mut v = Visits::new(seed);
            v.summon(0.0);
            if let Some(visit) = v.tick(2.0, false, ALL, NOON) {
                seen.insert(format!("{:?} {:?}", visit.kind, visit.spot));
            }
        }
        assert_eq!(seen.len(), 6, "{seen:?}");
    }
}
