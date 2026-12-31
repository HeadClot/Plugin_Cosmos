//! Biomes to add to a planet. Each is an ordinary biome as a `.planet` file
//! holds them: the built-in ones in `design/presets/built_in.json`, those of a
//! project one to a file. A preset is copied into the planet, so changing it
//! later changes no planet.

use std::sync::{Arc, OnceLock};

use cosmos_planet::{Biome, Ground, Place, Recipe, Special, Stroke, StrokeKind};
use glam::DVec3;

use crate::edits;
use crate::probe::Probe;
use crate::starts::Start;

/// The extension of a preset's file.
pub const EXTENSION: &str = "biome";
/// Where a project keeps its own, seen from the project.
pub const FOLDER: [&str; 2] = ["assets", "biome_presets"];
/// No preset is larger than this. A file that is, is not read.
pub const MOST_BYTES: u64 = 64 * 1024;
/// Strokes a planet has at most.
pub const MOST_STROKES: usize = 4000;

/// The smallest brush there is, in metres.
const LEAST_BRUSH_M: f64 = 50.0;
/// The size of a dab, as a part of the height it is seen from.
const DAB: f64 = 0.12;
/// How much of a dab is soft edge.
const DAB_SOFT: f64 = 0.5;
/// A step of the climate chart: 10 °C, or 10 points of moisture.
const STEP: f64 = 10.0;

/// The presets everybody has. A test makes sure that they read.
pub fn built_in() -> &'static [Arc<Biome>] {
    static READ: OnceLock<Vec<Arc<Biome>>> = OnceLock::new();
    READ.get_or_init(|| {
        let text = include_str!("../presets/built_in.json");
        let read: Vec<Biome> = serde_json::from_str(text).unwrap_or_default();
        read.into_iter().map(Arc::new).collect()
    })
}

/// What a biome looks like as a preset: without what only means something on
/// its planet.
pub fn of(biome: &Biome) -> Biome {
    let mut preset = biome.clone();
    preset.slot = 0;
    preset.locked.clear();
    if let Some(special) = &mut preset.special {
        special.order = 0;
    }
    preset
}

/// Reads the text of a preset's file.
pub fn from_text(text: &str) -> Result<Biome, serde_json::Error> {
    serde_json::from_str(text)
}

/// The text of a preset's file. One that could not be read again, because a
/// value is not a number, is refused.
pub fn to_text(preset: &Biome) -> Result<String, serde_json::Error> {
    let mut text = serde_json::to_string_pretty(preset)?;
    text.push('\n');
    from_text(&text).map(|_| text)
}

/// The biome's id on the planet that shows a preset.
const SHOWN: &str = "preset";
/// No planet is this cold, so what grows there is only where nothing else is.
const NOWHERE_C: f64 = -1000.0;

/// A planet to look at a preset on. One with a climate covers all of it. A
/// special one grows where its rules hold, on bare ground.
pub fn planet_of(preset: &Biome) -> Recipe {
    let mut recipe = Start::Empty.recipe(0);
    for biome in recipe.biomes.values_mut() {
        if let Some(place) = &mut biome.place {
            place.temperature_c = NOWHERE_C;
        }
    }
    // An almost empty planet has room.
    let _ = add(&mut recipe, SHOWN, preset, Where::AsItIs);
    recipe
}

/// The preset that such a planet shows.
pub fn on_planet(recipe: &Recipe) -> Option<&Biome> {
    recipe.biomes.get(SHOWN)
}

/// What a newly created preset's file holds. Without a name it is called as its
/// file is.
pub fn new_file() -> Biome {
    let mut preset = built_in()
        .first()
        .map(|preset| Biome::clone(preset))
        .unwrap_or_default();
    preset.name.clear();
    preset
}

