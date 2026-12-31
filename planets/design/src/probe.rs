//! Why a place is what it is.

use cosmos_planet::{Biome, Ground, Paint, Recipe, SLOTS, StrokeKind};
use glam::DVec3;

/// What put a biome where it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    /// It is the nearest one on the climate chart. Also where a brush changed
    /// the climate, and where there is no biome at all.
    Climate,
    /// The rules of a special biome hold there.
    Special,
    /// A brush laid it there.
    Painted,
}

/// What there is to say about a place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Probe {
    pub up: DVec3,
    /// The slot of the strongest biome drawn there.
    pub biome: Option<u8>,
    pub reason: Reason,
    pub temperature_c: f64,
    /// 0 to 100.
    pub moisture: f64,
    /// Above the sea, as the rules of the biomes see it.
    pub altitude_m: f64,
    /// The drawn ground above the sea, in its finest detail.
    pub ground_m: f64,
    /// Degrees north of the equator, less than 0 in the south.
    pub latitude_deg: f64,
    /// The next nearest biome on the climate chart, where the climate decided.
    pub next: Option<u8>,
}

/// Asks about `up`, a direction of length 1. `recipe` is the one `ground` was
/// made from. It tells of biomes, whatever the ground shows.
pub fn probe(ground: &Ground, recipe: &Recipe, up: DVec3) -> Probe {
    let patch = ground.near(up, 0.0);
    // Only the height depends on the spacing, so the biome is the same one in
    // tiles of every size.
    let sample = patch.sample(up, ground.finest_spacing());
    let biome = sample.main_biome();
    let by_climate = ground.by_climate(sample.temperature_c, sample.moisture);
    let reason = biome.map_or(Reason::Climate, |slot| {
        let special = |biome: &Biome| biome.slot == slot && biome.special.is_some();
        // Most places have no paint, and need no closer look at it.
        let painted = if patch.painted(up)[Paint::Biome as usize] > 0.0 {
            painted_biomes(ground, recipe, up)[usize::from(slot)]
        } else {
            0.0
        };
        if painted * 2.0 > sample.biomes[usize::from(slot)] {
            Reason::Painted
        } else if by_climate.first() == Some(&slot) {
            Reason::Climate
        } else if recipe.biomes.values().any(special) {
            Reason::Special
        } else {
            // A little paint was enough to make it the strongest.
            Reason::Painted
        }
    });
    let next = by_climate.into_iter().find(|slot| Some(*slot) != biome);
    Probe {
        up,
        biome,
        reason,
        temperature_c: sample.temperature_c,
        moisture: sample.moisture,
        altitude_m: sample.altitude_m,
        ground_m: sample.height_m - ground.sea_level(),
        latitude_deg: up.y.clamp(-1.0, 1.0).asin().to_degrees(),
        next: next.filter(|_| biome.is_some() && reason == Reason::Climate),
    }
}

/// How much of each biome brushes laid at `up`: what there is on the same
/// planet when no biome grows anywhere by itself.
fn painted_biomes(ground: &Ground, recipe: &Recipe, up: DVec3) -> [f64; SLOTS] {
    let unplaced = |(id, biome): (&String, &Biome)| {
        let biome = Biome {
            slot: biome.slot,
            ..Biome::default()
        };
        (id.clone(), biome)
    };
    let strokes = recipe.strokes.iter();
    let only_paint = Recipe {
        design_radius_m: recipe.design_radius_m,
        biomes: recipe.biomes.iter().map(unplaced).collect(),
        strokes: strokes
            .filter(|stroke| stroke.kind == StrokeKind::Biome)
            .cloned()
            .collect(),
        ..Recipe::default()
    };
    let paint = Ground::new(&only_paint, ground.radius(), None);
    paint
        .near(up, 0.0)
        .sample(up, ground.finest_spacing())
        .biomes
}

#[cfg(test)]
mod tests {
    use cosmos_planet::{GRID, Shows, Stroke, TileId, TileMesh, finest_level, from_text};
    use rayon::prelude::*;

    use super::*;
    use crate::map::{Map, SIZE};

    const RADIUS: f64 = 1_200_000.0;

    fn temperate() -> Recipe {
        let text = include_str!("../../world/starts/temperate.planet");
        from_text(text).unwrap().recipe
    }

    fn ground(recipe: &Recipe) -> Ground {
        Ground::new(recipe, RADIUS, None)
    }

    fn dab(kind: StrokeKind, amount: f64, biome: &str, up: DVec3) -> Stroke {
        Stroke {
            id: "s".into(),
            kind,
            amount,
            biome: biome.into(),
            radius_m: 60_000.0,
            soft: 0.5,
            path: vec![Stroke::point(up)],
            hidden: false,
            other: Default::default(),
        }
    }

    /// A good example of a biome.
    fn example(recipe: &Recipe, id: &str) -> DVec3 {
        let map = Map::new(&ground(recipe), SIZE);
        map.example(recipe.biomes[id].slot).expect(id)
    }

