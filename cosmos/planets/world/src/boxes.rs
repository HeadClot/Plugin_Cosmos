//! A planet's biomes as boxes of climate and height, for ground that takes a short
//! list of rules in place of the climate chart.
//!
//! Voxel ground tries at most [`RULES`] rules in order, each a range of
//! temperature, moisture, height and slope. The borders on the chart are slanted,
//! and a planet may have more biomes than that. So the climates that the planet
//! really has are cut in two, again and again, where that tells its biomes apart
//! best, until the rules are used up. What gets no box of its own is merged into
//! what lies in its place, and [`Boxes::merged`] says so.
//!
//! Biomes that lie in patches come first, as rules of their own, and the boxes sort
//! what is under them. Voxel ground has patches of the same size and amount, but
//! not at the same places. What was painted, and latitudes, are seen only as far
//! as climate and height tell them apart.
//!
//! The same planet gives the same boxes on every computer.

use glam::DVec3;

use crate::{Biome, Ground, LAYERS, Patches, Recipe, SLOTS, Special, TileId};

/// The most rules that voxel ground takes.
pub const RULES: usize = 16;
/// One of them is for the rock under everything.
const FOR_SURFACE: usize = RULES - 1;
/// Patches get no more rules than this: the ground under them needs the rest.
const FOR_PATCHES: usize = 6;
/// A biome in patches with less of the planet than this gets no rule.
const LEAST_PATCHES: f64 = 0.005;
/// The part of a biome's places that may be colder, or warmer, than its rule says
/// when only the latitude says where it is.
const STRAY: f64 = 0.03;
/// Places along each side of the cube's faces that are looked at.
const SIDE: usize = 64;
/// How fine the ground is that is looked at, in metres. Biomes do not depend on it.
const SPACING: f64 = 1.0e4;
/// Cuts are at whole steps: 1 °C, one part of moisture in 100, 25 m.
const STEPS: [f64; 3] = [1.0, 1.0, 25.0];
/// A cut that sorts less than this part of the planet is not worth a rule.
const LEAST_GAIN: f64 = 1.0e-4;
/// Everywhere.
const ANY: [f64; 2] = [f64::NEG_INFINITY, f64::INFINITY];
/// Borders are steeper than any slope.
const ANY_SLOPE: [f64; 2] = [0.0, 90.0];

/// From and to in °C, in moisture of 0 to 100, and in metres above the planet's
/// radius. A side without an end is infinite.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Range {
    pub temperature_c: [f64; 2],
    pub moisture: [f64; 2],
    pub height_m: [f64; 2],
}

/// The part of all climates and heights that one biome gets.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClimateBox {
    pub slot: u8,
    pub range: Range,
}

/// A biome that lies in patches over the others.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PatchBox {
    pub slot: u8,
    pub range: Range,
    pub patches: Patches,
}

/// One rule for the surface. The first in the list that holds counts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rule {
    pub slot: u8,
    /// Which of the biome's layers. `None`: it has none, and shows its colour on
    /// the map.
    pub layer: Option<usize>,
    pub range: Range,
    pub slope_deg: [f64; 2],
    /// Only in patches like these.
    pub patches: Option<Patches>,
}

/// A biome that has no box.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Merged {
    pub slot: u8,
    /// What is shown over most of its places.
    pub into: u8,
    /// Its part of the planet, 0 to 1.
    pub share: f64,
}

/// See the module.
#[derive(Clone, Debug, PartialEq)]
pub struct Boxes {
    /// These lie over the boxes, the first on top.
    pub patches: Vec<PatchBox>,
    /// They fill all climates and do not overlap. None when the planet has nothing
    /// but patches.
    pub boxes: Vec<ClimateBox>,
    /// The largest first.
    pub merged: Vec<Merged>,
    /// How many biomes the planet has somewhere.
    pub biomes: usize,
    /// The part of the planet that shows the biome it should, 0 to 1. Patches count
    /// as if they were at the same places, but not where they cover what should lie
    /// on top of them.
    pub right: f64,
}

/// A place on the planet: its steps of temperature, moisture and height.
struct Spot {
    up: DVec3,
    at: [i64; 3],
    /// The biome there, but for patches that have a rule.
    slot: u8,
    /// The biome of the patch over it.
    patch: Option<u8>,
    /// The part of it that patches cover which should lie below, 0 to 1.
    covered: f64,
    area: f64,
}

/// A part of all climates and what is in it.
struct Leaf {
    /// In steps. From is inside, to is not.
    from: [i64; 3],
    to: [i64; 3],
    spots: Vec<Spot>,
    slot: u8,
    /// The best cut, unless there is none or no room for it.
    cut: Option<Cut>,
    /// Leaves that were one before share all but the last of these.
    path: Vec<bool>,
}

