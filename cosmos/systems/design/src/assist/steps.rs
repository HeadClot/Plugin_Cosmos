//! Several changes in one go: all of them, or none.

use super::{add, describe, edit, find, head, remove, set, Wanted, MOST_BYTES};
use crate::fields::Note;
use crate::presets::Preset;
use cosmos_system::{BodyId, Random, System};
use serde_json::{json, Map, Value};
use std::collections::BTreeSet;

/// Steps in one call.
pub const MOST_STEPS: usize = 200;
/// About what a step takes in an answer that has no room for more.
const SHORT_BYTES: usize = 90;

/// Does every step of a list, each of which sees what those before it did.
///
/// - `{"add": preset, "around": body, "values": {..}}`
/// - `{"change": body, "around": body, "values": {..}}`
/// - `{"delete": body, "keep_children": true}`
/// - `{"system": {..}}`: settings of the system itself
///
/// `preset` finds one by name. When a step is wrong the system stays as it was, and
/// the answer names the step, counted from 1.
pub fn steps(
    system: &mut System,
    wanted: &Value,
    preset: &dyn Fn(&str) -> Option<Preset>,
    days: f64,
    random: &mut Random,
) -> Result<Value, String> {
    let wanted = wanted.as_array().ok_or("\"steps\" must be a list.")?;
    if wanted.is_empty() || wanted.len() > MOST_STEPS {
        return Err(format!("Give 1 to {MOST_STEPS} steps."));
    }
    let mut next = system.clone();
    let mut told = Vec::new();
    for (at, step) in wanted.iter().enumerate() {
        let done = one(&mut next, step, preset, days, random);
        told.push(done.map_err(|why| {
            format!(
                "Step {} cannot be done, so nothing was changed: {why}",
                at + 1
            )
        })?);
    }
    // As it is at the end: a later step may have changed the same body.
    let answer = answer(told, &next);
    *system = next;
    Ok(answer)
}

/// What the steps did, in at most about [`MOST_BYTES`]. Each body is told whole
/// once. Where there is no room any more only its id is, and of a list only how
/// long it is.
fn answer(told: Vec<Told>, system: &System) -> Value {
    let mut left = MOST_BYTES.saturating_sub(SHORT_BYTES * (told.len() + 2));
    let mut is_shortened = false;
    let mut seen = BTreeSet::new();
    let steps = told.into_iter().map(|told| {
        let is_new = told.body.as_ref().is_none_or(|id| seen.insert(id.clone()));
        let short = told.short();
        let whole = if is_new {
            told.shown(system)
        } else {
            told.again()
        };
        let bytes = whole.to_string().len();
        if bytes <= SHORT_BYTES {
            whole
        } else if bytes <= left {
            left -= bytes;
            whole
        } else {
            is_shortened = true;
            short
        }
    });
    let steps: Vec<Value> = steps.collect();
    let mut answer = json!({ "steps": steps });
    if is_shortened {
        answer["shortened"] = json!("Ask for single bodies to see more.");
    }
    answer
}

/// What one step did.
struct Told {
    did: &'static str,
    /// `None` when it was about the system itself, or about bodies that are gone.
    body: Option<BodyId>,
    more: Map<String, Value>,
}

impl Told {
    /// For a body that an earlier step has told of.
    fn again(self) -> Value {
        let mut out = self.more;
        out.insert("did".to_owned(), json!(self.did));
        out.insert(
            "id".to_owned(),
            json!(self.body.as_ref().map(BodyId::as_str)),
        );
        out.into()
    }

    fn short(&self) -> Value {
        let mut out = Map::new();
        out.insert("did".to_owned(), json!(self.did));
        if let Some(id) = &self.body {
            out.insert("id".to_owned(), json!(id.as_str()));
        }
        for (key, value) in &self.more {
            let count = value.as_array().map_or(0, Vec::len);
            out.insert(format!("{key}_count"), json!(count));
        }
        out.into()
    }

    fn shown(self, system: &System) -> Value {
        let mut out = self.more;
        out.insert("did".to_owned(), json!(self.did));
        if let Some(id) = self.body {
            // Deleted again by a later step.
            let is_there = system.body(&id).is_some();
            let shown = is_there.then(|| describe(system, &id));
            out.insert("body".to_owned(), shown.unwrap_or(Value::Null));
        }
        out.into()
    }
}

