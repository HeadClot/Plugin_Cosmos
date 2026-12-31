//! What is too far from the middle for a level that several players share.

use super::{Check, Finding, Fix};
use crate::chart::Reach;
use crate::simple::scale::set_scales;
use cosmos_system::{Body, System};

/// Positions are sent as whole numbers, which end this far out on each axis.
const REACH_KM: f64 = 8_796_093_022.208; // 2^43 m, about 59 AU
/// The share of it that the fix uses, so that the farthest body is well inside.
const INSIDE: f64 = 0.98;

/// The farthest a body can be from the middle of the system, whatever the day.
/// `None` when its parents go round in a circle or are not there.
fn farthest_km(system: &System, body: &Body) -> Option<f64> {
    let mut km = 0.0;
    let mut now = body;
    for _ in 0..=system.bodies.len() {
        km += Reach::of(now).outer_km;
        match &now.parent {
            Some(parent) => now = system.body(parent)?,
            None => return Some(km).filter(|km| km.is_finite()),
        }
    }
    None
}

fn farthest(system: &System) -> Option<(&Body, f64)> {
    let bodies = system.bodies.values();
    let all = bodies.filter_map(|body| Some((body, farthest_km(system, body)?)));
    all.max_by(|a, b| a.1.total_cmp(&b.1))
}

/// Tells of the farthest body only: one number for the whole system puts them
/// all right.
pub(super) fn check(system: &System) -> Option<Finding> {
    let limit = REACH_KM / system.distance_scale;
    let (body, km) = farthest(system)?;
    let is_out = limit.is_finite() && limit > 0.0 && km > limit;
    is_out.then(|| {
        Finding::new(Check::OutOfReach, body)
            .at(km, limit)
            .fixed_by(Fix::Shrink)
    })
}

/// Makes distances and sizes smaller by the same share. Distances alone would
/// push moons and stations into their planets.
pub(super) fn shrink(system: &mut System, finding: &Finding) -> bool {
    let share = INSIDE * finding.km / finding.now_km;
    // Rounded down to two digits, so that the number stays readable.
    let digit = libm::pow(10.0, libm::floor(libm::log10(share)) - 1.0);
    let share = libm::floor(share / digit) * digit;
    if !(share > 0.0 && share < 1.0) {
        return false;
    }
    let [distance, size] = [system.distance_scale, system.size_scale].map(|scale| scale * share);
    set_scales(system, distance, size);
    true
}
