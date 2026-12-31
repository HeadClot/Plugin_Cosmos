//! What is wrong with a settlement. None of it stops a save.
//!
//! Still to come: a fix for each, and the check on ground that has to be moved too
//! far, which waits for how ground is levelled.

use crate::generate;
use crate::model::{Id, Settlement, Size, district_of};
use crate::presets::{self, Group};
use crate::shape::{self, Footprint, Point};

/// Corners of a building may lie so far apart in height; the foundation hides it.
const FOUNDATION_M: f64 = 2.0;
/// The steepest road, in metres up for each metre along.
const STEEPEST: f64 = 0.15;
/// How often a road's height is looked at.
const STEP_M: f64 = 10.0;
/// So far from a road, or from a pad, a door can still be reached.
const WALK_M: f64 = 30.0;
/// Districts smaller than this have no room for a building.
const LEAST_DISTRICT_M2: f64 = 100.0;

/// The ground under the plan.
pub trait Land {
    /// Metres above the sea, or above where one would be.
    fn height_m(&self, at: Point) -> f64;
    fn has_sea(&self) -> bool;
}

#[derive(Clone, Debug, PartialEq)]
pub enum Problem {
    /// The ground under it falls by so many metres.
    OnSlope {
        fall_m: f64,
    },
    InSea,
    /// Up for each metre along, at its steepest.
    TooSteep {
        rise: f64,
    },
    /// Something stands on the pad.
    PadCovered {
        by: About,
    },
    /// No road, and no short walk, leads from any pad to it.
    NoWay,
    NoPlayerSpot,
    /// More than a city: see [`Size`].
    TooLarge {
        across_m: f64,
        buildings: usize,
    },
    /// Its sides cross, so it has no clear inside.
    Knot,
    /// A road without a length, or a district without room.
    TooSmall,
}

/// What a problem is about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum About {
    All,
    /// A road, district or thing.
    Part(Id),
    /// A generated building that somebody touched: see [`crate::Kept::from`].
    Building(String),
}

/// A problem and what it is about.
#[derive(Clone, Debug, PartialEq)]
pub struct Finding {
    pub about: About,
    pub problem: Problem,
}

/// Everything that is wrong. Without `land`, what depends on the ground is left
/// out.
pub fn check(plan: &Settlement, land: Option<&dyn Land>) -> Vec<Finding> {
    let mut found = Vec::new();
    let mut tell = |about: About, problem| found.push(Finding { about, problem });
    let things = stands(plan);
    let is_building = |it: &&Stand| {
        matches!(
            it.group,
            None | Some(Group::Homes | Group::Trade | Group::Industry)
        )
    };

    for district in &plan.districts {
        if shape::crosses_itself(&district.outline) {
            tell(About::Part(district.id), Problem::Knot);
        } else if shape::area(&district.outline) < LEAST_DISTRICT_M2 {
            tell(About::Part(district.id), Problem::TooSmall);
        }
    }
    for road in &plan.roads {
        let long: f64 = lines(&road.points)
            .map(|[a, b]| shape::distance(a, b))
            .sum();
        if long <= 0.0 {
            tell(About::Part(road.id), Problem::TooSmall);
        }
    }

    let pads = things.iter().filter(|it| it.group == Some(Group::Pads));
    for pad in pads.clone() {
        let mut others = things.iter().filter(|it| it.about != pad.about);
        let on_it = others.find(|it| it.group != Some(Group::Spots) && it.on.overlaps(&pad.on));
        if let Some(by) = on_it {
            let by = by.about.clone();
            tell(pad.about.clone(), Problem::PadCovered { by });
        }
    }
    // Without a pad nobody lands, and there is no way to miss.
    if pads.clone().next().is_some() {
        let ways = Ways::new(plan, pads.map(|pad| &pad.on));
        for it in things.iter().filter(is_building) {
            if !it.is_at_home && !ways.reach(&it.on) {
                tell(it.about.clone(), Problem::NoWay);
            }
        }
    }

    if let Some(land) = land {
        for it in things.iter().filter(|it| it.group != Some(Group::Spots)) {
            if let Some(problem) = bad_ground(&it.on, land) {
                tell(it.about.clone(), problem);
            }
        }
        for road in &plan.roads {
            let rise = steepest(&road.points, land);
            if rise > STEEPEST {
                tell(About::Part(road.id), Problem::TooSteep { rise });
            }
        }
    }

    let is_empty = plan.ids().next().is_none() && plan.kept.is_empty();
    if !is_empty && !plan.things.iter().any(|it| it.preset == "spot_player") {
        tell(About::All, Problem::NoPlayerSpot);
    }
    let across_m = plan.across_m();
    let generated = generate::buildings(plan, land).len();
    let is_kept = |it: &&Stand| matches!(it.about, About::Building(_));
    let placed = things.iter().filter(|it| is_kept(it) || is_building(it));
    let buildings = generated + placed.count();
    if Size::of(across_m, buildings).is_none() {
        tell(
            About::All,
            Problem::TooLarge {
                across_m,
                buildings,
            },
        );
    }
    found
}

