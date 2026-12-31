//! Moving, turning, locking, copying and deleting.
//!
//! A building that nobody touched is not in the file. The first edit writes it
//! down: see [`cosmos_settlement::Kept`]. What is locked is not moved, turned or
//! deleted, and the edits tell how much they changed.
//!
//! During a drag, always start from the settlement as it was when the drag began.

use std::collections::BTreeSet;

use cosmos_settlement::shape::Point;
use cosmos_settlement::{Kept, Land, Settlement, Thing, district_of};

use crate::pick::{self, Pick, is_locked};
use crate::{is_sane, plus, tidy};

/// Moves everything picked by so many metres. A district takes its buildings along.
pub fn shift(plan: &mut Settlement, picks: &[Pick], by: Point, land: Option<&dyn Land>) -> usize {
    // Less than a file holds is a slip of the mouse.
    let by = by.map(tidy);
    if !is_sane(&by) || by == [0.0; 2] {
        return 0;
    }
    let picks = free(plan, picks, land);
    for district in &mut plan.districts {
        if picks.contains(&Pick::District(district.id)) {
            district.grid = plus(district.grid, by);
        }
    }
    each_place(plan, &picks, |at, _| *at = plus(*at, by));
    picks.len()
}

/// Turns everything picked round its common middle, to the right. The plots of a
/// district stay straight, so its untouched buildings are made again.
pub fn turn(plan: &mut Settlement, picks: &[Pick], degrees: f64, land: Option<&dyn Land>) -> usize {
    if !degrees.is_finite() || round_turn(degrees) == 0.0 {
        return 0;
    }
    let picks = free(plan, picks, land);
    let mut places = Vec::new();
    each_place(plan, &picks, |at, _| places.push(*at));
    if places.is_empty() {
        return 0;
    }
    // The mean turns with the points. The middle of the box round them does not, and
    // turn after turn they would wander off.
    let count = places.len() as f64;
    let middle = [0, 1].map(|axis| places.iter().map(|at| at[axis]).sum::<f64>() / count);
    let (sin, cos) = libm::sincos(degrees.to_radians());
    each_place(plan, &picks, |at, turn| {
        let [x, y] = [at[0] - middle[0], at[1] - middle[1]];
        *at = plus(middle, [x * cos + y * sin, y * cos - x * sin]);
        if let Some(turn) = turn {
            *turn = round_turn(*turn + degrees);
        }
    });
    picks.len()
}

/// From 0 up to 360, to a hundredth.
pub(crate) fn round_turn(degrees: f64) -> f64 {
    // What is just under 360 can be rounded up to it.
    tidy(libm::fmod(libm::fmod(degrees, 360.0) + 360.0, 360.0)) % 360.0
}

/// Locks or unlocks. A generated building is written down for it, and stays so.
pub fn set_locked(
    plan: &mut Settlement,
    picks: &[Pick],
    locked: bool,
    land: Option<&dyn Land>,
) -> usize {
    let picks: BTreeSet<Pick> = picks.iter().cloned().collect();
    // What was never touched is not locked already.
    if locked {
        pick::keep(plan, &picks, land);
    }
    let mut count = 0;
    let mut set = |pick: Pick, it: &mut bool| {
        if picks.contains(&pick) && *it != locked {
            *it = locked;
            count += 1;
        }
    };
    for it in &mut plan.districts {
        set(Pick::District(it.id), &mut it.locked);
    }
    for it in &mut plan.things {
        set(Pick::Thing(it.id), &mut it.locked);
    }
    for it in &mut plan.kept {
        set(Pick::Building(it.from.clone()), &mut it.locked);
    }
    count
}

/// Deletes. The plot of a building stays empty, and a district takes all of its
/// buildings along, also locked ones.
pub fn delete(plan: &mut Settlement, picks: &[Pick], land: Option<&dyn Land>) -> usize {
    let mut all: BTreeSet<Pick> = picks.iter().cloned().collect();
    all.retain(|pick| !is_locked(plan, pick));
    pick::keep(plan, &all, land);
    all.retain(|pick| is_there(plan, pick));

    let goes = |pick: Pick| all.contains(&pick);
    plan.roads.retain(|it| !goes(Pick::Road(it.id)));
    plan.things.retain(|it| !goes(Pick::Thing(it.id)));
    plan.districts.retain(|it| !goes(Pick::District(it.id)));
    let has_ground = |plot: &str| {
        let district = district_of(plot).map(Pick::District);
        !district.is_some_and(goes)
    };
    let gone: Vec<String> = plan
        .kept
        .iter()
        .map(|it| &it.from)
        .filter(|plot| goes(Pick::Building(plot.to_string())))
        .cloned()
        .collect();
    plan.kept.retain(|it| !gone.contains(&it.from));
    plan.gone.extend(gone);
    plan.kept.retain(|it| has_ground(&it.from));
    plan.gone.retain(|plot| has_ground(plot));
    all.len()
}

