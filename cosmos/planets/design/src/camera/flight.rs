//! The way from one view to another.

use std::f64::consts::{PI, SQRT_2};

use cosmos_planet::Ground;
use glam::DVec3;

use super::ray::surface;
use super::{Camera, EYE, compass, ease, highest, wrapped};

/// Pieces of the way whose ground is known.
const PIECES: usize = 64;
/// How much a flight goes up rather than along: the way that looks shortest to
/// people, after van Wijk and Nuij, "Smooth and efficient zooming and panning".
const RISE: f64 = SQRT_2;

/// From one camera to another: it rises, crosses and comes down, as far as the
/// way asks for.
#[derive(Clone, Debug)]
pub struct Flight {
    from: Camera,
    to: Camera,
    pub(super) seconds: f64,
    /// The way at the start, along the great circle, and its length as an angle.
    ahead: DVec3,
    angle: f64,
    /// Its length in metres.
    metres: f64,
    /// The length of the flight as it looks, and where on the curve it starts.
    looks: f64,
    start: f64,
    /// The heading by the way it flies, at the start, and what it gains. So the
    /// picture does not spin when the way crosses a pole.
    heading: f64,
    turns: f64,
    /// The ground on the way, in metres from the middle.
    levels: [f64; PIECES + 1],
    highest: f64,
}

impl Flight {
    pub fn new(ground: &Ground, from: Camera, to: Camera) -> Self {
        let (a, b) = (from.place, to.place);
        let cross = a.cross(b);
        let angle = cross.length().atan2(a.dot(b));
        let [_, north] = compass(a);
        // Between opposite places, and from a place to itself, any way will do.
        let axis = cross.try_normalize().filter(|_| cross.length() > 1e-12);
        let ahead = axis.map_or(north, |axis| axis.cross(a).normalize());

        let [low, high] = [from.height, to.height];
        // A way nobody sees is none: it would only divide by almost nothing.
        let metres = Some(angle * ground.radius()).filter(|way| *way > low.min(high) * 1e-6);
        let metres = metres.unwrap_or(0.0);
        let rise = RISE * RISE;
        let (looks, start) = if metres > 0.0 {
            let [square, up] = [high * high - low * low, rise * metres];
            let curve = |end: f64, by: f64| -((square + by * up * up) / (2.0 * end * up)).asinh();
            let start = curve(low, 1.0);
            ((curve(high, -1.0) - start) / RISE, start)
        } else {
            ((high / low).ln().abs() / RISE, 0.0)
        };

        let mut flight = Self {
            from,
            to,
            seconds: (0.5 + 0.12 * looks).clamp(0.6, 1.8),
            ahead,
            angle,
            metres,
            looks,
            start,
            heading: 0.0,
            turns: 0.0,
            levels: [0.0; PIECES + 1],
            highest: highest(ground),
        };
        flight.heading = from.heading - flight.course(0.0);
        flight.turns = wrapped(to.heading - flight.course(1.0) - flight.heading);
        let all = ground.near(DVec3::ZERO, 2.0);
        flight.levels = std::array::from_fn(|piece| {
            let along = ease(piece as f64 / PIECES as f64);
            surface(ground, &all, flight.place(along))
        });
        flight
    }

    /// The camera after some seconds, and whether it is there.
    pub fn at(&self, seconds: f64) -> (Camera, bool) {
        if seconds <= 0.0 {
            return (self.from, false);
        }
        let time = seconds / self.seconds;
        // Not a number is there too, so that no flight lasts for ever.
        if time.is_nan() || time >= 1.0 {
            return (self.to, true);
        }
        let part = ease(time);
        let gone = part * self.looks * RISE;
        let low = self.from.height;
        let (along, height) = if self.metres > 0.0 {
            let now = self.start + gone;
            let wide = low * self.start.cosh();
            let metres = (wide * now.tanh() - low * self.start.sinh()) / (RISE * RISE);
            ((metres / self.metres).clamp(0.0, 1.0), wide / now.cosh())
        } else {
            (part, low * (self.to.height / low).powf(part))
        };

        // The eye goes in a curve of its own and not up and down with every
        // hill, as long as that keeps it well above them.
        let [first, .., last] = self.levels;
        let free = first + (last - first) * along + height - self.level(along);
        let camera = Camera {
            place: self.place(along),
            heading: wrapped(self.course(along) + self.heading + self.turns * part),
            lean: self.from.lean + (self.to.lean - self.from.lean) * part,
            height: free.max(height * 0.3).min(self.highest).max(EYE),
        };
        (camera, false)
    }

    fn place(&self, along: f64) -> DVec3 {
        let (sin, cos) = (self.angle * along).sin_cos();
        (self.from.place * cos + self.ahead * sin).normalize()
    }

    /// The way it flies there, clockwise from north.
    fn course(&self, along: f64) -> f64 {
        let (sin, cos) = (self.angle * along).sin_cos();
        let ahead = self.ahead * cos - self.from.place * sin;
        let [east, north] = compass(self.place(along));
        ahead.dot(east).atan2(ahead.dot(north))
    }

    /// The ground there, from the pieces, which are shorter close to both ends.
    fn level(&self, along: f64) -> f64 {
        let at = (1.0 - 2.0 * along).acos() / PI * PIECES as f64;
        let piece = (at as usize).min(PIECES - 1);
        let [a, b] = [self.levels[piece], self.levels[piece + 1]];
        a + (b - a) * (at - piece as f64)
    }
}
