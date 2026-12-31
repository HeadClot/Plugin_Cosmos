//! A planet of its own: a climate and a land, and biomes that suit them. What is
//! locked is put in first, so that the rest is chosen to go with it.

use std::collections::BTreeSet;

use cosmos_planet::{Biome, Climate, Ground, Land, LandStyle, Recipe, SLOTS, Sample, StrokeKind};
use glam::DVec3;

use super::chance::Chance;
use super::vary::{NO_END, move_ends, neat, put, tint, vary};
use crate::edits;
use crate::fields::{Control, FIELDS, Field, Group, Of, Value, Whose, write};
use crate::locks::{BIOME, CURVE, LAYERS, can_lock, held, is_locked};
use crate::presets;
use crate::starts::Start;

/// How often it is a variation of a starting planet, whose biomes no preset has.
const OF_A_START: f64 = 0.35;
/// The relief is at most this much of the radius, as the check has it.
const MOST_RELIEF: f64 = 0.05;
/// Places the biomes are chosen by.
const PLACES: usize = 3000;
/// A step of the climate chart: 10 °C, or 10 points of moisture.
const STEP: f64 = 10.0;
/// In steps, how far from its climate a biome does not suit at all.
const FAR: f64 = 4.0;
/// A biome that would serve less of the land than this is not worth adding.
const WORTH: f64 = 0.04;

/// Where a named belt of moisture is, as the sine of the latitude.
const BELTS: [(&str, f64); 5] = [
    ("wet_equator", 0.0),
    ("wet_dry_belt", 0.45),
    ("wet_between", 0.5),
    ("wet_temperate", 0.8),
    ("wet_pole", 1.0),
];

/// Values to begin from, and the biomes to choose among.
struct Theme {
    recipe: Recipe,
    chart: Vec<Biome>,
    /// The topmost first.
    special: Vec<Biome>,
}

/// What came out, and the ids of the biomes that are new.
pub struct Fresh {
    pub recipe: Recipe,
    pub new: BTreeSet<String>,
}

pub fn fresh(old: &Recipe, chance: &Chance) -> Fresh {
    let is_living = !chance.of("", "theme").is(OF_A_START);
    let theme = if is_living {
        living(chance)
    } else {
        of_a_start(chance)
    };
    let mut recipe = planet(old, &theme.recipe);
    let mut special = if is_living {
        living_rules(&recipe, chance)
    } else {
        let mut special = theme.special;
        special.retain(|biome| bears(&recipe, &biome.name));
        fitted(special, &theme.recipe, &recipe)
    };
    // Biomes that stay, and those of which only something does.
    let mut open = Vec::new();
    recipe.biomes.clear();
    let known: BTreeSet<&String> = edits::known(old).map(|(id, _)| id).collect();
    for (id, biome) in &old.biomes {
        let painted = old
            .strokes
            .iter()
            .any(|stroke| stroke.kind == StrokeKind::Biome && stroke.biome == *id);
        let is_known = known.contains(id);
        let whose = Whose::Biome(biome.slot);
        let locked = if is_known {
            held(old, whose).next().is_some()
        } else {
            !biome.locked.is_empty()
        };
        if is_known && !biome.locked.iter().any(|lock| lock == BIOME) {
            if painted || locked {
                open.push(id);
            }
        } else if painted || locked {
            // One whose slot is another's has no values to lock one by one. The
            // problem list says how to mend it.
            recipe.biomes.insert(id.clone(), biome.clone());
        }
    }
    let mut chart = suiting(&recipe, &theme.chart, open.len(), chance);
    for id in open {
        let was = &old.biomes[id];
        let keeps_place = keeps_place(old, was);
        let by_rules = keeps_place && has_rules(was);
        let look = if by_rules {
            like_rules(was, &mut special)
        } else if keeps_place && was.place.is_some() {
            like_place(was, &theme.chart)
        } else if chart.is_empty() {
            None
        } else {
            Some(chart.remove(0))
        };
        let renewed = renew(old, was, look.unwrap_or_else(|| was.clone()), keeps_place);
        let mut renewed = renewed;
        if !is_locked(old, Whose::Biome(was.slot), "biome_name") {
            renewed.name = edits::free_name(&recipe, &renewed.name);
        }
        recipe.biomes.insert(id.clone(), renewed);
    }
    let mut new = BTreeSet::new();
    let mut numbers = chance.of("", "ids");
    let ordered = in_order(&recipe, special);
    for biome in chart.into_iter().chain(ordered) {
        let Some(slot) = edits::free_slot(&recipe) else {
            break;
        };
        let id = loop {
            let id = format!("b{:07x}", numbers.next() >> 36);
            if !recipe.biomes.contains_key(&id) {
                break id;
            }
        };
        let mut biome = Biome { slot, ..biome };
        biome.name = edits::free_name(&recipe, &biome.name);
        recipe.biomes.insert(id.clone(), biome);
        new.insert(id);
    }
    // One planet has one kind of light and soil, so its colours turn together.
    let mut colors = chance.of("", "colors");
    let most = if colors.is(0.6) { 8.0 } else { 45.0 };
    let by = [colors.swing() * most, colors.swing() * 0.12];
    let slots: Vec<u8> = recipe
        .biomes
        .iter()
        .filter(|(id, biome)| new.contains(*id) && biome.place.is_some())
        .map(|(_, biome)| biome.slot)
        .collect();
    for slot in slots {
        tint(&mut recipe, slot, by);
    }
    Fresh { recipe, new }
}