/// The name of the file for a preset called `name`, which every system allows.
pub fn file_name(name: &str) -> String {
    let mut plain = String::new();
    for letter in name.chars() {
        if letter.is_alphanumeric() {
            plain.extend(letter.to_lowercase());
        } else if !plain.ends_with('_') && !plain.is_empty() {
            plain.push('_');
        }
        if plain.len() >= 60 {
            break;
        }
    }
    let plain = plain.trim_end_matches('_');
    // Some names belong to Windows, whatever the extension.
    let taken = |name: &str| {
        let numbered = name.len() == 4 && (name.starts_with("com") || name.starts_with("lpt"));
        matches!(name, "" | "con" | "prn" | "aux" | "nul") || numbered
    };
    if taken(plain) {
        format!("biome_{plain}.{EXTENSION}")
    } else {
        format!("{plain}.{EXTENSION}")
    }
}

/// Whether rules put it on the planet, and not the climate chart.
pub fn is_special(preset: &Biome) -> bool {
    preset.special.is_some()
}

/// Whether every one of the typed `words` is somewhere in its name or in those
/// of its ground.
pub fn matches(preset: &Biome, words: &str) -> bool {
    let mut names = preset.name.to_lowercase();
    for layer in &preset.layers {
        names.push(' ');
        names.push_str(&layer.name.to_lowercase());
    }
    let words = words.to_lowercase();
    words.split_whitespace().all(|word| names.contains(word))
}

/// Where a preset is to grow.
#[derive(Clone, Debug)]
pub enum Where<'a> {
    /// Where its own climate or its own rules put it.
    AsItIs,
    /// In this climate, wherever the planet has it.
    Climate(Place),
    /// Wherever it is as at this place.
    Like(&'a Probe),
    /// Only here, as one dab of a brush.
    Dab {
        up: DVec3,
        radius_m: f64,
        /// The id of the new stroke.
        stroke: String,
    },
}

/// Why a preset was not added.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// The planet has as many biomes as there can be.
    Full,
    /// It has as many brush strokes as there can be.
    TooManyStrokes,
}

/// Adds a copy of `preset` under `id`, which has to be new, and gives back its
/// slot. A planet that has no room for it stays as it was.
pub fn add(recipe: &mut Recipe, id: &str, preset: &Biome, place: Where<'_>) -> Result<u8, Refused> {
    let mut new = of(preset);
    match place {
        Where::AsItIs => {}
        Where::Climate(at) => grow_in(recipe, &mut new, at),
        Where::Like(probe) => {
            // A beach dropped on a beach stays one. Its own rules only make way
            // where they do not hold.
            if is_special(&new) {
                let mut tried = recipe.clone();
                let slot = edits::add(&mut tried, id, new.clone()).ok_or(Refused::Full)?;
                if biome_at(&tried, probe.up) == Some(slot) {
                    *recipe = tried;
                    return Ok(slot);
                }
            }
            let at = Place {
                temperature_c: probe.temperature_c,
                moisture: probe.moisture,
                ..Place::default()
            };
            grow_in(recipe, &mut new, at);
        }
        Where::Dab {
            up,
            radius_m,
            stroke,
        } => {
            if recipe.strokes.len() >= MOST_STROKES {
                return Err(Refused::TooManyStrokes);
            }
            // Without conditions a biome is only where it is painted.
            (new.place, new.special) = (None, Some(Special::default()));
            let slot = edits::add(recipe, id, new).ok_or(Refused::Full)?;
            recipe.strokes.push(Stroke {
                id: stroke,
                kind: StrokeKind::Biome,
                amount: 0.0,
                biome: id.to_owned(),
                radius_m,
                soft: DAB_SOFT,
                path: vec![Stroke::point(up)],
                hidden: false,
                other: Default::default(),
            });
            return Ok(slot);
        }
    }
    edits::add(recipe, id, new).ok_or(Refused::Full)
}

/// How far a dab reaches that is made from `height_m` above the ground of a
/// planet with the radius `planet_m`.
pub fn dab_radius(height_m: f64, planet_m: f64) -> f64 {
    (height_m * DAB).min(planet_m / 3.0).max(LEAST_BRUSH_M)
}

/// The strongest biome at a place of a planet.
pub fn biome_at(recipe: &Recipe, up: DVec3) -> Option<u8> {
    let ground = Ground::new(recipe, recipe.design_radius_m, None);
    let sample = ground.near(up, 0.0).sample(up, ground.finest_spacing());
    sample.main_biome()
}

