//! Fills districts with buildings.
//!
//! What it makes is not saved, so the editor and every game have to make the same.
//! Each plot draws its own numbers from the seed, the district and its place:
//! a district that grows, or a road that moves, changes only what is there.

use std::collections::BTreeSet;

use crate::checks::{self, Land};
use crate::model::{District, Id, Kept, Road, Settlement, Size, Use};
use crate::random::Random;
use crate::shape::{self, Footprint, Point};

/// Between a building and the edge of its plot, in metres.
const MARGIN_M: f64 = 1.5;
/// Between a building and the edge of a road.
const PAVEMENT_M: f64 = 2.0;
/// A building this near a road has its front to it.
const FACES_M: f64 = 60.0;
/// Nothing is built higher.
const MOST_STOREYS: u32 = 120;

/// A building that nobody touched.
#[derive(Clone, Debug, PartialEq)]
pub struct Building {
    pub district: Id,
    /// Its plot: see [`Kept::from`].
    pub from: String,
    pub preset: &'static str,
    /// Width, depth and height in metres.
    pub size: [f64; 3],
    pub at: Point,
    pub turn: f64,
}

impl Building {
    pub fn on(&self) -> Footprint {
        Footprint::new(self.at, self.turn, [self.size[0], self.size[1]])
    }
}

/// What a building becomes as soon as somebody moves, turns or locks it.
impl From<Building> for Kept {
    fn from(it: Building) -> Self {
        Self {
            from: it.from,
            preset: it.preset.to_owned(),
            size: it.size,
            at: it.at,
            turn: it.turn,
            ..Self::default()
        }
    }
}

/// What *Generate* does: other buildings, but not in districts that are locked.
/// What somebody touched or deleted stays so.
pub fn set_seed(plan: &mut Settlement, seed: u64) {
    for district in &mut plan.districts {
        district.seed = match district.locked {
            true => Some(district.seed.unwrap_or(plan.seed)),
            false => None,
        };
    }
    plan.seed = seed;
}

/// The buildings of all districts, without those that are kept in the file.
/// With `land`, none stand in the sea or on a slope.
pub fn buildings(plan: &Settlement, land: Option<&dyn Land>) -> Vec<Building> {
    let taken: BTreeSet<&str> = plan
        .kept
        .iter()
        .map(|it| &it.from)
        .chain(&plan.gone)
        .map(String::as_str)
        .collect();
    let site = Site {
        plan,
        land,
        taken,
        full: checks::stands(plan).into_iter().map(|it| it.on).collect(),
    };
    let mut out = Vec::new();
    for at in 0..plan.districts.len() {
        site.fill(at, &mut out);
    }
    out
}

/// What the plots of a district are like.
struct Style {
    /// Width and depth in metres, whole numbers.
    plot: [i64; 2],
    storey_m: f64,
    kinds: &'static [Shape],
}

/// One kind of building. With its margins it fits on its plot either way round.
struct Shape {
    preset: &'static str,
    /// It is built from so many storeys on.
    from_storeys: u32,
    width: [f64; 2],
    depth: [f64; 2],
}

const fn shape(preset: &'static str, from_storeys: u32, width: [f64; 2], depth: [f64; 2]) -> Shape {
    Shape {
        preset,
        from_storeys,
        width,
        depth,
    }
}

/// `None` where nothing is built, or for a use that this version does not know.
fn style(used_for: &Use) -> Option<Style> {
    let (plot, storey_m, kinds): (_, _, &'static [Shape]) = match used_for {
        Use::Homes => (
            [22, 20],
            3.2,
            const {
                &[
                    shape("house", 1, [10.0, 15.0], [8.0, 12.0]),
                    shape("block", 4, [14.0, 17.0], [11.0, 15.0]),
                ]
            },
        ),
        Use::Trade => (
            [26, 24],
            3.8,
            const {
                &[
                    shape("shop", 1, [12.0, 20.0], [10.0, 16.0]),
                    shape("office", 4, [15.0, 21.0], [14.0, 20.0]),
                ]
            },
        ),
        Use::Industry | Use::Port => (
            [44, 40],
            4.5,
            const {
                &[
                    shape("store", 1, [16.0, 26.0], [18.0, 34.0]),
                    shape("hangar", 2, [24.0, 36.0], [26.0, 36.0]),
                    shape("tank", 1, [10.0, 18.0], [10.0, 18.0]),
                ]
            },
        ),
        Use::Defence => (
            [28, 26],
            3.5,
            const {
                &[
                    shape("barracks", 1, [14.0, 22.0], [9.0, 13.0]),
                    shape("tower", 3, [7.0, 10.0], [7.0, 10.0]),
                ]
            },
        ),
        Use::Green | Use::Other(_) => return None,
    };
    Some(Style {
        plot,
        storey_m,
        kinds,
    })
}

