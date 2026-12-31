//! Moving the planet by the pointer: the place under it stays under it.

use std::f64::consts::{FRAC_PI_2, PI};

use cosmos_planet::Ground;
use glam::DVec3;

use super::ray::{onto, surface};
use super::{Camera, EYE, Lens, STEP, compass, highest, unit, wrapped};

/// Ground farther away than this, in heights of the eye, cannot be held: close
/// to the horizon a pixel is kilometres.
const HOLDS: f64 = 50.0;
/// The most latitude and longitude change for a move of the pointer. Next to a
/// pole it would be any number of turns.
const SPIN: f64 = 2.5;
/// How close to a pole the eye goes from far away. From low it goes closer.
const POLE: f64 = 5.0 * PI / 180.0;

impl Camera {
    /// Moves so that the place at `from` comes to `to`, two points of the
    /// picture. Where there is no ground to hold it moves about as far. North
    /// stays where it is in the picture.
    pub fn drag(&mut self, ground: &Ground, from: [f64; 2], to: [f64; 2], lens: Lens) {
        let ways = [from, to].map(|at| self.way(ground, at, lens));
        let [Some(before), Some(after)] = ways else {
            return;
        };
        let moved = before.distance(after);
        if moved == 0.0 {
            return;
        }
        let held = self.held(ground, from, lens);
        if held.is_none_or(|held| !self.put(ground, held, after, moved)) {
            self.pan(ground, before - after);
        }
    }

    /// Goes closer by `steps` of the wheel, or away if they are negative. The
    /// place at `at` stays there as long as it can.
    pub fn zoom(&mut self, ground: &Ground, steps: f64, at: [f64; 2], lens: Lens) {
        if steps.is_nan() {
            return;
        }
        let held = self.held(ground, at, lens);
        let before = self.height;
        self.height = (before * STEP.powf(-steps)).clamp(EYE, highest(ground));
        let (Some(held), Some(way)) = (held, self.way(ground, at, lens)) else {
            return;
        };
        let closer = self.height / before;
        if closer == 1.0 {
            return;
        }
        if !self.put(ground, held, way, closer.ln().abs()) && closer < 1.0 {
            // The pointer is on the sky now. The place still comes closer as
            // everything does.
            let to = unit(held).unwrap_or(self.place);
            let [lat, lon] = angles(self.place);
            if let Some(place) = unit(self.place.lerp(to, 1.0 - closer)) {
                let [lat_to, lon_to] = angles(place);
                self.go(ground, [lat_to - lat, wrapped(lon_to - lon)]);
            }
        }
    }

    /// The ground at a point of the picture, if it is close enough to hold.
    pub(super) fn held(&self, ground: &Ground, at: [f64; 2], lens: Lens) -> Option<DVec3> {
        let up = self.pick_within(ground, at, lens, self.height * HOLDS)?;
        let patch = ground.near(up, 0.0);
        Some(up * surface(ground, &patch, up))
    }

    /// Moves so that `held` is seen along `way`, which is east, north and up of
    /// the place. `false`, and nothing moved, when no place does that.
    ///
    /// The eye goes up and down with the ground under it, so its level is
    /// looked for: the one that is right for the place that follows from it.
    fn put(&mut self, ground: &Ground, held: DVec3, way: DVec3, moved: f64) -> bool {
        let radius = held.length();
        let up = held / radius;
        let start = angles(self.place);
        let at = |eye: f64| {
            let eye = DVec3::Z * eye;
            let far = onto(eye, way, radius).filter(|far| *far <= self.height * HOLDS)?;
            Some((eye + way * far) / radius)
        };
        let try_level = |eye: f64| {
            let by = self.under(ground, at(eye)?, up);
            let place = place_at([start[0] + by[0], start[1] + by[1]]);
            Some((by, Self { place, ..*self }.eye(ground) - eye))
        };

        let level = self.eye(ground);
        let good = self.height * 1e-8;
        // Levels too low and too high, with how much is missing.
        let mut ends: [Option<(f64, f64)>; 2] = [None; 2];
        let mut last: Option<(f64, f64)> = None;
        let mut eye = level;
        let mut found = None;
        for _ in 0..40 {
            let Some((by, missing)) = try_level(eye) else {
                break;
            };
            if missing.abs() <= good {
                found = Some(by);
                break;
            }
            let side = usize::from(missing < 0.0);
            let again = last.is_some_and(|(_, m)| (m < 0.0) == (missing < 0.0));
            ends[side] = Some((eye, missing));
            if again && let Some((_, other)) = &mut ends[1 - side] {
                *other *= 0.5;
            }
            let next = match (ends, last) {
                ([Some((low, a)), Some((high, b))], _) => low + (high - low) * a / (a - b),
                // The line through the last two, if it does not run off.
                (_, Some((before, was))) => {
                    let by = missing * (eye - before) / (was - missing);
                    if (0.0..8.0).contains(&(by / missing)) {
                        eye + by
                    } else {
                        eye + missing * 2.0
                    }
                }
                _ => eye + missing,
            };
            last = Some((eye, missing));
            eye = next;
        }
        let (Some(by), Some(now)) = (found, at(level)) else {
            return false;
        };

        let [east, north] = compass(self.place);
        let now = east * now.x + north * now.y + self.place * now.z;
        let most = SPIN * moved.max(now.distance(up));
        let part = (most / by[0].abs().max(by[1].abs())).min(1.0);
        self.go(ground, by.map(|by| by * part));
        true
    }

