//! The climate chart: temperature to the right, moisture up, and every point is
//! the nearest biome's.
//!
//! Places on it are parts of the chart, both 0 to 1 from its top left, or pixels
//! from there. Only [`Climate`] knows which way the values run.

use cosmos_planet::{Biome, Color, Ground, Layer, Paint, Place, Recipe, SLOTS};
use rayon::prelude::*;

use crate::edits::{MOISTURE, TEMPERATURE_C, known};
use crate::look::{View, colors, paint_color};
use crate::map::Map;

/// Dots across and down the picture of the biomes.
pub const SIZE: [usize; 2] = [400, 200];
/// Dots across and down the haze. On the usual scale each stands for half a degree
/// and one point of moisture.
pub const HAZE_SIZE: [usize; 2] = [200, 100];

/// How far a ring can be dragged, in steps of the chart.
pub const REACH: [f64; 2] = [0.0, 3.0];
/// The radius of the ring of a biome without any reach, in pixels, and how much
/// each step of reach adds.
const RING: f64 = 16.0;
const RING_STEP: f64 = 22.0;
/// How far from a dot's middle, and from a ring's line, the pointer still holds
/// it, in pixels.
const NEAR_DOT: f64 = 10.0;
const NEAR_RING: f64 = 5.0;

/// How light the picture is. A biome's own colour is kept for its dot, which has
/// to be seen on it, as has the haze.
const DARKER: f64 = 0.6;

/// How strong the haze is where a climate is rare and where it is common.
const HAZE: [f64; 2] = [0.15, 0.5];
/// The same under the sea, where the chart's biomes are often covered.
const HAZE_AT_SEA: f64 = 0.25;

/// A temperature and a moisture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Climate {
    pub temperature_c: f64,
    /// 0 to 100.
    pub moisture: f64,
}

/// The temperatures at the left and the right side of the chart, in °C.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scale([f64; 2]);

impl Scale {
    /// The usual one, or wider for a planet that is hotter or colder than that:
    /// its climates near the sea and all its dots are on its chart. What is
    /// colder, on high mountains, is at the side.
    pub fn of(recipe: &Recipe) -> Self {
        const STEP: f64 = 10.0;
        // Nearly as far as the climate strays from what the rules say.
        const MARGIN: f64 = 5.0;
        // As far as the inspector goes. A file can say more.
        const MOST: f64 = 1000.0;
        let climate = &recipe.climate;
        let ends = [climate.equator_c, climate.pole_c].into_iter();
        let ends = ends.flat_map(|end| [end - MARGIN, end + MARGIN]);
        let dots = dots(recipe)
            .into_iter()
            .map(|dot| dot.climate.temperature_c);
        let [low, high] = TEMPERATURE_C;
        let sound = ends.chain(dots).filter(|value| value.is_finite());
        let sound = sound.map(|value| value.clamp(-MOST, MOST));
        Self(sound.fold([low, high], |[low, high], value| {
            [
                low.min((value / STEP).floor() * STEP),
                high.max((value / STEP).ceil() * STEP),
            ]
        }))
    }

    pub fn ends(self) -> [f64; 2] {
        self.0
    }

    /// Round temperatures to write below the chart, at most `most`. Those too
    /// near a side are left out.
    pub fn marks(self, most: usize) -> Vec<f64> {
        let [low, high] = self.0;
        let mut steps = [20.0, 40.0, 50.0, 100.0, 200.0, 500.0].into_iter();
        let marks = |step: f64| -> Vec<f64> {
            let side = (high - low) * 0.05;
            let first = ((low + side) / step).ceil() as i64;
            let last = ((high - side) / step).floor() as i64;
            (first..=last).map(|at| at as f64 * step).collect()
        };
        steps
            .find_map(|step| Some(marks(step)).filter(|marks| marks.len() <= most))
            .unwrap_or_default()
    }
}

impl Default for Scale {
    fn default() -> Self {
        Self(TEMPERATURE_C)
    }
}