/// Gives touched and deleted buildings back: their plots are filled from the seed
/// again. What is locked stays as it is.
pub fn give_back(plan: &mut Settlement, plots: &[String]) -> usize {
    let before = plan.kept.len() + plan.gone.len();
    let locked = |plot: &String| is_locked(plan, &Pick::Building(plot.clone()));
    let free = plots.iter().filter(|plot| !locked(plot));
    let free: BTreeSet<&String> = free.collect();
    plan.kept.retain(|it| !free.contains(&it.from));
    plan.gone.retain(|plot| !free.contains(plot));
    before - plan.kept.len() - plan.gone.len()
}

/// Copies everything picked, moved by so many metres, and tells what the copies
/// are. A copy of a building has no plot, so it is one that was placed by hand. A
/// copy of a district is filled with other buildings.
pub fn duplicate(
    plan: &mut Settlement,
    picks: &[Pick],
    by: Point,
    land: Option<&dyn Land>,
) -> Vec<Pick> {
    if !is_sane(&by) {
        return Vec::new();
    }
    let picks: BTreeSet<Pick> = picks.iter().cloned().collect();
    let mut written = plan.clone();
    pick::keep(&mut written, &picks, land);
    let mut copies = Vec::new();
    for pick in picks {
        let id = plan.free_id();
        match pick {
            Pick::Road(of) => {
                let Some(mut road) = plan.roads.iter().find(|it| it.id == of).cloned() else {
                    continue;
                };
                road.id = id;
                road.points.iter_mut().for_each(|at| *at = plus(*at, by));
                plan.roads.push(road);
                copies.push(Pick::Road(id));
            }
            Pick::District(of) => {
                let district = plan.districts.iter().find(|it| it.id == of).cloned();
                let Some(mut district) = district else {
                    continue;
                };
                district.id = id;
                district.locked = false;
                district.grid = plus(district.grid, by);
                let corners = district.outline.iter_mut();
                corners.for_each(|at| *at = plus(*at, by));
                plan.districts.push(district);
                copies.push(Pick::District(id));
            }
            Pick::Thing(of) => {
                let Some(mut thing) = plan.things.iter().find(|it| it.id == of).cloned() else {
                    continue;
                };
                (thing.id, thing.locked) = (id, false);
                thing.at = plus(thing.at, by);
                plan.things.push(thing);
                copies.push(Pick::Thing(id));
            }
            Pick::Building(plot) => {
                let Some(kept) = written.kept.iter().find(|it| it.from == plot) else {
                    continue;
                };
                plan.things.push(placed(kept.clone(), id, by));
                copies.push(Pick::Thing(id));
            }
        }
    }
    copies
}

fn placed(kept: Kept, id: cosmos_settlement::Id, by: Point) -> Thing {
    Thing {
        id,
        preset: kept.preset,
        at: plus(kept.at, by),
        turn: kept.turn,
        size: Some(kept.size),
        locked: false,
        other: kept.other,
    }
}

/// What of it is there and may be moved, with its buildings written down.
fn free(plan: &mut Settlement, picks: &[Pick], land: Option<&dyn Land>) -> BTreeSet<Pick> {
    // A district that goes takes its buildings along, locked ones too.
    let goes_along = |plot: &str| {
        let district = district_of(plot).map(Pick::District);
        district.is_some_and(|it| picks.contains(&it) && !is_locked(plan, &it))
    };
    let mut all = pick::with_buildings(plan, picks);
    all.retain(|pick| match pick {
        Pick::Building(plot) if goes_along(plot) => true,
        _ => !is_locked(plan, pick),
    });
    pick::keep(plan, &all, land);
    all.retain(|pick| is_there(plan, pick));
    all
}