#[derive(Clone, Copy)]
struct Cut {
    axis: usize,
    /// The first step that is on the upper side.
    at: i64,
    gain: f64,
}

impl Boxes {
    pub fn new(recipe: &Recipe, ground: &Ground) -> Self {
        let mut spots = spots(ground);
        let mut shares = [0.0; SLOTS];
        for spot in &spots {
            shares[usize::from(spot.slot)] += spot.area;
        }
        let (patches, bare) = patches(recipe, ground, &mut spots, &shares);
        // What is under the patches counts from here on.
        let mut under = [0.0; SLOTS];
        for spot in &spots {
            under[usize::from(spot.slot)] += spot.area;
        }
        // A small biome is worth more than its area, or only the borders of the
        // largest ones would get better.
        let worth = under.map(|share| if share > 0.0 { 1.0 / share.sqrt() } else { 0.0 });
        let costs = costs(recipe);
        let used: usize = patches.iter().map(|it| costs[usize::from(it.slot)]).sum();
        let left = FOR_SURFACE - used;

        let Some(whole) = Leaf::new([i64::MIN; 3], [i64::MAX; 3], spots, Vec::new(), &worth) else {
            return Self::told(patches, &[], &bare, &shares);
        };
        let mut leaves = vec![whole];
        while let Some((next, cut)) = best(&leaves) {
            let halves = leaves[next].halves(cut, &worth);
            let Some(halves) = halves else {
                leaves[next].cut = None;
                continue;
            };
            let was = leaves.splice(next..=next, halves).next();
            if cost(&leaves, &costs) > left
                && let Some(mut was) = was
            {
                was.cut = None;
                leaves.splice(next..next + 2, [was]);
            }
        }
        while let Some(at) = same_halves(&leaves) {
            let upper = leaves.remove(at + 1);
            leaves[at].to = upper.to;
            leaves[at].path.pop();
            leaves[at].spots.extend(upper.spots);
        }
        Self::told(patches, &leaves, &bare, &shares)
    }

    /// `bare` are the places with a patch and nothing under it.
    fn told(patches: Vec<PatchBox>, leaves: &[Leaf], bare: &[Spot], shares: &[f64; SLOTS]) -> Self {
        let mut over = [[0.0; SLOTS]; SLOTS];
        for spot in bare {
            let slot = usize::from(spot.patch.unwrap_or(spot.slot));
            over[slot][slot] += spot.area;
        }
        for leaf in leaves {
            for spot in &leaf.spots {
                let is = spot.patch.unwrap_or(spot.slot);
                let shown = spot.patch.unwrap_or(leaf.slot);
                over[usize::from(is)][usize::from(shown)] += spot.area * (1.0 - spot.covered);
            }
        }
        let has_box = |slot: usize| {
            let mut shown = leaves.iter().map(|leaf| leaf.slot);
            shown.any(|it| usize::from(it) == slot)
                || patches.iter().any(|it| usize::from(it.slot) == slot)
        };
        let there = (0..SLOTS).filter(|slot| shares[*slot] > 0.0);
        let mut merged: Vec<Merged> = there
            .clone()
            .filter(|slot| !has_box(*slot))
            .map(|slot| Merged {
                slot: slot as u8,
                into: largest(&over[slot]),
                share: shares[slot],
            })
            .collect();
        merged.sort_by(|a, b| b.share.total_cmp(&a.share));
        let boxes = leaves.iter().map(|leaf| ClimateBox {
            slot: leaf.slot,
            range: leaf.range(),
        });
        let biomes = there.count();
        Self {
            patches,
            boxes: boxes.collect(),
            merged,
            biomes,
            right: if biomes > 0 {
                (0..SLOTS).map(|slot| over[slot][slot]).sum()
            } else {
                1.0
            },
        }
    }

    /// The biome that is shown in a climate at a height, under any patches. `None` for a planet
    /// without biomes.
    pub fn slot_at(&self, temperature_c: f64, moisture: f64, height_m: f64) -> Option<u8> {
        let at = [temperature_c, moisture, height_m];
        let is_in = |it: &&ClimateBox| it.range.holds(at);
        self.boxes.iter().find(is_in).map(|it| it.slot)
    }

    /// The rules for the surface, the one that counts first. At most
    /// [`RULES`] less the one for the rock below.
    pub fn rules(&self, recipe: &Recipe) -> Vec<Rule> {
        let over = self.patches.iter();
        let over = over.map(|it| (it.slot, it.range, Some(it.patches)));
        let boxes = self.boxes.iter().map(|it| (it.slot, it.range, None));
        let mut out = Vec::new();
        for (slot, range, patches) in over.chain(boxes) {
            let rule = |layer, slope_deg| Rule {
                slot,
                layer,
                range,
                slope_deg,
                patches,
            };
            let shown = biome(recipe, slot).map(shown_layers).unwrap_or_default();
            if shown.is_empty() {
                out.push(rule(None, ANY_SLOPE));
            }
            out.extend(
                shown
                    .iter()
                    .map(|(layer, slope)| rule(Some(*layer), *slope)),
            );
        }
        out
    }
}