    /// A number from 0 to 1 that looks random.
    fn chance(seed: u32) -> f64 {
        let bits = u64::from(seed + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let bits = (bits ^ (bits >> 31)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        (bits >> 40) as f64 / f64::from(1u32 << 24)
    }

    #[test]
    fn a_hundred_places_are_named_as_they_are_drawn() {
        let mut recipe = temperate();
        recipe.strokes = vec![dab(StrokeKind::Biome, 0.0, "desert", DVec3::X)];
        let ground = ground(&recipe);
        let levels = [0, 3, 8, finest_level(RADIUS)];
        let mut found = [false; SLOTS];
        for level in levels {
            let named: Vec<_> = (0..100u32)
                .into_par_iter()
                .map(|n| {
                    let pick = |part: u32, of: u32| {
                        let chance = chance(n * 8 + part + u32::from(level) * 1000);
                        (chance * f64::from(of)) as u32
                    };
                    let tile = TileId {
                        face: pick(0, 6) as u8,
                        level,
                        x: pick(1, 1 << level),
                        y: pick(2, 1 << level),
                    };
                    let [x, y] = [pick(3, GRID + 1), pick(4, GRID + 1)];
                    let vertex =
                        TileMesh::build(&ground, tile).vertices[(y * (GRID + 1) + x) as usize];
                    let up = tile.up([x, y].map(|v| f64::from(v) / f64::from(GRID)));
                    let probe = probe(&ground, &recipe, up);
                    assert!(vertex.weights[0] > 0);
                    assert_eq!(probe.biome, Some(vertex.slots[0]), "{tile:?} {x} {y}");
                    vertex.slots[0]
                })
                .collect();
            named
                .into_iter()
                .for_each(|slot| found[usize::from(slot)] = true);
        }
        assert!(found.iter().filter(|found| **found).count() >= 8);
    }

    #[test]
    fn the_climate_is_the_reason_for_grass() {
        let recipe = temperate();
        let up = example(&recipe, "grass");
        // What the ground shows is no matter.
        let ground = ground(&recipe).showing(Shows::Moisture);
        let probe = probe(&ground, &recipe, up);
        assert_eq!(probe.biome, Some(recipe.biomes["grass"].slot));
        assert_eq!(probe.reason, Reason::Climate);
        let order = ground.by_climate(probe.temperature_c, probe.moisture);
        assert_eq!(probe.next, Some(order[1]));
        assert!(probe.altitude_m > 0.0 && probe.ground_m > 0.0);
    }

    #[test]
    fn the_sea_floor_and_peaks_are_there_by_their_rules() {
        let recipe = temperate();
        let ground = ground(&recipe);
        for (id, heights) in [("floor", -9000.0..0.0), ("peaks", 2000.0..9000.0)] {
            let probe = probe(&ground, &recipe, example(&recipe, id));
            assert_eq!(probe.biome, Some(recipe.biomes[id].slot));
            assert_eq!((probe.reason, probe.next), (Reason::Special, None));
            assert!(heights.contains(&probe.altitude_m), "{probe:?}");
        }
    }

    #[test]
    fn a_painted_biome_says_so_wherever_it_is_painted() {
        let plain = temperate();
        // Under the sea too, and where the same biome grows by itself.
        for place in ["floor", "grass", "peaks"] {
            let up = example(&plain, place);
            for id in ["grass", "floor"] {
                let mut recipe = plain.clone();
                recipe.strokes = vec![
                    dab(StrokeKind::Temperature, 5.0, "", up),
                    dab(StrokeKind::Biome, 0.0, id, up),
                ];
                let painted = ground(&recipe);
                let here = probe(&painted, &recipe, up);
                assert_eq!(here.biome, Some(recipe.biomes[id].slot));
                assert_eq!((here.reason, here.next), (Reason::Painted, None));
                // Past the brush everything is as it was.
                let beside = (up + up.any_orthonormal_vector() * 0.06).normalize();
                assert_eq!(
                    probe(&painted, &recipe, beside),
                    probe(&ground(&plain), &plain, beside)
                );
            }
        }
    }

    #[test]
    fn a_climate_brush_leaves_the_climate_as_the_reason() {
        let mut recipe = temperate();
        let up = example(&recipe, "grass");
        let before = probe(&ground(&recipe), &recipe, up);
        recipe.strokes = vec![dab(StrokeKind::Temperature, -40.0, "", up)];
        let after = probe(&ground(&recipe), &recipe, up);
        assert!((before.temperature_c - after.temperature_c - 40.0).abs() < 1.0e-9);
        assert_eq!(after.biome, Some(recipe.biomes["ice"].slot));
        assert_eq!(after.reason, Reason::Climate);
        assert!(after.next.is_some());
    }

    #[test]
    fn latitude_is_north_of_the_equator() {
        let recipe = Recipe::bare();
        let ground = ground(&recipe);
        for (up, degrees) in [
            (DVec3::Y, 90.0),
            (DVec3::X, 0.0),
            (DVec3::new(0.0, -0.5, 0.75f64.sqrt()), -30.0),
        ] {
            let found = probe(&ground, &recipe, up).latitude_deg;
            assert!((found - degrees).abs() < 1.0e-9);
        }
    }

    #[test]
    fn a_planet_without_biomes_has_nothing_to_name() {
        let mut recipe = temperate();
        recipe.biomes.clear();
        let probe = probe(&ground(&recipe), &recipe, DVec3::X);
        assert_eq!((probe.biome, probe.next), (None, None));
    }
}
