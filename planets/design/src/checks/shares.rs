//! Biomes that are nowhere on the planet, or nearly so, and why.
//!
//! What counts is the [`Map`](crate::map::Map), as in the list of biomes. Why
//! something is not on it is looked up on places of their own, fewer of them.

use std::cell::OnceCell;
use std::collections::BTreeSet;

use cosmos_planet::{Biome, Ground, Recipe, SLOTS, StrokeKind};
use rayon::prelude::*;

use super::{Finding, Fix, Nowhere, Problem, Subject, known, shown};
use crate::chart::{Dot, dots};
use crate::map;
use crate::shares::Share;

/// A biome with less than this is one that hardly anybody finds.
pub const LITTLE: f64 = 0.005;
/// What a dot that is moved has to win, as a part of the planet. More than
/// [`LITTLE`], because the places here are fewer than those of the map.
const ENOUGH: f64 = 0.015;
/// Places across and down.
const SIZE: [usize; 2] = [192, 96];
/// A step of the climate chart: 10 °C, or 10 points of moisture.
const STEP: f64 = 10.0;
/// A dot is moved to whole numbers that are this far apart.
const ROUND: f64 = 2.0;

struct Spot {
    /// In steps of the chart.
    climate: [f64; 2],
    /// The part of the planet it stands for.
    area: f64,
    main: Option<u8>,
    /// The biome that the chart alone gives.
    by_climate: Option<u8>,
}

pub(super) fn check(
    subject: &Subject<'_>,
    wanted: &(dyn Fn() -> bool + Sync),
) -> Option<Vec<Finding>> {
    let recipe = subject.recipe;
    let dots = dots(recipe);
    // Most planets have nothing to explain.
    let spots = OnceCell::new();
    let spots = || spots.get_or_init(|| look(subject.ground, &dots));
    let painted: BTreeSet<&String> = shown(recipe)
        .filter(|(_, stroke)| stroke.kind == StrokeKind::Biome)
        .map(|(_, stroke)| &stroke.biome)
        .collect();
    let mut found = Vec::new();
    for (id, biome) in known(recipe) {
        wanted().then_some(())?;
        let slot = biome.slot;
        let (Share::OfLand(share) | Share::OfPlanet(share)) = subject.shares.share(slot);
        let grows = biome.place.is_some() || has_rules(biome);
        // Paint is as large as somebody wanted it.
        if share >= LITTLE || (!grows && painted.contains(id)) {
            continue;
        }
        let problem = if share > 0.0 {
            Problem::Little { share }
        } else if !grows {
            Problem::Nowhere(Nowhere::NotPainted)
        } else if biome.place.is_some() {
            let would = spots().iter().filter(|spot| spot.by_climate == Some(slot));
            Problem::Nowhere(covered(would, slot).unwrap_or(Nowhere::Climate))
        } else {
            let alone = alone(recipe, id);
            let would = spots().iter().zip(alone);
            let would = would.filter(|(_, grows)| *grows).map(|(spot, _)| spot);
            Problem::Nowhere(covered(would, slot).unwrap_or(Nowhere::Rules))
        };
        let own = dots.iter().find(|dot| dot.slot == slot);
        found.push(Finding {
            problem,
            biome: Some(slot),
            fix: own.and_then(|own| move_dot(own, &dots, spots())),
        });
    }
    Some(found)
}

/// Whether a special biome has a condition that puts it somewhere.
fn has_rules(biome: &Biome) -> bool {
    biome.special.as_ref().is_some_and(|special| {
        special.altitude_m.is_some() || special.latitude_deg.is_some() || special.patches.is_some()
    })
}

/// Asks the ground at [`SIZE`] places.
fn look(ground: &Ground, dots: &[Dot]) -> Vec<Spot> {
    let mut spots = places(ground, |sample, area| {
        let climate = [sample.temperature_c / STEP, sample.moisture / STEP];
        let score = |dot: &&Dot| score(dot, climate);
        let nearest = dots.iter().min_by(|a, b| score(a).total_cmp(&score(b)));
        Spot {
            climate,
            area,
            main: sample.main_biome(),
            by_climate: nearest.map(|dot| dot.slot),
        }
    });
    let all: f64 = spots.iter().map(|spot| spot.area).sum();
    spots.iter_mut().for_each(|spot| spot.area /= all);
    spots
}