struct Site<'a> {
    plan: &'a Settlement,
    land: Option<&'a dyn Land>,
    /// Plots that were touched.
    taken: BTreeSet<&'a str>,
    /// What stands already.
    full: Vec<Footprint>,
}

impl Site<'_> {
    fn fill(&self, at: usize, out: &mut Vec<Building>) {
        let (earlier, rest) = self.plan.districts.split_at(at);
        let district = &rest[0];
        let (Some(style), Some([low, high])) = (
            style(&district.used_for),
            shape::bounds(district.outline.iter().copied()),
        ) else {
            return;
        };
        // Beyond a city there is no end to it. The checks tell that it is too large.
        let across = (high[0] - low[0]).max(high[1] - low[1]);
        let has_end = across <= Size::City.across_m();
        if !has_end || shape::crosses_itself(&district.outline) {
            return;
        }
        let plots = |axis: usize| {
            let pitch = style.plot[axis];
            let grid = district.grid[axis];
            let plot = |at: f64| libm::floor((at - grid) / pitch as f64) as i64;
            (plot(low[axis])..=plot(high[axis])).map(move |plot| plot.saturating_mul(pitch))
        };
        for y in plots(1) {
            for x in plots(0) {
                let from = format!("{}:{x}:{y}", district.id);
                if self.taken.contains(from.as_str()) {
                    continue;
                }
                let made = self.build(district, &style, [x, y], from);
                out.extend(made.filter(|it| self.is_free(it, district, earlier)));
            }
        }
    }

    /// What the plot has if nothing is in the way. Every draw is made in the same
    /// order, whatever comes of it.
    fn build(
        &self,
        district: &District,
        style: &Style,
        corner: [i64; 2],
        from: String,
    ) -> Option<Building> {
        let seed = district.seed.unwrap_or(self.plan.seed);
        let mut random = Random::of(seed, &[district.id, corner[0] as u64, corner[1] as u64]);
        let is_built = random.unit() < district.density;
        let [a, b] = district.storeys.map(|it| it.clamp(1, MOST_STOREYS));
        let (least, most) = (a.min(b), a.max(b));
        let storeys = least + random.below((most - least + 1) as usize) as u32;
        let kinds: Vec<&Shape> = style
            .kinds
            .iter()
            .filter(|it| it.from_storeys <= storeys)
            .collect();
        let kind = kinds[random.below(kinds.len())];
        let width = tenth(random.between(kind.width[0], kind.width[1]));
        let depth = tenth(random.between(kind.depth[0], kind.depth[1]));
        let quarter = random.below(4) * 90;
        let aside = [random.between(-0.5, 0.5), random.between(-0.5, 0.5)];
        if !is_built {
            return None;
        }

        let plot = style.plot.map(|side| side as f64);
        // Counted from the grid, so that the place on the plot stays the same to the
        // last digit wherever the district is moved.
        let middle = [0, 1].map(|axis| corner[axis] as f64 + plot[axis] / 2.0);
        let on_plan = [0, 1].map(|axis| district.grid[axis] + middle[axis]);
        let turn = self.to_the_road(on_plan).unwrap_or(quarter as f64);
        let across = if turn % 180.0 == 0.0 {
            [width, depth]
        } else {
            [depth, width]
        };
        let at = [0, 1].map(|axis| {
            let room = (plot[axis] - across[axis] - 2.0 * MARGIN_M).max(0.0);
            let at = district.grid[axis] + tenth(middle[axis] + aside[axis] * room);
            // Adding leaves a hair, such as 99.44000000000001.
            libm::round(at * 1.0e6) / 1.0e6
        });
        Some(Building {
            district: district.id,
            from,
            preset: kind.preset,
            size: [width, depth, tenth(f64::from(storeys) * style.storey_m)],
            at,
            turn,
        })
    }

    /// The quarter turn that has the front, which is forward, to the nearest road.
    fn to_the_road(&self, at: Point) -> Option<f64> {
        let lines = self
            .plan
            .roads
            .iter()
            .flat_map(|it| checks::lines(&it.points));
        let places = lines.map(|line| shape::nearest_on_line(at, line));
        let (far, place) = places
            .map(|place| (shape::distance(at, place), place))
            .min_by(|a, b| a.0.total_cmp(&b.0))?;
        if far > FACES_M {
            return None;
        }
        let way = shape::minus(place, at);
        Some(match (way[0].abs() > way[1].abs(), way) {
            (true, [x, _]) if x > 0.0 => 90.0,
            (true, _) => 270.0,
            (false, [_, y]) if y < 0.0 => 180.0,
            (false, _) => 0.0,
        })
    }

    fn is_free(&self, it: &Building, district: &District, earlier: &[District]) -> bool {
        let on = it.on();
        let is_on = |road: &Road| {
            let reach = road.width / 2.0 + PAVEMENT_M;
            checks::lines(&road.points).any(|line| on.distance_to_line(line) < reach)
        };
        on.is_within(&district.outline)
            // Where two districts overlap, the first one has the ground.
            && !earlier.iter().any(|other| on.touches(&other.outline))
            && !self.full.iter().any(|other| on.overlaps(other))
            && !self.plan.roads.iter().any(is_on)
            && self.land.is_none_or(|land| checks::bad_ground(&on, land).is_none())
    }
}

