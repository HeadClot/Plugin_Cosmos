//! Looking at a system that moves while nobody plays it: the time bar of the map, and
//! the bodies in a level that is edited. None of it is ever saved.
//!
//! The clock of a game is [`crate::clock`]. This one belongs to one person who looks.

use crate::constants::DAYS_PER_YEAR;
use crate::BodyId;
use glam::{DQuat, DVec3};

/// The farthest the time may be moved, either way. Later than that, small errors in
/// the orbit times would show.
pub const MOST_DAYS: f64 = 10_000.0 * DAYS_PER_YEAR;
/// The longest step in seconds: when nobody looked for a while, time goes on from
/// where it was.
const LONGEST_STEP: f64 = 0.25;
/// How fast time goes at first, in days a second.
const USUAL_SPEED: f64 = 10.0;

/// Time that somebody lets run to see what moves.
#[derive(Clone, Debug, PartialEq)]
pub struct ViewClock {
    days: f64,
    /// Seconds that somebody watched, for what turns by the second.
    seconds: f64,
    /// Which way it runs: 1, -1 for back in time, or 0 for not at all.
    way: i8,
    /// Days that go by in a second.
    speed: f64,
    held: bool,
    /// Levels show this time, and not time zero.
    in_levels: bool,
    /// When somebody last looked, in seconds.
    seen: Option<f64>,
}

impl Default for ViewClock {
    fn default() -> Self {
        Self {
            days: 0.0,
            seconds: 0.0,
            way: 0,
            speed: USUAL_SPEED,
            held: false,
            in_levels: false,
            seen: None,
        }
    }
}

impl ViewClock {
    pub fn days(&self) -> f64 {
        self.days
    }

    pub fn seconds(&self) -> f64 {
        self.seconds
    }

    pub fn way(&self) -> i8 {
        self.way
    }

    pub fn speed(&self) -> f64 {
        self.speed
    }

    pub fn set_speed(&mut self, days_a_second: f64) {
        if days_a_second.is_finite() {
            self.speed = days_a_second;
        }
    }

    /// Whether levels show the bodies at this time: from the first *Play* until
    /// [`Self::go_back`].
    pub fn is_in_levels(&self) -> bool {
        self.in_levels
    }

    /// Stands still while a body is held, so that it does not run away from the
    /// pointer.
    pub fn hold(&mut self, held: bool) {
        self.held = held;
    }

    pub fn runs(&self) -> bool {
        self.way != 0 && !self.held
    }

    /// Lets time run on, back, or not at all.
    pub fn play(&mut self, way: i8) {
        self.way = way.signum();
        self.in_levels |= way != 0;
    }

    /// Goes to a day. What is not a number changes nothing.
    pub fn go_to(&mut self, days: f64) {
        if days.is_finite() {
            self.days = days.clamp(-MOST_DAYS, MOST_DAYS);
        }
    }

    /// Stops at time zero, and gives the levels back their own places.
    pub fn go_back(&mut self) {
        self.days = 0.0;
        self.leave_levels();
    }

    /// Stops. Levels show their own places again; the map stays at its day.
    pub fn leave_levels(&mut self) {
        self.way = 0;
        self.seconds = 0.0;
        self.in_levels = false;
    }

    /// Somebody looks at `now`, in seconds of any clock that only goes on. However
    /// many look, a second is a second. `true` while time runs.
    pub fn look(&mut self, now: f64) -> bool {
        let last = self.seen.replace(now).unwrap_or(now);
        self.step((now - last).clamp(0.0, LONGEST_STEP))
    }

    /// Goes on by `seconds`. `true` while time runs.
    pub fn step(&mut self, seconds: f64) -> bool {
        if !self.runs() {
            return false;
        }
        let seconds = seconds * f64::from(self.way);
        self.seconds += seconds;
        self.go_to(self.days + seconds * self.speed);
        if self.days.abs() >= MOST_DAYS {
            self.way = 0;
        }
        self.runs()
    }
}

/// A camera this near rides with a body, in radii from its middle.
pub const RIDE_WITHIN: f64 = 3.0;
/// It goes a little farther before it stays behind, so that it does not flicker.
const SLACK: f64 = 1.1;
/// A ride that was asked for from farther away never reaches beyond this.
const FARTHEST_RIDE: f64 = 6.0;