/// How much of the ground the rules of a biome could cover, in metres of height.
fn size(biome: &Biome) -> f64 {
    let Some(rules) = &biome.special else {
        return f64::MAX;
    };
    let heights = rules.altitude_m.map_or(f64::MAX, |[from, to]| to - from);
    heights * rules.patches.map_or(1.0, |patches| patches.amount)
}

/// Gives new biomes with rules their order among those that stay, whose order
/// stays too: above one that would cover far more, such as reefs above the sea
/// floor, and otherwise below. `new` has the topmost first.
fn in_order(recipe: &Recipe, new: Vec<Biome>) -> Vec<Biome> {
    let kept: Vec<(i32, f64)> = edits::specials(recipe)
        .into_iter()
        .filter_map(|slot| Some(edits::biome(recipe, slot)?.1))
        .filter_map(|biome| Some((biome.special.as_ref()?.order, size(biome))))
        .collect();
    let last = kept.last().map_or(0, |(order, _)| *order);
    let above: Vec<Option<i32>> = new
        .iter()
        .map(|biome| {
            let larger = kept.iter().find(|(_, kept)| *kept > size(biome) * 4.0);
            larger.map(|(order, _)| *order)
        })
        .collect();
    let mut below = 0;
    let mut out = Vec::new();
    for (at, mut biome) in new.into_iter().enumerate() {
        let order = match above[at] {
            Some(order) => {
                let after = above[at..].iter().filter(|it| **it == Some(order));
                order.saturating_sub(after.count() as i32)
            }
            None => {
                below += 10;
                last.saturating_add(below)
            }
        };
        if let Some(rules) = &mut biome.special {
            rules.order = order;
        }
        out.push(biome);
    }
    out
}

/// The rules of another planet, for the mountains and the size of this one.
pub(crate) fn fitted(mut all: Vec<Biome>, of: &Recipe, to: &Recipe) -> Vec<Biome> {
    let part = |a: f64, b: f64| if a > 0.0 && b > 0.0 { a / b } else { 1.0 };
    let higher = part(to.land.relief_m, of.land.relief_m);
    let larger = part(to.design_radius_m, of.design_radius_m);
    for rules in all.iter_mut().filter_map(|biome| biome.special.as_mut()) {
        for end in rules.altitude_m.iter_mut().flatten() {
            if end.abs() < NO_END {
                *end = neat(*end * higher);
            }
        }
        rules.soft_m = neat(rules.soft_m * higher);
        if let Some(patches) = &mut rules.patches {
            patches.size_m = neat(patches.size_m * larger).max(1000.0);
        }
    }
    all
}

