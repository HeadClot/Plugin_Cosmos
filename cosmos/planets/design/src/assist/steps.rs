//! Several changes to a planet in one go: all of them, or none.

use std::collections::BTreeSet;

use cosmos_planet::{Biome, Color, Recipe};
use serde_json::{Map, Value, json};

use super::{MOST_BYTES, describe_biome, find, values};
use crate::fields::{self, Control, Field, Problem, Value as Held, Whose, Wrote};
use crate::presets::{self, Refused, Where};
use crate::{edits, locks};

/// Steps in one call.
pub const MOST_STEPS: usize = 200;
/// About what a step takes in an answer that has no room for more.
const SHORT_BYTES: usize = 90;

/// Does every step of a list, each of which sees what those before it did.
///
/// - `{"set": {..}}`, with `"biome"` for one of its biomes, and with `"layer"` too
///   for one of that biome's ground layers, counted from 0
/// - `{"add_biome": preset, "name": ..}`
/// - `{"copy_biome": biome, "name": ..}`, `{"remove_biome": biome}`
/// - `{"add_layer": biome, "name": ..}`, `{"remove_layer": biome, "layer": 1}`
/// - `{"lock": [keys], "biome": ..}`, `{"unlock": [keys], "biome": ..}`: what
///   randomising leaves alone
///
/// `preset` finds a preset by name, and `new_id` makes ids that nothing has yet.
/// When a step is wrong the planet stays as it was, and the answer names the step,
/// counted from 1.
pub fn steps(
    recipe: &mut Recipe,
    wanted: &Value,
    preset: &dyn Fn(&str) -> Option<Biome>,
    new_id: &mut dyn FnMut() -> String,
) -> Result<Value, String> {
    let wanted = wanted.as_array().ok_or("\"steps\" must be a list.")?;
    if wanted.is_empty() || wanted.len() > MOST_STEPS {
        return Err(format!("Give 1 to {MOST_STEPS} steps."));
    }
    let mut next = recipe.clone();
    let mut told: Vec<(&str, Option<String>)> = Vec::new();
    for (at, step) in wanted.iter().enumerate() {
        let done = one(&mut next, step, preset, new_id);
        told.push(done.map_err(|why| {
            format!(
                "Step {} cannot be done, so nothing was changed: {why}",
                at + 1
            )
        })?);
    }
    let answer = answer(told, &next);
    *recipe = next;
    Ok(answer)
}

/// What the steps did, in at most about [`MOST_BYTES`]. Each biome is told whole
/// once, as it is at the end. Where there is no room any more only its id is.
fn answer(told: Vec<(&str, Option<String>)>, recipe: &Recipe) -> Value {
    let planet = Value::from(values(recipe, Whose::Planet).0);
    let taken = planet.to_string().len() + SHORT_BYTES * (told.len() + 2);
    let mut left = MOST_BYTES.saturating_sub(taken);
    let mut is_shortened = false;
    let mut seen = BTreeSet::new();
    let steps = told.into_iter().map(|(did, id)| {
        // Removed again by a later step, or about the planet.
        let there = id.and_then(|id| recipe.biomes.get(&id).map(|biome| (id, biome.slot)));
        let Some((id, slot)) = there else {
            return json!({ "did": did });
        };
        let short = json!({ "did": did, "id": id });
        if !seen.insert(id) {
            return short;
        }
        let whole = json!({ "did": did, "biome": describe_biome(recipe, slot) });
        let bytes = whole.to_string().len();
        if bytes > left {
            is_shortened = true;
            return short;
        }
        left -= bytes;
        whole
    });
    let steps: Vec<Value> = steps.collect();
    let mut answer = json!({ "steps": steps, "planet": planet });
    if is_shortened {
        answer["shortened"] = json!("Ask for single biomes to see more.");
    }
    answer
}

/// Refuses a name that another biome has. With a number behind it, as by hand, a
/// later step with that name would change the other one.
fn is_free(recipe: &Recipe, name: &str) -> Result<(), String> {
    let same = |biome: &&Biome| biome.name.to_lowercase() == name.to_lowercase();
    match recipe.biomes.values().find(same) {
        None => Ok(()),
        Some(biome) => Err(format!("There is a biome \"{}\" already.", biome.name)),
    }
}

