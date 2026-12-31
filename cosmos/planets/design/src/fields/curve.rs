//! The points of the moisture curve that have a name, such as the dry belt. A
//! curve with other points keeps them.

/// Where the dry belt and the temperate lands are when a curve has neither, as
/// the sine of the latitude: about 27° and 53°.
const DRY: f64 = 0.45;
const TEMPERATE: f64 = 0.8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Belt {
    Equator,
    Dry,
    /// The only point between the equator and the poles.
    Between,
    Temperate,
    Pole,
}

/// The file keeps a curve in order from 0 at the equator to 1 at the poles. One
/// that somebody wrote in another way has no names.
fn is_plain(curve: &[[f64; 2]]) -> bool {
    let [first, .., last] = curve else {
        return false;
    };
    first[0] == 0.0 && last[0] == 1.0 && curve.windows(2).all(|pair| pair[0][0] < pair[1][0])
}

/// Which point of a curve of `count` points a belt is.
fn point(belt: Belt, count: usize) -> Option<usize> {
    match (belt, count) {
        (Belt::Equator, _) => Some(0),
        (Belt::Pole, _) => Some(count - 1),
        (Belt::Dry, 4) | (Belt::Between, 3) => Some(1),
        (Belt::Temperate, 4) => Some(2),
        _ => None,
    }
}

/// A straight line has a dry belt and temperate lands too, though nobody has
/// changed them yet.
fn on_line(curve: &[[f64; 2]], belt: Belt) -> Option<f64> {
    let [[_, from], [_, to]] = curve else {
        return None;
    };
    let at = match belt {
        Belt::Dry => DRY,
        Belt::Temperate => TEMPERATE,
        _ => return None,
    };
    Some(from + (to - from) * at)
}

pub(super) fn read(curve: &[[f64; 2]], belt: Belt) -> Option<f64> {
    if !is_plain(curve) {
        return None;
    }
    match point(belt, curve.len()) {
        Some(point) => Some(curve[point][1]),
        None => on_line(curve, belt),
    }
}

pub(super) fn write(curve: &mut Vec<[f64; 2]>, belt: Belt, moisture: f64) {
    if !is_plain(curve) {
        return;
    }
    let line = [on_line(curve, Belt::Dry), on_line(curve, Belt::Temperate)];
    if let [Some(dry), Some(temperate)] = line {
        // Every belt that was shown stays as it was but the one that changes.
        curve.splice(1..1, [[DRY, dry], [TEMPERATE, temperate]]);
    }
    if let Some(point) = point(belt, curve.len()) {
        curve[point][1] = moisture;
    }
}

/// How many points the curve has that no row shows.
pub fn hidden_points(curve: &[[f64; 2]]) -> usize {
    match curve.len() {
        count if !is_plain(curve) => count,
        count @ 5.. => count - 2,
        _ => 0,
    }
}