/// How far a climate is from a dot on the chart, in steps and squared, less its
/// reach. The biome with the lowest score grows there.
pub(crate) fn score(dot: &Place, [temperature_c, moisture]: [f64; 2]) -> f64 {
    let (dt, dm) = (temperature_c - dot.temperature_c, moisture - dot.moisture);
    (dt * dt + dm * dm) / (STEP * STEP) - dot.reach.max(0.0).powi(2)
}

/// Puts the dot of `new` at the climate `at`, with a reach that is enough for it
/// to win there against the biomes the planet has.
fn grow_in(recipe: &Recipe, new: &mut Biome, at: Place) {
    let round = |value: f64| (value * 10.0).round() / 10.0;
    let mut dot = new.place.take().unwrap_or_default();
    dot.temperature_c = round(at.temperature_c);
    dot.moisture = round(at.moisture);
    dot.reach = dot.reach.max(at.reach);
    let climate = [at.temperature_c, at.moisture];
    let dots = recipe
        .biomes
        .values()
        .filter_map(|biome| biome.place.as_ref());
    let strongest = dots.map(|dot| -score(dot, climate)).fold(0.0, f64::max);
    // Half a blend ahead of the next one it is clearly the most of the mix.
    let needed = strongest + recipe.blend.max(0.1) * 0.5;
    if dot.reach.powi(2) < needed {
        dot.reach = (needed.sqrt() * 100.0).ceil() / 100.0;
    }
    (new.place, new.special) = (Some(dot), None);
}

#[cfg(test)]
mod tests {
    use cosmos_planet::LAYERS;
    use rayon::prelude::*;

    use super::*;
    use crate::map::Map;
    use crate::probe::{Reason, probe};
    use crate::shares::Shares;
    use crate::starts::Start;

    const SIZE: [usize; 2] = [256, 128];