/// The biome among these, or else of the presets, whose rules are most like
/// those of `was`: what lies at the coast gets the look of a coast.
fn like_rules(was: &Biome, among: &mut Vec<Biome>) -> Option<Biome> {
    let far = |biome: &Biome| {
        let ends = |biome: &Biome| {
            let rules = biome.special.as_ref();
            let heights = rules.and_then(|rules| rules.altitude_m);
            let heights = heights.unwrap_or([-NO_END, NO_END]);
            heights.map(|end| end.clamp(-5000.0, 5000.0))
        };
        let ([a, b], [c, d]) = (ends(was), ends(biome));
        let has = |biome: &Biome| {
            let rules = biome.special.as_ref();
            rules.map(|rules| (rules.latitude_deg.is_some(), rules.patches.is_some()))
        };
        (a - c).abs() + (b - d).abs() + if has(was) == has(biome) { 0.0 } else { 2000.0 }
    };
    let nearest = |all: &[Biome]| {
        let all = all.iter().enumerate().map(|(at, biome)| (far(biome), at));
        all.min_by(|a, b| a.0.total_cmp(&b.0))
    };
    let presets: Vec<Biome> = presets::built_in()
        .iter()
        .filter(|preset| presets::is_special(preset))
        .map(|preset| (**preset).clone())
        .collect();
    let preset = nearest(&presets);
    match nearest(among) {
        Some((far, at)) if preset.is_none_or(|(other, _)| far <= other + 1000.0) => {
            Some(among.remove(at))
        }
        _ => preset.map(|(_, at)| presets[at].clone()),
    }
}

/// The biome among these that grows in the climate most like that of `was`.
fn like_place(was: &Biome, among: &[Biome]) -> Option<Biome> {
    let at = was.place.as_ref()?;
    let far = |biome: &Biome| {
        biome.place.as_ref().map_or(f64::MAX, |place| {
            (place.temperature_c - at.temperature_c).hypot(place.moisture - at.moisture)
        })
    };
    let nearest = among.iter().min_by(|a, b| far(a).total_cmp(&far(b)));
    nearest.cloned()
}

/// The old file with the values of the theme, but for those that are locked.
fn planet(old: &Recipe, theme: &Recipe) -> Recipe {
    let mut new = old.clone();
    let whose = Whose::Planet;
    let curve = [CURVE].into_iter().chain(BELTS.map(|(key, _)| key));
    let any_wet = curve.into_iter().any(|key| is_locked(old, whose, key));
    if !any_wet {
        new.climate.moisture.clone_from(&theme.climate.moisture);
    }
    for field in FIELDS
        .iter()
        .filter(|it| it.of == Of::Planet && can_lock(it))
    {
        if let Some((_, at)) = BELTS.iter().find(|(key, _)| *key == field.key) {
            if any_wet {
                let wet = moisture(theme, *at).round();
                put(&mut new, field.key, whose, Value::Number(wet));
            }
        } else if let Some(value) = field.read(theme, whose) {
            put(&mut new, field.key, whose, value);
        }
    }
    let most = (old.design_radius_m * MOST_RELIEF * 0.8).max(1.0);
    let relief = theme.land.relief_m.min(most).round();
    put(&mut new, "relief", whose, Value::Number(relief));
    // The sea goes with the land there is, also with locked mountains.
    let sea = theme.land.sea_level_m / theme.land.relief_m * new.land.relief_m;
    put(&mut new, "sea_level", whose, Value::Number(sea.round()));
    new
}

fn moisture(recipe: &Recipe, at: f64) -> f64 {
    let curve = &recipe.climate.moisture;
    let pair = curve.windows(2).find(|pair| at <= pair[1][0]);
    match pair {
        Some([[from, a], [to, b]]) if to > from => a + (b - a) * (at - from) / (to - from),
        _ => curve.last().map_or(50.0, |point| point[1]),
    }
}

