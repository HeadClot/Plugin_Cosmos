//! What `.planet` and `.biome` files look like, for somebody who has never seen
//! one, and what is wrong with a text that is meant to be one. The editor gives
//! both to the engine's tools for files. The words are in English, as all words for
//! assistants.

#[cfg(test)]
mod tests;

use cosmos_planet::{Biome, FileNote, LAYERS, Recipe, STROKE_UNIT, from_text, to_text};
use cosmos_weather::{Kind, MOST_WISHED, Wish};
use serde_json::{Map, Value, json};

use crate::assist;
use crate::checks::{Finding, Problem};
use crate::fields::{Control, Field};
use crate::shares::Shares;
use crate::{edits, presets};

type Lines = &'static [(&'static str, &'static str)];

const FILE: Lines = &[
    (
        "format",
        "The version of the format. Keep what the file has; 1 in a new one.",
    ),
    (
        "generator",
        "The version of the rules that make the ground. Keep it, or the land changes; 1 in a new one.",
    ),
    (
        "id",
        "Tells the file from all others. Cosmos makes it: never change it, never make one up.",
    ),
    ("name", "What the planet is called."),
    (
        "seed",
        "A whole number. Another one gives other continents and hills. Default 0.",
    ),
    (
        "design_radius_m",
        "The radius it is made at, in metres. Shown larger, the continents grow and the hills stay as high. Default 1000000.",
    ),
    ("land", "The broad shape of the ground: see `land`."),
    ("climate", "How warm and wet it is where: see `climate`."),
    (
        "blend",
        "How far biomes mix into each other, 0.1 to 10. Default 0.6.",
    ),
    (
        "biomes",
        "An object: an id that never changes, with a `biome`. At most 32. At least one needs a `place`.",
    ),
    (
        "strokes",
        "What was painted by hand, in the order it applies: a list of `stroke`. Better left to the editor.",
    ),
    ("air", "One of `choices.air`. Default None."),
    (
        "gravity_m_s2",
        "How strongly things fall. The Earth has 9.81, and that is the default.",
    ),
    (
        "volcanoes",
        "How much of the ground is volcanic, 0 to 1. Default 0.05, as on Earth. Ash needs 0.3.",
    ),
    (
        "ice_over_water",
        "How much of the planet is ice over something warmer, 0 to 1. Default 0. Geysers need 0.2.",
    ),
    (
        "weather",
        "Weather that shall be different from what follows from the planet: an object, a key of `choices.weather` with a `wish`.",
    ),
    (
        "locked",
        "Names of values that randomising leaves alone. Do not change those.",
    ),
];

const LAND: Lines = &[
    ("style", "One of `choices.style`. Default continents."),
    (
        "sea_level_m",
        "Higher floods more land. Lower than the deepest ground there is no sea. Default 0.",
    ),
    (
        "relief_m",
        "From about the deepest sea floor to about the highest peak. Default 7000.",
    ),
];

const CLIMATE: Lines = &[
    (
        "equator_c",
        "Warmth at the equator, at the sea. Default 30.",
    ),
    ("pole_c", "Warmth at the poles, at the sea. Default -28."),
    (
        "lapse_c_per_km",
        "How much colder it gets with each kilometre up. Default 6.5.",
    ),
    (
        "moisture",
        "How wet it is by latitude: a list of [place, moisture]. The place goes up from 0 at the equator to 1 at the poles, as the sine of the latitude. The moisture is 0, a desert, to 100, a rainforest.",
    ),
    (
        "sea_influence",
        "How much wetter coasts are, 0 to 1. Default 0.4.",
    ),
    (
        "roughness",
        "How far the bands of climate wander, 0 to 1. Default 0.35.",
    ),
];

const BIOME: Lines = &[
    (
        "slot",
        "What the game knows it by, 0 to 31, another one for each biome of a planet. It never changes. Not used in a .biome file.",
    ),
    ("name", "What it is called."),
    (
        "map_color",
        "\"#rrggbb\", for lists and maps. The ground does not change.",
    ),
    (
        "place",
        "For a biome that grows by its climate: see `place`. Everywhere the nearest one grows.",
    ),
    (
        "special",
        "For a biome that lies over the others by rules: see `special`. A biome has a place or this. With neither it is only where it is painted.",
    ),
    ("ground", "The shape it gives the ground: see `ground`."),
    (
        "layers",
        "What the ground looks like, a list of `layer`. At most 4: the game does not show more. A later one covers an earlier one.",
    ),
    (
        "locked",
        "Names of values that randomising leaves alone. Do not change those.",
    ),
];

