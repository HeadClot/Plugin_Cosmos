//! Where a look meets the ground.

use cosmos_planet::{Ground, Patch};
use glam::DVec3;

use super::unit;

/// Steps this long, by the distance from the eye, are about a pixel. They are
/// longer where the look goes along the ground: it sees them from the side.
const FINE: f64 = 0.0015;
const ALONG: f64 = 0.2;
/// More than there can be: from a metre to the horizon the steps grow.
const STEPS: usize = 2000;

/// The ground's distance from the planet's middle. The file allows hollows
/// deeper than a small planet is.
pub(super) fn surface(ground: &Ground, patch: &Patch, up: DVec3) -> f64 {
    let height = patch.sample(up, ground.finest_spacing()).height_m;
    above_middle(ground, height)
}

fn above_middle(ground: &Ground, height: f64) -> f64 {
    (ground.radius() + height).max(ground.radius() * 0.1)
}

/// How far along `way` from `eye` a ball around the middle begins and ends.
/// Neither is before the eye.
fn through(eye: DVec3, way: DVec3, radius: f64) -> Option<[f64; 2]> {
    let far = eye.length();
    let along = eye.dot(way);
    let outside = (far - radius) * (far + radius);
    let root = (along * along - outside).max(0.0).sqrt();
    if outside > 0.0 && (along >= 0.0 || along * along < outside) {
        return None;
    }
    // Two ways to write each, and the one that does not take two almost equal
    // numbers from each other.
    let enters = if outside > 0.0 {
        outside / (root - along)
    } else {
        0.0
    };
    let leaves = if along > 0.0 && root + along > 0.0 {
        -outside / (along + root)
    } else {
        root - along
    };
    Some([enters, leaves.max(enters)])
}

/// The first distance along `way` where a ball of that radius begins, or where
/// it ends for an eye inside.
pub(super) fn onto(eye: DVec3, way: DVec3, radius: f64) -> Option<f64> {
    let [enters, leaves] = through(eye, way, radius)?;
    Some(if eye.length() > radius {
        enters
    } else {
        leaves
    })
}

/// How far from `eye` the first ground along `way` is, unless it is farther
/// than `until`.
pub(super) fn first_ground(ground: &Ground, eye: DVec3, way: DVec3, until: f64) -> Option<f64> {
    let [low, high] = ground.range().map(|height| above_middle(ground, height));
    let [start, mut end] = through(eye, way, high)?;
    // A little below the lowest, where there is ground for sure.
    let low = low * (1.0 - 1e-9);
    if eye.length() > low
        && let Some([enters, _]) = through(eye, way, low)
    {
        end = enters;
    }

    let [first, last] = [start, end].map(|far| unit(eye + way * far).unwrap_or(way));
    let middle = unit(first + last).unwrap_or(first);
    let patch = ground.near(middle, middle.distance(first).max(middle.distance(last)));
    let clear = |far: f64| {
        let at = eye + way * far;
        at.length() - surface(ground, &patch, unit(at).unwrap_or(way))
    };

    let (mut near, mut free) = (start, clear(start));
    if free <= 0.0 {
        return (start <= until).then_some(start);
    }
    for _ in 0..STEPS {
        // The ground is seldom so steep that it comes closer faster than this.
        let at = eye + way * near;
        let steep = (at.dot(way) / at.length()).abs().max(ALONG);
        let far = (near + (free * 0.8).max(near * FINE / steep)).min(end);
        if far > until || far <= near {
            return None;
        }
        let left = clear(far);
        if left <= 0.0 {
            return Some(crossing(clear, [near, far], [free, left]));
        }
        (near, free) = (far, left);
    }
    None
}

/// Where `clear` is zero between two distances with one on either side.
fn crossing(clear: impl Fn(f64) -> f64, mut at: [f64; 2], mut is: [f64; 2]) -> f64 {
    let good = at[1] * 1e-9;
    let mut last = None;
    for _ in 0..60 {
        if at[1] - at[0] <= good {
            break;
        }
        let far = at[0] + (at[1] - at[0]) * is[0] / (is[0] - is[1]);
        let left = clear(far);
        if left.abs() <= good {
            return far;
        }
        let side = usize::from(left <= 0.0);
        (at[side], is[side]) = (far, left);
        // An end that stays is counted for less, or the other one would creep.
        if last == Some(side) {
            is[1 - side] *= 0.5;
        }
        last = Some(side);
    }
    at[1]
}