impl Climate {
    /// The climate at a part of the chart. Past its sides it is that of the side.
    pub fn at([x, y]: [f64; 2], scale: Scale) -> Self {
        let on = |[low, high]: [f64; 2], at: f64| low + (high - low) * at.clamp(0.0, 1.0);
        Self {
            temperature_c: on(scale.0, x),
            moisture: on(MOISTURE, 1.0 - y),
        }
    }

    /// Where it is on the chart. The other way of [`Self::at`].
    pub fn part(self, scale: Scale) -> [f64; 2] {
        let on = |[low, high]: [f64; 2], value: f64| ((value - low) / (high - low)).clamp(0.0, 1.0);
        [
            on(scale.0, self.temperature_c),
            1.0 - on(MOISTURE, self.moisture),
        ]
    }

    /// The nearest one in half steps, which are about as fine as a hand is.
    pub fn rounded(self) -> Self {
        // Zero has no sign.
        let half = |value: f64| (value * 2.0).round() / 2.0 + 0.0;
        Self {
            temperature_c: half(self.temperature_c),
            moisture: half(self.moisture),
        }
    }
}

/// A biome on the chart.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dot {
    pub slot: u8,
    pub climate: Climate,
    /// How much farther than its neighbours it spreads, in steps of the chart.
    pub reach: f64,
}

/// The biomes that have a place on the chart: those the ground knows, so of two
/// with one slot only the first.
pub fn dots(recipe: &Recipe) -> Vec<Dot> {
    let mut dots = Vec::new();
    for (_, biome) in known(recipe) {
        if let Some(place) = &biome.place {
            dots.push(Dot {
                slot: biome.slot,
                climate: Climate {
                    temperature_c: place.temperature_c,
                    moisture: place.moisture,
                },
                reach: place.reach.max(0.0),
            });
        }
    }
    dots
}

/// What of a biome the pointer holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grab {
    /// Its dot, by the biome's slot: where it grows.
    Dot(u8),
    /// Its ring: how far it reaches.
    Ring(u8),
}

/// The radius of the ring of a biome that reaches this far, in pixels.
pub fn ring(reach: f64) -> f64 {
    RING + reach.max(0.0) * RING_STEP
}

/// How far a biome reaches whose ring was dragged `by` pixels outward. A file can
/// say more than a drag can, and is not cut down to it by a small one.
pub fn reach_after(reach: f64, by: f64) -> f64 {
    let most = reach.max(REACH[1]);
    let to = (reach + by / RING_STEP).clamp(REACH[0], most);
    (to * 20.0).round() / 20.0
}

/// How far apart two places are, in pixels.
pub fn apart([ax, ay]: [f64; 2], [bx, by]: [f64; 2]) -> f64 {
    (ax - bx).hypot(ay - by)
}

/// Where a climate is on a chart of `size` pixels.
pub fn pixel(climate: Climate, scale: Scale, size: [f64; 2]) -> [f64; 2] {
    let [x, y] = climate.part(scale);
    [x * size[0], y * size[1]]
}

/// What there is to hold at a place on a chart of `size` pixels. Only the
/// `chosen` biome has a ring. A dot is easier to hold than a ring, and that of
/// the chosen biome lies on top of the others.
pub fn grab(
    dots: &[Dot],
    chosen: Option<u8>,
    scale: Scale,
    size: [f64; 2],
    at: [f64; 2],
) -> Option<Grab> {
    let far = |dot: &Dot| apart(pixel(dot.climate, scale, size), at);
    let is_chosen = |dot: &&Dot| Some(dot.slot) == chosen;
    let on_top = dots
        .iter()
        .filter(is_chosen)
        .find(|dot| far(dot) <= NEAR_DOT);
    let nearest = || {
        dots.iter()
            .filter(|dot| far(dot) <= NEAR_DOT)
            .min_by(|a, b| far(a).total_cmp(&far(b)))
    };
    if let Some(dot) = on_top.or_else(nearest) {
        return Some(Grab::Dot(dot.slot));
    }
    let chosen = dots.iter().find(is_chosen)?;
    let is_near = (far(chosen) - ring(chosen.reach)).abs() <= NEAR_RING;
    is_near.then_some(Grab::Ring(chosen.slot))
}