const PLACE: Lines = &[
    ("temperature_c", "Default 15."),
    ("moisture", "0 to 100. Default 50."),
    (
        "reach",
        "How much farther than its neighbours it spreads: 1 is 10 °C or 10 points of moisture. Default 0.",
    ),
];

const SPECIAL: Lines = &[
    (
        "order",
        "Which one lies on top where several hold: the lowest.",
    ),
    (
        "altitude_m",
        "[from, to] above the sea. Left out: at every height.",
    ),
    ("soft_m", "How wide the edges of that are. Default 3."),
    (
        "latitude_deg",
        "[from, to] from the equator, 0 to 90, on both halves. Left out: everywhere.",
    ),
    (
        "patches",
        "Only in patches: { size_m, amount }, and the amount is the share they cover, 0 to 1. Left out: everywhere the rest holds.",
    ),
];

const GROUND: Lines = &[
    ("shape", "One of `choices.shape`. Default flat."),
    ("height_m", "How high the shape is. Default 0."),
    ("size_m", "How large one hill or crater is. Default 1000."),
    (
        "mountains",
        "How much of the planet's mountains it keeps, 0 to 1. Default 1.",
    ),
];

const LAYER: Lines = &[
    ("name", "What it is called."),
    ("color", "\"#rrggbb\", used without a material."),
    (
        "material_asset",
        "A material of the project, by its path. Empty: the colour.",
    ),
    (
        "slope_deg",
        "[from, to], 0 is flat and 90 a wall: where it lies. Left out: everywhere.",
    ),
];

const STROKE: Lines = &[
    ("id", "Used once in the file. Needed."),
    ("kind", "Needed. One of `choices.stroke`."),
    (
        "amount",
        "Degrees, or points of moisture, more or less. Not used for a biome.",
    ),
    ("biome", "The id of the biome it paints."),
    ("radius_m", "At the planet's design radius. Needed."),
    (
        "soft",
        "How much of the radius is a soft edge, 0 to 1. Default 0.",
    ),
    (
        "path",
        "Where it goes: a list of directions [x, y, z] from the middle of the planet, Y up. Needed. `stroke_unit` is a length of 1.",
    ),
    ("hidden", "true: it does nothing for now."),
];

const WISH: Lines = &[
    ("forbidden", "true: it never happens."),
    ("often", "2 is twice as often, 0 is never. At most 4."),
    ("strength", "2 is twice as strong, 0 is never. At most 4."),
];

/// What a biome is made of, in a planet and in a file of its own.
const OF_BIOME: [(&str, Lines); 5] = [
    ("biome", BIOME),
    ("place", PLACE),
    ("special", SPECIAL),
    ("ground", GROUND),
    ("layer", LAYER),
];

/// What else a planet has.
const OF_PLANET: [(&str, Lines); 5] = [
    ("file", FILE),
    ("land", LAND),
    ("climate", CLIMATE),
    ("stroke", STROKE),
    ("wish", WISH),
];

/// What the inspector offers for the field with this key.
fn choices(key: &str) -> &'static [&'static str] {
    match Field::by_key(key).map(|field| field.control) {
        Some(Control::Choice(choices)) => choices,
        _ => &[],
    }
}

fn lines(parts: &[(&str, Lines)], out: &mut Map<String, Value>) {
    for (part, lines) in parts {
        let lines = lines.iter().map(|(key, is)| ((*key).to_owned(), json!(is)));
        out.insert((*part).to_owned(), Value::Object(lines.collect()));
    }
}

/// How a `.planet` file is laid out.
pub fn describe_planet() -> Value {
    let mut out = Map::new();
    lines(&OF_PLANET, &mut out);
    lines(&OF_BIOME, &mut out);
    let weather: Vec<&str> = Kind::ALL.into_iter().map(Kind::key).collect();
    let more = json!({
        "choices": {
            "air": choices("air"),
            "style": choices("land_style"),
            "shape": choices("shape"),
            "stroke": STROKES,
            "weather": weather,
        },
        "stroke_unit": STROKE_UNIT,
        "notes": "A field that is left out has its default. What Cosmos does not know is kept. Heights and \
            sizes are metres, warmth is in °C.",
        "example": planet(),
    });
    out.extend(more.as_object().cloned().unwrap_or_default());
    out.into()
}

/// How a `.biome` file is laid out: one biome, to be used on several planets.
pub fn describe_biome() -> Value {
    let mut out = Map::new();
    lines(&OF_BIOME, &mut out);
    // The file is the biome itself.
    if let Some(biome) = out.remove("biome") {
        out.insert("file".to_owned(), biome);
    }
    let more = json!({
        "choices": { "shape": choices("shape") },
        "notes": "A field that is left out has its default. What Cosmos does not know is kept.",
        "example": meadow(),
    });
    out.extend(more.as_object().cloned().unwrap_or_default());
    out.into()
}