/// Why nothing can stand there.
pub(crate) fn bad_ground(on: &Footprint, land: &dyn Land) -> Option<Problem> {
    let heights = on.corners.map(|corner| land.height_m(corner));
    let low = heights.into_iter().fold(f64::INFINITY, f64::min);
    let fall_m = heights.into_iter().fold(f64::NEG_INFINITY, f64::max) - low;
    if land.has_sea() && low < 0.0 {
        return Some(Problem::InSea);
    }
    (fall_m > FOUNDATION_M).then_some(Problem::OnSlope { fall_m })
}

/// Something placed or touched by hand, and the ground it covers.
pub(crate) struct Stand {
    about: About,
    /// A building that is still in its district. Its streets are not drawn, so it
    /// is no worse off than those that nobody touched.
    is_at_home: bool,
    /// `None` for one of the project's own.
    pub(crate) group: Option<Group>,
    pub(crate) on: Footprint,
}

pub(crate) fn stands(plan: &Settlement) -> Vec<Stand> {
    let all = plan.things.iter().map(|it| {
        let preset = presets::find(&it.preset);
        // How large a project's own is only the editor knows.
        let size = it.size.or(preset.map(|preset| preset.size));
        let [width, depth, _] = size.unwrap_or_default();
        Stand {
            about: About::Part(it.id),
            is_at_home: false,
            group: preset.map(|preset| preset.group),
            on: Footprint::new(it.at, it.turn, [width, depth]),
        }
    });
    let kept = plan.kept.iter().map(|it| {
        let own = district_of(&it.from);
        let mut own = plan.districts.iter().filter(|it| Some(it.id) == own);
        Stand {
            about: About::Building(it.from.clone()),
            is_at_home: own.any(|district| shape::contains(&district.outline, it.at)),
            group: presets::find(&it.preset).map(|preset| preset.group),
            on: Footprint::new(it.at, it.turn, [it.size[0], it.size[1]]),
        }
    });
    all.chain(kept).collect()
}

pub(crate) fn lines(points: &[Point]) -> impl Iterator<Item = [Point; 2]> + '_ {
    points.windows(2).map(|ends| [ends[0], ends[1]])
}

/// Metres up or down for each metre along.
fn steepest(points: &[Point], land: &dyn Land) -> f64 {
    let mut most: f64 = 0.0;
    for [a, b] in lines(points) {
        let long = shape::distance(a, b);
        if long <= 0.0 {
            continue;
        }
        let steps = libm::ceil(long / STEP_M).clamp(1.0, 10_000.0) as usize;
        let height = |step: usize| {
            let share = step as f64 / steps as f64;
            land.height_m([a[0] + (b[0] - a[0]) * share, a[1] + (b[1] - a[1]) * share])
        };
        let step_m = long / steps as f64;
        for step in 0..steps {
            most = most.max((height(step + 1) - height(step)).abs() / step_m);
        }
    }
    most
}

/// The pads, and the roads that lead from them.
struct Ways<'a> {
    pads: Vec<&'a Footprint>,
    roads: Vec<&'a crate::Road>,
}