/// To 10 cm, so that a building that is kept has short numbers in the file.
fn tenth(it: f64) -> f64 {
    libm::round(it * 10.0) / 10.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Thing, from_text, to_text};

    const PORT_VEYRA: &str = include_str!("../samples/port_veyra.settlement");

    fn square(id: Id, used_for: Use, [x, y]: Point, side: f64) -> District {
        District {
            id,
            used_for,
            density: 1.0,
            storeys: [1, 6],
            outline: vec![[x, y], [x + side, y], [x + side, y + side], [x, y + side]],
            ..District::default()
        }
    }

    fn town() -> Settlement {
        Settlement {
            seed: 9,
            districts: vec![
                square(1, Use::Homes, [0.0, 0.0], 300.0),
                square(2, Use::Trade, [250.0, 0.0], 300.0),
                square(3, Use::Industry, [0.0, 320.0], 400.0),
                square(4, Use::Defence, [-300.0, 0.0], 200.0),
                square(5, Use::Port, [-300.0, 320.0], 200.0),
                square(6, Use::Green, [600.0, 0.0], 200.0),
            ],
            roads: vec![Road {
                id: 7,
                points: vec![[-300.0, 40.0], [150.0, 60.0], [150.0, 700.0]],
                ..Road::default()
            }],
            things: vec![Thing {
                id: 8,
                preset: "pad_large".into(),
                at: [60.0, 200.0],
                turn: 20.0,
                ..Thing::default()
            }],
            ..Settlement::default()
        }
    }

    /// These are not in any file. Other ones here means other towns in every game.
    #[test]
    fn a_seed_gives_the_same_buildings_for_ever() {
        let plan = from_text(PORT_VEYRA).unwrap().settlement;
        let made = buildings(&plan, None);
        let short = |it: &Building| {
            let ([w, d, h], [x, y]) = (it.size, it.at);
            format!(
                "{} {} {w}x{d}x{h} at {x},{y} {}",
                it.from, it.preset, it.turn
            )
        };
        let made: Vec<String> = made.iter().map(short).collect();
        assert_eq!(
            made,
            [
                "2:88:60 house 11.1x9.8x6.4 at 96.4,67.9 180",
                "2:88:80 house 14.6x8.9x3.2 at 100.5,92.2 180",
                "2:66:100 house 10.1x11.8x9.6 at 76.2,110.7 0",
                "2:88:100 house 14.3x9.7x6.4 at 101.8,109.8 90",
                "2:110:100 house 12.5x11.5x9.6 at 119.8,112.4 180",
                "2:88:120 house 12.5x9.3x9.6 at 103.3,131.4 90",
            ]
        );
    }

    #[test]
    fn buildings_stand_free_and_inside() {
        let plan = town();
        let made = buildings(&plan, None);
        let stands = checks::stands(&plan);
        for (at, it) in made.iter().enumerate() {
            let on = it.on();
            let own = plan.districts.iter().find(|d| d.id == it.district).unwrap();
            assert!(on.is_within(&own.outline), "{it:?}");
            assert!(!on.overlaps(&stands[0].on), "{it:?}");
            let next = made[at + 1..].iter().find(|other| on.overlaps(&other.on()));
            assert!(next.is_none(), "{it:?} {next:?}");
            for line in checks::lines(&plan.roads[0].points) {
                assert!(on.distance_to_line(line) >= 6.0, "{it:?}");
            }
        }
        for id in 1..=5 {
            assert!(made.iter().any(|it| it.district == id), "none in {id}");
        }
        assert!(made.iter().all(|it| it.district != 6), "green stays green");
        let kinds: BTreeSet<_> = made.iter().map(|it| it.preset).collect();
        assert_eq!(kinds.len(), 9, "{kinds:?}");
        assert!(kinds.iter().all(|key| crate::preset(key).is_some()));
    }

    #[test]
    fn every_kind_fits_on_its_plot_either_way_round() {
        for used_for in Use::ALL {
            let Some(style) = style(&used_for) else {
                continue;
            };
            let room = style.plot[0].min(style.plot[1]) as f64 - 2.0 * MARGIN_M;
            for kind in style.kinds {
                assert!(kind.width[1].max(kind.depth[1]) <= room, "{}", kind.preset);
            }
            assert!(style.kinds.iter().any(|kind| kind.from_storeys == 1));
        }
    }

    #[test]
    fn what_changes_in_one_place_changes_nothing_elsewhere() {
        let mut plan = town();
        let before = buildings(&plan, None);
        // The first district grows to the back; the road goes.
        plan.districts[0].outline[0] = [0.0, -100.0];
        plan.districts[0].outline[1] = [300.0, -100.0];
        plan.things.clear();
        let after = buildings(&plan, None);
        assert!(after.len() > before.len());
        assert!(before.iter().all(|it| after.contains(it)));
        // Another number for one district changes only that one.
        plan.districts[2].density = 0.3;
        let thinner = buildings(&plan, None);
        let of = |all: &[Building], id| -> Vec<Building> {
            all.iter().filter(|it| it.district == id).cloned().collect()
        };
        assert!(of(&thinner, 3).len() < of(&after, 3).len());
        assert!(of(&thinner, 3).iter().all(|it| after.contains(it)));
        assert_eq!(of(&thinner, 1), of(&after, 1));
    }

    #[test]
    fn a_district_that_moves_takes_its_buildings_along() {
        for by in [
            [-1_000.3, 57.1],
            [3.04, 0.0],
            [0.05, -0.06],
            [777.77, 1_234.56],
        ] {
            moves_along(by);
        }
    }

    fn moves_along(by: Point) {
        let mut plan = town();
        plan.roads.clear();
        plan.things.clear();
        // Alone, so that no other district is in the way.
        plan.districts = vec![plan.districts.remove(3)];
        let before = buildings(&plan, None);
        let district = &mut plan.districts[0];
        district.grid = by;
        for corner in &mut district.outline {
            *corner = [corner[0] + by[0], corner[1] + by[1]];
        }
        let of = |all: Vec<Building>| all.into_iter().filter(|it| it.district == 4);
        let (before, after): (Vec<_>, Vec<_>) =
            (of(before).collect(), of(buildings(&plan, None)).collect());
        assert!(!before.is_empty());
        assert_eq!(before.len(), after.len());
        for (a, b) in before.iter().zip(&after) {
            assert_eq!(
                (&a.from, a.preset, a.size, a.turn),
                (&b.from, b.preset, b.size, b.turn)
            );
            let off = shape::distance([a.at[0] + by[0], a.at[1] + by[1]], b.at);
            assert!(off < 1.0e-6, "{a:?} {b:?}");
        }
    }

    #[test]
    fn spots_stay_free() {
        let mut plan = town();
        plan.roads.clear();
        plan.things.clear();
        let under = buildings(&plan, None).remove(7);
        for preset in ["spot_player", "spot_vehicle"] {
            plan.things = vec![Thing {
                id: 8,
                preset: preset.into(),
                at: under.at,
                ..Thing::default()
            }];
            let spot = checks::stands(&plan)[0].on;
            let made = buildings(&plan, None);
            assert!(!made.is_empty() && made.iter().all(|it| !it.on().overlaps(&spot)));
        }
    }

    #[test]
    fn a_touched_building_stays_and_a_deleted_one_does_not_come_back() {
        let mut plan = town();
        let before = buildings(&plan, None);
        let mut kept = Kept::from(before[3].clone());
        assert_eq!(kept.from, before[3].from);
        // It is moved onto another one, which makes room.
        kept.at = before[10].at;
        plan.kept.push(kept);
        plan.gone.push(before[5].from.clone());
        let after = buildings(&plan, None);
        for (at, it) in before.iter().enumerate() {
            let on = it.on();
            let kept = &plan.kept[0];
            let kept = Footprint::new(kept.at, kept.turn, [kept.size[0], kept.size[1]]);
            let stays = at != 3 && at != 5 && !on.overlaps(&kept);
            assert_eq!(after.contains(it), stays, "{it:?}");
        }
        assert!(!after.contains(&before[10]));
    }

    #[test]
    fn another_seed_leaves_locked_districts_alone() {
        let mut plan = town();
        let of = |plan: &Settlement, id| -> Vec<Building> {
            let all = buildings(plan, None).into_iter();
            all.filter(|it| it.district == id).collect()
        };
        let (one, four) = (of(&plan, 1), of(&plan, 4));
        plan.districts[0].locked = true;
        set_seed(&mut plan, 10);
        set_seed(&mut plan, 11);
        // Also after it was saved.
        let mut plan = from_text(&to_text(&plan).unwrap()).unwrap().settlement;
        assert_eq!(of(&plan, 1), one);
        assert_ne!(of(&plan, 4), four);
        // Not locked any more, it goes with the others next time.
        plan.districts[0].locked = false;
        assert_eq!(of(&plan, 1), one);
        set_seed(&mut plan, 12);
        assert_ne!(of(&plan, 1), one);
        assert_eq!(plan.districts[0].seed, None);
        set_seed(&mut plan, 9);
        assert_eq!(of(&plan, 1), one);
    }

    #[test]
    fn fronts_look_to_the_road() {
        let mut plan = town();
        plan.districts.truncate(1);
        plan.things.clear();
        plan.roads[0].points = vec![[150.0, 0.0], [150.0, 300.0]];
        for it in buildings(&plan, None) {
            let far = it.at[0] - 150.0;
            if far.abs() < 50.0 {
                assert_eq!(it.turn, if far < 0.0 { 90.0 } else { 270.0 }, "{it:?}");
            }
        }
    }

    struct Coast;

    impl Land for Coast {
        fn height_m(&self, at: Point) -> f64 {
            // The sea on the left, a cliff on the right.
            if at[0] > 200.0 { at[0] } else { at[0] - 100.0 }
        }
        fn has_sea(&self) -> bool {
            true
        }
    }

    #[test]
    fn nothing_is_built_in_the_sea_or_on_a_slope() {
        let mut plan = town();
        plan.districts.truncate(1);
        assert!(buildings(&plan, Some(&Coast)).is_empty());
        struct Bay;
        impl Land for Bay {
            fn height_m(&self, at: Point) -> f64 {
                if at[0] < 100.0 { -1.0 } else { 3.0 }
            }
            fn has_sea(&self) -> bool {
                true
            }
        }
        let dry = buildings(&plan, Some(&Bay));
        assert!(!dry.is_empty() && dry.iter().all(|it| it.at[0] > 100.0));
    }

    #[test]
    fn numbers_that_make_no_sense_do_no_harm() {
        let mut plan = town();
        plan.districts[0].storeys = [9, 0];
        plan.districts[1].density = f64::NAN;
        plan.districts[2].outline = vec![[f64::NAN, 0.0], [1.0e300, 0.0], [0.0, f64::INFINITY]];
        plan.districts[3].outline.clear();
        plan.districts[4].outline = vec![[0.0, 0.0], [1.0e9, 0.0], [0.0, 1.0e9]];
        let made = buildings(&plan, None);
        assert!(!made.is_empty() && made.iter().all(|it| it.district == 1));
        assert!(made.iter().all(|it| it.size[2] <= 9.0 * 3.2 + 0.1));
    }
}
