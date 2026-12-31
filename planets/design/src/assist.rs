//! What an assistant can ask and change of a planet, as JSON. It reads and writes
//! the same table of fields as the inspector, with the same limits.
//!
//! Every change works on a copy first, so that a request with one mistake in it
//! changes nothing. Whoever calls keeps it as one step to undo.
//!
//! - `steps`: changes to the planet and its biomes.
//! - `sky`: which weather there is, why others are missing, and wishes for it.

mod sky;
mod steps;
#[cfg(test)]
mod tests;

pub use sky::{set_weather, weather};
pub use steps::{MOST_STEPS, steps};

use cosmos_planet::{Ground, Recipe};
use glam::DVec3;
use serde_json::{Map, Value, json};

use crate::checks::{self, Finding, Level, Nowhere, Problem, Subject};
use crate::edits;
use crate::fields::{self, Value as Held, Whose};
use crate::locks;
use crate::map::Map as Flat;
use crate::probe::{Reason, probe};
use crate::randomise::{self, Amount, SEEDS, Settings};
use crate::shares::{Share, Shares};

/// Places in one question.
pub const MOST_PLACES: usize = 100;
/// An answer to a list of steps stays below this many bytes.
pub const MOST_BYTES: usize = 20_000;
/// Cells of the map that problems are looked for on, as when randomising.
const SIZE: [usize; 2] = [256, 128];

/// Finds a biome by its id or its name.
pub fn find(recipe: &Recipe, wanted: &str) -> Result<u8, String> {
    let wanted = wanted.trim();
    if let Some((_, biome)) = edits::known(recipe).find(|(id, _)| *id == wanted) {
        return Ok(biome.slot);
    }
    let same = |name: &str| name.to_lowercase() == wanted.to_lowercase();
    let named: Vec<_> = edits::known(recipe)
        .filter(|(_, biome)| same(&biome.name))
        .collect();
    match named.as_slice() {
        [(_, biome)] => Ok(biome.slot),
        [] => {
            let names = edits::known(recipe).map(|(_, biome)| biome.name.as_str());
            let names: Vec<_> = names.collect();
            Err(format!(
                "There is no biome \"{wanted}\". There are: {}.",
                names.join(", ")
            ))
        }
        several => {
            let ids: Vec<_> = several.iter().map(|(id, _)| id.as_str()).collect();
            Err(format!(
                "{} biomes are called \"{wanted}\". Use one of these ids: {}.",
                ids.len(),
                ids.join(", ")
            ))
        }
    }
}

/// A word that is passed over would look as if it had been done.
fn only(asked: &Map<String, Value>, known: &[&str]) -> Result<(), String> {
    match asked.keys().find(|key| !known.contains(&key.as_str())) {
        None => Ok(()),
        Some(strange) => Err(format!(
            "There is no \"{strange}\" here. There are: {}.",
            known.join(", ")
        )),
    }
}

/// The values by key. Numbers are in the unit that the inspector shows, which is
/// in `units` where there is one.
fn values(recipe: &Recipe, whose: Whose) -> (Map<String, Value>, Map<String, Value>) {
    let mut units = Map::new();
    let rows = fields::rows(recipe, whose).map(|row| {
        let key = row.field.key.to_owned();
        if let fields::Control::Number(number) = row.field.control
            && !number.unit.is_empty()
        {
            units.insert(key.clone(), json!(number.unit));
        }
        let value = match &row.value {
            // As it is shown, without the digits that nobody can see.
            Held::Number(_) => {
                let shown = row.field.text(&row.value).parse::<f64>();
                shown.map_or(Value::Null, |number| json!(number))
            }
            Held::Whole(number) => json!(number),
            Held::Flag(on) => json!(on),
            Held::Text(_) | Held::Color(_) => json!(row.field.text(&row.value)),
        };
        (key, value)
    });
    let values = rows.collect();
    (values, units)
}

fn part(recipe: &Recipe, whose: Whose) -> Map<String, Value> {
    let (values, units) = values(recipe, whose);
    let mut out = Map::new();
    out.insert("values".to_owned(), values.into());
    out.insert("units".to_owned(), units.into());
    let locked: Vec<&str> = match whose {
        Whose::Layer(..) => Vec::new(),
        _ => locks::held(recipe, whose).collect(),
    };
    if !locked.is_empty() {
        out.insert("locked".to_owned(), json!(locked));
    }
    out
}

