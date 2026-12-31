//! Which bodies have real ground while somebody flies about, and how fast a ship
//! may come. Far away a body is a ball that is painted like its ground.
//!
//! Only the numbers are here. Whoever shows the ground asks once in a while and
//! hands back what it was told the last time.

use crate::BodyId;
use std::collections::BTreeSet;

/// Ground appears this near, in radii from the middle of the body.
pub const APPEARS_RADII: f64 = 20.0;
/// And goes again this far out. Farther than it appears, or it would come and go
/// at the border.
pub const GOES_RADII: f64 = 25.0;
/// Who comes faster is given ground this long before arriving.
pub const AHEAD_S: f64 = 15.0;
/// And keeps it until arriving is this far off. Later than it appears, or a ship
/// whose speed changes a little would make it come and go.
pub const GOES_S: f64 = 20.0;
/// How many bodies have ground at once: the one that is stood on, and its moon or
/// a neighbour.
pub const MOST: usize = 2;
/// Another body takes the place of one that has ground only when it is this much
/// nearer. Two at the same distance would take turns otherwise.
const KEEPS: f64 = 1.25;

/// A body that can have ground, as one traveller sees it.
#[derive(Clone, Debug, PartialEq)]
pub struct Near {
    pub id: BodyId,
    pub radius_m: f64,
    /// From the middle of the body.
    pub distance_m: f64,
    /// How fast it comes nearer. Below 0 it gets farther away.
    pub closing_m_s: f64,
}

impl Near {
    fn height_m(&self) -> f64 {
        (self.distance_m - self.radius_m).max(0.0)
    }

    fn wants_ground(&self, has_it: bool) -> bool {
        let (radii, seconds) = if has_it {
            (GOES_RADII, GOES_S)
        } else {
            (APPEARS_RADII, AHEAD_S)
        };
        let soon = self.closing_m_s > 0.0 && self.height_m() < seconds * self.closing_m_s;
        self.distance_m <= radii * self.radius_m || soon
    }

    fn is_sensible(&self) -> bool {
        self.radius_m > 0.0 && self.radius_m.is_finite() && self.distance_m.is_finite()
    }

    /// The fastest a ship may fly here so that the ground is there in time: one
    /// radius a second. `None` where it is far enough from everything.
    pub fn safe_speed_m_s(&self) -> Option<f64> {
        let is_near = self.is_sensible() && self.distance_m <= APPEARS_RADII * self.radius_m;
        is_near.then_some(self.radius_m)
    }
}

/// The bodies that shall have ground now, nearest first. `had` are those that have
/// it already.
pub fn with_ground(near: &[Near], had: &BTreeSet<BodyId>) -> Vec<BodyId> {
    let wanted = near
        .iter()
        .filter(|body| body.is_sensible() && body.wants_ground(had.contains(&body.id)));
    let mut wanted: Vec<_> = wanted
        .map(|body| {
            let keeps = if had.contains(&body.id) { KEEPS } else { 1.0 };
            (body.height_m() / keeps, &body.id)
        })
        .collect();
    // The id decides between equals, so that every machine chooses the same.
    wanted.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(b.1)));
    wanted.truncate(MOST);
    wanted.into_iter().map(|(_, id)| id.clone()).collect()
}

/// The slowest of the safe speeds of all bodies near a ship.
pub fn safe_speed_m_s(near: &[Near]) -> Option<f64> {
    near.iter()
        .filter_map(Near::safe_speed_m_s)
        .min_by(f64::total_cmp)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(id: &str, radii: f64) -> Near {
        Near {
            id: BodyId::new(id),
            radius_m: 1.0e6,
            distance_m: radii * 1.0e6,
            closing_m_s: 0.0,
        }
    }

    fn ids(all: &[&str]) -> BTreeSet<BodyId> {
        all.iter().map(|id| BodyId::new(*id)).collect()
    }

    fn chosen(near: &[Near], had: &[&str]) -> Vec<String> {
        let chosen = with_ground(near, &ids(had));
        chosen.iter().map(|id| id.as_str().to_owned()).collect()
    }

    #[test]
    fn ground_comes_at_20_radii_and_goes_at_25() {
        assert!(chosen(&[near("a", 20.1)], &[]).is_empty());
        assert_eq!(chosen(&[near("a", 19.9)], &[]), ["a"]);
        assert_eq!(chosen(&[near("a", 24.9)], &["a"]), ["a"]);
        assert!(chosen(&[near("a", 25.1)], &["a"]).is_empty());
    }

    #[test]
    fn who_comes_fast_gets_it_earlier_and_who_leaves_does_not() {
        let mut fast = near("a", 100.0);
        fast.closing_m_s = 7.0e6; // 99 radii in 14.1 s
        assert_eq!(chosen(&[fast.clone()], &[]), ["a"]);
        fast.closing_m_s = -7.0e6;
        assert!(chosen(&[fast], &[]).is_empty());
    }

    #[test]
    fn a_speed_that_changes_a_little_does_not_make_ground_flicker() {
        let mut ship = near("a", 100.0);
        let after = |ship: &Near| ship.height_m() / ship.closing_m_s;
        ship.closing_m_s = 6.7e6;
        assert!(after(&ship) < AHEAD_S);
        assert_eq!(chosen(&[ship.clone()], &[]), ["a"]);
        ship.closing_m_s = 6.5e6;
        assert!(after(&ship) > AHEAD_S);
        assert_eq!(chosen(&[ship.clone()], &["a"]), ["a"]);
        assert!(chosen(&[ship.clone()], &[]).is_empty());
        // Who really slows down loses it.
        ship.closing_m_s = 4.0e6;
        assert!(chosen(&[ship], &["a"]).is_empty());
    }

    #[test]
    fn the_two_nearest_have_it_and_equals_do_not_take_turns() {
        let three = [near("a", 9.0), near("b", 1.0), near("c", 5.0)];
        assert_eq!(chosen(&three, &[]), ["b", "c"]);
        // A little nearer is not enough to take a place, much nearer is.
        let close = [near("a", 9.0), near("b", 1.0), near("c", 8.0)];
        assert_eq!(chosen(&close, &["a", "b"]), ["b", "a"]);
        assert_eq!(chosen(&three, &["a", "b"]), ["b", "c"]);
        let equal = [near("d", 3.0), near("c", 3.0), near("b", 3.0)];
        assert_eq!(chosen(&equal, &[]), ["b", "c"]);
    }

    #[test]
    fn a_ship_is_told_the_slowest_safe_speed_near_it() {
        let mut moon = near("moon", 15.0);
        moon.radius_m = 2.0e5;
        moon.distance_m = 3.0e6;
        assert_eq!(safe_speed_m_s(&[near("a", 4.0), moon]), Some(2.0e5));
        assert_eq!(safe_speed_m_s(&[near("a", 21.0)]), None);
        // At that speed nobody arrives before the ground had 15 seconds.
        let start = near("a", APPEARS_RADII);
        assert!(start.height_m() / start.radius_m >= AHEAD_S);
    }

    #[test]
    fn values_without_sense_do_no_harm() {
        let mut bad = near("a", f64::NAN);
        assert!(chosen(std::slice::from_ref(&bad), &[]).is_empty());
        bad = near("a", 1.0);
        bad.radius_m = 0.0;
        assert!(chosen(std::slice::from_ref(&bad), &["a"]).is_empty());
        assert_eq!(bad.safe_speed_m_s(), None);
    }
}