impl<'a> Ways<'a> {
    fn new(plan: &'a Settlement, pads: impl Iterator<Item = &'a Footprint>) -> Self {
        let pads: Vec<_> = pads.collect();
        let (mut roads, mut rest): (Vec<_>, Vec<_>) = plan
            .roads
            .iter()
            .partition(|road| pads.iter().any(|pad| is_near(pad, road)));
        // From road to road, until no other one is met.
        let mut next = 0;
        while let Some(road) = roads.get(next).copied() {
            let (met, others) = rest.into_iter().partition(|other| do_meet(road, other));
            roads.extend::<Vec<_>>(met);
            rest = others;
            next += 1;
        }
        Self { pads, roads }
    }

    fn reach(&self, door: &Footprint) -> bool {
        self.pads.iter().any(|pad| pad.distance(door) <= WALK_M)
            || self.roads.iter().any(|road| is_near(door, road))
    }
}

fn is_near(it: &Footprint, road: &crate::Road) -> bool {
    lines(&road.points).any(|line| it.distance_to_line(line) <= WALK_M + road.width / 2.0)
}

fn do_meet(one: &crate::Road, two: &crate::Road) -> bool {
    let reach = (one.width + two.width) / 2.0;
    lines(&one.points).any(|a| lines(&two.points).any(|b| shape::between_lines(a, b) <= reach))
}

#[cfg(test)]
mod tests {
    use super::About::{All, Part};
    use super::*;
    use crate::{District, Kept, Road, Thing};

    fn thing(id: Id, preset: &str, at: Point) -> Thing {
        Thing {
            id,
            preset: preset.into(),
            at,
            ..Thing::default()
        }
    }

    fn road(id: Id, points: &[Point]) -> Road {
        Road {
            id,
            points: points.to_vec(),
            ..Road::default()
        }
    }

    /// A pad, a road from it and a house there.
    fn outpost() -> Settlement {
        Settlement {
            roads: vec![road(1, &[[0.0, 30.0], [0.0, 200.0]])],
            things: vec![
                thing(2, "pad_medium", [0.0, 0.0]),
                thing(3, "house", [15.0, 180.0]),
                thing(4, "spot_player", [0.0, 0.0]),
            ],
            ..Settlement::default()
        }
    }

    fn told(plan: &Settlement, land: Option<&dyn Land>) -> Vec<(About, Problem)> {
        let found = check(plan, land).into_iter();
        found.map(|it| (it.about, it.problem)).collect()
    }

    /// So high at 0, and rising to the front.
    struct Hill(f64, f64);

    impl Land for Hill {
        fn height_m(&self, at: Point) -> f64 {
            self.0 + self.1 * at[1]
        }
        fn has_sea(&self) -> bool {
            true
        }
    }

    #[test]
    fn a_plan_that_works_has_no_problems() {
        assert_eq!(told(&outpost(), Some(&Hill(50.0, 0.01))), []);
        assert_eq!(told(&Settlement::default(), None), []);
        let sample = crate::from_text(include_str!("../samples/port_veyra.settlement"));
        assert_eq!(told(&sample.unwrap().settlement, None), []);
    }

    #[test]
    fn slopes_steep_roads_and_the_sea_are_told() {
        let found = told(&outpost(), Some(&Hill(100.0, 0.25)));
        let [
            (Part(2), Problem::OnSlope { fall_m }),
            house,
            (Part(1), Problem::TooSteep { rise }),
        ] = found.as_slice()
        else {
            panic!("{found:?}");
        };
        assert!((fall_m - 10.0).abs() < 1.0e-9 && (rise - 0.25).abs() < 1.0e-9);
        assert_eq!(*house, (Part(3), Problem::OnSlope { fall_m: 2.5 }));
        // The sea counts more than the slope under it.
        let found = told(&outpost(), Some(&Hill(-1.0, 0.01)));
        assert_eq!(found, [(Part(2), Problem::InSea)]);
    }

    #[test]
    fn a_pad_has_to_be_free() {
        let mut plan = outpost();
        plan.things.push(thing(5, "tower", [18.0, 18.0]));
        assert_eq!(
            told(&plan, None),
            [(Part(2), Problem::PadCovered { by: Part(5) })]
        );
        plan.things.last_mut().unwrap().at = [24.0, 18.0];
        assert_eq!(told(&plan, None), []);
    }