impl Range {
    fn holds(&self, at: [f64; 3]) -> bool {
        let ranges = [self.temperature_c, self.moisture, self.height_m];
        at.iter()
            .zip(ranges)
            .all(|(at, [from, to])| (from..to).contains(at))
    }
}

impl Spot {
    /// The middle of its steps, in units.
    fn middle(&self) -> [f64; 3] {
        std::array::from_fn(|axis| (self.at[axis] as f64 + 0.5) * STEPS[axis])
    }
}

impl Leaf {
    fn new(
        from: [i64; 3],
        to: [i64; 3],
        mut spots: Vec<Spot>,
        path: Vec<bool>,
        worth: &[f64; SLOTS],
    ) -> Option<Self> {
        if spots.is_empty() {
            return None;
        }
        let mut areas = [0.0; SLOTS];
        for spot in &spots {
            areas[usize::from(spot.slot)] += spot.area;
        }
        let cut = best_cut(&mut spots, worth);
        Some(Self {
            from,
            to,
            spots,
            slot: largest(&areas),
            cut,
            path,
        })
    }

    fn halves(&mut self, cut: Cut, worth: &[f64; SLOTS]) -> Option<[Self; 2]> {
        // Copied, for it comes back when there are not enough rules.
        let part = |upper: bool| {
            let spots = self
                .spots
                .iter()
                .filter(|spot| (spot.at[cut.axis] >= cut.at) == upper);
            let spots = spots.map(|spot| Spot { ..*spot }).collect();
            let (mut from, mut to) = (self.from, self.to);
            if upper {
                from[cut.axis] = cut.at;
            } else {
                to[cut.axis] = cut.at;
            }
            let mut path = self.path.clone();
            path.push(upper);
            Self::new(from, to, spots, path, worth)
        };
        Some([part(false)?, part(true)?])
    }

    fn range(&self) -> Range {
        let side = |axis: usize| {
            let end = |step: i64| match step {
                i64::MIN => f64::NEG_INFINITY,
                i64::MAX => f64::INFINITY,
                step => step as f64 * STEPS[axis],
            };
            [end(self.from[axis]), end(self.to[axis])]
        };
        Range {
            temperature_c: side(0),
            moisture: side(1),
            height_m: side(2),
        }
    }
}

/// Places all over the planet, each with the part of it that it stands for.
fn spots(ground: &Ground) -> Vec<Spot> {
    let mut out = Vec::with_capacity(6 * SIDE * SIDE);
    let mut all = 0.0;
    for face in 0..6 {
        for i in 0..SIDE * SIDE {
            let at = [i % SIDE, i / SIDE].map(|cell| (cell as f64 + 0.5) / SIDE as f64);
            let up = TileId::root(face).up(at);
            let sample = ground.near(up, 0.0).sample(up, SPACING);
            let Some(slot) = sample.main_biome() else {
                continue;
            };
            let felt = [sample.temperature_c, sample.moisture, sample.height_m];
            let steps: [f64; 3] = std::array::from_fn(|axis| (felt[axis] / STEPS[axis]).floor());
            let area = area(up);
            all += area;
            out.push(Spot {
                up,
                at: steps.map(|step| step as i64),
                slot,
                patch: None,
                covered: 0.0,
                area,
            });
        }
    }
    out.iter_mut().for_each(|spot| spot.area /= all);
    out
}

