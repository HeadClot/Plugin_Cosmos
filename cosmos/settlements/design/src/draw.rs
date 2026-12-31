//! New roads, districts and things, and the points of those that are there.

use cosmos_settlement::shape::Point;
use cosmos_settlement::{District, Id, Road, Settlement, Thing, Use};

use crate::{Pick, is_sane, pick, tidy};

/// A road needs so many points, and a district so many.
const ROAD_POINTS: usize = 2;
const DISTRICT_POINTS: usize = 3;

/// `None` when that is no road: it takes a width and two points that are not the
/// same.
pub fn road(plan: &mut Settlement, width: f64, points: &[Point]) -> Option<Id> {
    if !width.is_finite() {
        return None;
    }
    let points = clean(points).filter(|it| it.len() >= ROAD_POINTS)?;
    let id = plan.free_id();
    plan.roads.push(Road {
        id,
        width: tidy(width.clamp(1.0, 100.0)),
        points,
        ..Road::default()
    });
    Some(id)
}

/// `None` when that is no outline: it takes three corners.
pub fn district(plan: &mut Settlement, used_for: Use, outline: &[Point]) -> Option<Id> {
    let mut outline = clean(outline)?;
    // Closed by a click on the first corner.
    if outline.len() > 1 && outline.first() == outline.last() {
        outline.pop();
    }
    if outline.len() < DISTRICT_POINTS {
        return None;
    }
    let id = plan.free_id();
    plan.districts.push(District {
        id,
        used_for,
        outline,
        ..District::default()
    });
    Some(id)
}

/// `size` is for one of the project's own, which only the editor can measure.
pub fn place(
    plan: &mut Settlement,
    preset: &str,
    size: Option<[f64; 3]>,
    at: Point,
    turn: f64,
) -> Option<Id> {
    let is_good = is_sane(&at) && turn.is_finite();
    if !is_good || size.is_some_and(|size| !is_sane(&size)) {
        return None;
    }
    let id = plan.free_id();
    plan.things.push(Thing {
        id,
        preset: preset.to_owned(),
        at: at.map(tidy),
        turn: crate::edits::round_turn(turn),
        size,
        ..Thing::default()
    });
    Some(id)
}

/// Points of a click each, without those that were clicked twice.
fn clean(points: &[Point]) -> Option<Vec<Point>> {
    if !points.iter().all(|at| is_sane(at)) {
        return None;
    }
    let mut points: Vec<Point> = points.iter().map(|at| at.map(tidy)).collect();
    points.dedup();
    Some(points)
}

/// Moves one point. `false` when it is not there or locked.
pub fn move_point(plan: &mut Settlement, of: &Pick, index: usize, to: Point) -> bool {
    let point = points(plan, of).and_then(|(points, _)| points.get_mut(index));
    match point {
        Some(point) if is_sane(&to) => {
            *point = to.map(tidy);
            true
        }
        _ => false,
    }
}

/// Puts a new point after the one at `index`. After the last corner of a district
/// comes its first.
pub fn add_point(plan: &mut Settlement, of: &Pick, index: usize, at: Point) -> bool {
    match points(plan, of) {
        Some((points, _)) if index < points.len() && is_sane(&at) => {
            points.insert(index + 1, at.map(tidy));
            true
        }
        _ => false,
    }
}

/// `false` when too few would be left.
pub fn remove_point(plan: &mut Settlement, of: &Pick, index: usize) -> bool {
    match points(plan, of) {
        Some((points, least)) if index < points.len() && points.len() > least => {
            points.remove(index);
            true
        }
        _ => false,
    }
}

/// The points of a road or district that is not locked, and how many it needs.
fn points<'a>(plan: &'a mut Settlement, of: &Pick) -> Option<(&'a mut Vec<Point>, usize)> {
    if pick::is_locked(plan, of) {
        return None;
    }
    match of {
        Pick::Road(id) => {
            let road = plan.roads.iter_mut().find(|it| it.id == *id)?;
            Some((&mut road.points, ROAD_POINTS))
        }
        Pick::District(id) => {
            let district = plan.districts.iter_mut().find(|it| it.id == *id)?;
            Some((&mut district.outline, DISTRICT_POINTS))
        }
        Pick::Thing(_) | Pick::Building(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_can_be_one_is_drawn() {
        let mut plan = Settlement::default();
        let (a, b, c) = ([0.0, 0.0], [50.004, 0.0], [50.0, 50.0]);
        assert_eq!(road(&mut plan, 8.0, &[a, a]), None);
        assert_eq!(road(&mut plan, 8.0, &[a, [f64::NAN, 0.0]]), None);
        assert_eq!(district(&mut plan, Use::Homes, &[a, b, a]), None);
        assert_eq!(
            place(&mut plan, "dome", None, [f64::INFINITY, 0.0], 0.0),
            None
        );
        for width in [f64::NAN, f64::INFINITY] {
            assert_eq!(road(&mut plan, width, &[a, b]), None);
        }
        // Finite, but too large to be worked with.
        let far = [1.0e307, 0.0];
        assert_eq!(road(&mut plan, 8.0, &[a, far]), None);
        assert_eq!(place(&mut plan, "dome", None, far, 0.0), None);
        assert_eq!(place(&mut plan, "dome", Some([1.0e307; 3]), a, 0.0), None);
        assert_eq!(plan, Settlement::default());

        assert_eq!(road(&mut plan, 8.0, &[a, b, b, c]), Some(1));
        assert_eq!(plan.roads[0].points, [a, [50.0, 0.0], c]);
        assert_eq!(district(&mut plan, Use::Port, &[a, b, c, a]), Some(2));
        assert_eq!(plan.districts[0].outline.len(), 3);
        assert_eq!(place(&mut plan, "dome", None, c, -90.0), Some(3));
        assert_eq!(plan.things[0].turn, 270.0);
    }

    #[test]
    fn a_corner_dragged_onto_the_next_one_keeps_the_buildings() {
        let mut plan = Settlement::default();
        let corners = [
            [0.0, 0.0],
            [99.0, 0.0],
            [200.0, 0.0],
            [200.0, 200.0],
            [0.0, 200.0],
        ];
        let id = district(&mut plan, Use::Homes, &corners).unwrap();
        let before = cosmos_settlement::buildings(&plan, None);
        assert!(move_point(&mut plan, &Pick::District(id), 1, corners[2]));
        assert!(!before.is_empty());
        assert_eq!(cosmos_settlement::buildings(&plan, None), before);
    }

    #[test]
    fn points_come_and_go_but_not_too_many() {
        let mut plan = Settlement::default();
        let id = district(&mut plan, Use::Homes, &[[0.0, 0.0], [9.0, 0.0], [9.0, 9.0]]);
        let it = Pick::District(id.unwrap());
        assert!(!remove_point(&mut plan, &it, 0));
        assert!(add_point(&mut plan, &it, 2, [0.0, 9.0]));
        assert_eq!(plan.districts[0].outline[3], [0.0, 9.0]);
        assert!(move_point(&mut plan, &it, 3, [-1.0, 9.0]));
        assert!(remove_point(&mut plan, &it, 0));
        assert!(!add_point(&mut plan, &it, 3, [0.0, 0.0]));
        assert!(!move_point(&mut plan, &it, 0, [f64::NAN, 0.0]));
        assert!(!add_point(&mut plan, &it, 0, [-1.0e307, 0.0]));
        plan.districts[0].locked = true;
        assert!(!move_point(&mut plan, &it, 0, [0.0, 0.0]));
        assert!(!move_point(&mut plan, &Pick::Road(7), 0, [0.0, 0.0]));
    }
}