fn places<T: Send>(
    ground: &Ground,
    of: impl Fn(&cosmos_planet::Sample, f64) -> T + Sync,
) -> Vec<T> {
    let [width, height] = SIZE;
    (0..width * height)
        .into_par_iter()
        .map(|i| {
            let part = |cell: usize, cells: usize| (cell as f64 + 0.5) / cells as f64;
            let up = map::at([part(i % width, width), part(i / width, height)]);
            let sample = ground.near(up, 0.0).sample(up, 1.0e9);
            // Places are closer to each other toward the poles.
            of(&sample, up.x.hypot(up.z))
        })
        .collect()
}

/// Lower is nearer: see "Biomes on the chart" in the spec.
fn score(dot: &Dot, [temperature, moisture]: [f64; 2]) -> f64 {
    let dt = temperature - dot.climate.temperature_c / STEP;
    let dm = moisture - dot.climate.moisture / STEP;
    dt * dt + dm * dm - dot.reach * dot.reach
}

/// What lies over the places where the biome would be, if there are any.
fn covered<'a>(would: impl Iterator<Item = &'a Spot>, slot: u8) -> Option<Nowhere> {
    let mut over = [0.0; SLOTS];
    for spot in would {
        // Where nothing lies over it the map has only missed it.
        if let Some(main) = spot.main.filter(|main| *main != slot) {
            over[usize::from(main)] += spot.area;
        }
    }
    let most = (0..SLOTS as u8).max_by(|a, b| {
        let [a, b] = [a, b].map(|slot| over[usize::from(*slot)]);
        a.total_cmp(&b)
    })?;
    (over[usize::from(most)] > 0.0).then_some(Nowhere::Covered { by: most })
}

/// At which places a special biome would be if it were the only one.
fn alone(recipe: &Recipe, id: &str) -> Vec<bool> {
    let mut recipe = recipe.clone();
    recipe.biomes.retain(|other, _| other == id);
    recipe.strokes.clear();
    let ground = Ground::new(&recipe, recipe.design_radius_m, None);
    places(&ground, |sample, _| {
        sample.biomes.iter().any(|share| *share > 0.5)
    })
}

/// The nearest climate the planet has where a biome covers enough of it. One
/// that leaves every other biome enough is better than one that is nearer.
fn move_dot(own: &Dot, dots: &[Dot], spots: &[Spot]) -> Option<Fix> {
    let others: Vec<&Dot> = dots.iter().filter(|dot| dot.slot != own.slot).collect();
    // Where a special biome or paint lies on top, no dot shows.
    let free: Vec<_> = spots
        .iter()
        .filter(|spot| spot.main.is_some() && spot.main == spot.by_climate)
        .map(|spot| {
            let scores = others
                .iter()
                .map(|dot| (score(dot, spot.climate), dot.slot));
            let lowest = scores.min_by(|a, b| a.0.total_cmp(&b.0));
            (spot, lowest)
        })
        .collect();
    let mut before = [0.0; SLOTS];
    for (spot, lowest) in &free {
        if let Some((_, slot)) = lowest {
            before[usize::from(*slot)] += spot.area;
        }
    }
    let round = |step: f64| (step * STEP / ROUND).round() as i32;
    let climates: BTreeSet<[i32; 2]> = free
        .iter()
        .map(|(spot, _)| spot.climate.map(round))
        .collect();
    let from = [own.climate.temperature_c, own.climate.moisture];
    let mut climates: Vec<(f64, [f64; 2])> = climates
        .into_iter()
        .map(|at| at.map(|at| f64::from(at) * ROUND))
        .map(|to| ((to[0] - from[0]).hypot(to[1] - from[1]), to))
        .filter(|(far, _)| *far > 0.0)
        .collect();
    climates.sort_by(|a, b| a.0.total_cmp(&b.0));

    let mut second = None;
    for (_, [temperature_c, moisture]) in climates {
        let mut moved = *own;
        moved.climate.temperature_c = temperature_c;
        moved.climate.moisture = moisture;
        let (mut won, mut left) = (0.0, before);
        for (spot, lowest) in &free {
            if lowest.is_none_or(|(lowest, _)| score(&moved, spot.climate) < lowest) {
                won += spot.area;
                if let Some((_, slot)) = lowest {
                    left[usize::from(*slot)] -= spot.area;
                }
            }
        }
        if won < ENOUGH {
            continue;
        }
        let fix = Fix::MoveDot {
            slot: own.slot,
            temperature_c,
            moisture,
        };
        let harms = before
            .iter()
            .zip(left)
            .any(|(before, left)| *before >= ENOUGH && left < ENOUGH);
        if !harms {
            return Some(fix);
        }
        second.get_or_insert(fix);
    }
    second
}
