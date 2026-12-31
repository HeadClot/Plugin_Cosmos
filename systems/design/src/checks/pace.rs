//! What moves too fast to land on, by itself or because of the time of a level, and how
//! many bodies move at once.

use super::{Check, Finding, Fix};
use crate::words::number;
use cosmos_system::clock::Speeds;
use cosmos_system::constants::SECONDS_PER_DAY;
use cosmos_system::model::SurfaceClass;
use cosmos_system::{Body, Kind, System};

/// The fastest that a place to stand on may move through the level. The spec has
/// this speed tried in phase 2; what comes out of it goes here.
pub(super) const FASTEST_KM_S: f64 = 100.0;
/// Time may run this many times as fast as real time, whatever moves by it.
const FASTEST_TIME: f64 = 60.0;
/// A day that is over sooner than an Earth's at that speed, in hours of real time,
/// makes the sun flash past.
const SHORTEST_DAY_HOURS: f64 = 24.0 / FASTEST_TIME;
/// So many bodies can be drawn with a space of their own that moves.
pub(super) const MOST_MOVING: usize = 255;

/// How fast it goes past its parent at the nearest point of its orbit, which is
/// the fastest.
fn own_km_s(system: &System, body: &Body) -> f64 {
    Some(system.fastest_km_s(body))
        .filter(|speed| speed.is_finite())
        .unwrap_or(0.0)
}

/// How fast it can be in the level, in the system's scale and in real time: all
/// speeds up to the middle, for sooner or later they point the same way. A level
/// can let its time run faster, which no system file knows.
fn fastest_km_s(system: &System, body: &Body) -> f64 {
    let above: f64 = system
        .ancestors(&body.id)
        .into_iter()
        .map(|parent| own_km_s(system, parent))
        .sum();
    (own_km_s(system, body) + above) * system.distance_scale
}

/// Somebody can stand on it or dock at it.
fn can_be_landed_on(body: &Body) -> bool {
    let class = body.surface.as_ref().map(|surface| &surface.class);
    let is_gas = matches!(class, Some(SurfaceClass::GasGiant | SurfaceClass::IceGiant));
    body.kind == Kind::Structure || (body.kind.has_ground() && !is_gas)
}

/// Tells of the first in a chain only: what goes round it is fast because of it.
pub(super) fn too_fast(system: &System, body: &Body) -> Option<Finding> {
    let is_over = |body: &Body| can_be_landed_on(body) && fastest_km_s(system, body) > FASTEST_KM_S;
    if !is_over(body) || system.ancestors(&body.id).into_iter().any(is_over) {
        return None;
    }
    let speed = fastest_km_s(system, body);
    let own = own_km_s(system, body) * system.distance_scale;
    let finding = Finding::new(Check::TooFast, body).at(speed, FASTEST_KM_S);
    // Holding it is of no use when its parent is what is fast.
    Some(if speed - own > FASTEST_KM_S {
        finding
    } else {
        finding.fixed_by(Fix::Hold)
    })
}

/// Time in a level that shows `system`, when it runs too fast for a body one can land
/// on. Only the level knows its `speeds`, and only there they can be put right, so
/// there is no fix here. One number does for all bodies, so it is told once for the
/// orbits or else for the days: about the body that it is worst for.
///
/// What `now_km` and `km` count is how many times as fast as real time it runs, and may
/// run. `what` is the property of the level's component, with its highest good value.
pub fn fast_time(system: &System, speeds: Speeds) -> Option<Finding> {
    let days = speeds.days.unwrap_or(0.0).abs();
    let hours = speeds.turn_hours.unwrap_or(0.0).abs();
    let land = || {
        let bodies = system.bodies.values();
        bodies.filter(|body| can_be_landed_on(body))
    };
    let orbits = land().map(|body| (body, FASTEST_KM_S / fastest_km_s(system, body)));
    let turning = land().filter(|body| system.can_turn(body));
    let turning = turning.filter_map(|body| {
        let spin = body.spin.as_ref().filter(|spin| !spin.tidally_locked)?;
        Some((body, spin.day_hours.abs() / SHORTEST_DAY_HOURS))
    });
    let orbits = worst(orbits.collect(), days * SECONDS_PER_DAY).map(|found| {
        let most = found.km / SECONDS_PER_DAY;
        found.what(format!("Days Per Second = {}", number(most)))
    });
    let found = orbits.or_else(|| {
        let found = worst(turning.collect(), hours * 3600.0)?;
        let most = found.km / 3600.0;
        Some(found.what(format!("Turn Hours Per Second = {}", number(most))))
    });
    found.map(|mut found| {
        found.intended = super::intended::reason(system, &found);
        found
    })
}

/// The body that bears the least when time runs `now` times as fast as real time, if
/// that is too much for it. `bodies` come with how much they bear.
fn worst(bodies: Vec<(&Body, f64)>, now: f64) -> Option<Finding> {
    let bodies = bodies.into_iter().filter(|(_, most)| *most > 0.0);
    let (body, most) = bodies.min_by(|a, b| a.1.total_cmp(&b.1))?;
    let most = most.max(FASTEST_TIME);
    // The value that is told has four digits, and must be good itself.
    (now > most * 1.001).then(|| Finding::new(Check::FastTime, body).at(now, most))
}

/// Tells it once, about the middle of the system. What stands on the ground is
/// carried by its planet and needs no space of its own.
pub(super) fn too_many(system: &System) -> Option<Finding> {
    let moves = |body: &Body| own_km_s(system, body) > 0.0;
    let is_drawn = |body: &&Body| {
        body.kind.has_substance()
            || (body.kind == Kind::Structure && system.stands_on(body).is_none())
    };
    let bodies = system.bodies.values().filter(is_drawn);
    let moving = bodies
        .filter(|body| moves(body) || system.ancestors(&body.id).into_iter().any(moves))
        .count();
    let middle = system.bodies.values().find(|body| body.parent.is_none())?;
    (moving > MOST_MOVING)
        .then(|| Finding::new(Check::TooMany, middle).at(moving as f64, MOST_MOVING as f64))
}