fn meadow() -> Value {
    json!({
        "name": "Meadow",
        "map_color": "#7ea04d",
        "place": { "temperature_c": 12.0, "moisture": 55.0 },
        "ground": { "shape": "rolling", "height_m": 30.0, "size_m": 900.0 },
        "layers": [
            { "name": "Grass", "color": "#6f9142" },
            { "name": "Rock", "color": "#7b766d", "slope_deg": [35.0, 90.0] }
        ]
    })
}

fn planet() -> Value {
    let mut desert = meadow();
    desert["slot"] = json!(1);
    desert["name"] = json!("Dunes");
    desert["map_color"] = json!("#d8b26a");
    desert["place"] = json!({ "temperature_c": 28.0, "moisture": 12.0 });
    desert["ground"] = json!({ "shape": "dunes", "height_m": 25.0, "size_m": 600.0 });
    desert["layers"] = json!([{ "name": "Sand", "color": "#d3ae6d" }]);
    json!({
        "format": 1,
        "generator": 1,
        "name": "Nim",
        "seed": 7,
        "land": { "style": "continents", "relief_m": 6000.0 },
        "climate": { "equator_c": 32.0, "pole_c": -10.0 },
        "biomes": { "meadow": meadow(), "dunes": desert },
        "air": "Earthlike",
        "weather": { "fog": { "often": 2.0 } }
    })
}

type Ranges = &'static [(&'static str, [f64; 2])];

const SHARE: [f64; 2] = [0.0, 1.0];
const NOT_BELOW_0: [f64; 2] = [0.0, f64::MAX];
const TIMES: [f64; 2] = [0.0, MOST_WISHED];

const PATCHES: Lines = &[("size_m", ""), ("amount", "")];

/// Air that Sky knows and the inspector does not offer.
const CUSTOM_AIR: &str = "Custom";
const STROKES: [&str; 3] = ["biome", "temperature", "moisture"];

/// The words and numbers of a biome that cannot be meant. `at` is where it is.
fn odd_biome(biome: &Value, at: &str, odd: &mut Vec<Odd>) {
    let parts: [(&str, Lines, Ranges); 5] = [
        ("", BIOME, &[]),
        (
            "/place",
            PLACE,
            &[("moisture", [0.0, 100.0]), ("reach", [0.0, 10.0])],
        ),
        (
            "/special",
            SPECIAL,
            &[("soft_m", NOT_BELOW_0), ("latitude_deg", [0.0, 90.0])],
        ),
        (
            "/special/patches",
            PATCHES,
            &[("size_m", NOT_BELOW_0), ("amount", SHARE)],
        ),
        (
            "/ground",
            GROUND,
            &[
                ("height_m", NOT_BELOW_0),
                ("size_m", NOT_BELOW_0),
                ("mountains", SHARE),
            ],
        ),
    ];
    for (place, lines, ranges) in parts {
        if let Some(object) = biome.pointer(place) {
            let at = format!("{at}{place}");
            strange_fields(object, lines, &at, odd);
            out_of_range(object, ranges, &at, odd);
        }
    }
    let shapes = choices("shape");
    strange_word(
        &biome["ground"],
        "shape",
        shapes,
        &format!("{at}/ground"),
        odd,
    );
    let layers = biome["layers"].as_array().map_or(&[][..], Vec::as_slice);
    for (number, layer) in layers.iter().enumerate() {
        let at = format!("{at}/layers/{number}");
        strange_fields(layer, LAYER, &at, odd);
        out_of_range(layer, &[("slope_deg", [0.0, 90.0])], &at, odd);
    }
    if layers.len() > LAYERS {
        odd.push(Odd {
            at: format!("{at}/layers/{LAYERS}"),
            message: format!(
                "It has {} layers. Only the first {LAYERS} are shown.",
                layers.len()
            ),
        });
    }
}

