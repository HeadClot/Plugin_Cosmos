//! The camera that looks at a planet.
//!
//! The renderer's camera never moves. It is at the origin, looks along -Z and
//! has +Y above it. The planet is put and turned in front of it ([`Pose`]), so
//! close to the ground the numbers stay small and the horizon stays level.
//!
//! What moves is a [`Camera`]: the place that is under the eye, the way that
//! is up in the picture, and how high the eye is. From far away it looks
//! straight down, as on a map. On the way to the ground it looks up by itself,
//! until it sees the land as somebody who stands there.

use std::f64::consts::{FRAC_PI_2, PI, TAU};

use cosmos_planet::Ground;
use glam::{DMat3, DQuat, DVec3};

mod flight;
mod hold;
mod ray;
#[cfg(test)]
mod tests;

pub use flight::Flight;
use ray::{first_ground, surface};

/// How high the eye of somebody who stands is.
pub const EYE: f64 = 1.7;

/// The highest the eye goes, in sizes of the planet.
const HIGHEST: f64 = 6.0;
/// More than any planet needs. It keeps the squares of heights finite.
const HIGHEST_M: f64 = 1e12;
/// How far from straight down it looks at eye height.
const STANDING: f64 = 82.0 * PI / 180.0;
/// How far above the horizon it can look.
const ABOVE_HORIZON: f64 = 15.0 * PI / 180.0;
/// Looking up from the map begins below this, or below a share of the radius
/// on small planets.
const LANDING_M: f64 = 30_000.0;
const LANDING_SHARE: f64 = 0.3;
/// How much of the picture a whole planet fills.
const FILLED: f64 = 0.8;
/// Closer in one step of the wheel.
const STEP: f64 = 1.25;

/// The picture's opening.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lens {
    /// From the bottom to the top, in radians.
    pub fov_y: f64,
    /// Width by height.
    pub aspect: f64,
}

impl Lens {
    /// How far the picture reaches to the side and up, one metre in front of
    /// the eye.
    fn reach(self) -> [f64; 2] {
        let sound = |value: f64, low, high, other| {
            if value.is_finite() {
                value.clamp(low, high)
            } else {
                other
            }
        };
        let up = (sound(self.fov_y, 0.01, 3.0, 0.8) * 0.5).tan();
        [up * sound(self.aspect, 0.01, 100.0, 1.0), up]
    }
}

/// Where the planet is in front of the renderer's camera.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub centre: DVec3,
    /// From the planet's frame to the renderer's.
    pub rotation: DQuat,
}

/// Where a planet is seen from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    place: DVec3,
    /// Clockwise from north, in radians: what is up in the picture.
    heading: f64,
    /// What the user adds to the tilt that belongs to the height. -1 looks
    /// straight down, 1 as far up as it goes. A share and no angle, so that it
    /// fits at every height.
    lean: f64,
    height: f64,
}

impl Camera {
    /// The whole planet, a little from the north.
    pub fn whole(ground: &Ground, lens: Lens) -> Self {
        let [side, up] = lens.reach();
        let away = size(ground) / (side.min(up) * FILLED).atan().sin();
        let (sin, cos) = 20f64.to_radians().sin_cos();
        let height = (away - ground.radius()).min(highest(ground));
        Self::seen_from(DVec3::new(0.0, sin, cos), height)
    }

    /// Standing at a place.
    pub fn landed(up: DVec3) -> Self {
        Self::seen_from(up, EYE)
    }

    /// Over a place, with north up.
    pub fn seen_from(up: DVec3, height: f64) -> Self {
        Self {
            place: unit(up).unwrap_or(DVec3::Z),
            heading: 0.0,
            lean: 0.0,
            height: if height.is_nan() {
                EYE
            } else {
                height.clamp(EYE, HIGHEST_M)
            },
        }
    }

    /// The place the eye is above.
    pub fn above(&self) -> DVec3 {
        self.place
    }

    /// Metres from the ground to the eye.
    pub fn height(&self) -> f64 {
        self.height
    }

    pub fn pose(&self, ground: &Ground) -> Pose {
        let [right, up, look] = self.axes(ground);
        let rotation = DQuat::from_mat3(&DMat3::from_cols(right, up, -look).transpose());
        Pose {
            centre: rotation * (self.place * -self.eye(ground)),
            rotation,
        }
    }

    /// The place at a point of the picture, which goes from 0 to 1 from its top
    /// left. `None` for the sky.
    pub fn pick(&self, ground: &Ground, at: [f64; 2], lens: Lens) -> Option<DVec3> {
        self.pick_within(ground, at, lens, f64::INFINITY)
    }

    /// [`Camera::pick`], for ground at most `until` metres from the eye.
    fn pick_within(&self, ground: &Ground, at: [f64; 2], lens: Lens, until: f64) -> Option<DVec3> {
        let way = self.way(ground, at, lens)?;
        let [east, north] = compass(self.place);
        let way = east * way.x + north * way.y + self.place * way.z;
        let eye = self.place * self.eye(ground);
        let far = first_ground(ground, eye, way, until)?;
        unit(eye + way * far)
    }

    /// The point of the picture where a place is, which can be past its edges.
    /// `None` when ground hides it or it is behind the eye.
    pub fn project(&self, ground: &Ground, up: DVec3, lens: Lens) -> Option<[f64; 2]> {
        let up = unit(up)?;
        let eye = self.place * self.eye(ground);
        let patch = ground.near(up, 0.0);
        let to = up * surface(ground, &patch, up) - eye;
        let [right, above, look] = self.axes(ground);
        let deep = to.dot(look);
        if deep <= 0.0 {
            return None;
        }
        // Not up to the place itself, which is ground too.
        let far = to.length();
        if first_ground(ground, eye, to / far, far * 0.998).is_some() {
            return None;
        }
        let [side, high] = lens.reach();
        let at = [
            0.5 + to.dot(right) / (deep * side) * 0.5,
            0.5 - to.dot(above) / (deep * high) * 0.5,
        ];
        at.iter().all(|v| v.is_finite()).then_some(at)
    }