fn one(
    system: &mut System,
    step: &Value,
    preset: &dyn Fn(&str) -> Option<Preset>,
    days: f64,
    random: &mut Random,
) -> Result<Told, String> {
    const KINDS: [&str; 4] = ["add", "change", "delete", "system"];
    let step = step.as_object().ok_or("A step must be an object.")?;
    let mut kinds = KINDS.into_iter().filter(|kind| step.contains_key(*kind));
    let (Some(kind), None) = (kinds.next(), kinds.next()) else {
        return Err(format!("A step has one of: {}.", KINDS.join(", ")));
    };
    let known: &[&str] = match kind {
        "add" | "change" => &["around", "values"],
        "delete" => &["keep_children"],
        _ => &[],
    };
    // A word that is passed over would look as if it had been done.
    let strange = |key: &&String| key.as_str() != kind && !known.contains(&key.as_str());
    if let Some(strange) = step.keys().find(strange) {
        return Err(format!("\"{strange}\" does not belong to \"{kind}\"."));
    }
    let nothing = Map::new();
    let values = match step.get("values") {
        None | Some(Value::Null) => &nothing,
        Some(values) => values.as_object().ok_or("\"values\" must be an object.")?,
    };
    let around = text(step, "around")?;
    let told = |did, body, more| Told { did, body, more };
    if kind == "system" {
        let values = step[kind].as_object();
        let values = values.ok_or("\"system\" must be an object of values.")?;
        let notes = set(system, None, values)?;
        return Ok(told("system", None, noted(&notes)));
    }
    let name = text(step, kind)?.ok_or(format!("\"{kind}\" must be a name."))?;
    match kind {
        "add" => {
            let preset = preset(name).ok_or(format!("There is no preset \"{name}\"."))?;
            let wanted = Wanted {
                preset: &preset,
                around,
                values,
            };
            let id = add(system, &wanted, days, random)?;
            Ok(told("added", Some(id), Map::new()))
        }
        "change" => {
            let id = find(system, name)?;
            let notes = edit(system, Some(&id), around, values, days)?;
            Ok(told("changed", Some(id), noted(&notes)))
        }
        _ => {
            let keep = match step.get("keep_children") {
                None | Some(Value::Null) => false,
                Some(keep) => keep
                    .as_bool()
                    .ok_or("\"keep_children\" must be true or false.")?,
            };
            let id = find(system, name)?;
            let gone = remove(system, &id, keep)?;
            let more = gone.as_object().cloned().unwrap_or_default();
            Ok(told("deleted", None, more))
        }
    }
}

fn text<'a>(step: &'a Map<String, Value>, key: &str) -> Result<Option<&'a str>, String> {
    match step.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(text)) if !text.trim().is_empty() => Ok(Some(text)),
        Some(_) => Err(format!("\"{key}\" must be a name.")),
    }
}

/// What there is to know about values that were taken.
fn noted(notes: &[Note]) -> Map<String, Value> {
    let words = notes.iter().map(|note| match note {
        Note::Limited => "A value was more than stays accurate and was stopped at the most.".into(),
        Note::OrbitTimes(count) => {
            format!("{count} other bodies now take another time to go round.")
        }
    });
    let words: Vec<String> = words.collect();
    let mut out = Map::new();
    if !words.is_empty() {
        out.insert("notes".to_owned(), json!(words));
    }
    out
}

/// Makes planets or moons from a seed, as "Generate" does.
///
/// `{"around", "count", "style", "star", "seed", "replace_structures"}`. All but the
/// seed can be left out. What is locked stays.
pub fn generate(system: &mut System, asked: &Map<String, Value>) -> Result<Value, String> {
    use crate::generate::{Generate, Style, MOST};
    const STYLES: [&str; 4] = ["like_ours", "compact", "giants", "wild"];
    const KNOWN: [&str; 6] = [
        "around",
        "count",
        "style",
        "star",
        "seed",
        "replace_structures",
    ];
    // Without its "around" this would make the whole system anew.
    if let Some(strange) = asked.keys().find(|key| !KNOWN.contains(&key.as_str())) {
        return Err(format!(
            "There is no \"{strange}\" here. There are: {}.",
            KNOWN.join(", ")
        ));
    }
    let whole = |key: &str| match asked.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(value) => match value.as_u64() {
            Some(value) => Ok(Some(value)),
            None => Err(format!("\"{key}\" must be a whole number from 0 up.")),
        },
    };
    let parent = text(asked, "around")?.map(|name| find(system, name));
    let seed = whole("seed")?.ok_or("Give a \"seed\", so that it can be made again.")?;
    let mut settings = Generate::new(system, parent.transpose()?, seed);
    if let Some(count) = whole("count")? {
        if count > MOST as u64 {
            return Err(format!("\"count\" can be at most {MOST}."));
        }
        settings.count = count as usize;
    }
    if let Some(style) = text(asked, "style")? {
        let at = STYLES.iter().position(|known| *known == style);
        let at = at.ok_or(format!("\"style\" must be one of {}.", STYLES.join(", ")))?;
        settings.style = Style::ALL[at];
    }
    if let Some(star) = text(asked, "star")? {
        let known = crate::presets::named(star).filter(|star| star.body.star.is_some());
        if known.is_none() {
            return Err(format!(
                "There is no star among the presets called \"{star}\"."
            ));
        }
        if !settings.can_change_star(system) {
            return Err("The star in the middle cannot be changed here.".to_owned());
        }
        settings.star = Some(star.to_owned());
    }
    // Somebody put them there by hand.
    let lost = settings.replaced_structures(system);
    if !lost.is_empty() && asked.get("replace_structures") != Some(&json!(true)) {
        let names = lost.iter().filter_map(|id| system.body(id));
        let names: Vec<&str> = names.map(|body| body.name.as_str()).collect();
        return Err(format!(
            "This would take man-made things away: {}. Lock them, or say \"replace_structures\": true.",
            names.join(", ")
        ));
    }
    let mut next = system.clone();
    let made = settings.apply(&mut next);
    let made = made.ok_or("Nothing can go round that body.")?;
    let gone = system.bodies.keys().filter(|id| next.body(id).is_none());
    let gone = gone.count();
    let around = next.children(Some(&made.middle)).into_iter();
    let around: Vec<Value> = around.map(|body| head(&next, &body.id).into()).collect();
    let answer = json!({
        "around": head(&next, &made.middle),
        "there_are": made.count,
        "no_room_for": made.left_out,
        "replaced": gone,
        "bodies": around,
        "seed": seed,
    });
    *system = next;
    Ok(answer)
}