/// The words of a planet that Cosmos does not know, and numbers that cannot be
/// meant. They do no harm to the file, but nothing else would say so.
fn odd_planet(recipe: &Recipe) -> Vec<Odd> {
    let mut odd = Vec::new();
    let file = serde_json::to_value(recipe).unwrap_or_default();
    let planet: Ranges = &[
        ("design_radius_m", [1000.0, 1.0e9]),
        ("blend", [0.1, 10.0]),
        ("gravity_m_s2", [0.0, 200.0]),
        ("volcanoes", SHARE),
        ("ice_over_water", SHARE),
    ];
    strange_fields(&file, FILE, "", &mut odd);
    out_of_range(&file, planet, "", &mut odd);
    let mut airs = choices("air").to_vec();
    airs.push(CUSTOM_AIR);
    strange_word(&file, "air", &airs, "", &mut odd);

    let (land, climate) = (&file["land"], &file["climate"]);
    strange_fields(land, LAND, "/land", &mut odd);
    out_of_range(land, &[("relief_m", NOT_BELOW_0)], "/land", &mut odd);
    strange_word(land, "style", choices("land_style"), "/land", &mut odd);
    strange_fields(climate, CLIMATE, "/climate", &mut odd);
    let shares: Ranges = &[("sea_influence", SHARE), ("roughness", SHARE)];
    out_of_range(climate, shares, "/climate", &mut odd);
    let points = &recipe.climate.moisture;
    let is_point =
        |[place, wet]: &[f64; 2]| (0.0..=1.0).contains(place) && (0.0..=100.0).contains(wet);
    if let Some(number) = points.iter().position(|point| !is_point(point)) {
        odd.push(Odd {
            at: format!("/climate/moisture/{number}"),
            message: "A point is [place, moisture]: 0 to 1, and 0 to 100.".to_owned(),
        });
    }

    for (id, biome) in file["biomes"].as_object().into_iter().flatten() {
        odd_biome(biome, &pointer_to(id), &mut odd);
    }
    for (number, stroke) in file["strokes"].as_array().into_iter().flatten().enumerate() {
        let at = format!("/strokes/{number}");
        strange_fields(stroke, STROKE, &at, &mut odd);
        out_of_range(stroke, &[("soft", SHARE)], &at, &mut odd);
        strange_word(stroke, "kind", &STROKES, &at, &mut odd);
    }
    for (key, wish) in file["weather"].as_object().into_iter().flatten() {
        let at = format!("/weather/{}", escaped(key));
        if !Kind::ALL.into_iter().any(|kind| kind.key() == key) {
            let known: Vec<&str> = Kind::ALL.into_iter().map(Kind::key).collect();
            let known = known.join(", ");
            let message = format!("Cosmos does not know this weather. There are: {known}.");
            odd.push(Odd { at, message });
        } else if let Err(why) = serde_json::from_value::<Wish>(wish.clone()) {
            let message = format!("It is kept and does nothing: {why}.");
            odd.push(Odd { at, message });
        } else {
            strange_fields(wish, WISH, &at, &mut odd);
            out_of_range(
                wish,
                &[("often", TIMES), ("strength", TIMES)],
                &at,
                &mut odd,
            );
        }
    }
    odd
}

fn escaped(id: &str) -> String {
    id.replace('~', "~0").replace('/', "~1")
}

fn pointer_to(biome: &str) -> String {
    format!("/biomes/{}", escaped(biome))
}

/// Something in a file that is kept as it is, and most likely not what was meant.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Odd {
    /// Where in the file, as a JSON pointer. Empty: the file as a whole.
    pub at: String,
    pub message: String,
}

/// Fields of `object` that are not among its lines.
fn strange_fields(object: &Value, lines: Lines, at: &str, odd: &mut Vec<Odd>) {
    for key in object.as_object().into_iter().flat_map(Map::keys) {
        if !lines.iter().any(|(known, _)| known == key) {
            let known: Vec<&str> = lines.iter().map(|(known, _)| *known).collect();
            odd.push(Odd {
                at: at.to_owned(),
                message: format!(
                    "Cosmos does not know the field \"{key}\" here. It is kept and does nothing. There are: {}.",
                    known.join(", ")
                ),
            });
        }
    }
}

/// A word that is none of `known`. A name of a newer version looks the same.
fn strange_word(object: &Value, key: &str, known: &[&str], at: &str, odd: &mut Vec<Odd>) {
    if let Some(word) = object[key].as_str().filter(|word| !known.contains(word)) {
        odd.push(Odd {
            at: at.to_owned(),
            message: format!(
                "Cosmos does not know the {key} \"{word}\". There are: {}.",
                known.join(", ")
            ),
        });
    }
}

/// Numbers of `object` that are outside what makes sense. Of a list, each one.
fn out_of_range(object: &Value, ranges: Ranges, at: &str, odd: &mut Vec<Odd>) {
    for (key, [least, most]) in ranges {
        let value = &object[*key];
        let mut numbers = value
            .as_array()
            .map_or(vec![value], |all| all.iter().collect());
        numbers.retain(|number| {
            let number = number.as_f64();
            number.is_some_and(|number| !(*least..=*most).contains(&number))
        });
        if let Some(number) = numbers.first() {
            let range = if *most == f64::MAX {
                format!("at least {least}")
            } else {
                format!("from {least} to {most}")
            };
            odd.push(Odd {
                at: at.to_owned(),
                message: format!("{key} is {number}. It should be {range}."),
            });
        }
    }
}

