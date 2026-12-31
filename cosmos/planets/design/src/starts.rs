//! The planets a new file can begin from. Each is an ordinary `.planet` file in
//! `design/starts/`: open one in the editor to change it.

use std::sync::OnceLock;

use cosmos_planet::{Biome, Color, Land, Recipe, Shape, ShapeKind, from_text};

use crate::checks::MOST_RELIEF;
use crate::randomise::fresh::fitted;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Start {
    Temperate,
    Desert,
    Ice,
    Ocean,
    Volcanic,
    BarrenMoon,
    /// One of the others with another ground for each seed.
    Surprise,
    /// Land and a climate with one biome, for somebody who wants to choose all
    /// of them.
    Empty,
}

/// The starts that have a file.
const PLANETS: usize = 6;

const TEXTS: [&str; PLANETS] = [
    // The planet of the ground's own tests.
    include_str!("../../world/starts/temperate.planet"),
    include_str!("../starts/desert.planet"),
    include_str!("../starts/ice.planet"),
    include_str!("../starts/ocean.planet"),
    include_str!("../starts/volcanic.planet"),
    include_str!("../starts/barren_moon.planet"),
];

/// They are read once: the start page asks for all of them each time it opens.
/// One that did not read would be a bare ball, and a test makes sure that all
/// of them do.
fn planet(which: usize) -> Recipe {
    static PLANETS_READ: OnceLock<[Recipe; PLANETS]> = OnceLock::new();
    let read = |text| from_text(text).map_or_else(|_| Recipe::bare(), |loaded| loaded.recipe);
    PLANETS_READ.get_or_init(|| TEXTS.map(read))[which].clone()
}

impl Start {
    pub const ALL: [Self; 8] = [
        Self::Temperate,
        Self::Desert,
        Self::Ice,
        Self::Ocean,
        Self::Volcanic,
        Self::BarrenMoon,
        Self::Surprise,
        Self::Empty,
    ];

    /// What it is called in the keys of texts. It never changes.
    pub fn id(self) -> &'static str {
        match self {
            Self::Temperate => "temperate",
            Self::Desert => "desert",
            Self::Ice => "ice",
            Self::Ocean => "ocean",
            Self::Volcanic => "volcanic",
            Self::BarrenMoon => "barren_moon",
            Self::Surprise => "surprise",
            Self::Empty => "empty",
        }
    }

    /// The planet it stands for. `seed` is only for the surprise.
    pub fn recipe(self, seed: u64) -> Recipe {
        match self {
            Self::Surprise => {
                // Seeds that follow each other are to give different planets.
                let mixed = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 32;
                Recipe {
                    seed,
                    ..planet((mixed % PLANETS as u64) as usize)
                }
            }
            Self::Empty => empty(),
            _ => planet(self as usize),
        }
    }
}

fn empty() -> Recipe {
    let mut recipe = Recipe {
        name: "Empty".to_owned(),
        land: Land {
            relief_m: 3000.0,
            ..Land::default()
        },
        air: "Earthlike".to_owned(),
        ..Recipe::bare()
    };
    for ground in recipe.biomes.values_mut() {
        ground.ground = Shape {
            shape: ShapeKind::Rolling,
            height_m: 30.0,
            size_m: 1000.0,
            mountains: 0.6,
            ..Shape::default()
        };
        // Lighter than what has no biome at all, so that it is seen to be one.
        let color = Color([0x9a, 0x8d, 0x78]);
        ground.map_color = color;
        for layer in &mut ground.layers {
            layer.color = color;
        }
    }
    recipe
}

/// What a newly created file holds: a planet nobody chose a start for.
pub fn new_file() -> Recipe {
    Recipe::default()
}

/// Whether `recipe` still has to begin. A planet somebody works on has a biome.
pub fn is_new(recipe: &Recipe) -> bool {
    recipe.biomes.is_empty()
}

/// The planet of `start` in the file that held `old`. The file stays the same
/// one to everything that knows it, so it keeps its id, and the name somebody
/// gave it.
pub fn begin(old: &Recipe, start: Start, seed: u64) -> Recipe {
    let mut recipe = start.recipe(seed);
    if !old.id.is_empty() {
        recipe.id.clone_from(&old.id);
    }
    if !old.name.is_empty() {
        recipe.name.clone_from(&old.name);
    }
    recipe
}