fn is_there(plan: &Settlement, pick: &Pick) -> bool {
    match pick {
        Pick::Road(id) => plan.roads.iter().any(|it| it.id == *id),
        Pick::District(id) => plan.districts.iter().any(|it| it.id == *id),
        Pick::Thing(id) => plan.things.iter().any(|it| it.id == *id),
        Pick::Building(plot) => plan.kept.iter().any(|it| it.from == *plot),
    }
}

/// Every point of what is picked, and how far it is turned if it can be.
fn each_place(
    plan: &mut Settlement,
    picks: &BTreeSet<Pick>,
    mut change: impl FnMut(&mut Point, Option<&mut f64>),
) {
    for it in &mut plan.roads {
        if picks.contains(&Pick::Road(it.id)) {
            it.points.iter_mut().for_each(|at| change(at, None));
        }
    }
    for it in &mut plan.districts {
        if picks.contains(&Pick::District(it.id)) {
            it.outline.iter_mut().for_each(|at| change(at, None));
        }
    }
    for it in &mut plan.things {
        if picks.contains(&Pick::Thing(it.id)) {
            change(&mut it.at, Some(&mut it.turn));
        }
    }
    for it in &mut plan.kept {
        if picks.contains(&Pick::Building(it.from.clone())) {
            change(&mut it.at, Some(&mut it.turn));
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::{What, draw, record};
    use cosmos_settlement::{Building, Use, buildings, from_text, set_seed, to_text};

    fn town() -> Settlement {
        let mut plan = Settlement {
            seed: 5,
            ..Settlement::default()
        };
        let square = [[0.0, 0.0], [200.0, 0.0], [200.0, 200.0], [0.0, 200.0]];
        draw::district(&mut plan, Use::Homes, &square).unwrap();
        draw::road(&mut plan, 8.0, &[[-50.0, -20.0], [250.0, -20.0]]).unwrap();
        draw::place(&mut plan, "pad_medium", None, [-60.0, 50.0], 0.0).unwrap();
        plan.districts[0].density = 1.0;
        plan
    }

    fn building(plan: &Settlement, index: usize) -> Building {
        buildings(plan, None)[index].clone()
    }

    fn pick(it: &Building) -> Pick {
        Pick::Building(it.from.clone())
    }

    #[test]
    fn a_moved_building_is_written_down_and_stays_through_generate() {
        let mut plan = town();
        let it = building(&plan, 4);
        assert_eq!(shift(&mut plan, &[pick(&it)], [3.0, -1.5], None), 1);
        let kept = plan.kept[0].clone();
        assert_eq!(kept.at, [tidy(it.at[0] + 3.0), tidy(it.at[1] - 1.5)]);
        assert_eq!((&kept.from, kept.size), (&it.from, it.size));
        set_seed(&mut plan, 99);
        assert_eq!(plan.kept, [kept]);
        assert!(
            buildings(&plan, None)
                .iter()
                .all(|other| other.from != it.from)
        );
        // One that is not there is nothing to move.
        let none = Pick::Building("1:9999:0".into());
        assert_eq!(
            shift(&mut plan, &[none, Pick::Thing(77)], [1.0, 0.0], None),
            0
        );
    }

    #[test]
    fn a_district_takes_its_buildings_along() {
        let mut plan = town();
        plan.roads.clear();
        let touched = building(&plan, 2);
        set_locked(&mut plan, &[pick(&touched)], true, None);
        let before = buildings(&plan, None);
        // The touched one and the district are one move, also if both are picked.
        let picks = [Pick::District(1), Pick::District(1)];
        assert_eq!(shift(&mut plan, &picks, [500.0, 0.0], None), 2);
        assert_eq!(plan.kept[0].at[0], tidy(touched.at[0] + 500.0));
        let after = buildings(&plan, None);
        assert_eq!(before.len(), after.len());
        for (a, b) in before.iter().zip(&after) {
            assert_eq!((&a.from, a.size), (&b.from, b.size));
            assert!((a.at[0] + 500.0 - b.at[0]).abs() < 1.0e-6);
        }
    }

    #[test]
    fn what_is_locked_stays_where_it_is() {
        let mut plan = town();
        let it = building(&plan, 0);
        let all = [Pick::District(1), Pick::Thing(3), pick(&it), Pick::Road(2)];
        // Roads have no lock.
        assert_eq!(set_locked(&mut plan, &all, true, None), 3);
        assert_eq!(set_locked(&mut plan, &all, true, None), 0);
        let same = plan.clone();
        assert_eq!(shift(&mut plan, &all[..3], [9.0, 9.0], None), 0);
        assert_eq!(turn(&mut plan, &all[..3], 45.0, None), 0);
        assert_eq!(delete(&mut plan, &all[..3], None), 0);
        assert_eq!(plan, same);
        assert_eq!(set_locked(&mut plan, &all, false, None), 3);
        // It was touched, so it stays in the file.
        assert_eq!(plan.kept.len(), 1);
        assert_eq!(shift(&mut plan, &all, [9.0, 9.0], None), 4);
    }

    #[test]
    fn a_locked_building_goes_with_its_district_however_it_is_picked() {
        let start = {
            let mut plan = town();
            let it = pick(&building(&plan, 0));
            set_locked(&mut plan, &[it], true, None);
            plan
        };
        let it = Pick::Building(start.kept[0].from.clone());
        let (mut one, mut two) = (start.clone(), start.clone());
        shift(&mut one, &[Pick::District(1)], [500.0, 0.0], None);
        shift(
            &mut two,
            &[Pick::District(1), it.clone()],
            [500.0, 0.0],
            None,
        );
        assert_eq!(one, two);
        assert_eq!(one.kept[0].at[0], tidy(start.kept[0].at[0] + 500.0));
        turn(&mut one, &[Pick::District(1)], 90.0, None);
        turn(&mut two, &[Pick::District(1), it.clone()], 90.0, None);
        assert_eq!(one, two);
        // Without its district it stays.
        assert_eq!(shift(&mut two, &[it], [500.0, 0.0], None), 0);
    }

    #[test]
    fn the_lock_of_a_district_holds_its_buildings() {
        let mut plan = town();
        let (one, two, three) = (building(&plan, 0), building(&plan, 1), building(&plan, 2));
        shift(&mut plan, &[pick(&one)], [1.0, 0.0], None);
        delete(&mut plan, &[pick(&three)], None);
        set_locked(&mut plan, &[Pick::District(1)], true, None);
        let same = plan.clone();
        let box_select = [Pick::District(1), pick(&one), pick(&two)];
        assert_eq!(delete(&mut plan, &box_select, None), 0);
        assert_eq!(shift(&mut plan, &box_select, [9.0, 0.0], None), 0);
        assert_eq!(turn(&mut plan, &box_select[1..], 90.0, None), 0);
        assert_eq!(give_back(&mut plan, &[one.from, three.from]), 0);
        assert_eq!(plan, same);
    }

    #[test]
    fn a_slip_of_the_mouse_is_no_move() {
        let mut plan = town();
        let it = [pick(&building(&plan, 0)), Pick::District(1)];
        let same = plan.clone();
        for by in [[0.003, -0.004], [1.0e307, 0.0], [f64::NAN, 0.0]] {
            assert_eq!(shift(&mut plan, &it, by, None), 0);
        }
        assert!(duplicate(&mut plan, &it, [1.0e307, 0.0], None).is_empty());
        assert_eq!(plan, same);
    }

    #[test]
    fn turn_after_turn_comes_back() {
        let mut plan = Settlement::default();
        let points = [[0.0, 0.0], [100.0, 0.0], [0.0, 40.0]];
        draw::road(&mut plan, 8.0, &points).unwrap();
        for _ in 0..24 {
            turn(&mut plan, &[Pick::Road(1)], 15.0, None);
        }
        for (now, then) in plan.roads[0].points.iter().zip(points) {
            let off = cosmos_settlement::shape::distance(*now, then);
            assert!(off < 0.1, "{now:?} {then:?}");
        }
    }

    #[test]
    fn things_turn_round_their_common_middle() {
        let mut plan = Settlement::default();
        draw::place(&mut plan, "dome", None, [0.0, 0.0], 0.0);
        draw::place(&mut plan, "tank", None, [0.0, 20.0], 350.0);
        let both = [Pick::Thing(1), Pick::Thing(2)];
        assert_eq!(turn(&mut plan, &both, 90.0, None), 2);
        // To the right: what was in front is now on the right.
        assert_eq!(
            (plan.things[1].at, plan.things[1].turn),
            ([10.0, 10.0], 80.0)
        );
        assert_eq!(
            (plan.things[0].at, plan.things[0].turn),
            ([-10.0, 10.0], 90.0)
        );
        assert_eq!(turn(&mut plan, &both, 360.0, None), 0);
        assert_eq!(turn(&mut plan, &both[..1], -90.004, None), 1);
        assert_eq!(plan.things[0].turn, 0.0);
    }

    #[test]
    fn what_is_deleted_is_gone_with_what_belongs_to_it() {
        let mut plan = town();
        let (one, two) = (building(&plan, 1), building(&plan, 6));
        shift(&mut plan, &[pick(&two)], [1.0, 0.0], None);
        assert_eq!(delete(&mut plan, &[pick(&one), pick(&two)], None), 2);
        assert!(plan.kept.is_empty());
        let mut gone = plan.gone.clone();
        gone.sort();
        let mut wanted = [one.from.clone(), two.from];
        wanted.sort();
        assert_eq!(gone, wanted);
        assert!(!buildings(&plan, None).contains(&one));
        // One of them comes back.
        assert_eq!(give_back(&mut plan, std::slice::from_ref(&one.from)), 1);
        assert!(buildings(&plan, None).contains(&one));

        set_locked(&mut plan, &[pick(&one)], true, None);
        assert_eq!(
            delete(&mut plan, &[Pick::District(1), Pick::Road(2)], None),
            2
        );
        assert!(plan.kept.is_empty() && plan.gone.is_empty() && plan.roads.is_empty());
        assert_eq!(from_text(&to_text(&plan).unwrap()).unwrap().notes, []);
    }

    #[test]
    fn copies_are_things_of_their_own() {
        let mut plan = town();
        let it = building(&plan, 3);
        set_locked(&mut plan, &[Pick::District(1)], true, None);
        let all = [Pick::Road(2), Pick::District(1), Pick::Thing(3), pick(&it)];
        let made = duplicate(&mut plan, &all, [400.0, 0.0], None);
        assert_eq!(
            made,
            [
                Pick::Road(4),
                Pick::District(5),
                Pick::Thing(6),
                Pick::Thing(7)
            ]
        );
        assert!(!plan.districts[1].locked && plan.kept.is_empty());
        let copy = &plan.things[2];
        assert_eq!(
            (copy.size, copy.preset.as_str()),
            (Some(it.size), it.preset)
        );
        assert_eq!(copy.at, [tidy(it.at[0] + 400.0), it.at[1]]);
        // The first ones are as they were.
        assert!(buildings(&plan, None).contains(&it));
        assert_eq!(from_text(&to_text(&plan).unwrap()).unwrap().notes, []);
    }

    #[test]
    fn every_edit_is_one_step_back() {
        let start = Arc::new(town());
        let mut plan = start.clone();
        let it = [pick(&building(&plan, 2)), Pick::District(1), Pick::Thing(3)];
        type Edit = fn(&mut Settlement, &[Pick]);
        let edits: [(What, Edit); 7] = [
            (What::Move, |p, it| _ = shift(p, it, [7.0, 3.0], None)),
            (What::Turn, |p, it| _ = turn(p, it, 15.0, None)),
            (What::Duplicate, |p, it| {
                _ = duplicate(p, it, [300.0, 0.0], None)
            }),
            (What::Lock, |p, it| _ = set_locked(p, it, true, None)),
            (What::Generate, |p, _| set_seed(p, 1234)),
            (What::Unlock, |p, it| _ = set_locked(p, it, false, None)),
            (What::Delete, |p, it| _ = delete(p, it, None)),
        ];
        let mut states = vec![plan.clone()];
        let mut steps = Vec::new();
        for (what, edit) in &edits {
            let ((), step) = record(&mut plan, *what, |plan| edit(plan, &it));
            steps.push(step.unwrap_or_else(|| panic!("{what:?} did nothing")));
            states.push(plan.clone());
        }
        for (at, step) in steps.iter().enumerate().rev() {
            step.undo(&mut plan);
            assert_eq!(plan, states[at], "{:?}", step.what);
            assert_eq!(buildings(&plan, None), buildings(&states[at], None));
        }
        assert_eq!(plan, start);
        steps.iter().for_each(|step| step.redo(&mut plan));
        assert_eq!(Some(&plan), states.last());
    }

    #[test]
    fn the_grid_is_kept() {
        assert_eq!(crate::snap([7.4, -7.6], 5.0), [5.0, -10.0]);
        assert_eq!(crate::snap([7.4, -0.1], 0.0), [7.4, -0.1]);
    }
}
