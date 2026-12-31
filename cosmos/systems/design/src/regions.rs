//! Which regions of a body's level stay open in the level that shows the star
//! system: what a choice on the map or in the inspector comes to.
//!
//! Nothing uses this yet. Opening and closing them needs the engine's draft of
//! regions in linked levels (Pulsar-Native pull request 3621). That takes the
//! regions to leave closed, which is what [`Regions::closed_after`] gives.
//!
//! All places are metres of the linked level's own ground. They stay the same
//! while its body turns and moves.

use std::collections::{BTreeMap, BTreeSet};

/// The number of a region along x and z, as in the engine's `level_files::Region`.
pub type Region = (i64, i64);

/// A circle on the ground.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Around {
    pub x_m: f64,
    pub z_m: f64,
    pub radius_m: f64,
}

/// What somebody wants.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Choice {
    OpenAll,
    CloseAll,
    /// Open one that is closed, close one that is open.
    Switch(Region),
    /// Open what the circle touches, and leave the others as they are.
    Open(Around),
    /// Open what the circle touches, and close the others.
    OpenOnly(Around),
}

/// The regions of a linked level that have something in them.
#[derive(Clone, Debug, PartialEq)]
pub struct Regions {
    /// The side of each.
    pub size_m: f64,
    /// Which are open.
    pub open: BTreeMap<Region, bool>,
}

impl Regions {
    /// The regions to leave closed after `choice`, or `None` when that changes
    /// nothing.
    pub fn closed_after(&self, choice: Choice) -> Option<BTreeSet<Region>> {
        let stays_open = |region: Region, is_open: bool| match choice {
            Choice::OpenAll => true,
            Choice::CloseAll => false,
            Choice::Switch(other) => is_open != (region == other),
            Choice::Open(around) => is_open || self.touches(region, around),
            Choice::OpenOnly(around) => self.touches(region, around),
        };
        let all = self
            .open
            .iter()
            .map(|(region, is_open)| (*region, *is_open));
        let changes = all
            .clone()
            .any(|(region, is_open)| stays_open(region, is_open) != is_open);
        let closed = all.filter(|(region, is_open)| !stays_open(*region, *is_open));
        changes.then(|| closed.map(|(region, _)| region).collect())
    }

    fn touches(&self, region: Region, around: Around) -> bool {
        // From the middle of the circle to the nearest point of the square.
        let off = |number: i64, at: f64| {
            let low = number as f64 * self.size_m;
            at - at.clamp(low, low + self.size_m)
        };
        let (x, z) = (off(region.0, around.x_m), off(region.1, around.z_m));
        x * x + z * z <= around.radius_m * around.radius_m
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Three in a row, and one far away. The first and the last are open.
    fn town() -> Regions {
        let open = [
            ((-1, 0), true),
            ((0, 0), false),
            ((1, 0), false),
            ((9, 9), true),
        ];
        Regions {
            size_m: 512.0,
            open: open.into(),
        }
    }

    fn closed(choice: Choice) -> Option<Vec<Region>> {
        let closed = town().closed_after(choice);
        closed.map(|closed| closed.into_iter().collect())
    }

    #[test]
    fn all_none_or_one_can_be_opened() {
        assert_eq!(closed(Choice::OpenAll), Some(vec![]));
        let all = vec![(-1, 0), (0, 0), (1, 0), (9, 9)];
        assert_eq!(closed(Choice::CloseAll), Some(all));
        assert_eq!(closed(Choice::Switch((0, 0))), Some(vec![(1, 0)]));
        let three = vec![(0, 0), (1, 0), (9, 9)];
        assert_eq!(closed(Choice::Switch((9, 9))), Some(three));
        // Where nothing stands there is nothing to open.
        assert_eq!(closed(Choice::Switch((5, 5))), None);
    }

    #[test]
    fn a_circle_opens_every_square_it_touches() {
        let around = |x_m: f64, radius_m: f64| Around {
            x_m,
            z_m: 100.0,
            radius_m,
        };
        // Also when its middle is in another one.
        assert_eq!(closed(Choice::Open(around(500.0, 20.0))), Some(vec![]));
        assert_eq!(closed(Choice::Open(around(500.0, 5.0))), Some(vec![(1, 0)]));
        assert_eq!(closed(Choice::Open(around(-100.0, 5.0))), None);
        let rest = vec![(-1, 0), (1, 0), (9, 9)];
        assert_eq!(closed(Choice::OpenOnly(around(300.0, 5.0))), Some(rest));
    }
}
