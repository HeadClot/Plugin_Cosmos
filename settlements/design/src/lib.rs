//! The rules of editing a settlement, as plain functions. The mouse, the keys, the
//! menus and an assistant all call the same ones.
//!
//! - [`change`]: one step to undo.
//! - [`pick`]: what an edit is done to.
//! - [`draw`]: new roads, districts and things, and their points.
//! - [`edits`]: moving, turning, locking, copying and deleting.

pub mod change;
pub mod draw;
pub mod edits;
pub mod pick;

pub use change::{Change, What, record};
pub use pick::Pick;

use cosmos_settlement::shape::Point;

/// To the nearest point of a grid that has lines every `step` metres.
pub fn snap(at: Point, step: f64) -> Point {
    if step > 0.0 {
        at.map(|it| tidy(libm::round(it / step) * step))
    } else {
        at
    }
}

/// To a centimetre, so that files have short numbers.
fn tidy(it: f64) -> f64 {
    let it = libm::round(it * 100.0) / 100.0;
    // Not "-0.0".
    it + 0.0
}

fn plus(a: Point, b: Point) -> Point {
    [tidy(a[0] + b[0]), tidy(a[1] + b[1])]
}

/// Nothing is placed or moved farther than this, in metres. Far larger numbers are
/// finite too, but what is worked out from them is not, and no file can hold that.
const FARTHEST_M: f64 = 1.0e6;

/// Whether a place, a distance or a size makes sense.
fn is_sane(numbers: &[f64]) -> bool {
    numbers.iter().all(|it| it.abs() <= FARTHEST_M)
}