/// Does one step. Says what was done, and the id of the biome it was done to.
fn one(
    recipe: &mut Recipe,
    step: &Value,
    preset: &dyn Fn(&str) -> Option<Biome>,
    new_id: &mut dyn FnMut() -> String,
) -> Result<(&'static str, Option<String>), String> {
    // What each step may have beside it.
    const KINDS: [(&str, &[&str]); 8] = [
        ("set", &["biome", "layer"]),
        ("add_biome", &["name"]),
        ("copy_biome", &["name"]),
        ("remove_biome", &[]),
        ("add_layer", &["name"]),
        ("remove_layer", &["layer"]),
        ("lock", &["biome"]),
        ("unlock", &["biome"]),
    ];
    let step = step.as_object().ok_or("A step must be an object.")?;
    let mut kinds = KINDS.iter().filter(|(kind, _)| step.contains_key(*kind));
    let (Some((kind, known)), None) = (kinds.next(), kinds.next()) else {
        let kinds: Vec<_> = KINDS.iter().map(|(kind, _)| *kind).collect();
        return Err(format!("A step has one of: {}.", kinds.join(", ")));
    };
    // A word that is passed over would look as if it had been done.
    let strange = |key: &&String| key != kind && !known.contains(&key.as_str());
    if let Some(strange) = step.keys().find(strange) {
        return Err(format!("\"{strange}\" does not belong to \"{kind}\"."));
    }
    let named = |key: &str| {
        let text = text(step, key)?;
        text.ok_or(format!("\"{key}\" must be a name."))
    };
    let id_of = |recipe: &Recipe, slot| edits::biome(recipe, slot).map(|(id, _)| id.to_owned());
    match *kind {
        "set" => {
            let whose = whose(recipe, step)?;
            let values = step[*kind].as_object();
            let values = values.ok_or("\"set\" must be an object of values.")?;
            set(recipe, whose, values)?;
            let id = whose.slot().and_then(|slot| id_of(recipe, slot));
            Ok(("changed", id))
        }
        "lock" | "unlock" => {
            let whose = whose(recipe, step)?;
            let keys = serde_json::from_value::<Vec<String>>(step[*kind].clone());
            let keys = keys.map_err(|_| format!("\"{kind}\" must be a list of keys."))?;
            let can = |key: &str| {
                let whole = match whose {
                    Whose::Planet => key == locks::CURVE,
                    _ => key == locks::BIOME || key == locks::LAYERS,
                };
                let field = Field::by_key(key).filter(|field| locks::can_lock(field));
                whole || field.is_some_and(|field| field.read(recipe, whose).is_some())
            };
            if let Some(key) = keys.iter().find(|key| !can(key)) {
                return Err(format!("There is nothing to lock called \"{key}\" here."));
            }
            let keys: Vec<&str> = keys.iter().map(String::as_str).collect();
            locks::set(recipe, whose, &keys, *kind == "lock");
            let id = whose.slot().and_then(|slot| id_of(recipe, slot));
            let did = if *kind == "lock" {
                "locked"
            } else {
                "unlocked"
            };
            Ok((did, id))
        }
        "add_biome" => {
            let wanted = named(kind)?;
            let mut new = preset(wanted).ok_or(format!("There is no preset \"{wanted}\"."))?;
            if let Some(name) = text(step, "name")? {
                is_free(recipe, name)?;
                new.name = name.to_owned();
            }
            let id = new_id();
            presets::add(recipe, &id, &new, Where::AsItIs).map_err(|why| match why {
                Refused::Full => "The planet has as many biomes as there can be.",
                Refused::TooManyStrokes => "The planet has too many brush strokes.",
            })?;
            Ok(("added", Some(id)))
        }
        "copy_biome" => {
            let slot = find(recipe, named(kind)?)?;
            let name = text(step, "name")?;
            name.map_or(Ok(()), |name| is_free(recipe, name))?;
            let id = new_id();
            let slot = edits::duplicate(recipe, slot, &id)
                .ok_or("The planet has as many biomes as there can be.")?;
            if let (Some(name), Some(biome)) = (name, edits::biome_mut(recipe, slot)) {
                biome.name = name.to_owned();
            }
            Ok(("copied", Some(id)))
        }
        "remove_biome" => {
            let slot = find(recipe, named(kind)?)?;
            // A planet without a biome is one that nobody has begun.
            if edits::known(recipe).count() < 2 {
                return Err("The last biome has to stay.".to_owned());
            }
            edits::remove(recipe, slot);
            Ok(("removed", None))
        }
        "add_layer" => {
            let slot = find(recipe, named(kind)?)?;
            let name = text(step, "name")?.unwrap_or("Layer").to_owned();
            edits::add_layer(recipe, slot, name)
                .ok_or("The biome has as many layers as there can be.")?;
            Ok(("added_layer", id_of(recipe, slot)))
        }
        _ => {
            let slot = find(recipe, named(kind)?)?;
            let layer = layer(step)?.ok_or("Say which one with \"layer\", from 0.")?;
            let layers = edits::biome(recipe, slot).map_or(0, |(_, biome)| biome.layers.len());
            // Without a layer there would be nothing to see.
            if layers == 1 && layer == 0 {
                return Err("The last layer has to stay.".to_owned());
            }
            edits::remove_layer(recipe, slot, layer).ok_or("There is no such layer.")?;
            Ok(("removed_layer", id_of(recipe, slot)))
        }
    }
}

fn text<'a>(step: &'a Map<String, Value>, key: &str) -> Result<Option<&'a str>, String> {
    match step.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(text)) if !text.trim().is_empty() => Ok(Some(text.trim())),
        Some(_) => Err(format!("\"{key}\" must be a name.")),
    }
}

