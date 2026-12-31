//! Whether too many brush strokes lie over one place. Every one of them is asked
//! for each vertex there, so the ground takes longer to build.

use std::collections::BTreeSet;

use cosmos_planet::{Recipe, STROKE_UNIT, Stroke, StrokeKind};
use glam::DVec3;
use rayon::prelude::*;

use super::{Finding, Fix, Problem, shown};

/// Strokes over one place that are still quick enough.
pub const MOST_OVER_ONE_PLACE: usize = 64;
/// Places that are looked at. They are spread evenly over all paths.
const MOST_PLACES: usize = 4096;

/// A stroke on a planet of radius 1.
struct Brush {
    /// Where it is in the file.
    at: usize,
    is_biome: bool,
    radius: f64,
    /// As far as it is felt in full.
    inner: f64,
    path: Vec<DVec3>,
    /// A ball that holds all of it.
    middle: DVec3,
    reach: f64,
}

impl Brush {
    fn new(recipe: &Recipe, at: usize, stroke: &Stroke) -> Self {
        let radius = (stroke.radius_m / recipe.design_radius_m.max(1.0)).max(0.0);
        let to_way = |point: &[i32; 3]| DVec3::from(point.map(f64::from)) / STROKE_UNIT;
        let path: Vec<_> = stroke.path.iter().map(to_way).collect();
        let sum: DVec3 = path.iter().sum();
        let middle = sum / path.len().max(1) as f64;
        let far = path.iter().map(|point| point.distance(middle));
        Self {
            at,
            is_biome: stroke.kind == StrokeKind::Biome,
            radius,
            inner: radius * (1.0 - stroke.soft.clamp(0.0, 1.0)),
            reach: far.fold(0.0, f64::max) + radius,
            path,
            middle,
        }
    }

    /// Its straight pieces. A dab is one without any length.
    fn pieces(&self) -> impl Iterator<Item = [DVec3; 2]> {
        let next = self.path.iter().skip(1).chain(self.path.last());
        let pieces = self.path.iter().zip(next).map(|(a, b)| [*a, *b]);
        pieces.take(self.path.len().saturating_sub(1).max(1))
    }

    fn is_felt(&self, up: DVec3) -> bool {
        up.distance(self.middle) < self.reach
            && self.pieces().any(|piece| distance(piece, up) < self.radius)
    }

    /// Whether nothing is left to see of `under`, which was painted before. Each
    /// piece has to lie inside one piece of this one, so it can miss a stroke
    /// that several pieces cover together, and is never wrong about one it names.
    fn covers(&self, under: &Self) -> bool {
        let room = self.inner - under.radius;
        let inside = |[a, b]: [DVec3; 2]| {
            let mut pieces = self.pieces();
            // Between its ends a piece is never farther away than at one of them.
            pieces.any(|piece| distance(piece, a) <= room && distance(piece, b) <= room)
        };
        // Only a biome hides what was there. Changes of the climate add up.
        self.is_biome && under.is_biome && room >= 0.0 && under.pieces().all(inside)
    }
}

fn distance([from, to]: [DVec3; 2], at: DVec3) -> f64 {
    let along = to - from;
    let length = along.length_squared();
    let t = if length > 0.0 {
        ((at - from).dot(along) / length).clamp(0.0, 1.0)
    } else {
        0.0
    };
    at.distance(from + along * t)
}

/// The most strokes that lie over one place of any path.
fn most_over_one_place(brushes: &[Brush]) -> usize {
    if brushes.len() <= MOST_OVER_ONE_PLACE {
        return brushes.len().min(1);
    }
    let points: Vec<DVec3> = brushes.iter().flat_map(|b| &b.path).copied().collect();
    let every = points.len().div_ceil(MOST_PLACES).max(1);
    points
        .par_iter()
        .step_by(every)
        .map(|up| brushes.iter().filter(|brush| brush.is_felt(*up)).count())
        .max()
        .unwrap_or(0)
}

pub(super) fn check(recipe: &Recipe) -> Option<Finding> {
    let mut brushes: Vec<Brush> = shown(recipe)
        .map(|(at, stroke)| Brush::new(recipe, at, stroke))
        .collect();
    let strokes = most_over_one_place(&brushes);
    if strokes <= MOST_OVER_ONE_PLACE {
        return None;
    }
    let covered: BTreeSet<usize> = brushes
        .par_iter()
        .enumerate()
        .filter(|(i, under)| brushes[i + 1..].iter().any(|over| over.covers(under)))
        .map(|(_, under)| under.at)
        .collect();
    brushes.retain(|brush| !covered.contains(&brush.at));
    // Offered only where it is enough.
    let helps = most_over_one_place(&brushes) <= MOST_OVER_ONE_PLACE;
    Some(Finding {
        problem: Problem::ManyStrokes { strokes },
        biome: None,
        fix: helps.then_some(Fix::RemoveStrokes(covered)),
    })
}