/// The planet's own values and its biomes in short.
pub fn describe(recipe: &Recipe) -> Value {
    let mut out = part(recipe, Whose::Planet);
    let biomes = edits::known(recipe).map(|(id, biome)| {
        json!({
            "id": id,
            "name": biome.name,
            "special": biome.special.is_some(),
            "layers": biome.layers.len(),
        })
    });
    out.insert("biomes".to_owned(), biomes.collect());
    out.insert("strokes".to_owned(), json!(recipe.strokes.len()));
    out.into()
}

/// Everything about one biome.
pub fn describe_biome(recipe: &Recipe, slot: u8) -> Value {
    let Some((id, biome)) = edits::biome(recipe, slot) else {
        return Value::Null;
    };
    let mut out = part(recipe, Whose::Biome(slot));
    out.insert("id".to_owned(), json!(id));
    let layers = (0..biome.layers.len())
        .map(|layer| Value::from(part(recipe, Whose::Layer(slot, layer as u8))));
    out.insert("layers".to_owned(), layers.collect());
    out.into()
}

/// What it is like at places given as `[latitude, longitude]` in degrees, counted as
/// for things that stand on the ground of a body in a system.
pub fn places(recipe: &Recipe, ground: &Ground, wanted: &Value) -> Result<Vec<Value>, String> {
    let wanted = serde_json::from_value::<Vec<[f64; 2]>>(wanted.clone());
    let wanted = wanted.map_err(|_| "\"places\" must be a list of [latitude, longitude].")?;
    if wanted.is_empty() || wanted.len() > MOST_PLACES {
        return Err(format!("Ask for 1 to {MOST_PLACES} places at once."));
    }
    if let Some([latitude, _]) = wanted.iter().find(|place| !place[0].abs().le(&90.0)) {
        return Err(format!("A latitude is from -90 to 90, not {latitude}."));
    }
    let name = |slot: Option<u8>| Some(edits::biome(recipe, slot?)?.1.name.as_str());
    let one = |[latitude, longitude]: [f64; 2]| {
        let told = probe(ground, recipe, up(latitude, longitude));
        json!({
            "latitude": latitude,
            "longitude": longitude,
            "biome": name(told.biome),
            "because_of": match told.reason {
                Reason::Climate => "climate",
                Reason::Special => "rules",
                Reason::Painted => "paint",
            },
            "next_biome": name(told.next),
            "temperature_c": told.temperature_c,
            "moisture": told.moisture,
            "above_sea_m": told.ground_m,
            "under_water": told.ground_m < 0.0,
        })
    };
    Ok(wanted.into_iter().map(one).collect())
}

/// Straight up at a place. The systems' `cosmos_system::ground::up` counts the same.
fn up(latitude_deg: f64, longitude_deg: f64) -> DVec3 {
    let (up, across) = libm::sincos(latitude_deg.to_radians());
    let (east, ahead) = libm::sincos(longitude_deg.to_radians());
    DVec3::new(across * ahead, up, -across * east)
}

/// Everything that may be a mistake, the worst first. `None` as soon as `wanted`
/// says no. It asks the ground many times, so never on the thread that draws.
pub fn look(
    recipe: &Recipe,
    exists: &(dyn Fn(&str) -> bool + Sync),
    wanted: &(dyn Fn() -> bool + Sync),
) -> Option<Vec<Finding>> {
    look_with_shares(recipe, exists, wanted).map(|(found, _)| found)
}

/// Like [`look`], with how much of the planet each biome has: some sentences about
/// what was found need it.
pub fn look_with_shares(
    recipe: &Recipe,
    exists: &(dyn Fn(&str) -> bool + Sync),
    wanted: &(dyn Fn() -> bool + Sync),
) -> Option<(Vec<Finding>, Shares)> {
    let ground = Ground::new(recipe, recipe.design_radius_m, None);
    let map = Flat::new_while(&ground, SIZE, wanted)?;
    let shares = Shares::of(&map);
    let subject = Subject {
        recipe,
        ground: &ground,
        map: &map,
        shares: &shares,
        uses: &[],
        exists,
    };
    let found = checks::check(&subject, wanted)?;
    Some((found, shares))
}