/// One of the starting planets on other land, in a somewhat other climate.
fn of_a_start(chance: &Chance) -> Theme {
    let all = Start::ALL.map(|start| match start {
        Start::Surprise | Start::Empty => None,
        start => Some(start),
    });
    let all: Vec<Start> = all.into_iter().flatten().collect();
    let start = chance.of("", "start").pick(&all).copied();
    let recipe = start.unwrap_or(Start::Temperate).recipe(0);
    let recipe = vary(&recipe, chance, 0.7, true);
    let order = edits::specials(&recipe);
    let specials = order.iter().filter_map(|slot| edits::biome(&recipe, *slot));
    Theme {
        chart: recipe
            .biomes
            .values()
            .filter(|biome| biome.place.is_some())
            .cloned()
            .collect(),
        special: specials.map(|(_, biome)| biome.clone()).collect(),
        recipe,
    }
}

/// A planet where something grows, or nearly so, of the presets.
fn living(chance: &Chance) -> Theme {
    let of = |what: &str, range: [f64; 2]| chance.of("", what).between(range);
    let kind = chance.of("", "warmth").unit();
    let [equator, fall] = if kind < 0.55 {
        [[20.0, 36.0], [25.0, 62.0]]
    } else if kind < 0.8 {
        [[36.0, 58.0], [25.0, 50.0]]
    } else {
        [[-6.0, 14.0], [20.0, 45.0]]
    };
    let equator = of("equator", equator).round();
    let pole = equator - of("pole", fall).round();
    let wet = of("wet", [-28.0, 22.0]);
    let belt = |key: &str, middle: f64| {
        let at = middle + wet + chance.of("", key).swing() * 25.0;
        at.round().clamp(2.0, 98.0)
    };
    let styles = [
        LandStyle::Continent,
        LandStyle::Continents,
        LandStyle::Continents,
        LandStyle::Islands,
        LandStyle::Dry,
    ];
    let style = chance.of("", "land_style").pick(&styles).cloned();
    let style = style.unwrap_or(LandStyle::Continents);
    let relief = neat(of("relief", [4500.0, 9500.0]));
    let has_sea = style != LandStyle::Dry;
    let sea = if has_sea {
        of("sea_level", [-0.08, 0.05])
    } else {
        -0.5
    };
    let airs = ["Earthlike", "Earthlike", "Earthlike", "Thin", "Dense"];
    let air = chance.of("", "air").pick(&airs).copied();
    let recipe = Recipe {
        seed: chance.of("", "seed").next() % super::SEEDS,
        land: Land {
            style,
            relief_m: relief,
            sea_level_m: neat(relief * sea),
            ..Land::default()
        },
        climate: Climate {
            equator_c: equator,
            pole_c: pole,
            lapse_c_per_km: neat(of("colder_with_height", [5.0, 8.0])),
            moisture: vec![
                [0.0, belt("wet_equator", 72.0)],
                [0.45, belt("wet_dry_belt", 32.0)],
                [0.8, belt("wet_temperate", 60.0)],
                [1.0, belt("wet_pole", 40.0)],
            ],
            sea_influence: if has_sea {
                neat(of("sea_influence", [0.1, 0.5]))
            } else {
                0.0
            },
            roughness: neat(of("roughness", [0.25, 0.65])),
            ..Climate::default()
        },
        blend: neat(of("blend", [0.4, 0.9])),
        air: air.unwrap_or("Earthlike").to_owned(),
        gravity_m_s2: neat(of("gravity", [4.0, 14.0])),
        ..Recipe::default()
    };
    let presets = presets::built_in().iter();
    Theme {
        special: Vec::new(),
        chart: presets
            .filter(|preset| preset.place.is_some())
            .map(|preset| (**preset).clone())
            .collect(),
        recipe,
    }
}

/// Whether it is cold enough for a biome of snow or ice. Others are fine anywhere.
fn bears(recipe: &Recipe, name: &str) -> bool {
    let climate = &recipe.climate;
    match name {
        "High peaks" => climate.equator_c.max(climate.pole_c) < 45.0,
        "Ice cap" => climate.pole_c < -8.0,
        _ => true,
    }
}