/// Makes a starting planet as large as `radius_m`. Its mountains stay as high as
/// they are, unless the planet is too small for them: then everything that goes
/// by height shrinks with them.
pub fn resize(recipe: &mut Recipe, radius_m: f64) {
    if !radius_m.is_finite() || radius_m <= 0.0 || recipe.design_radius_m <= 0.0 {
        return;
    }
    let old = recipe.clone();
    recipe.design_radius_m = radius_m;
    let most = radius_m * MOST_RELIEF * 0.8;
    if old.land.relief_m > most {
        recipe.land.relief_m = most;
        let less = most / old.land.relief_m;
        recipe.land.sea_level_m *= less;
        // Hills keep their slopes.
        for biome in recipe.biomes.values_mut() {
            biome.ground.height_m *= less;
            biome.ground.size_m *= less;
        }
    }
    let special = |biome: &Biome| biome.special.is_some();
    let ids: Vec<&String> = old
        .biomes
        .iter()
        .filter(|(_, biome)| special(biome))
        .map(|(id, _)| id)
        .collect();
    let all = ids.iter().map(|id| recipe.biomes[*id].clone()).collect();
    for (id, biome) in ids.into_iter().zip(fitted(all, &old, recipe)) {
        recipe.biomes.insert(id.clone(), biome);
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use cosmos_planet::{Ground, SLOTS, to_text};
    use glam::DVec3;
    use rayon::prelude::*;

    use super::*;

    /// All but Temperate, whose file was written by hand.
    const OWN: [Start; 5] = [
        Start::Desert,
        Start::Ice,
        Start::Ocean,
        Start::Volcanic,
        Start::BarrenMoon,
    ];

    /// The share of the planet that each slot has, and the one below the sea.
    fn shares(recipe: &Recipe) -> ([f64; SLOTS], f64) {
        const COUNT: u32 = 12_000;
        let ground = Ground::new(recipe, recipe.design_radius_m, None);
        let all = ground.near(DVec3::ZERO, 2.0);
        // A spiral from pole to pole: as many places on each piece of the ball.
        let samples: Vec<_> = (0..COUNT)
            .into_par_iter()
            .map(|i| {
                let y = 1.0 - (2.0 * f64::from(i) + 1.0) / f64::from(COUNT);
                let (sin, cos) = (f64::from(i) * 2.399_963_229_728_653).sin_cos();
                let out = (1.0 - y * y).sqrt();
                all.sample(DVec3::new(out * cos, y, out * sin), 10_000.0)
            })
            .collect();
        let mut shares = [0.0; SLOTS];
        let mut sea = 0.0;
        for sample in samples {
            for (share, here) in shares.iter_mut().zip(sample.biomes) {
                *share += here / f64::from(COUNT);
            }
            if sample.altitude_m < 0.0 {
                sea += 1.0 / f64::from(COUNT);
            }
        }
        (shares, sea)
    }

    #[test]
    fn every_file_reads_without_a_note_and_is_written_the_same() {
        for (text, start) in TEXTS.iter().zip(Start::ALL) {
            let loaded = from_text(text).expect("reads");
            assert_eq!(loaded.notes, [], "{start:?}");
            assert_eq!(loaded.recipe, start.recipe(0));
            if OWN.contains(&start) {
                assert_eq!(to_text(&loaded.recipe).expect("writes"), *text, "{start:?}");
            }
        }
    }

    #[test]
    fn every_biome_has_a_place_on_its_planet_and_none_has_it_all() {
        for start in OWN {
            let recipe = start.recipe(0);
            assert!((5..=9).contains(&recipe.biomes.len()), "{start:?}");
            let (shares, _) = shares(&recipe);
            for (id, biome) in &recipe.biomes {
                let share = shares[usize::from(biome.slot)];
                assert!((0.005..0.7).contains(&share), "{start:?} {id}: {share}");
            }
        }
    }

    #[test]
    fn the_sea_is_where_the_name_says() {
        let sea = |start: Start| shares(&start.recipe(0)).1;
        assert!((0.8..0.95).contains(&sea(Start::Ocean)));
        assert_eq!(sea(Start::Desert), 0.0);
        assert_eq!(sea(Start::BarrenMoon), 0.0);
        // Of lava.
        assert!((0.2..0.5).contains(&sea(Start::Volcanic)));
    }

    #[test]
    fn biomes_are_told_apart_on_the_map() {
        for start in OWN {
            let recipe = start.recipe(0);
            let all: Vec<_> = recipe.biomes.iter().collect();
            for (i, (a, first)) in all.iter().enumerate() {
                for (b, second) in &all[i + 1..] {
                    let apart: f64 = first
                        .map_color
                        .0
                        .iter()
                        .zip(second.map_color.0)
                        .map(|(&a, b)| (f64::from(a) - f64::from(b)).powi(2))
                        .sum();
                    assert!(apart.sqrt() > 40.0, "{start:?}: {a} and {b}");
                }
            }
        }
    }

    #[test]
    fn every_biome_has_ground_to_look_at() {
        for start in Start::ALL {
            for (id, biome) in start.recipe(3).biomes {
                let [first, others @ ..] = &biome.layers[..] else {
                    panic!("{start:?} {id} has no layer");
                };
                // Without a hole on any slope.
                assert_eq!(first.slope_deg, None, "{start:?} {id}");
                assert!(others.iter().all(|layer| layer.slope_deg.is_some()));
            }
        }
    }

    #[test]
    fn a_seed_always_gives_the_same_surprise_and_all_of_them_come() {
        let surprise = |seed| Start::Surprise.recipe(seed);
        assert_eq!(surprise(3), surprise(3));
        assert_eq!(surprise(3).seed, 3);
        let names: BTreeSet<_> = (0..60).map(|seed| surprise(seed).name).collect();
        assert_eq!(names.len(), PLANETS);
        assert_eq!(Start::Ice.recipe(1), Start::Ice.recipe(2));
    }

    #[test]
    fn a_start_can_be_made_for_another_size() {
        for start in Start::ALL {
            let mut small = start.recipe(1);
            resize(&mut small, 60_000.0);
            assert_eq!(small.design_radius_m, 60_000.0);
            assert!(small.land.relief_m <= 60_000.0 * MOST_RELIEF, "{start:?}");
            let ground = Ground::new(&small, 60_000.0, None);
            let ways: Vec<DVec3> = (0..500)
                .map(|at| {
                    let y = (f64::from(at) + 0.5) / 250.0 - 1.0;
                    let (sin, cos) = (f64::from(at) * 2.4).sin_cos();
                    let flat = (1.0 - y * y).sqrt();
                    DVec3::new(cos * flat, y, sin * flat)
                })
                .collect();
            let mut out = vec![cosmos_planet::Sample::default(); ways.len()];
            ground.samples(&ways, &mut out);
            let steepest = out.iter().map(|it| it.height_m.abs()).fold(0.0, f64::max);
            assert!(steepest < 60_000.0 * MOST_RELIEF, "{start:?}: {steepest}");
            let mut large = start.recipe(1);
            let relief = large.land.relief_m;
            resize(&mut large, 6e6);
            assert_eq!(large.land.relief_m, relief, "{start:?}");
            let mut same = start.recipe(1);
            let radius = same.design_radius_m;
            resize(&mut same, radius);
            assert_eq!(same, start.recipe(1), "{start:?}");
            resize(&mut same, 0.0);
            assert_eq!(same.design_radius_m, radius);
        }
    }

    #[test]
    fn a_new_file_begins_once_and_stays_the_same_file() {
        let mut file = new_file();
        assert!(is_new(&file));
        assert_eq!(begin(&file, Start::Ice, 0).name, "Ice");
        (file.id, file.name) = ("mine".to_owned(), "Home".to_owned());
        let ids: BTreeSet<_> = Start::ALL.map(Start::id).into_iter().collect();
        assert_eq!(ids.len(), Start::ALL.len());
        for start in Start::ALL {
            let begun = begin(&file, start, 5);
            assert!(!is_new(&begun), "{start:?}");
            assert_eq!((&*begun.id, &*begun.name), ("mine", "Home"));
        }
    }

    /// On ground that takes boxes, as long as voxels have no table of biomes.
    #[test]
    fn most_of_every_planet_looks_the_same_in_boxes() {
        for start in Start::ALL {
            let recipe = start.recipe(3);
            let ground = Ground::new(&recipe, recipe.design_radius_m, None);
            let boxes = cosmos_planet::Boxes::new(&recipe, &ground);
            let rules = boxes.rules(&recipe).len();
            assert!(rules < cosmos_planet::RULES, "{start:?}: {rules}");
            assert!(boxes.right > 0.75, "{start:?}: {}", boxes.right);
            // Only small ones are given up.
            let largest = boxes.merged.first().map_or(0.0, |merged| merged.share);
            assert!(largest < 0.07, "{start:?}: {:?}", boxes.merged);
        }
    }
}
