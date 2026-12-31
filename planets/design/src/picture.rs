//! A small picture of a whole planet, for a card or a file's icon.
//!
//! It is drawn without the renderer, so that a list of planets has its pictures
//! before any globe is open.

use std::f64::consts::TAU;

use cosmos_planet::{Color, Ground, Recipe, Sample, strongest};
use glam::{DMat3, DVec3, Vec3};
use rayon::prelude::*;

use crate::look::{View, colors};

/// How much of the picture the planet takes, from side to side. The rest is for
/// its air.
const FILLS: f64 = 0.92;
/// Where the picture looks from: above the northern half, so that a pole and
/// the equator are both in it.
const LATITUDE: f64 = 0.38;
const LONGITUDE: f64 = 0.6;
/// Toward the sun, with x to the right, y up and z toward the eye.
const SUN: Vec3 = Vec3::new(-0.46, 0.5, 0.73);
/// Light on the side away from the sun.
const SHADE: f32 = 0.035;
const SUNLIGHT: f32 = 1.35;
/// Mountains are this much steeper than they are: true ones hardly show from so
/// far away.
const STEEPER: f64 = 5.0;

/// How strongly an air glows, and its light.
fn glow(air: &str) -> (f32, Vec3) {
    match air {
        "None" => (0.0, Vec3::ZERO),
        "Thin" => (0.35, Vec3::new(0.75, 0.62, 0.5)),
        "Dense" => (1.0, Vec3::new(0.85, 0.55, 0.28)),
        _ => (0.8, Vec3::new(0.3, 0.55, 1.0)),
    }
}