/// The biomes with rules that suit a planet as it came out, the topmost first.
fn living_rules(recipe: &Recipe, chance: &Chance) -> Vec<Biome> {
    let (climate, land) = (&recipe.climate, &recipe.land);
    let warmest = climate.equator_c.max(climate.pole_c);
    let moisture = climate.moisture.iter().map(|point| point[1]);
    let driest = moisture.fold(100.0, f64::min);
    let has_sea = land.sea_level_m > land.relief_m * -0.3;
    let maybe = |name: &str, often: f64| chance.of("", name).is(often);
    let all = [
        ("High peaks", true),
        ("Ice cap", maybe("Ice cap", 0.4)),
        ("Volcanic field", maybe("Volcanic field", 0.25)),
        ("Oases", driest < 28.0 && maybe("Oases", 0.4)),
        ("Salt flats", driest < 28.0 && maybe("Salt flats", 0.35)),
        ("Beach", has_sea),
        ("Reefs", has_sea && warmest > 20.0 && maybe("Reefs", 0.6)),
        ("Sea floor", has_sea),
    ];
    let there = all
        .into_iter()
        .filter(|(name, is_there)| *is_there && bears(recipe, name));
    let there = there.filter_map(|(name, _)| {
        let mut presets = presets::built_in().iter();
        let preset = presets.find(|preset| preset.name == name)?;
        Some((**preset).clone())
    });
    // The presets are for a planet like the first of the starting ones.
    let like = Recipe {
        design_radius_m: 1e6,
        land: Land {
            relief_m: 7200.0,
            ..Land::default()
        },
        ..Recipe::default()
    };
    fitted(there.collect(), &like, recipe)
}

/// Biomes for the climates that the land has, the one that serves most of it
/// first. There are `least` or more if there are as many to choose from.
fn suiting(recipe: &Recipe, all: &[Biome], least: usize, chance: &Chance) -> Vec<Biome> {
    let ground = Ground::new(recipe, recipe.design_radius_m, None);
    let places: Vec<DVec3> = (0..PLACES)
        .map(|i| {
            // A spiral from pole to pole: as many on each piece of the ball.
            let y = 1.0 - (2.0 * i as f64 + 1.0) / PLACES as f64;
            let (sin, cos) = (i as f64 * 2.399_963_229_728_653).sin_cos();
            let out = (1.0 - y * y).sqrt();
            DVec3::new(out * cos, y, out * sin)
        })
        .collect();
    let mut samples = vec![
        Sample {
            height_m: 0.0,
            altitude_m: 0.0,
            temperature_c: 0.0,
            moisture: 0.0,
            biomes: [0.0; SLOTS],
        };
        PLACES
    ];
    ground.samples(&places, &mut samples);
    let mut land: Vec<[f64; 2]> = samples
        .iter()
        .filter(|sample| sample.altitude_m >= 0.0)
        .map(|sample| [sample.temperature_c, sample.moisture])
        .collect();
    if land.is_empty() {
        let all = samples.iter();
        land = all.map(|it| [it.temperature_c, it.moisture]).collect();
    }
    let away = |biome: &Biome, [temperature, moisture]: [f64; 2]| {
        let place = biome.place.as_ref()?;
        let warmer = (place.temperature_c - temperature) / STEP;
        let wetter = (place.moisture - moisture) / STEP;
        Some((warmer.hypot(wetter) - place.reach).max(0.0))
    };
    // How badly each place is served by now.
    let mut served = vec![FAR; land.len()];
    let serve = |biome: &Biome, served: &mut Vec<f64>| {
        for (served, at) in served.iter_mut().zip(&land) {
            *served = away(biome, *at).map_or(*served, |away| served.min(away));
        }
    };
    let mut kept = 0;
    for biome in recipe.biomes.values().filter(|it| it.place.is_some()) {
        serve(biome, &mut served);
        kept += 1;
    }
    let most = (4 + (chance.of("", "biomes").unit() * 4.0) as usize)
        .saturating_sub(kept)
        .max(least);
    // Some are liked better by one seed, some by another.
    let mut left: Vec<(f64, &Biome)> = all
        .iter()
        .map(|biome| (chance.of(&biome.name, "liked").between([0.35, 1.0]), biome))
        .collect();
    let mut out: Vec<Biome> = Vec::new();
    while out.len() < most {
        let gain = |biome: &Biome| {
            let places = served.iter().zip(&land);
            let gains = places
                .map(|(served, at)| away(biome, *at).map_or(0.0, |away| (served - away).max(0.0)));
            gains.sum::<f64>() / (FAR * land.len() as f64)
        };
        let gains = left
            .iter()
            .map(|(liked, biome)| (liked * gain(biome), gain(biome)));
        let best = gains
            .enumerate()
            .max_by(|(_, a), (_, b)| a.0.total_cmp(&b.0));
        let Some((at, (_, gain))) = best else {
            break;
        };
        // A planet needs one, however little it suits.
        let is_needed = out.len() < least || (kept == 0 && out.is_empty());
        if gain < WORTH / FAR && !is_needed {
            break;
        }
        let (_, biome) = left.remove(at);
        serve(biome, &mut served);
        out.push(biome.clone());
    }
    out
}