    /// The change of latitude and longitude that brings `up` to where `seen` is
    /// now, given as east, north and up of the place.
    ///
    /// Turning about the axis changes no latitude, so that of `up` alone gives
    /// the place's. There are two such places, and the closer one is meant.
    fn under(&self, ground: &Ground, seen: DVec3, up: DVec3) -> [f64; 2] {
        let [lat, lon] = angles(self.place);
        let most = self.most_north(ground);
        let lean = seen.y.atan2(seen.z);
        let rise = (up.y / seen.y.hypot(seen.z).max(1e-300)).clamp(-1.0, 1.0);
        let rise = rise.asin();
        let up_lon = angles(up)[1];
        let both = [rise - lean, PI - rise - lean].map(|to| {
            let to = wrapped(to);
            let kept = to.clamp(-most, most);
            let (sin, cos) = kept.sin_cos();
            let side = seen.x.atan2(seen.z * cos - seen.y * sin);
            let by = [kept - lat, wrapped(up_lon - side - lon)];
            (by, by[0].abs() + by[1].abs() * cos + (to - kept).abs())
        });
        let [(one, a), (other, b)] = both;
        if a <= b { one } else { other }
    }

    /// Moves about as far as the pointer went, for a look that meets no ground:
    /// what it holds is as far away as the horizon.
    fn pan(&mut self, ground: &Ground, by: DVec3) {
        let eye = self.eye(ground);
        let horizon = (self.height * (2.0 * eye - self.height)).max(0.0).sqrt();
        let by = by * (horizon.min(self.height * HOLDS) / ground.radius());
        let round = angles(self.place)[0]
            .cos()
            .max((least_polar(self, ground) * 4.0).sin());
        self.go(ground, [by.y, by.x / round].map(|by| by.clamp(-0.5, 0.5)));
    }

    /// Changes latitude and longitude.
    fn go(&mut self, ground: &Ground, by: [f64; 2]) {
        let most = self.most_north(ground);
        let [lat, lon] = angles(self.place);
        self.place = place_at([(lat + by[0]).clamp(-most, most), lon + by[1]]);
    }

    /// The highest latitude, north or south. A camera that is closer to the
    /// pole already is not pushed away.
    fn most_north(&self, ground: &Ground) -> f64 {
        let own = angles(self.place)[0].abs();
        own.max(FRAC_PI_2 - least_polar(self, ground))
    }
}

/// The least angle to a pole: a part of what is in the picture.
fn least_polar(camera: &Camera, ground: &Ground) -> f64 {
    (camera.height * 0.3 / ground.radius()).min(POLE)
}

/// Latitude and longitude, from +Z toward +X.
fn angles(up: DVec3) -> [f64; 2] {
    [up.y.atan2(up.x.hypot(up.z)), up.x.atan2(up.z)]
}

fn place_at([lat, lon]: [f64; 2]) -> DVec3 {
    let ((y, level), (x, z)) = (lat.sin_cos(), lon.sin_cos());
    DVec3::new(x * level, y, z * level)
}
