//! Reading and writing the `.planet` file. Text in, text out: the caller owns
//! the disk.

use crate::recipe::{FORMAT, GENERATOR, Recipe, SLOTS};

/// The extension of a planet's file.
pub const EXTENSION: &str = "planet";

/// Why a file could not be read or written.
#[derive(Debug, thiserror::Error)]
pub enum FileError {
    #[error("this is not a planet file: {0}")]
    Unreadable(#[source] serde_json::Error),
    /// Text cannot hold "infinity" or "not a number". Writing it anyway would
    /// make a file that no longer opens.
    #[error("{0} has a value that is not a number")]
    NotANumber(String),
    #[error("the planet could not be written: {0}")]
    Unwritable(#[source] serde_json::Error),
}

/// Something the designer should know about a file that did open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileNote {
    /// Made by a newer version. What this one does not know is kept.
    NewerFormat(u32),
    /// Its ground needs rules that this version does not have, so it is made
    /// with the newest ones there are.
    UnknownGenerator(u32),
    /// Two biomes have one slot, or a slot is past the last. The biome is left
    /// out.
    BadSlot { biome: String },
    /// A stroke paints a biome that is not in the file.
    MissingBiome { stroke: String },
}

/// A file that was read.
#[derive(Clone, Debug)]
pub struct Loaded {
    pub recipe: Recipe,
    pub notes: Vec<FileNote>,
}

pub fn from_text(text: &str) -> Result<Loaded, FileError> {
    // When the format goes up, older files are brought forward here, one step
    // at a time, before they are read.
    let recipe: Recipe = serde_json::from_str(text).map_err(FileError::Unreadable)?;
    let notes = notes_on(&recipe);
    Ok(Loaded { recipe, notes })
}

fn notes_on(recipe: &Recipe) -> Vec<FileNote> {
    let mut notes = Vec::new();
    if recipe.format > FORMAT {
        notes.push(FileNote::NewerFormat(recipe.format));
    }
    if !(1..=GENERATOR).contains(&recipe.generator) {
        notes.push(FileNote::UnknownGenerator(recipe.generator));
    }
    let mut taken = [false; SLOTS];
    for (id, biome) in &recipe.biomes {
        match taken.get_mut(usize::from(biome.slot)) {
            Some(slot) if !*slot => *slot = true,
            _ => notes.push(FileNote::BadSlot { biome: id.clone() }),
        }
    }
    for stroke in &recipe.strokes {
        if stroke.kind == crate::StrokeKind::Biome && !recipe.biomes.contains_key(&stroke.biome) {
            notes.push(FileNote::MissingBiome {
                stroke: stroke.id.clone(),
            });
        }
    }
    notes
}

/// The text of the file that holds `recipe`. The same planet always gives the
/// same text.
pub fn to_text(recipe: &Recipe) -> Result<String, FileError> {
    if let Some(place) = first_bad_number(recipe) {
        return Err(FileError::NotANumber(place));
    }
    let mut text = serde_json::to_string_pretty(recipe).map_err(FileError::Unwritable)?;
    text.push('\n');
    Ok(text)
}

/// Where the first number is that text cannot hold.
fn first_bad_number(recipe: &Recipe) -> Option<String> {
    let bad = |numbers: &[f64]| numbers.iter().any(|number| !number.is_finite());
    let (land, climate) = (&recipe.land, &recipe.climate);
    if bad(&[
        recipe.design_radius_m,
        recipe.blend,
        recipe.gravity_m_s2,
        recipe.volcanoes,
        recipe.ice_over_water,
        land.sea_level_m,
        land.relief_m,
        climate.equator_c,
        climate.pole_c,
        climate.lapse_c_per_km,
        climate.sea_influence,
        climate.roughness,
    ]) || climate.moisture.iter().any(|point| bad(point))
    {
        return Some("the planet".to_owned());
    }
    if !recipe.weather.are_finite() {
        return Some("the weather".to_owned());
    }
    for biome in recipe.biomes.values() {
        let mut numbers = vec![
            biome.ground.height_m,
            biome.ground.size_m,
            biome.ground.mountains,
        ];
        if let Some(place) = &biome.place {
            numbers.extend([place.temperature_c, place.moisture, place.reach]);
        }
        if let Some(special) = &biome.special {
            numbers.push(special.soft_m);
            numbers.extend(special.altitude_m.into_iter().flatten());
            numbers.extend(special.latitude_deg.into_iter().flatten());
            numbers.extend(
                special
                    .patches
                    .map(|p| [p.size_m, p.amount])
                    .into_iter()
                    .flatten(),
            );
        }
        numbers.extend(
            biome
                .layers
                .iter()
                .filter_map(|layer| layer.slope_deg)
                .flatten(),
        );
        if bad(&numbers) {
            return Some(format!("\"{}\"", biome.name));
        }
    }
    recipe
        .strokes
        .iter()
        .find(|stroke| bad(&[stroke.amount, stroke.radius_m, stroke.soft]))
        .map(|stroke| format!("the stroke {}", stroke.id))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wishes_for_the_weather_are_kept_and_old_files_stay_as_they_are() {
        use cosmos_weather::{Kind, Wish};
        let mut recipe = Recipe::bare();
        assert!(!to_text(&recipe).unwrap().contains("weather"));
        let wish = Wish {
            forbidden: true,
            ..Wish::default()
        };
        recipe.weather.set(Kind::Meteors, wish);
        let text = to_text(&recipe).unwrap();
        // One of a newer version stays too.
        let text = text.replace(
            "\"meteors\": {",
            "\"frogs\": {\"often\": 2.0}, \"meteors\": {",
        );
        let read = from_text(&text).unwrap().recipe;
        assert!(read.weather.of(Kind::Meteors).forbidden);
        assert!(to_text(&read).unwrap().contains("frogs"));
        let endless = Wish {
            often: Some(f64::INFINITY),
            ..Wish::default()
        };
        recipe.weather.set(Kind::Meteors, endless);
        assert!(matches!(to_text(&recipe), Err(FileError::NotANumber(_))));
    }

    use crate::{LandStyle, ShapeKind};

    #[test]
    fn volcanoes_and_buried_seas_are_only_in_files_that_need_them() {
        let mut recipe = Recipe::default();
        let text = to_text(&recipe).unwrap();
        assert!(!text.contains("volcanoes") && !text.contains("ice_over_water"));
        (recipe.volcanoes, recipe.ice_over_water) = (0.0, 0.4);
        let read = from_text(&to_text(&recipe).unwrap()).unwrap().recipe;
        assert_eq!(read, recipe);
    }

    const TEMPERATE: &str = include_str!("../starts/temperate.planet");

    #[test]
    fn a_shipped_planet_reads_clean_and_writes_the_same_values() {
        let loaded = from_text(TEMPERATE).expect("reads");
        assert_eq!(loaded.notes, []);
        let text = to_text(&loaded.recipe).expect("writes");
        assert_eq!(from_text(&text).expect("reads").recipe, loaded.recipe);
    }

    #[test]
    fn what_a_newer_version_wrote_is_kept() {
        let text = r##"{"format": 9, "generator": 7, "weather": {"storms": 3},
            "land": {"style": "rings", "tilt": 1.5},
            "biomes": {"a": {"slot": 0, "ground": {"shape": "reefs", "age": 4}, "smell": "salt"},
                       "b": {"slot": 0}, "c": {"slot": 40}},
            "strokes": [{"id": "s", "kind": "biome", "biome": "z", "radius_m": 5.0, "path": []},
                        {"id": "t", "kind": "sound", "radius_m": 5.0, "path": [], "loud": true}]}"##;
        let loaded = from_text(text).expect("reads");
        assert_eq!(
            loaded.notes,
            [
                FileNote::NewerFormat(9),
                FileNote::UnknownGenerator(7),
                FileNote::BadSlot { biome: "b".into() },
                FileNote::BadSlot { biome: "c".into() },
                FileNote::MissingBiome { stroke: "s".into() },
            ]
        );
        let recipe = &loaded.recipe;
        assert_eq!(recipe.land.style, LandStyle::Other("rings".into()));
        assert_eq!(
            recipe.biomes["a"].ground.shape,
            ShapeKind::Other("reefs".into())
        );
        let again: serde_json::Value =
            serde_json::from_str(&to_text(recipe).expect("writes")).expect("json");
        assert_eq!(again["weather"]["storms"], 3);
        assert_eq!(again["land"]["style"], "rings");
        assert_eq!(again["land"]["tilt"], 1.5);
        assert_eq!(again["biomes"]["a"]["ground"]["shape"], "reefs");
        assert_eq!(again["biomes"]["a"]["ground"]["age"], 4);
        assert_eq!(again["biomes"]["a"]["smell"], "salt");
        assert_eq!(again["strokes"][1]["kind"], "sound");
        assert_eq!(again["strokes"][1]["loud"], true);
    }

    #[test]
    fn a_number_that_text_cannot_hold_is_named() {
        let mut recipe = from_text(TEMPERATE).expect("reads").recipe;
        recipe
            .biomes
            .values_mut()
            .next()
            .expect("a biome")
            .ground
            .height_m = f64::NAN;
        assert!(matches!(to_text(&recipe), Err(FileError::NotANumber(_))));
    }

    #[test]
    fn other_text_is_refused() {
        assert!(matches!(from_text("[]x"), Err(FileError::Unreadable(_))));
        let colour = r#"{"biomes": {"a": {"map_color": "green"}}}"#;
        assert!(from_text(colour).is_err());
    }
}