/// The biomes that lie in patches and get rules for it, the one on top first. Their
/// places in `spots` become those of what is under them. Those with nothing under
/// them come back on their own.
fn patches(
    recipe: &Recipe,
    ground: &Ground,
    spots: &mut Vec<Spot>,
    shares: &[f64; SLOTS],
) -> (Vec<PatchBox>, Vec<Spot>) {
    let costs = costs(recipe);
    let mut all: Vec<_> = recipe
        .biomes
        .iter()
        .filter(|(_, biome)| usize::from(biome.slot) < SLOTS && biome.place.is_none())
        // Of several with one slot, the ground has only the first.
        .filter(|(_, it)| biome(recipe, it.slot).is_some_and(|first| std::ptr::eq(first, *it)))
        .filter_map(|(id, biome)| {
            let special = biome.special.as_ref()?;
            let patches = special.patches.filter(|it| it.size_m > 0.0)?;
            let share = shares[usize::from(biome.slot)];
            (share >= LEAST_PATCHES).then_some((share, id, biome.slot, special, patches))
        })
        .collect();
    all.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut left = FOR_PATCHES;
    all.retain(|(_, _, slot, ..)| {
        let has_room = costs[usize::from(*slot)] <= left;
        if has_room {
            left -= costs[usize::from(*slot)];
        }
        has_room
    });
    if all.is_empty() {
        return (Vec::new(), Vec::new());
    }
    // As the ground lays them over each other: of two alike the later one is on top.
    all.sort_by_key(|(_, id, _, special, _)| (special.order, std::cmp::Reverse(*id)));

    let mut under = recipe.clone();
    under
        .biomes
        .retain(|_, biome| all.iter().all(|(_, _, slot, ..)| *slot != biome.slot));
    let under = Ground::new(&under, ground.radius(), Some(ground.seed()));
    let out: Vec<PatchBox> = all
        .iter()
        .map(|(_, id, slot, special, patches)| {
            let over = above(recipe, id, special);
            PatchBox {
                slot: *slot,
                range: patch_range(ground, spots, *slot, special, &over),
                patches: *patches,
            }
        })
        .collect();
    // Patches come before all boxes, so they cover what the ground has on top of them.
    for ((_, id, _, special, _), patch) in all.iter().zip(&out) {
        let over: Vec<u8> = above(recipe, id, special)
            .into_iter()
            .map(|(slot, _)| slot)
            .filter(|slot| out.iter().all(|patch| patch.slot != *slot))
            .collect();
        for spot in spots.iter_mut() {
            if over.contains(&spot.slot) && patch.range.holds(spot.middle()) {
                let left = 1.0 - patch.patches.amount.clamp(0.0, 1.0);
                spot.covered = 1.0 - (1.0 - spot.covered) * left;
            }
        }
    }
    let mut bare = Vec::new();
    for mut spot in std::mem::take(spots) {
        if out.iter().any(|patch| patch.slot == spot.slot) {
            spot.patch = Some(spot.slot);
            let sample = under.near(spot.up, 0.0).sample(spot.up, SPACING);
            let Some(slot) = sample.main_biome() else {
                bare.push(spot);
                continue;
            };
            spot.slot = slot;
        }
        spots.push(spot);
    }
    (out, bare)
}

/// The special biomes that the ground lays over the one called `id`, by slot.
fn above<'a>(recipe: &'a Recipe, id: &str, special: &Special) -> Vec<(u8, &'a Special)> {
    let rank = |order: i32, id: &str| (order, std::cmp::Reverse(id.to_owned()));
    let own = rank(special.order, id);
    let all = recipe.biomes.iter();
    let all = all.filter_map(|(id, biome)| Some((id, biome.slot, biome.special.as_ref()?)));
    all.filter(|(id, _, special)| rank(special.order, id) < own)
        .map(|(_, slot, special)| (slot, special))
        .collect()
}

/// Where the patches of `slot` are, less what lies over them as far as a range can
/// say it.
fn patch_range(
    ground: &Ground,
    spots: &[Spot],
    slot: u8,
    special: &Special,
    over: &[(u8, &Special)],
) -> Range {
    let [mut low, mut high] = special.altitude_m.unwrap_or(ANY);
    // No ground is lower or higher than this.
    let [lowest, highest] = ground.range().map(|height| height - ground.sea_level());
    for (_, over) in over {
        if over.latitude_deg.is_some() || over.patches.is_some() {
            continue;
        }
        let Some([from, to]) = over.altitude_m else {
            continue;
        };
        if to >= high.min(highest) {
            high = high.min(from);
        } else if from <= low.max(lowest) {
            low = low.max(to);
        }
    }
    let mut range = Range {
        temperature_c: ANY,
        moisture: ANY,
        // Heights go from the planet's radius, altitudes from the sea.
        height_m: [low + ground.sea_level(), high + ground.sea_level()],
    };
    // A latitude is told by its warmth, as far as it goes.
    let is_over = |spot: &Spot| {
        let mut caps = over.iter().filter(|(_, over)| over.latitude_deg.is_some());
        caps.any(|(slot, _)| *slot == spot.slot) && range.holds(spot.middle())
    };
    if special.latitude_deg.is_some() || spots.iter().any(is_over) {
        range.temperature_c = usual_warmth(spots.iter().filter(|spot| spot.slot == slot));
    }
    range
}

/// From the coldest to the warmest of the places, but for a few.
fn usual_warmth<'a>(places: impl Iterator<Item = &'a Spot>) -> [f64; 2] {
    let mut steps: Vec<i64> = places.map(|spot| spot.at[0]).collect();
    steps.sort_unstable();
    let stray = (steps.len() as f64 * STRAY) as usize;
    let (coldest, warmest) = (steps[stray], steps[steps.len() - 1 - stray]);
    [coldest, warmest + 1].map(|step| step as f64 * STEPS[0])
}