/// The whole planet from the side, `size` pixels wide and high: rows from the
/// top, four bytes for each pixel, colours not multiplied by the last one, which
/// is 0 where there is no planet.
pub fn globe(recipe: &Recipe, size: usize) -> Vec<u8> {
    let half = size as f64 * 0.5;
    let radius = half * FILLS;
    // Pixels from the middle, right and up.
    let offset = |x: usize, y: usize| [x as f64 + 0.5 - half, half - y as f64 - 0.5];
    // Of a planet of radius 1. The last ones lie outside and take the edge's.
    let front = |[x, y]: [f64; 2]| {
        let out = (x * x + y * y).sqrt() / radius;
        let shrink = 1.0 / (radius * out.max(1.0));
        let z = (1.0 - out * out).max(0.0).sqrt();
        DVec3::new(x * shrink, y * shrink, z)
    };
    let turn = DMat3::from_rotation_y(TAU * LONGITUDE) * DMat3::from_rotation_x(-LATITUDE);

    let palette = colors(recipe, View::Natural, None).map(|color| Vec3::from(color.linear()));
    let ground = Ground::new(recipe, recipe.design_radius_m, None);
    let all = ground.near(DVec3::ZERO, 2.0);
    let spacing = ground.radius() / radius.max(1.0);
    // A planet without biomes is not made yet: it has a colour and no land.
    let made = !recipe.biomes.is_empty();
    let seen = |x: usize, y: usize| {
        let [right, up] = offset(x, y);
        if !made || right.hypot(up) > radius + 1.0 {
            return (0.0, palette[0]);
        }
        let place = (turn * front([right, up])).normalize();
        let Sample {
            height_m, biomes, ..
        } = all.sample(place, spacing);
        let (slots, weights) = strongest(&biomes);
        let mixed = slots
            .iter()
            .zip(weights)
            .map(|(&slot, weight)| palette[usize::from(slot)] * (f32::from(weight) / 255.0));
        (height_m / ground.radius(), mixed.sum())
    };
    let places: Vec<(f64, Vec3)> = (0..size * size)
        .into_par_iter()
        .with_min_len(size.max(1))
        .map(|at| seen(at % size, at / size))
        .collect();

    // The ground's own direction, from how high its neighbours are.
    let normal = |x: usize, y: usize| {
        let sphere = front(offset(x, y));
        // Leaning away from what rises. At the edge a pixel covers much ground,
        // and `way` grows with it.
        let lean = |from: [usize; 2], to: [usize; 2]| {
            let at = |[x, y]: [usize; 2]| (front(offset(x, y)), places[y * size + x].0 * STEEPER);
            let ((from, low), (to, high)) = (at(from), at(to));
            let way = to - from;
            way * ((high - low) / way.length_squared().max(1.0e-12))
        };
        let last = size - 1;
        let across = lean([x.saturating_sub(1), y], [(x + 1).min(last), y]);
        let down = lean([x, y.saturating_sub(1)], [x, (y + 1).min(last)]);
        (sphere - across - down).normalize_or(sphere).as_vec3()
    };

    let (strength, air) = glow(&recipe.air);
    let sun = SUN.normalize();
    // How far the glow reaches past the ground, in pixels.
    let reach = (half - radius).max(1.0) as f32;
    let mut out = vec![0; size * size * 4];
    out.par_chunks_mut(4).enumerate().for_each(|(at, pixel)| {
        let (x, y) = (at % size, at / size);
        let [right, up] = offset(x, y);
        let past = (right.hypot(up) - radius) as f32;
        if past > reach {
            return;
        }
        let sphere = front([right, up]).as_vec3();
        let day = (sphere.dot(sun) * 1.6 + 0.25).clamp(0.0, 1.0);
        let solid = (0.5 - past).clamp(0.0, 1.0);
        let lit = if solid > 0.0 {
            let light = normal(x, y).dot(sun).max(0.0) * day;
            let rim = (1.0 - sphere.z).powi(3) * strength * day;
            let ground = places[at].1 * (SHADE + SUNLIGHT * light);
            ground.lerp(air, rim.min(0.75))
        } else {
            Vec3::ZERO
        };
        let fade = (1.0 - past.max(0.0) / reach).powi(2);
        let halo = strength * day * fade * 0.6 * (1.0 - solid);
        let alpha = solid + halo;
        if alpha > 0.0 {
            let light = (lit * solid + air * halo) / alpha;
            pixel[..3].copy_from_slice(&Color::from_linear(light.to_array()).0);
            pixel[3] = (alpha.min(1.0) * 255.0).round() as u8;
        }
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::starts::Start;

    const SIZE: usize = 64;

    fn pixel(picture: &[u8], x: usize, y: usize) -> [u8; 4] {
        let at = (y * SIZE + x) * 4;
        [0, 1, 2, 3].map(|part| picture[at + part])
    }

    #[test]
    fn a_planet_is_round_and_what_is_round_it_is_clear() {
        for start in Start::ALL {
            let picture = globe(&start.recipe(1), SIZE);
            assert_eq!(picture.len(), SIZE * SIZE * 4);
            assert_eq!(pixel(&picture, SIZE / 2, SIZE / 2)[3], 255, "{start:?}");
            for (x, y) in [(0, 0), (63, 0), (0, 63), (63, 63)] {
                assert_eq!(pixel(&picture, x, y), [0; 4], "{start:?}");
            }
        }
    }

    #[test]
    fn the_light_comes_from_the_upper_left() {
        let picture = globe(&Recipe::default(), SIZE);
        let [near, far] = [16, 47].map(|at| pixel(&picture, at, at));
        assert!(near[0] > far[0] + 60, "{near:?} {far:?}");
    }

    #[test]
    fn a_planet_without_biomes_is_a_plain_grey_ball() {
        let recipe = Recipe {
            seed: 9,
            ..Recipe::default()
        };
        let picture = globe(&recipe, SIZE);
        // Another seed would show if it had land.
        assert_eq!(picture, globe(&Recipe::default(), SIZE));
        for [r, g, b, _] in picture.as_chunks().0 {
            assert!(r.abs_diff(*b) < 12 && r.abs_diff(*g) < 12);
        }
    }

    #[test]
    fn only_air_glows_past_the_edge() {
        // Up and to the left of the ball, by less than its air.
        let clear = |air: &str| {
            let recipe = Recipe {
                air: air.to_owned(),
                ..Recipe::default()
            };
            let picture = globe(&recipe, 256);
            let at = 127 - (128.0 * (FILLS + 0.03) / 2.0f64.sqrt()) as usize;
            picture[(at * 256 + at) * 4 + 3]
        };
        assert_eq!(clear("None"), 0);
        assert!(clear("Earthlike") > clear("Thin") && clear("Thin") > 0);
    }

    #[test]
    fn the_smallest_pictures_work() {
        let recipe = Start::Ocean.recipe(0);
        for size in 0..4 {
            assert_eq!(globe(&recipe, size).len(), size * size * 4);
        }
    }
}