    fn preset(name: &str) -> &'static Biome {
        let found = built_in().iter().find(|preset| preset.name == name);
        found.expect(name)
    }

    fn ground(recipe: &Recipe) -> Ground {
        Ground::new(recipe, recipe.design_radius_m, None)
    }

    fn share(recipe: &Recipe, slot: u8) -> f64 {
        Shares::of(&Map::new(&ground(recipe), SIZE)).of_planet(slot)
    }

    /// The probe at a good example of a biome.
    fn at_example(recipe: &Recipe, id: &str) -> Probe {
        let ground = ground(recipe);
        let up = Map::new(&ground, SIZE).example(recipe.biomes[id].slot);
        probe(&ground, recipe, up.expect(id))
    }

    #[test]
    fn there_are_enough_and_every_value_makes_sense() {
        assert!((18..=26).contains(&built_in().len()));
        let within = |value: f64, from: f64, to: f64| (from..=to).contains(&value);
        for preset in built_in() {
            let name = &preset.name;
            assert!((1..=LAYERS).contains(&preset.layers.len()), "{name}");
            assert_eq!(preset.layers[0].slope_deg, None, "{name}");
            for layer in &preset.layers[1..] {
                let [from, to] = layer.slope_deg.expect(name);
                assert!(from < to && within(from, 0.0, 90.0) && within(to, 0.0, 90.0));
            }
            assert!(preset.layers.iter().all(|layer| !layer.name.is_empty()));
            let shape = &preset.ground;
            assert!(within(shape.height_m, 0.0, 1000.0), "{name}");
            assert!(within(shape.size_m, 10.0, 100_000.0), "{name}");
            assert!(within(shape.mountains, 0.0, 1.0), "{name}");
            assert_ne!(preset.place.is_some(), preset.special.is_some(), "{name}");
            if let Some(place) = &preset.place {
                assert!(within(place.temperature_c, -50.0, 60.0), "{name}");
                assert!(within(place.moisture, 0.0, 100.0), "{name}");
                assert!(within(place.reach, 0.0, 1.0), "{name}");
            }
            // Nothing is misspelt.
            assert!(preset.other.is_empty() && preset.ground.other.is_empty());
            assert_eq!(**preset, of(preset), "{name}");
        }
    }

    #[test]
    fn a_planet_shows_a_preset_and_gives_it_back() {
        built_in().par_iter().for_each(|preset| {
            let name = &preset.name;
            let recipe = planet_of(preset);
            let shown = on_planet(&recipe).expect(name);
            assert_eq!(of(shown), **preset, "{name}");
            if !is_special(preset) {
                assert!(share(&recipe, shown.slot) > 0.999, "{name}");
            }
        });
        // The rest is bare ground, not nothing.
        let recipe = planet_of(preset("Sea floor"));
        let shown = share(&recipe, on_planet(&recipe).expect("shown").slot);
        let rest: f64 = recipe
            .biomes
            .values()
            .map(|it| share(&recipe, it.slot))
            .sum();
        assert!(shown > 0.05 && shown < 0.95, "{shown}");
        assert!(rest > 0.999, "{rest}");
    }

    #[test]
    fn a_new_file_reads_back_and_has_no_name() {
        let text = to_text(&new_file()).expect("writes");
        let read = from_text(&text).expect("reads");
        assert_eq!(read, new_file());
        assert!(read.name.is_empty() && !read.layers.is_empty());
    }

    #[test]
    fn they_are_told_apart_by_name_and_on_the_map() {
        for (i, a) in built_in().iter().enumerate() {
            assert!(a.map_color.0.iter().any(|part| *part > 0x28), "{}", a.name);
            for b in &built_in()[i + 1..] {
                assert_ne!(a.name, b.name);
                let parts = a.map_color.0.iter().zip(b.map_color.0);
                let apart: f64 = parts
                    .map(|(&a, b)| (f64::from(a) - f64::from(b)).powi(2))
                    .sum();
                assert!(apart.sqrt() > 24.0, "{} and {}", a.name, b.name);
            }
        }
    }

    #[test]
    fn each_grows_on_a_planet_that_suits_it() {
        let starts = [
            Start::Temperate,
            Start::Desert,
            Start::Ice,
            Start::Ocean,
            Start::Volcanic,
        ];
        let found: Vec<_> = built_in()
            .par_iter()
            .map(|preset| {
                let shares = starts.map(|start| {
                    let mut recipe = start.recipe(0);
                    let slot = add(&mut recipe, "new", preset, Where::AsItIs).unwrap();
                    share(&recipe, slot)
                });
                shares.into_iter().fold(0.0, f64::max)
            })
            .collect();
        for (preset, most) in built_in().iter().zip(found) {
            // A beach is a thin line.
            let enough = if preset.name == "Beach" {
                0.0005
            } else {
                0.005
            };
            assert!(most > enough, "{}: {most}", preset.name);
        }
    }

    #[test]
    fn a_dropped_one_grows_where_it_was_dropped() {
        let recipe = Start::Temperate.recipe(0);
        for place in ["grass", "desert", "ice", "rain"] {
            let here = at_example(&recipe, place);
            for preset in built_in() {
                let mut recipe = recipe.clone();
                let slot = add(&mut recipe, "new", preset, Where::Like(&here)).unwrap();
                let name = &preset.name;
                assert_eq!(biome_at(&recipe, here.up), Some(slot), "{name} {place}");
                let at = recipe.biomes["new"].place.as_ref();
                assert!(at.is_none_or(|at| at.reach < 2.0), "{name} {place}");
            }
        }
    }

    #[test]
    fn a_special_one_keeps_rules_that_hold_there() {
        let recipe = Start::Temperate.recipe(0);
        let mut on_land = recipe.clone();
        let mut at_sea = recipe.clone();
        let sea_floor = preset("Sea floor");
        let sea = at_example(&recipe, "floor");
        add(&mut at_sea, "new", sea_floor, Where::Like(&sea)).unwrap();
        assert!(at_sea.biomes["new"].special.is_some());
        let grass = at_example(&recipe, "grass");
        add(&mut on_land, "new", sea_floor, Where::Like(&grass)).unwrap();
        let new = &on_land.biomes["new"];
        assert!(new.special.is_none() && new.place.is_some());
    }

    #[test]
    fn a_climate_from_the_chart_is_taken_as_it_is() {
        let mut recipe = Start::Temperate.recipe(0);
        let at = Place {
            temperature_c: 13.0,
            moisture: 48.0,
            reach: 0.0,
            ..Place::default()
        };
        let slot = add(&mut recipe, "new", preset("Moor"), Where::Climate(at)).unwrap();
        let place = recipe.biomes["new"].place.clone().unwrap();
        assert_eq!((place.temperature_c, place.moisture), (13.0, 48.0));
        assert_eq!(ground(&recipe).by_climate(13.0, 48.0)[0], slot);
    }

    #[test]
    fn a_dab_is_only_where_it_was_made() {
        let plain = Start::Temperate.recipe(0);
        let up = at_example(&plain, "grass").up;
        let mut recipe = plain.clone();
        let dab = Where::Dab {
            up,
            radius_m: 150_000.0,
            stroke: "dab".to_owned(),
        };
        let slot = add(&mut recipe, "new", preset("Rainforest"), dab).unwrap();
        let here = probe(&ground(&recipe), &recipe, up);
        assert_eq!((here.biome, here.reason), (Some(slot), Reason::Painted));
        // A cap of the ball that is about as large as the brush.
        let part = share(&recipe, slot) / (150_000.0f64 / 1_200_000.0).powi(2) * 4.0;
        assert!((0.4..1.0).contains(&part), "{part}");
        assert_eq!(recipe.strokes.len(), 1);
        // A brush keeps to its smallest and largest size.
        assert_eq!(dab_radius(1.7, 1.0e6), 50.0);
        assert_eq!(dab_radius(1.0e9, 9.0e5), 3.0e5);
        assert_eq!(dab_radius(1.0e5, 1.0e6), 12_000.0);
    }

    #[test]
    fn a_full_planet_stays_as_it_was() {
        let mut recipe = Start::Temperate.recipe(0);
        let here = at_example(&recipe, "grass");
        let desert = preset("Desert");
        while edits::free_slot(&recipe).is_some() {
            let id = format!("n{}", recipe.biomes.len());
            add(&mut recipe, &id, desert, Where::AsItIs).unwrap();
        }
        let full = recipe.clone();
        let dab = Where::Dab {
            up: here.up,
            radius_m: 100.0,
            stroke: "dab".to_owned(),
        };
        for place in [Where::AsItIs, Where::Like(&here), dab] {
            let refused = add(&mut recipe, "x", preset("Beach"), place);
            assert_eq!(refused, Err(Refused::Full));
            assert_eq!(recipe, full);
        }
    }

    #[test]
    fn a_file_brings_back_the_same_biome() {
        let mut biome = Start::Temperate.recipe(0).biomes["peaks"].clone();
        biome.locked.push("name".to_owned());
        biome.other.insert("smell".to_owned(), "snow".into());
        let saved = of(&biome);
        assert!(saved.locked.is_empty() && saved.slot == 0);
        assert_eq!(from_text(&to_text(&saved).unwrap()).unwrap(), saved);
        biome.ground.height_m = f64::NAN;
        assert!(to_text(&biome).is_err());
        assert!(from_text("[1]").is_err());
    }

    #[test]
    fn a_file_can_have_any_name() {
        for (name, file) in [
            ("Red mesas", "red_mesas.biome"),
            ("  a/../b: c?", "a_b_c.biome"),
            ("Moräne", "moräne.biome"),
            ("CON", "biome_con.biome"),
            ("lpt1", "biome_lpt1.biome"),
            ("!!", "biome_.biome"),
        ] {
            assert_eq!(file_name(name), file);
        }
        assert!(file_name(&"ä".repeat(500)).len() < 80);
    }

    #[test]
    fn typed_words_find_presets_by_name_and_ground() {
        let mesas = preset("Red mesas");
        for words in ["", "MESA", "red  mes", "dust"] {
            assert!(matches(mesas, words), "{words}");
        }
        assert!(!matches(mesas, "red sand"));
    }
}