/// How much of the planet a place on the cube's faces stands for, all but the
/// unit: places are at even angles, which are closer together at the corners.
fn area(up: DVec3) -> f64 {
    let across = up.abs();
    let most = across.max_element();
    // Two of the three are the sides of the face, and the third gives 2.
    let sides = (across / most).to_array().map(|side| 1.0 + side * side);
    sides[0] * sides[1] * sides[2] * most * most * most
}

fn largest(areas: &[f64; SLOTS]) -> u8 {
    let mut best = 0;
    for slot in 1..SLOTS {
        if areas[slot] > areas[best] {
            best = slot;
        }
    }
    best as u8
}

/// How mixed so much of each biome is: 0 for one alone.
fn mix(areas: &[f64; SLOTS]) -> f64 {
    let all: f64 = areas.iter().sum();
    let squares: f64 = areas.iter().map(|area| area * area).sum();
    if all > 0.0 { all - squares / all } else { 0.0 }
}

/// Where a cut leaves both sides the least mixed.
fn best_cut(spots: &mut [Spot], worth: &[f64; SLOTS]) -> Option<Cut> {
    let mut all = [0.0; SLOTS];
    for spot in spots.iter() {
        let slot = usize::from(spot.slot);
        all[slot] += spot.area * worth[slot];
    }
    let before = mix(&all);
    let mut best: Option<Cut> = None;
    for axis in 0..STEPS.len() {
        // Places at the same step stay as they were, so sums are always the same.
        spots.sort_by_key(|spot| spot.at[axis]);
        let (mut low, mut high) = ([0.0; SLOTS], all);
        let mut last = None;
        for spot in spots.iter() {
            let step = spot.at[axis];
            if last.is_some_and(|last| last != step) {
                let gain = before - mix(&low) - mix(&high);
                if gain > best.map_or(LEAST_GAIN, |best| best.gain) {
                    best = Some(Cut {
                        axis,
                        at: step,
                        gain,
                    });
                }
            }
            last = Some(step);
            let slot = usize::from(spot.slot);
            let part = spot.area * worth[slot];
            low[slot] += part;
            high[slot] = (high[slot] - part).max(0.0);
        }
    }
    best
}

/// The leaf whose cut sorts the most.
fn best(leaves: &[Leaf]) -> Option<(usize, Cut)> {
    let mut best: Option<(usize, Cut)> = None;
    for (at, leaf) in leaves.iter().enumerate() {
        if let Some(cut) = leaf.cut
            && best.is_none_or(|(_, best)| cut.gain > best.gain)
        {
            best = Some((at, cut));
        }
    }
    best
}

/// Two halves of one leaf that turned out the same.
fn same_halves(leaves: &[Leaf]) -> Option<usize> {
    leaves.windows(2).position(|pair| {
        let [low, high] = pair else { return false };
        low.slot == high.slot
            && low.path.len() == high.path.len()
            && low.path[..low.path.len() - 1] == high.path[..high.path.len() - 1]
    })
}

/// How many rules the leaves need, with halves that are the same as one.
fn cost(leaves: &[Leaf], costs: &[usize; SLOTS]) -> usize {
    let mut left: Vec<(u8, &[bool])> = Vec::new();
    for leaf in leaves {
        let mut one = (leaf.slot, &leaf.path[..]);
        while let Some((slot, path)) = left.last()
            && *slot == one.0
            && path.len() == one.1.len()
            && !path.is_empty()
            && path[..path.len() - 1] == one.1[..path.len() - 1]
        {
            one.1 = &one.1[..one.1.len() - 1];
            left.pop();
        }
        left.push(one);
    }
    left.iter().map(|(slot, _)| costs[usize::from(*slot)]).sum()
}

fn biome(recipe: &Recipe, slot: u8) -> Option<&Biome> {
    recipe.biomes.values().find(|biome| biome.slot == slot)
}

/// How many rules each biome needs.
fn costs(recipe: &Recipe) -> [usize; SLOTS] {
    let layers = |slot: usize| biome(recipe, slot as u8).map_or(0, |it| shown_layers(it).len());
    std::array::from_fn(|slot| layers(slot).max(1))
}

