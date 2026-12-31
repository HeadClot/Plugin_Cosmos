//! What moves too fast to land on, and how many bodies move at once.

use super::{Check, Finding, Fix};
use cosmos_system::constants::SECONDS_PER_DAY;
use cosmos_system::model::SurfaceClass;
use cosmos_system::{Body, Kind, OrbitMode, System};
use std::f64::consts::TAU;

/// The fastest that a place to stand on may move through the level. The spec has
/// this speed tried in phase 2; what comes out of it goes here.
pub(super) const FASTEST_KM_S: f64 = 100.0;
/// So many bodies can be drawn with a space of their own that moves.
pub(super) const MOST_MOVING: usize = 255;

/// How fast it goes past its parent at the nearest point of its orbit, which is
/// the fastest.
fn own_km_s(system: &System, body: &Body) -> f64 {
    let Some(orbit) = &body.orbit else { return 0.0 };
    let days = system.orbit_time_days(body);
    if orbit.mode != OrbitMode::Moving || system.stands_on(body).is_some() || days <= 0.0 {
        return 0.0;
    }
    let average = TAU * orbit.average_distance_km / (days * SECONDS_PER_DAY);
    let round = orbit.roundness;
    let speed = average * libm::sqrt((1.0 + round) / (1.0 - round));
    if speed.is_finite() {
        speed
    } else {
        0.0
    }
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