fn has_rules(biome: &Biome) -> bool {
    biome.special.as_ref().is_some_and(|rules| {
        rules.altitude_m.is_some() || rules.latitude_deg.is_some() || rules.patches.is_some()
    })
}

/// What decides where a biome grows.
fn is_place(field: &Field) -> bool {
    matches!(field.group, Group::Climate | Group::Rules) || field.key == "biome_kind"
}

/// Whether that is locked, or the biome only grows where it is painted.
fn keeps_place(recipe: &Recipe, biome: &Biome) -> bool {
    let by_paint = biome.place.is_none() && !has_rules(biome);
    let mut locks = held(recipe, Whose::Biome(biome.slot));
    by_paint || locks.any(|key| Field::by_key(key).is_some_and(is_place))
}

/// The biome `was` with the look of another, but for what is locked. It stays
/// the same one to the game and to the strokes that paint it.
fn renew(old: &Recipe, was: &Biome, look: Biome, keeps_place: bool) -> Biome {
    let whose = Whose::Biome(was.slot);
    let alone = |biome: Biome| Recipe {
        biomes: [("it".to_owned(), biome)].into(),
        ..Recipe::default()
    };
    let mut new = alone(Biome {
        slot: was.slot,
        locked: was.locked.clone(),
        other: was.other.clone(),
        ..look.clone()
    });
    let look = alone(Biome {
        slot: was.slot,
        ..look
    });
    if let (true, Some(biome)) = (keeps_place, new.biomes.get_mut("it")) {
        biome.place.clone_from(&was.place);
        biome.special.clone_from(&was.special);
    }
    let of_biome = || {
        FIELDS
            .iter()
            .filter(|it| it.of == Of::Biome && can_lock(it))
    };
    let is_kept = |key: &str| is_locked(old, whose, key);
    // Flat ground has neither.
    let has_size = is_kept("shape_height") || is_kept("shape_size");
    // With one end of a range locked the other stays, or it could be on the wrong
    // side.
    let pairs = [
        ["altitude_from", "altitude_to"],
        ["latitude_from", "latitude_to"],
    ];
    let is_end = |key: &str| pairs.iter().any(|pair| pair.contains(&key));
    if keeps_place {
        for pair in pairs {
            let ends = pair.map(|key| Field::by_key(key)?.read(&look, whose));
            if let [Some(Value::Number(from)), Some(Value::Number(to))] = ends {
                let now = pair.map(|key| Field::by_key(key)?.read(&new, whose));
                let first = now[0].clone();
                move_ends(&mut new, whose, pair, &|at| {
                    if first == Some(Value::Number(at)) {
                        from
                    } else {
                        to
                    }
                });
            }
        }
    }
    for field in of_biome() {
        let locked = is_kept(field.key) || (has_size && field.key == "shape");
        let is_number = matches!(field.control, Control::Number(_));
        let from = match (locked, is_place(field)) {
            (true, false) => old,
            // The kind of rules stays, but not how much.
            (false, true) if keeps_place && is_number && !is_end(field.key) => &look,
            _ => continue,
        };
        if let Some(value) = field.read(from, whose) {
            // The lock is for the one who randomises, not for this.
            let _ = write(&mut new, field, whose, &value);
        }
    }
    let mut out = new.biomes.remove("it").unwrap_or_default();
    if is_locked(old, whose, LAYERS) {
        out.layers.clone_from(&was.layers);
    }
    out
}