    /// Looks around, in radians: to the right, and down. Where the whole planet
    /// stays in the middle, there is no down.
    pub fn turn(&mut self, ground: &Ground, by: [f64; 2]) {
        let [right, down] = by.map(|by| if by.is_finite() { by } else { 0.0 });
        self.heading = wrapped(self.heading + right);
        let down = down * (1.0 - self.far(ground));
        // The angles as they are on a large planet. A small one has its horizon
        // lower, where this turns a little slower.
        let (own, most) = (own_tilt(self.height, LANDING_M), FRAC_PI_2 + ABOVE_HORIZON);
        let tilt = (leaned(own, most, self.lean) - down).clamp(0.0, most);
        self.lean = if tilt >= own {
            (tilt - own) / (most - own)
        } else {
            tilt / own - 1.0
        };
    }

    /// How far from straight down it looks.
    fn tilt(&self, ground: &Ground) -> f64 {
        let radius = ground.radius();
        let near = radius * LANDING_SHARE;
        let horizon = (radius / (radius + self.height)).asin();
        let most = horizon + ABOVE_HORIZON;
        let own = own_tilt(self.height, near.min(LANDING_M)).min(most);
        leaned(own, most, self.lean * (1.0 - self.far(ground)))
    }

    /// 1 where the planet stays in the middle, however it was looked at from
    /// close.
    fn far(&self, ground: &Ground) -> f64 {
        let near = ground.radius() * LANDING_SHARE;
        ease((self.height / near).ln() / 10f64.ln())
    }

    /// Right and up in the picture, and the way it looks, in the planet's frame.
    fn axes(&self, ground: &Ground) -> [DVec3; 3] {
        let [east, north] = compass(self.place);
        self.local_axes(ground)
            .map(|v| east * v.x + north * v.y + self.place * v.z)
    }

    /// The same as east, north and up of the place, where they do not depend on
    /// which place it is.
    fn local_axes(&self, ground: &Ground) -> [DVec3; 3] {
        let (east, north) = self.heading.sin_cos();
        let (level, down) = self.tilt(ground).sin_cos();
        let ahead = DVec3::new(east, north, 0.0);
        [
            DVec3::new(north, -east, 0.0),
            ahead * down + DVec3::Z * level,
            ahead * level - DVec3::Z * down,
        ]
    }

    /// The way from the eye through a point of the picture, as east, north and
    /// up of the place.
    fn way(&self, ground: &Ground, at: [f64; 2], lens: Lens) -> Option<DVec3> {
        if !at.iter().all(|v| v.is_finite()) {
            return None;
        }
        let [x, y] = at.map(|v| v.clamp(-1e6, 1e6) * 2.0 - 1.0);
        let [side, high] = lens.reach();
        let [right, up, look] = self.local_axes(ground);
        unit(look + right * (x * side) - up * (y * high))
    }

    /// The eye's distance from the planet's middle.
    ///
    /// That is `height` above the ground, or more next to a steep slope: half
    /// of it stays free around the eye, so that no hill cuts through the
    /// picture.
    fn eye(&self, ground: &Ground) -> f64 {
        let around = (self.height * 0.6 / ground.radius()).min(1.0);
        let patch = ground.near(self.place, around);
        let own = surface(ground, &patch, self.place);
        let mut eye = own + self.height;
        let free = self.height * 0.5;
        if own + free < size(ground) {
            let [east, north] = compass(self.place);
            for n in 0..6 {
                let (sin, cos) = (f64::from(n) * TAU / 6.0).sin_cos();
                let up = (self.place + (east * sin + north * cos) * around).normalize();
                eye = eye.max(surface(ground, &patch, up) + free);
            }
        }
        eye
    }
}

/// From the middle to the highest ground there can be.
fn size(ground: &Ground) -> f64 {
    ground.radius() + ground.range()[1].max(0.0)
}

fn highest(ground: &Ground) -> f64 {
    (size(ground) * HIGHEST).clamp(EYE, HIGHEST_M)
}

/// The tilt that belongs to a height: straight down from `landing` and above.
/// It goes by how often the height halves, as the wheel does.
fn own_tilt(height: f64, landing: f64) -> f64 {
    let landing = landing.max(EYE * 2.0);
    STANDING * (1.0 - ease((height / EYE).ln() / (landing / EYE).ln()))
}

fn leaned(own: f64, most: f64, lean: f64) -> f64 {
    own + lean * if lean > 0.0 { most - own } else { own }
}

/// 0 to 1, without a jerk at either end.
fn ease(at: f64) -> f64 {
    0.5 - 0.5 * (at.clamp(0.0, 1.0) * PI).cos()
}

/// East and north at a place. At the poles, where every way is south, they are
/// those of the meridian through +Z.
fn compass(place: DVec3) -> [DVec3; 2] {
    let east = DVec3::new(place.z, 0.0, -place.x);
    let east = east.try_normalize().unwrap_or(DVec3::X);
    [east, place.cross(east)]
}

/// The same angle between half a turn left and right.
fn wrapped(angle: f64) -> f64 {
    let turned = (angle + PI).rem_euclid(TAU) - PI;
    if turned.is_finite() { turned } else { 0.0 }
}

/// `None` for what has no direction. Its largest part goes first, so that very
/// large and very small ones have one.
fn unit(v: DVec3) -> Option<DVec3> {
    (v / v.abs().max_element())
        .try_normalize()
        .filter(|v| v.is_finite())
}