/// Everything the picture of the biomes depends on.
#[derive(Clone, Debug, PartialEq)]
pub struct Cells {
    dots: Vec<Dot>,
    colors: [Color; SLOTS],
    blend: f64,
    scale: Scale,
}

impl Cells {
    pub fn of(recipe: &Recipe, scale: Scale) -> Self {
        let dots = dots(recipe);
        let mut colors = colors(recipe, View::Biomes, None);
        // Another colour of a special biome changes nothing here.
        for (color, slot) in colors.iter_mut().zip(0..) {
            if !dots.iter().any(|dot| dot.slot == slot) {
                *color = Color::default();
            }
        }
        Self {
            dots,
            colors,
            blend: recipe.blend,
            scale,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.dots.is_empty()
    }

    /// The picture, rows from the top, each dot red, green, blue and opaque.
    /// `ground` is that of the same planet: it says what grows in a climate, and
    /// where two biomes mix there they do so here.
    pub fn picture(&self, ground: &Ground, [width, height]: [usize; 2]) -> Vec<u8> {
        let darker = |Color(parts): Color| {
            let [r, g, b] = parts.map(|part| (f64::from(part) * DARKER).round() as u8);
            [r, g, b, 255]
        };
        let nothing = darker(paint_color(Paint::Nothing));
        let whole = self.colors.map(darker);
        let light = self.colors.map(Color::linear);
        let pixel = |x: usize, y: usize| {
            let part = [
                (x as f64 + 0.5) / width as f64,
                (y as f64 + 0.5) / height as f64,
            ];
            let climate = Climate::at(part, self.scale);
            let shares = ground.climate_shares(climate.temperature_c, climate.moisture);
            let mut mixed = [0.0; 3];
            let mut any = false;
            for (slot, &share) in shares.iter().enumerate() {
                if share >= 1.0 {
                    return whole[slot];
                }
                if share > 0.0 {
                    any = true;
                    for (out, part) in mixed.iter_mut().zip(light[slot]) {
                        *out += part * share as f32;
                    }
                }
            }
            if any {
                darker(Color::from_linear(mixed))
            } else {
                nothing
            }
        };
        let mut out = vec![0; width * height * 4];
        out.par_chunks_mut((width * 4).max(1))
            .enumerate()
            .for_each(|(y, row)| {
                for (x, out) in row.chunks_exact_mut(4).enumerate() {
                    out.copy_from_slice(&pixel(x, y));
                }
            });
        out
    }
}

/// The climates a planet really has, as a picture of [`HAZE_SIZE`] to lay over
/// that of the biomes: rows from the top, each dot red, green, blue and how much
/// covers what is below.
///
/// Every climate on the map has a dot, however rare it is, so nothing grows where
/// there is no haze. That of the sea floor is faint, unless there is no land.
pub fn haze(map: &Map, scale: Scale) -> Vec<u8> {
    let [width, height] = HAZE_SIZE;
    let mut areas = vec![[0.0; 2]; width * height];
    for (area, climate, land) in map.climates() {
        let [x, y] = climate.part(scale);
        let on = |part: f64, dots: usize| ((part * dots as f64) as usize).min(dots - 1);
        let at = on(y, height) * width + on(x, width);
        areas[at][usize::from(!land)] += area;
    }
    if areas.iter().all(|[land, _]| *land <= 0.0) {
        areas.iter_mut().for_each(|area| area.swap(0, 1));
    }
    // What is common on this planet is so by the climates it has.
    let usual = [0, 1].map(|kind| {
        let found = areas.iter().map(|area| area[kind]);
        let (sum, count) = found
            .filter(|area| *area > 0.0)
            .fold((0.0, 0.0), |(sum, count), area| (sum + area, count + 1.0));
        if count > 0.0 { sum / count } else { 1.0 }
    });
    let strength = |area: f64, usual: f64| {
        if area > 0.0 {
            HAZE[0] + (HAZE[1] - HAZE[0]) * area / (area + usual)
        } else {
            0.0
        }
    };
    areas
        .into_iter()
        .flat_map(|[land, sea]| {
            let covers = strength(land, usual[0]).max(strength(sea, usual[1]) * HAZE_AT_SEA);
            [255, 255, 255, (covers * 255.0).round() as u8]
        })
        .collect()
}

/// Whether two planets have the same climates everywhere, so that one's haze is
/// also the other's. What grows there changes no climate.
pub fn same_climates(a: &Recipe, b: &Recipe) -> bool {
    a.seed == b.seed
        && a.design_radius_m == b.design_radius_m
        && a.land == b.land
        && a.climate == b.climate
        && a.strokes == b.strokes
}

/// A biome to add at a climate, with one layer. Its colour is easy to tell from
/// those around it. It reaches as far as the biome that is there now, so the two
/// meet halfway between their dots.
pub fn new_biome(
    recipe: &Recipe,
    ground: &Ground,
    climate: Climate,
    name: String,
    layer: String,
) -> Biome {
    let around = ground.by_climate(climate.temperature_c, climate.moisture);
    let color = new_color(recipe, &around);
    let dots = dots(recipe);
    let there = around
        .first()
        .and_then(|slot| dots.iter().find(|dot| dot.slot == *slot));
    Biome {
        name,
        map_color: color,
        place: Some(Place {
            temperature_c: climate.temperature_c,
            moisture: climate.moisture,
            reach: there.map_or(0.0, |dot| dot.reach),
            ..Place::default()
        }),
        layers: vec![Layer {
            name: layer,
            color,
            ..Layer::default()
        }],
        ..Biome::default()
    }
}

/// The colour that differs most from those of the other biomes. The nearest ones,
/// which come first in `around`, count twice.
fn new_color(recipe: &Recipe, around: &[u8]) -> Color {
    const HUES: usize = 12;
    const NEIGHBOURS: usize = 4;
    let near = &around[..around.len().min(NEIGHBOURS)];
    let taken: Vec<(Color, f64)> = recipe
        .biomes
        .values()
        .map(|biome| {
            let is_near = near.contains(&biome.slot);
            (biome.map_color, if is_near { 1.0 } else { 2.0 })
        })
        .chain([(paint_color(Paint::Nothing), 1.0)])
        .collect();
    let difference = |color: Color| {
        let all = taken.iter().map(|(other, by)| unlike(color, *other) * by);
        all.fold(f64::MAX, f64::min)
    };
    // Neither so strong nor so dark that it looks like no ground at all.
    let all = [(0.55, 0.82), (0.6, 0.55)]
        .into_iter()
        .flat_map(|(strong, light)| (0..HUES).map(move |hue| (hue, strong, light)))
        .map(|(hue, strong, light)| of_hue(hue as f64 / HUES as f64, strong, light));
    all.max_by(|a, b| difference(*a).total_cmp(&difference(*b)))
        .unwrap_or_default()
}

/// How different two colours look, about: the eye sees green best and blue worst.
fn unlike(Color(a): Color, Color(b): Color) -> f64 {
    let parts = a.into_iter().zip(b).zip([3.0, 4.0, 2.0]);
    let sum: f64 = parts
        .map(|((a, b), weight)| weight * (f64::from(a) - f64::from(b)).powi(2))
        .sum();
    sum.sqrt()
}

/// A colour by its hue, how strong and how light it is, all 0 to 1.
fn of_hue(hue: f64, strong: f64, light: f64) -> Color {
    Color([5.0, 3.0, 1.0].map(|from: f64| {
        let at = (from + hue * 6.0) % 6.0;
        let part = at.min(4.0 - at).clamp(0.0, 1.0);
        (light * (1.0 - strong * part) * 255.0).round() as u8
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    const USUAL: Scale = Scale(TEMPERATURE_C);
    use crate::edits;
    use crate::starts::Start;

    const PIXELS: [f64; 2] = [500.0, 250.0];

    fn temperate() -> Recipe {
        let text = include_str!("../../world/starts/temperate.planet");
        cosmos_planet::from_text(text).unwrap().recipe
    }

    fn ground(recipe: &Recipe) -> Ground {
        Ground::new(recipe, recipe.design_radius_m, None)
    }

    fn climate(temperature_c: f64, moisture: f64) -> Climate {
        Climate {
            temperature_c,
            moisture,
        }
    }

    #[test]
    fn it_is_warm_on_the_right_and_wet_at_the_top() {
        assert_eq!(Climate::at([1.0, 0.0], USUAL), climate(50.0, 100.0));
        assert_eq!(Climate::at([-3.0, 7.0], USUAL), climate(-50.0, 0.0));
        assert_eq!(climate(0.0, 25.0).part(USUAL), [0.5, 0.75]);
        assert_eq!(climate(90.0, -1.0).part(USUAL), [1.0, 1.0]);
        for part in [[0.1, 0.9], [0.6, 0.25]] {
            assert!(apart(Climate::at(part, USUAL).part(USUAL), part) < 1.0e-12);
        }
        assert_eq!(climate(-0.1, 51.8).rounded(), climate(0.0, 52.0));
        assert!(
            climate(-0.1, 0.0)
                .rounded()
                .temperature_c
                .is_sign_positive()
        );
    }

    #[test]
    fn a_hot_planet_has_a_chart_that_goes_as_far() {
        assert_eq!(Scale::of(&temperate()), USUAL);
        assert_eq!(USUAL.marks(7), [-40.0, -20.0, 0.0, 20.0, 40.0]);
        assert_eq!(USUAL.marks(3), [-40.0, 0.0, 40.0]);
        for start in Start::ALL {
            let recipe = start.recipe(0);
            let scale = Scale::of(&recipe);
            let [low, high] = scale.ends();
            for dot in dots(&recipe) {
                let far = Climate::at(dot.climate.part(scale), scale);
                assert!((far.temperature_c - dot.climate.temperature_c).abs() < 1.0e-9);
            }
            let map = Map::new(&ground(&recipe), [128, 64]);
            let hotter = |(_, climate, _): &(f64, Climate, bool)| climate.temperature_c > high;
            assert_eq!(map.climates().filter(hotter).count(), 0, "{start:?}");
            assert!(low <= -50.0 && scale.marks(7).len() >= 3);
        }
        let mut recipe = temperate();
        recipe.climate.equator_c = 460.0;
        assert_eq!(Scale::of(&recipe).ends(), [-50.0, 470.0]);
        assert!((3..=7).contains(&Scale::of(&recipe).marks(7).len()));
        // A file can say anything.
        for far in [1.0e12, 1.0e300, -1.0e300] {
            recipe.climate.equator_c = far;
            assert!(Scale::of(&recipe).marks(7).len() <= 7);
        }
        recipe.climate.equator_c = f64::NAN;
        assert_eq!(Scale::of(&recipe), USUAL);
    }

    #[test]
    fn only_biomes_of_the_climate_have_a_dot() {
        let mut recipe = temperate();
        let shown = dots(&recipe);
        assert_eq!(shown.len(), 8);
        for dot in &shown {
            let (_, biome) = edits::biome(&recipe, dot.slot).unwrap();
            assert!(biome.special.is_none());
        }
        // One slot, one biome: the ground knows the first alone.
        let mut twin = recipe.biomes["grass"].clone();
        twin.place = Some(Place::default());
        recipe.biomes.insert("zz".to_owned(), twin.clone());
        twin.slot = 200;
        recipe.biomes.insert("zzz".to_owned(), twin);
        assert_eq!(dots(&recipe), shown);
    }

    #[test]
    fn the_picture_is_what_the_ground_grows() {
        let recipe = temperate();
        let ground = ground(&recipe);
        let size = [100, 50];
        let picture = Cells::of(&recipe, USUAL).picture(&ground, size);
        for dot in dots(&recipe) {
            let [x, y] = dot.climate.part(USUAL);
            let at = (y * 50.0) as usize * 100 + (x * 100.0) as usize;
            let (_, biome) = edits::biome(&recipe, dot.slot).unwrap();
            let wanted = biome
                .map_color
                .0
                .map(|p| (f64::from(p) * DARKER).round() as u8);
            assert_eq!(picture[at * 4..at * 4 + 3], wanted, "{}", biome.name);
        }
        // Without any biome it is still a picture.
        let bare = Recipe {
            biomes: Default::default(),
            ..recipe
        };
        let cells = Cells::of(&bare, USUAL);
        assert!(cells.is_empty());
        let picture = cells.picture(&self::ground(&bare), size);
        assert!(picture.chunks_exact(4).all(|dot| dot == &picture[..4]));
    }

    #[test]
    fn the_picture_is_drawn_again_only_for_what_is_on_it() {
        let old = temperate();
        let cells = Cells::of(&old, USUAL);
        let same = |change: &dyn Fn(&mut Recipe)| {
            let mut recipe = old.clone();
            change(&mut recipe);
            Cells::of(&recipe, USUAL) == cells
        };
        assert!(same(&|recipe| recipe.climate.equator_c += 5.0));
        assert!(same(&|recipe| {
            recipe.biomes.get_mut("grass").unwrap().name = "Other".to_owned();
        }));
        assert!(same(&|recipe| {
            let beach = recipe.biomes.get_mut("beach").unwrap();
            beach.map_color = Color([1, 2, 3]);
        }));
        assert!(!same(&|recipe| recipe.blend += 0.1));
        assert!(!same(&|recipe| {
            recipe.biomes.get_mut("grass").unwrap().map_color = Color([1, 2, 3]);
        }));
        assert!(!same(&|recipe| {
            let grass = recipe.biomes.get_mut("grass").unwrap();
            grass.place.as_mut().unwrap().reach += 0.1;
        }));
    }

    #[test]
    fn nothing_grows_where_there_is_no_haze() {
        let recipe = temperate();
        let ground = ground(&recipe);
        let map = Map::new(&ground, [128, 64]);
        let haze = haze(&map, USUAL);
        assert_eq!(haze.len(), HAZE_SIZE[0] * HAZE_SIZE[1] * 4);
        let covers = |[x, y]: [f64; 2]| {
            let [x, y] = [x * HAZE_SIZE[0] as f64, y * HAZE_SIZE[1] as f64].map(|at| at as usize);
            let (x, y) = (x.min(HAZE_SIZE[0] - 1), y.min(HAZE_SIZE[1] - 1));
            haze[(y * HAZE_SIZE[0] + x) * 4 + 3]
        };
        let least = (HAZE[0] * 255.0) as u8;
        let mut kinds = [0; 2];
        for (_, climate, land) in map.climates() {
            let here = covers(climate.part(USUAL));
            assert!(here > 0 && (!land || here >= least));
            kinds[usize::from(land)] += 1;
        }
        assert!(kinds[0] > 100 && kinds[1] > 100, "{kinds:?}");
        assert!(haze.chunks_exact(4).filter(|dot| dot[3] == 0).count() > 5000);
    }

    #[test]
    fn biomes_change_no_climate() {
        let old = temperate();
        let mut recipe = old.clone();
        recipe.biomes.get_mut("grass").unwrap().place = None;
        assert!(same_climates(&old, &recipe));
        recipe.climate.pole_c += 1.0;
        assert!(!same_climates(&old, &recipe));
    }

    #[test]
    fn dots_are_held_before_rings() {
        let dot = |slot, temperature_c| Dot {
            slot,
            climate: climate(temperature_c, 50.0),
            reach: 1.0,
        };
        // 250 and 256 pixels from the left, and one where the first's ring is.
        let dots = [dot(1, 0.0), dot(2, 1.2), dot(3, ring(1.0) / 5.0)];
        let at = |chosen, x: f64, y: f64| grab(&dots, chosen, USUAL, PIXELS, [x, y]);
        assert_eq!(at(None, 251.0, 125.0), Some(Grab::Dot(1)));
        assert_eq!(at(None, 255.0, 125.0), Some(Grab::Dot(2)));
        assert_eq!(at(Some(1), 255.0, 125.0), Some(Grab::Dot(1)));
        let ring = ring(1.0);
        assert_eq!(at(Some(1), 250.0 + ring, 125.0), Some(Grab::Dot(3)));
        assert_eq!(at(Some(1), 250.0, 125.0 + ring), Some(Grab::Ring(1)));
        assert_eq!(at(None, 250.0, 125.0 + ring), None);
        assert_eq!(at(Some(1), 250.0, 125.0 + ring * 0.6), None);
    }

    #[test]
    fn a_ring_is_dragged_from_where_it_is() {
        assert_eq!(reach_after(0.4, 0.0), 0.4);
        assert_eq!(reach_after(0.4, ring(1.4) - ring(0.4)), 1.4);
        assert_eq!(reach_after(0.4, -500.0), 0.0);
        assert_eq!(reach_after(0.4, 500.0), REACH[1]);
        assert_eq!(reach_after(6.0, 1.0), 6.0);
    }

    #[test]
    fn a_new_biome_is_seen_and_grows_where_it_was_put() {
        let mut recipe = temperate();
        for n in 0.. {
            let ground = ground(&recipe);
            let part = [(n * 7 % 23) as f64 / 23.0, (n * 5 % 19) as f64 / 19.0];
            let place = Climate::at(part, USUAL).rounded();
            let near = ground.by_climate(place.temperature_c, place.moisture);
            let new = new_biome(&recipe, &ground, place, "New".to_owned(), "G".to_owned());
            assert_eq!(new.layers.len(), 1);
            let color = new.map_color;
            for slot in near.into_iter().take(3) {
                let (_, other) = edits::biome(&recipe, slot).unwrap();
                assert!(unlike(color, other.map_color) > 60.0, "{n}: {color:?}");
            }
            let Some(slot) = edits::add(&mut recipe, &format!("n{n}"), new) else {
                break;
            };
            let after = self::ground(&recipe).by_climate(place.temperature_c, place.moisture);
            assert_eq!(after[0], slot);
        }
        assert_eq!(recipe.biomes.len(), SLOTS);
    }

    /// Prints how long the pictures take: run it in optimised code with
    /// `--ignored --nocapture`.
    #[test]
    #[ignore = "a measurement"]
    fn how_long_the_pictures_take() {
        let mut recipe = temperate();
        let time = |what: &str, work: &dyn Fn()| {
            let mut took: Vec<_> = (0..50)
                .map(|_| {
                    let since = std::time::Instant::now();
                    work();
                    since.elapsed()
                })
                .collect();
            took.sort();
            println!("{what}: best {:?}, middle {:?}", took[0], took[25]);
        };
        let ground = ground(&recipe);
        let map = Map::new(&ground, crate::map::SIZE);
        let cells = Cells::of(&recipe, USUAL);
        time("biomes, 8 dots", &|| drop(cells.picture(&ground, SIZE)));
        time("haze", &|| drop(haze(&map, USUAL)));
        time("what the picture depends on", &|| {
            drop(Cells::of(&recipe, USUAL))
        });
        time("ground", &|| drop(self::ground(&recipe)));
        let grass = recipe.biomes["grass"].slot;
        for n in 0..SLOTS {
            edits::duplicate(&mut recipe, grass, &format!("n{n}"));
        }
        let (cells, ground) = (Cells::of(&recipe, USUAL), self::ground(&recipe));
        let many = format!("biomes, {} dots", dots(&recipe).len());
        time(&many, &|| drop(cells.picture(&ground, SIZE)));
    }
}