/// Where something is and how it is turned.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub at: DVec3,
    pub turn: DQuat,
}

impl Pose {
    pub const NONE: Self = Self {
        at: DVec3::ZERO,
        turn: DQuat::IDENTITY,
    };

    /// `inner`, which is seen from here, seen from outside.
    pub fn around(&self, inner: &Self) -> Self {
        Self {
            at: self.at + self.turn * inner.at,
            turn: self.turn * inner.turn,
        }
    }

    /// The move that brings something from `from` to here.
    pub fn since(&self, from: &Self) -> Self {
        let turn = self.turn * from.turn.inverse();
        Self {
            at: self.at - turn * from.at,
            turn,
        }
    }
}

/// A body as it is shown now.
#[derive(Clone, Debug)]
pub struct Shown {
    pub id: BodyId,
    pub pose: Pose,
    /// Metres.
    pub radius_m: f64,
}

/// A camera that rides with a body.
///
/// The camera is not moved: the body stays where it is shown, and everything else
/// goes round it. So the ground stands as still as in a level without time, however
/// fast the body is and however long a frame takes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ride {
    on: Option<On>,
    /// How everything is moved from its true place. It stays when the ride ends, so
    /// that nothing jumps.
    moved: Option<Pose>,
}

#[derive(Clone, Debug, PartialEq)]
struct On {
    id: BodyId,
    /// Where the body was shown when the ride began.
    held: Pose,
    /// In radii. Farther away the ride ends.
    within: f64,
    /// Until when the camera is on its way there.
    arriving_until: Option<f64>,
}

impl Ride {
    /// The body that stays where it is shown, and where that is.
    pub fn on(&self) -> Option<(&BodyId, &Pose)> {
        self.on.as_ref().map(|on| (&on.id, &on.held))
    }

    /// Rides with `body` from now on, before the camera is there. It has until `until`,
    /// in the seconds of [`Self::follow`].
    pub fn wait_at(&mut self, body: &Shown, until: f64) {
        self.on = Some(On {
            id: body.id.clone(),
            held: body.pose,
            within: SLACK * RIDE_WITHIN,
            arriving_until: Some(until),
        });
    }

    /// The camera is at `eye`: looks whether it rides with one of `bodies`.
    pub fn follow(&mut self, eye: DVec3, bodies: &[Shown], now: f64) {
        let radii = |body: &Shown| body.pose.at.distance(eye) / body.radius_m;
        // By the way to the ground: a planet close to its star is within a few radii of
        // that too.
        let gap = |body: &Shown| (body.pose.at.distance(eye) - body.radius_m).max(0.0);
        if let Some(on) = &mut self.on {
            let there = bodies.iter().find(|body| body.id == on.id).map(radii);
            if let Some(until) = on.arriving_until {
                if now < until && there.is_some() {
                    return;
                }
                on.arriving_until = None;
                let far = there.unwrap_or_default() * SLACK;
                on.within = far.clamp(SLACK * RIDE_WITHIN, FARTHEST_RIDE);
            }
            if there.is_none_or(|there| !(there <= on.within)) {
                self.on = None;
            }
        }
        let now_at = self.on.as_ref().map(|on| on.id.clone());
        let own = bodies.iter().find(|body| Some(&body.id) == now_at.as_ref());
        let nearest = bodies
            .iter()
            .filter(|body| body.radius_m > 0.0 && radii(body) < RIDE_WITHIN)
            .min_by(|a, b| gap(a).total_cmp(&gap(b)));
        let Some(nearest) = nearest else {
            return;
        };
        // From a planet to its moon only when that is clearly nearer.
        if own.is_none_or(|own| gap(nearest) * SLACK < gap(own)) {
            self.on = Some(On {
                id: nearest.id.clone(),
                held: nearest.pose,
                within: SLACK * RIDE_WITHIN,
                arriving_until: None,
            });
        }
    }

    /// How everything has to be moved at a time when the bodies are truly at `place`.
    /// `None` while everything is at its true place.
    pub fn moves(&mut self, place: impl FnOnce(&BodyId) -> Option<Pose>) -> Option<Pose> {
        if let Some(on) = &self.on {
            match place(&on.id) {
                // From where the ride began, never from the last frame.
                Some(place) => self.moved = Some(on.held.since(&place)),
                None => self.on = None,
            }
        }
        self.moved
    }
}