fn layer(step: &Map<String, Value>) -> Result<Option<usize>, String> {
    match step.get("layer") {
        None | Some(Value::Null) => Ok(None),
        Some(layer) => match layer.as_u64().and_then(|layer| usize::try_from(layer).ok()) {
            Some(layer) => Ok(Some(layer)),
            None => Err("\"layer\" must be a whole number from 0 up.".to_owned()),
        },
    }
}

/// What a step is about.
fn whose(recipe: &Recipe, step: &Map<String, Value>) -> Result<Whose, String> {
    let slot = text(step, "biome")?.map(|name| find(recipe, name));
    match (slot.transpose()?, layer(step)?) {
        (None, None) => Ok(Whose::Planet),
        (None, Some(_)) => Err("Say whose layer with \"biome\".".to_owned()),
        (Some(slot), None) => Ok(Whose::Biome(slot)),
        (Some(slot), Some(layer)) => {
            let layers = edits::biome(recipe, slot).map_or(0, |(_, biome)| biome.layers.len());
            if layer >= layers {
                return Err(format!("There are {layers} layers, counted from 0."));
            }
            Ok(Whose::Layer(slot, layer as u8))
        }
    }
}

/// Writes values. What one may be can depend on another that comes later, such as
/// the two ends of a range, so what does not fit yet is tried again after the rest.
fn set(recipe: &mut Recipe, whose: Whose, wanted: &Map<String, Value>) -> Result<(), String> {
    let mut left: Vec<(&String, &Value)> = wanted.iter().collect();
    while !left.is_empty() {
        let mut later = Vec::new();
        let mut why = String::new();
        let before = left.len();
        for (key, value) in left {
            if let Err(wrong) = set_one(recipe, whose, key, value) {
                later.push((key, value));
                if why.is_empty() {
                    why = wrong;
                }
            }
        }
        if later.len() == before {
            return Err(why);
        }
        left = later;
    }
    Ok(())
}

fn set_one(recipe: &mut Recipe, whose: Whose, key: &str, value: &Value) -> Result<(), String> {
    let field = Field::by_key(key).filter(|field| field.read(recipe, whose).is_some());
    let Some(field) = field else {
        let known: Vec<_> = fields::rows(recipe, whose)
            .map(|row| row.field.key)
            .collect();
        let known = known.join(", ");
        return Err(format!(
            "There is no value \"{key}\" here. There are: {known}."
        ));
    };
    let typed = typed(field, value)?;
    // By hand a number stops at its limit, where one sees it. Here it is refused.
    let mut next = recipe.clone();
    match fields::write(&mut next, field, whose, &typed) {
        Ok(Wrote::Stopped([least, most])) => {
            let unit = match field.control {
                Control::Number(number) => number.unit,
                _ => "",
            };
            let limits = format!("\"{key}\" must be from {least} to {most} {unit}");
            Err(format!("{}.", limits.trim_end()))
        }
        Ok(Wrote::Same | Wrote::Done) => {
            *recipe = next;
            Ok(())
        }
        Err(why) => Err(refused(field, why)),
    }
}

/// The value as its field holds it.
fn typed(field: &Field, value: &Value) -> Result<Held, String> {
    let key = field.key;
    match (field.control, value) {
        (Control::Flag, Value::Bool(on)) => Ok(Held::Flag(*on)),
        (Control::Flag, _) => Err(format!("\"{key}\" must be true or false.")),
        (Control::Number(_), Value::Number(number)) => {
            Ok(Held::Number(number.as_f64().unwrap_or(f64::NAN)))
        }
        (Control::Whole, Value::Number(number)) => {
            let whole = number.as_u64().map(Held::Whole);
            whole.ok_or_else(|| refused(field, Problem::NotWhole))
        }
        (Control::Color, Value::String(text)) => {
            let color = Color::try_from(text.trim().to_owned());
            color
                .map(Held::Color)
                .map_err(|why| format!("{key}: {why}."))
        }
        (Control::Choice(_), Value::String(choice)) => Ok(Held::Text(choice.trim().to_owned())),
        (Control::Color, _) => Err(format!("\"{key}\" must be a colour like #7f9c4a.")),
        (_, Value::String(text)) => {
            fields::read_text(field, text).map_err(|why| refused(field, why))
        }
        (Control::Number(_), _) => Err(refused(field, Problem::NotANumber)),
        (Control::Whole, _) => Err(refused(field, Problem::NotWhole)),
        _ => Err(format!("\"{key}\" must be text.")),
    }
}

fn refused(field: &Field, why: Problem) -> String {
    let key = field.key;
    match (why, field.control) {
        (Problem::NoChoice, Control::Choice(choices)) => {
            format!("\"{key}\" must be one of {}.", choices.join(", "))
        }
        (Problem::NoChoice, _) => format!("\"{key}\" cannot be that."),
        (Problem::NotANumber, _) => format!("\"{key}\" must be a number."),
        (Problem::NotWhole, _) => format!("\"{key}\" must be a whole number from 0 up."),
        (Problem::Empty, _) => format!("\"{key}\" must not be empty."),
        (Problem::Gone, _) => format!("There is no value \"{key}\" any more."),
    }
}