/// The layers that can be seen, with their slopes. The first covers the others,
/// and the last lies everywhere.
fn shown_layers(biome: &Biome) -> Vec<(usize, [f64; 2])> {
    let mut out = Vec::new();
    // The game has room for so many, and leaves the others out.
    let used = &biome.layers[..biome.layers.len().min(LAYERS)];
    for (at, layer) in used.iter().enumerate().rev() {
        // The lowest layer shows wherever no other does, whatever it says.
        let slope = layer.slope_deg.filter(|_| at > 0).unwrap_or(ANY_SLOPE);
        out.push((at, slope));
        if slope == ANY_SLOPE {
            break;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Layer, Place, from_text};

    fn temperate() -> Recipe {
        from_text(include_str!("../starts/temperate.planet"))
            .unwrap()
            .recipe
    }

    fn boxes(recipe: &Recipe) -> Boxes {
        Boxes::new(recipe, &Ground::new(recipe, recipe.design_radius_m, None))
    }

    /// A planet of one biome, and what else it is given.
    fn with(places: &[(f64, f64)]) -> Recipe {
        let mut recipe = Recipe::bare();
        let bare = recipe.biomes["bare"].clone();
        for (at, (temperature_c, moisture)) in places.iter().enumerate() {
            let mut biome = bare.clone();
            biome.slot = at as u8;
            biome.place = Some(Place {
                temperature_c: *temperature_c,
                moisture: *moisture,
                ..Place::default()
            });
            recipe.biomes.insert(format!("b{at}"), biome);
        }
        recipe.biomes.remove("bare");
        (recipe.climate.equator_c, recipe.climate.pole_c) = (30.0, -30.0);
        recipe.climate.moisture = vec![[0.0, 90.0], [1.0, 10.0]];
        recipe
    }

    #[test]
    fn a_planet_of_one_biome_is_one_box() {
        let recipe = with(&[(10.0, 50.0)]);
        let boxes = boxes(&recipe);
        assert_eq!((boxes.boxes.len(), boxes.biomes), (1, 1));
        assert!((boxes.right - 1.0).abs() < 1.0e-9 && boxes.merged.is_empty());
        for at in [-1.0e6, 0.0, 1.0e6] {
            assert_eq!(boxes.slot_at(at, 0.0, at), Some(0));
        }
    }

    #[test]
    fn a_planet_without_biomes_has_no_boxes() {
        let mut recipe = Recipe::bare();
        recipe.biomes.clear();
        let boxes = boxes(&recipe);
        assert_eq!((boxes.biomes, boxes.right), (0, 1.0));
        assert!(boxes.boxes.is_empty() && boxes.patches.is_empty() && boxes.merged.is_empty());
        assert!(boxes.rules(&recipe).is_empty());
        assert_eq!(boxes.slot_at(0.0, 0.0, 0.0), None);
    }

    #[test]
    fn every_climate_is_in_one_box_and_the_rules_are_never_too_many() {
        let recipe = temperate();
        let boxes = boxes(&recipe);
        let rules = boxes.rules(&recipe);
        assert!(rules.len() <= FOR_SURFACE, "{}", rules.len());
        for temperature in -60..60 {
            for moisture in 0..=20 {
                for height in [-9000.0, -10.0, 10.0, 900.0, 9000.0] {
                    let at = [
                        f64::from(temperature) + 0.5,
                        f64::from(moisture) * 5.0,
                        height,
                    ];
                    let held = boxes.boxes.iter().filter(|it| it.range.holds(at));
                    assert_eq!(held.count(), 1, "{at:?}");
                }
            }
        }
    }

    #[test]
    fn the_sea_floor_is_told_apart_by_its_height() {
        let recipe = temperate();
        let boxes = boxes(&recipe);
        let floor = recipe.biomes["floor"].slot;
        assert_eq!(boxes.slot_at(15.0, 60.0, -3000.0), Some(floor));
        assert_ne!(boxes.slot_at(15.0, 60.0, 300.0), Some(floor));
    }

    #[test]
    fn with_too_many_biomes_the_rest_is_merged_and_told() {
        // Twenty along the climates of the planet, from its equator to its poles.
        let places: Vec<_> = (0..20)
            .map(|i| (30.0 - 3.0 * f64::from(i), 90.0 - 4.0 * f64::from(i)))
            .collect();
        let recipe = with(&places);
        let boxes = boxes(&recipe);
        assert!(boxes.biomes > FOR_SURFACE, "{}", boxes.biomes);
        let shown: std::collections::BTreeSet<_> = boxes.boxes.iter().map(|it| it.slot).collect();
        assert_eq!(shown.len() + boxes.merged.len(), boxes.biomes);
        // Every rule goes to another biome. With bands that slant, five of twenty
        // missing, more than half is as good as boxes get.
        assert_eq!(shown.len(), FOR_SURFACE);
        assert!(boxes.right > 0.5, "{}", boxes.right);
        for merged in &boxes.merged {
            assert!(shown.contains(&merged.into) && !shown.contains(&merged.slot));
            // Into a neighbour, not into something from the other end.
            assert!(merged.slot.abs_diff(merged.into) <= 2, "{merged:?}");
        }
        assert_eq!(boxes, self::boxes(&recipe));
    }

    #[test]
    fn steep_layers_come_before_what_they_lie_on() {
        let mut recipe = temperate();
        let boxes = boxes(&recipe);
        let rules = boxes.rules(&recipe);
        let grass = recipe.biomes["grass"].slot;
        let of_grass: Vec<_> = rules.iter().filter(|rule| rule.slot == grass).collect();
        assert_eq!(of_grass[0].layer, Some(1));
        assert!(of_grass[0].slope_deg[0] > 0.0);
        assert_eq!(
            (of_grass[1].layer, of_grass[1].slope_deg),
            (Some(0), ANY_SLOPE)
        );
        assert_eq!(of_grass[0].range, of_grass[1].range);

        // A layer that lies everywhere hides those under it, which need no rule.
        let layers = &mut recipe.biomes.get_mut("grass").unwrap().layers;
        layers[1].slope_deg = None;
        assert_eq!(shown_layers(&recipe.biomes["grass"]), [(1, ANY_SLOPE)]);
        recipe.biomes.get_mut("grass").unwrap().layers.clear();
        let bare = boxes.rules(&recipe);
        let bare: Vec<_> = bare.iter().filter(|rule| rule.slot == grass).collect();
        assert!(bare.iter().all(|rule| rule.layer.is_none()));
    }

    #[test]
    fn patches_are_rules_of_their_own_over_what_is_under_them() {
        // Half of the planet lies under patches, where climate says nothing of it.
        let mut recipe = with(&[(10.0, 50.0), (10.0, 50.0)]);
        let patches = Patches {
            size_m: 300_000.0,
            amount: 0.5,
        };
        let over = recipe.biomes.get_mut("b1").unwrap();
        over.place = None;
        over.special = Some(Special {
            patches: Some(patches),
            altitude_m: Some([-100.0, 90_000.0]),
            ..Special::default()
        });
        recipe.land.sea_level_m = 40.0;
        let boxes = boxes(&recipe);
        assert!(boxes.merged.is_empty(), "{:?}", boxes.merged);
        assert_eq!((boxes.boxes.len(), boxes.patches.len()), (1, 1));
        assert_eq!(boxes.patches[0].range.height_m, [-60.0, 90_040.0]);
        assert_eq!(boxes.slot_at(10.0, 50.0, 0.0), Some(0));
        let rules = boxes.rules(&recipe);
        assert_eq!((rules[0].slot, rules[0].patches), (1, Some(patches)));
        assert!(
            rules
                .iter()
                .skip(1)
                .any(|rule| rule.slot == 0 && rule.patches.is_none())
        );

        // Of two that are alike the ground has the later one on top.
        let mut twin = recipe.biomes["b1"].clone();
        twin.slot = 2;
        recipe.biomes.insert("b2".to_owned(), twin);
        let ground = Ground::new(&recipe, recipe.design_radius_m, None);
        let boxes = Boxes::new(&recipe, &ground);
        let order: Vec<_> = boxes.patches.iter().map(|it| it.slot).collect();
        assert_eq!(order, [2, 1]);
        let both = Special {
            order: 3,
            ..Special::default()
        };
        for id in ["b1", "b2"] {
            recipe.biomes.get_mut(id).unwrap().special = Some(Special {
                altitude_m: Some([-1.0e6, 1.0e6]),
                ..both.clone()
            });
        }
        let ground = Ground::new(&recipe, recipe.design_radius_m, None);
        let sample = ground.near(DVec3::X, 0.0).sample(DVec3::X, SPACING);
        assert_eq!(sample.main_biome(), Some(2));
    }

    /// Biome `id` lies in patches that cover half of what is there.
    fn in_patches(recipe: &mut Recipe, id: &str, special: Special) {
        let biome = recipe.biomes.get_mut(id).unwrap();
        biome.place = None;
        biome.special = Some(Special {
            patches: Some(Patches {
                size_m: 300_000.0,
                amount: 0.5,
            }),
            ..special
        });
    }

    #[test]
    fn a_planet_of_patches_alone_keeps_them() {
        let mut recipe = with(&[(10.0, 50.0)]);
        in_patches(&mut recipe, "b0", Special::default());
        let boxes = boxes(&recipe);
        assert_eq!((boxes.patches.len(), boxes.boxes.len()), (1, 0));
        assert_eq!((boxes.biomes, boxes.merged.len()), (1, 0));
        assert!((boxes.right - 1.0).abs() < 1.0e-9, "{}", boxes.right);
        assert!(!boxes.rules(&recipe).is_empty());
    }

    #[test]
    fn a_biome_that_the_planet_leaves_out_gets_no_patches() {
        let mut recipe = with(&[(10.0, 50.0), (10.0, 50.0)]);
        in_patches(&mut recipe, "b1", Special::default());
        recipe.biomes.get_mut("b1").unwrap().slot = 0;
        let twice = boxes(&recipe);
        assert!(twice.patches.is_empty(), "{:?}", twice.patches);
        assert_eq!(twice.biomes, 1);

        // Nor does it come up from under the one that has the slot.
        let mut recipe = with(&[(10.0, 50.0), (10.0, 50.0), (10.0, 50.0)]);
        in_patches(&mut recipe, "b0", Special::default());
        recipe.biomes.get_mut("b1").unwrap().slot = 0;
        let boxes = boxes(&recipe);
        assert_eq!(boxes.patches.len(), 1);
        assert!(
            boxes.boxes.iter().all(|it| it.slot == 2),
            "{:?}",
            boxes.boxes
        );
    }

    #[test]
    fn what_is_under_patches_is_that_of_the_same_seed() {
        let mut recipe = temperate();
        in_patches(&mut recipe, "grass", Special::default());
        let radius = recipe.design_radius_m;
        let other = Boxes::new(&recipe, &Ground::new(&recipe, radius, Some(77)));
        let mut seeded = recipe.clone();
        seeded.seed = 77;
        assert_eq!(other, boxes(&seeded));
        assert_ne!(other, boxes(&recipe));
    }

    #[test]
    fn patches_do_not_cover_what_lies_over_them() {
        let mut recipe = with(&[(10.0, 50.0), (10.0, 50.0), (10.0, 50.0)]);
        let below = Special {
            order: 3,
            ..Special::default()
        };
        in_patches(&mut recipe, "b1", below);
        let mut over = |special: Special| {
            let biome = recipe.biomes.get_mut("b2").unwrap();
            (biome.place, biome.special) = (None, Some(special));
            boxes(&recipe)
        };
        // Heights are cut out of them.
        let high = Special {
            altitude_m: Some([500.0, 99_999.0]),
            ..Special::default()
        };
        let peaks = over(high.clone());
        assert_eq!(peaks.patches[0].range.height_m[1], 500.0);
        // Over what lies below them they stay as they are.
        let peaks = over(Special { order: 9, ..high });
        assert_eq!(peaks.patches[0].range.height_m, ANY);

        // A cap at the poles is cold here, so patches end where it is warmer.
        let cap = Special {
            latitude_deg: Some([60.0, 90.0]),
            ..Special::default()
        };
        let cold = over(cap.clone());
        let [from, _] = cold.patches[0].range.temperature_c;
        assert!((-25.0..0.0).contains(&from), "{from}");
        assert!(cold.right > 0.9, "{}", cold.right);

        // Where it is as warm as everywhere, half of it is covered, which is told.
        (recipe.climate.equator_c, recipe.climate.pole_c) = (10.0, 10.0);
        (recipe.climate.lapse_c_per_km, recipe.climate.roughness) = (0.0, 0.0);
        recipe.biomes.get_mut("b2").unwrap().special = Some(cap);
        let covered = boxes(&recipe);
        assert!(covered.right < 0.94, "{}", covered.right);
    }

    #[test]
    fn layers_that_the_game_leaves_out_get_no_rule() {
        let mut biome = temperate().biomes["grass"].clone();
        let steep = |from: f64| Layer {
            slope_deg: Some([from, 90.0]),
            ..Layer::default()
        };
        biome.layers = (0..LAYERS).map(|at| steep(10.0 * at as f64)).collect();
        biome.layers.push(Layer::default());
        let shown: Vec<usize> = shown_layers(&biome).iter().map(|(at, _)| *at).collect();
        assert_eq!(shown, [3, 2, 1, 0]);
    }

    #[test]
    fn what_only_a_latitude_tells_apart_is_merged_if_nothing_else_does() {
        // The same climate and height everywhere, and a cap round the poles.
        let mut recipe = with(&[(10.0, 50.0), (10.0, 50.0)]);
        (recipe.climate.equator_c, recipe.climate.pole_c) = (10.0, 10.0);
        (recipe.climate.lapse_c_per_km, recipe.climate.roughness) = (0.0, 0.0);
        recipe.climate.moisture = vec![[0.0, 50.0], [1.0, 50.0]];
        (recipe.climate.sea_influence, recipe.land.relief_m) = (0.0, 0.0);
        let cap = recipe.biomes.get_mut("b1").unwrap();
        cap.place = None;
        cap.special = Some(Special {
            latitude_deg: Some([60.0, 90.0]),
            ..Special::default()
        });
        let boxes = boxes(&recipe);
        assert_eq!((boxes.boxes.len(), boxes.biomes), (1, 2));
        let [cap] = boxes.merged[..] else {
            panic!("{:?}", boxes.merged)
        };
        assert_eq!((cap.slot, cap.into), (1, 0));
        // 1 - sin 60 degrees.
        assert!((cap.share - 0.134).abs() < 0.01, "{}", cap.share);
        assert!((boxes.right + cap.share - 1.0).abs() < 1.0e-9);
    }
}
