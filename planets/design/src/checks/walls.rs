//! Whether the ground of a biome is so high that its border is a wall.
//!
//! A biome adds its shape to the ground by how much of it there is, so across
//! its border the shape grows from nothing to its height. That is measured at
//! places on the borders of the map, on the ground itself.

use cosmos_planet::{Biome, Ground, Recipe, ShapeKind};
use glam::DVec3;
use rayon::prelude::*;

use super::{Finding, Fix, Problem, Subject, known};
use crate::map;

/// The steepest a border may be, as metres up for each metre along the ground.
const STEEPEST: f64 = 1.0;
/// Lower steps than this are no walls, however steep.
const LEAST_RISE_M: f64 = 15.0;
/// So much of the border has to be steep: one odd place is no problem. It is a
/// small part, because most shapes are low in most places.
const OF_THE_BORDER: f64 = 0.05;
/// Places on the border of each biome that are measured.
const PLACES: usize = 200;
/// Half of the way over which a border is measured. What is steep for less than
/// this is not seen.
const HALF_STEP_M: f64 = 2.0;

/// What a biome adds to the ground at one place of its border.
struct Edge {
    rise_m: f64,
    /// Metres up for each metre along the ground.
    slope: f64,
}

pub(super) fn check(
    subject: &Subject<'_>,
    wanted: &(dyn Fn() -> bool + Sync),
) -> Option<Vec<Finding>> {
    let cells: Vec<Option<u8>> = subject.map.areas().map(|(_, biome, _)| biome).collect();
    let mut found = Vec::new();
    for (id, biome) in known(subject.recipe) {
        wanted().then_some(())?;
        found.extend(wall(subject, &cells, id, biome));
    }
    Some(found)
}

fn wall(subject: &Subject<'_>, cells: &[Option<u8>], id: &str, biome: &Biome) -> Option<Finding> {
    let shape = &biome.ground;
    let is_flat = matches!(shape.shape, ShapeKind::Flat | ShapeKind::Other(_));
    // No shape is higher than twice its height.
    if is_flat || shape.height_m.abs() * 2.0 < LEAST_RISE_M {
        return None;
    }
    let slot = biome.slot;
    let borders = borders(cells, subject.map.size(), slot);
    let every = borders.len().div_ceil(PLACES).max(1);
    let without = without_shape(subject.recipe, id);
    let mut edges: Vec<Edge> = borders
        .par_iter()
        .step_by(every)
        .filter_map(|border| edge(subject.ground, &without, slot, *border))
        .collect();
    edges.sort_by(|a, b| b.slope.total_cmp(&a.slope));
    let worst = edges.get((edges.len() as f64 * OF_THE_BORDER) as usize)?;
    if worst.slope <= STEEPEST {
        return None;
    }
    // Its slope goes with its height, and a little less is still steep enough.
    let height_m = shape.height_m * STEEPEST / worst.slope * 0.8;
    let parts = if height_m.abs() < 10.0 { 10.0 } else { 1.0 };
    Some(Finding {
        problem: Problem::Wall {
            rise_m: worst.rise_m,
            degrees: worst.slope.atan().to_degrees(),
        },
        biome: Some(slot),
        fix: Some(Fix::LowerGround {
            slot,
            height_m: (height_m * parts).trunc() / parts,
        }),
    })
}

/// The same planet, where one biome leaves the ground as it is.
fn without_shape(recipe: &Recipe, id: &str) -> Ground {
    let mut recipe = recipe.clone();
    if let Some(biome) = recipe.biomes.get_mut(id) {
        biome.ground.height_m = 0.0;
    }
    Ground::new(&recipe, recipe.design_radius_m, None)
}

/// Neighbouring cells of which only the first has the biome, as ways out at
/// their middles.
fn borders(cells: &[Option<u8>], [width, height]: [usize; 2], slot: u8) -> Vec<[DVec3; 2]> {
    let up = |x: usize, y: usize| {
        map::at([
            (x as f64 + 0.5) / width as f64,
            (y as f64 + 0.5) / height as f64,
        ])
    };
    let mut out = Vec::new();
    for (i, cell) in cells.iter().enumerate() {
        if *cell != Some(slot) {
            continue;
        }
        let (x, y) = (i % width, i / width);
        let beside = [
            Some(((x + 1) % width, y)),
            Some(((x + width - 1) % width, y)),
            (y + 1 < height).then_some((x, y + 1)),
            y.checked_sub(1).map(|y| (x, y)),
        ];
        for (to_x, to_y) in beside.into_iter().flatten() {
            if cells[to_y * width + to_x] != Some(slot) {
                out.push([up(x, y), up(to_x, to_y)]);
            }
        }
    }
    out
}

/// Measures the border between a place `inside` a biome and one outside.
fn edge(
    ground: &Ground,
    without: &Ground,
    slot: u8,
    [mut inside, mut outside]: [DVec3; 2],
) -> Option<Edge> {
    let reach = inside.distance(outside) + HALF_STEP_M * 2.0 / ground.radius();
    let patch = ground.near(inside, reach);
    let fine = ground.finest_spacing();
    // How much there is of a biome does not depend on the detail.
    let share = |up: DVec3| patch.sample(up, 1.0e9).biomes[usize::from(slot)];
    let half = share(inside) * 0.5;
    if half < 0.2 || share(outside) >= half {
        return None;
    }
    // On a huge planet no two places are as near as that.
    for _ in 0..64 {
        if inside.distance(outside) * ground.radius() <= HALF_STEP_M {
            break;
        }
        let middle = (inside + outside).normalize();
        if share(middle) >= half {
            inside = middle;
        } else {
            outside = middle;
        }
    }
    let up = inside;
    let with = patch.sample(up, fine).height_m;
    let shape = with - without.near(up, reach).sample(up, fine).height_m;
    let rise_m = (shape / share(up)).abs();
    let step = HALF_STEP_M / ground.radius();
    let [east, north] = {
        let east = up.any_orthonormal_vector();
        [east, up.cross(east)]
    };
    let by = |side: DVec3| {
        let [a, b] = [side, -side].map(|side| share((up + side * step).normalize()));
        (a - b) / (HALF_STEP_M * 2.0)
    };
    let slope = rise_m * by(east).hypot(by(north));
    Some(Edge {
        rise_m,
        slope: if rise_m < LEAST_RISE_M { 0.0 } else { slope },
    })
}