/// A text that is a planet.
#[derive(Clone, Debug)]
pub struct Checked {
    /// The file as Cosmos saves it, with what it does not know.
    pub text: String,
    pub recipe: Recipe,
    /// The worst first.
    pub found: Vec<Finding>,
    /// How much of the planet each biome has.
    pub shares: Shares,
    pub notes: Vec<FileNote>,
    /// Words and numbers that are most likely not meant.
    pub odd: Vec<Odd>,
}

/// Reads a text as a planet and says what is wrong with it. `exists` says whether
/// the project has a file. `Err` when it is no planet at all, or when `wanted` says
/// that nobody waits any more. It asks the ground many times, so never on the
/// thread that draws.
pub fn check_planet(
    text: &str,
    exists: &(dyn Fn(&str) -> bool + Sync),
    wanted: &(dyn Fn() -> bool + Sync),
) -> Result<Checked, String> {
    let loaded = from_text(text).map_err(|error| error.to_string())?;
    let looked = assist::look_with_shares(&loaded.recipe, exists, wanted);
    let (found, shares) = looked.ok_or("It was stopped.")?;
    Ok(Checked {
        text: to_text(&loaded.recipe).map_err(|error| error.to_string())?,
        found,
        shares,
        notes: loaded.notes,
        odd: odd_planet(&loaded.recipe),
        recipe: loaded.recipe,
    })
}

/// The problems for which `now` is not to be written over `before`, the file as it
/// is: biomes without a slot of their own, which are nowhere. A material that is
/// missing can still be made. What was wrong there already stops nothing, or a file
/// with two mistakes could not be put right one after the other.
pub fn stops(before: Option<&Checked>, now: &Checked) -> Vec<Finding> {
    let old = before.map_or(&[][..], |before| &before.found);
    let is_new = |finding: &&Finding| !old.iter().any(|old| old.problem == finding.problem);
    let bad = |finding: &&Finding| matches!(finding.problem, Problem::BadSlot { .. });
    now.found
        .iter()
        .filter(bad)
        .filter(is_new)
        .cloned()
        .collect()
}

/// Where in the file a problem is, as a JSON pointer. Empty: the whole planet.
pub fn place(recipe: &Recipe, finding: &Finding) -> String {
    let of_slot = |slot| edits::biome(recipe, slot).map(|(id, _)| id);
    let id = match &finding.problem {
        Problem::BadSlot { id } => Some(id.as_str()),
        _ => finding.biome.and_then(of_slot),
    };
    id.map_or(String::new(), pointer_to)
}

/// A text that is a biome.
#[derive(Clone, Debug)]
pub struct CheckedBiome {
    /// The file as its tab saves it, with what Cosmos does not know.
    pub text: String,
    /// The materials that the project does not have.
    pub missing: Vec<String>,
    /// Words and numbers that are most likely not meant.
    pub odd: Vec<Odd>,
}

/// Reads a text as a biome of its own and says what is wrong with it.
pub fn check_biome(text: &str, exists: &dyn Fn(&str) -> bool) -> Result<CheckedBiome, String> {
    let biome: Biome = presets::from_text(text).map_err(|error| error.to_string())?;
    let mut missing: Vec<String> = Vec::new();
    for layer in &biome.layers {
        let file = &layer.material_asset;
        if !file.is_empty() && !missing.contains(file) && !exists(file) {
            missing.push(file.clone());
        }
    }
    let mut odd = Vec::new();
    odd_biome(
        &serde_json::to_value(&biome).unwrap_or_default(),
        "",
        &mut odd,
    );
    // The tab holds a biome without what only means something on a planet. A file
    // that kept it would never be what its tab holds.
    let of_planet = [
        ("", "slot", biome.slot != 0),
        (
            "/special",
            "order",
            biome.special.as_ref().is_some_and(|it| it.order != 0),
        ),
        ("", "locked", !biome.locked.is_empty()),
    ];
    for (at, key, _) in of_planet.into_iter().filter(|(.., is_there)| *is_there) {
        odd.push(Odd {
            at: at.to_owned(),
            message: format!(
                "{key} means something on a planet only. A .biome file does not keep it: leave it out."
            ),
        });
    }
    Ok(CheckedBiome {
        text: presets::to_text(&presets::of(&biome)).map_err(|error| error.to_string())?,
        missing,
        odd,
    })
}