    #[test]
    fn a_touched_building_is_looked_at_too() {
        let mut plan = outpost();
        plan.districts.push(District {
            id: 9,
            outline: vec![[300.0, 0.0], [400.0, 0.0], [400.0, 100.0], [300.0, 100.0]],
            density: 0.0,
            ..District::default()
        });
        plan.kept.push(Kept {
            from: "9:308:40".into(),
            preset: "house".into(),
            size: [12.0, 10.0, 6.0],
            at: [350.0, 50.0],
            ..Kept::default()
        });
        let it = || About::Building("9:308:40".into());
        // Where it was made there is no road, and that is as good as for others.
        assert_eq!(told(&plan, None), []);
        plan.kept[0].at = [500.0, 50.0];
        assert_eq!(told(&plan, None), [(it(), Problem::NoWay)]);
        plan.kept[0].at = [15.0, 0.0];
        assert_eq!(
            told(&plan, None),
            [(Part(2), Problem::PadCovered { by: it() })]
        );
        plan.kept[0].at = [15.0, -80.0];
        let found = told(&plan, Some(&Hill(0.5, 0.01)));
        assert!(found.contains(&(it(), Problem::InSea)), "{found:?}");
    }

    #[test]
    fn there_has_to_be_a_way_from_a_pad_to_a_door() {
        let mut plan = outpost();
        plan.things.push(thing(5, "dome", [500.0, 190.0]));
        assert_eq!(told(&plan, None), [(Part(5), Problem::NoWay)]);
        // A road that leads there but starts nowhere is no way.
        plan.roads.push(road(6, &[[100.0, 190.0], [480.0, 190.0]]));
        assert_eq!(told(&plan, None), [(Part(5), Problem::NoWay)]);
        // One that meets the first is, also over a third.
        plan.roads.push(road(7, &[[-10.0, 190.0], [100.0, 190.0]]));
        assert_eq!(told(&plan, None), []);
        // Without a pad there is nothing to miss.
        plan.roads.clear();
        plan.things.retain(|it| it.id != 2);
        assert_eq!(told(&plan, None), []);
    }

    #[test]
    fn shapes_that_cannot_be_built_are_told() {
        let mut plan = outpost();
        let outline = |points: &[Point]| points.to_vec();
        let of = |id, points: &[Point]| District {
            id,
            outline: outline(points),
            ..District::default()
        };
        plan.districts = vec![
            of(10, &[[0.0, 0.0], [90.0, 90.0], [90.0, 0.0], [0.0, 90.0]]),
            of(11, &[[0.0, 0.0], [9.0, 0.0], [9.0, 9.0]]),
        ];
        plan.roads.push(road(12, &[[5.0, 5.0]]));
        assert_eq!(
            told(&plan, None),
            [
                (Part(10), Problem::Knot),
                (Part(11), Problem::TooSmall),
                (Part(12), Problem::TooSmall),
            ]
        );
    }

    #[test]
    fn a_player_needs_a_spot_and_a_city_has_an_end() {
        let mut plan = outpost();
        plan.things.retain(|it| it.id != 4);
        plan.roads.push(road(9, &[[0.0, 200.0], [0.0, 13_000.0]]));
        let [
            (All, Problem::NoPlayerSpot),
            (
                All,
                Problem::TooLarge {
                    across_m,
                    buildings: 1,
                },
            ),
        ] = told(&plan, None)[..]
        else {
            panic!("{:?}", told(&plan, None));
        };
        assert_eq!(across_m, 13_000.0);
    }

    #[test]
    fn generated_buildings_count_too() {
        let mut plan = outpost();
        plan.districts.push(District {
            id: 10,
            density: 1.0,
            outline: vec![
                [300.0, 0.0],
                [2_300.0, 0.0],
                [2_300.0, 2_300.0],
                [300.0, 2_300.0],
            ],
            ..District::default()
        });
        let found = told(&plan, None);
        let [(All, Problem::TooLarge { buildings, .. })] = found[..] else {
            panic!("{found:?}");
        };
        assert!(buildings > 5_000, "{buildings}");
    }
}