/// A problem as an assistant reads it. The sentence for it is the editor's, which
/// knows the language.
pub fn problem(recipe: &Recipe, finding: &Finding) -> Value {
    let level = match finding.problem.level() {
        Level::Error => "error",
        Level::Warning => "warning",
        Level::Info => "info",
    };
    let name = |slot: u8| edits::biome(recipe, slot).map(|(_, biome)| biome.name.as_str());
    let numbers = match &finding.problem {
        Problem::MissingFile { file } => json!({ "file": file }),
        Problem::BadSlot { id } => json!({ "id": id }),
        Problem::UnknownGround { generator } => json!({ "generator": generator }),
        Problem::Wall { rise_m, degrees } => json!({ "rise_m": rise_m, "degrees": degrees }),
        Problem::HighRelief { relief_m, most_m } => {
            json!({ "relief_m": relief_m, "most_m": most_m })
        }
        Problem::ManyStrokes { strokes } => json!({ "strokes": strokes }),
        Problem::OtherSize { used_m, designed_m } => {
            json!({ "used_m": used_m, "designed_m": designed_m })
        }
        Problem::OtherSeed => json!({}),
        Problem::Nowhere(why) => match why {
            Nowhere::Climate => json!({ "because": "another biome suits every climate better" }),
            Nowhere::Covered { by } => json!({ "because": "covered", "by": name(*by) }),
            Nowhere::Rules => json!({ "because": "its rules hold nowhere" }),
            Nowhere::NotPainted => json!({ "because": "it is painted nowhere" }),
        },
        Problem::Little { share } => json!({ "share": share }),
    };
    json!({
        "key": finding.problem.key(),
        "level": level,
        "biome": finding.biome.and_then(name),
        "can_be_fixed": finding.fix.is_some(),
        "numbers": numbers,
    })
}

/// Puts one of `found` right, by its key and the biome it is about.
pub fn fix(
    recipe: &mut Recipe,
    found: &[Finding],
    key: &str,
    biome: Option<&str>,
) -> Result<(), String> {
    let slot = biome.map(|biome| find(recipe, biome)).transpose()?;
    let mut about = found
        .iter()
        .filter(|finding| finding.problem.key() == key && finding.biome == slot);
    let finding = about.next().ok_or_else(|| {
        let whose = biome.unwrap_or("The planet");
        format!("{whose} has no problem \"{key}\".")
    })?;
    let fix = finding.fix.as_ref();
    let fix = fix.ok_or(format!("\"{key}\" has to be put right by hand."))?;
    fix.apply(recipe);
    Ok(())
}

/// A variation of the planet: `{"seed", "amount", "clear_painting"}`. What is locked
/// stays. It takes a while, so never on the thread that draws.
pub fn randomise(
    recipe: &Recipe,
    asked: &Map<String, Value>,
    wanted: &(dyn Fn() -> bool + Sync),
) -> Result<Recipe, String> {
    const AMOUNTS: [&str; 3] = ["little", "lot", "everything"];
    only(asked, &["seed", "amount", "clear_painting"])?;
    let seed = asked.get("seed").and_then(Value::as_u64);
    let seed = seed.filter(|seed| *seed < SEEDS);
    let seed = seed.ok_or(format!("\"seed\" must be a whole number below {SEEDS}."))?;
    let amount = match asked.get("amount") {
        None | Some(Value::Null) => Amount::default(),
        Some(amount) => {
            let at = AMOUNTS.iter().position(|known| amount == known);
            let at = at.ok_or(format!("\"amount\" must be one of {}.", AMOUNTS.join(", ")))?;
            Amount::ALL[at]
        }
    };
    let clear_painting = match asked.get("clear_painting") {
        None | Some(Value::Null) => false,
        Some(clear) => clear
            .as_bool()
            .ok_or("\"clear_painting\" must be true or false.")?,
    };
    let settings = Settings {
        amount,
        seed,
        clear_painting,
    };
    randomise::randomise(recipe, &settings, wanted).ok_or("It was stopped.".to_owned())
}

/// How much of the planet each biome covers, the largest first.
pub fn shares(recipe: &Recipe, shares: &Shares) -> Value {
    let mut all: Vec<_> = edits::known(recipe)
        .map(|(_, biome)| (biome, shares.share(biome.slot)))
        .collect();
    let of_planet = |slot| shares.of_planet(slot);
    all.sort_by(|a, b| of_planet(b.0.slot).total_cmp(&of_planet(a.0.slot)));
    let one = |(biome, share): (&cosmos_planet::Biome, Share)| match share {
        Share::OfLand(share) => json!({ "biome": biome.name, "of_land": share }),
        Share::OfPlanet(share) => json!({ "biome": biome.name, "of_planet": share }),
    };
    all.into_iter().map(one).collect()
}
