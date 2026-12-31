//! What a `.starsystem` file looks like, for somebody who has never seen one, and
//! what is wrong with a text that is meant to be one. The editor gives both to the
//! engine's tools for files. The words are in English, as all words for assistants.

use crate::checks::{self, Check, Finding};
use crate::fields::{self, Control};
use cosmos_system::model::{FieldShape, Jump};
use cosmos_system::values;
use cosmos_system::{from_text, to_text, Facing, FileNote, Kind, OrbitMode, System};
use serde_json::{json, Map, Value};
use std::collections::BTreeSet;

type Lines = &'static [(&'static str, &'static str)];

const FILE: Lines = &[
    ("format", "The version of the format. Keep what the file has; 1 in a new one."),
    ("id", "Tells the file from all others. Cosmos makes it: never change it, never make one up."),
    ("name", "What the system is called."),
    ("epoch", "The calendar date of time zero, such as \"2950-01-01\". Only for show."),
    ("size_scale", "Sizes in the game compared with real ones, more than 0. Default 1. Man-made things keep theirs."),
    ("distance_scale", "Distances in the game compared with real ones, more than 0. Default 1."),
    ("cruise_speed_km_s", "What travel times are worked out from. Default 50000."),
    ("orbits_on", "Whether bodies move along their orbits in the game, unless a level says otherwise. Default true."),
    ("bodies", "A list of bodies: see `body`. It is saved in the order of their ids."),
];

const BODY: Lines = &[
    ("id", "Letters and digits, used once in the file. Needed. It never changes, for levels and links know the body by it."),
    ("name", "What it is called. Needed. Not the same as another that goes round the same body."),
    ("kind", "What it is. Needed. One of `choices.kind`."),
    ("parent", "The id of what it goes round. Left out for the one in the middle of the system."),
    ("order", "Its place among those round the same parent, in lists. The lowest is first."),
    ("pair_with", "For the two halves of a pair: the id of the other one. Both have a barycentre as parent."),
    ("orbit", "Its path: see `orbit`. Everything with a parent has one."),
    ("radius_km", "More than 0. Needed for a star, planet, moon, asteroid and comet."),
    ("mass_kg", "More than 0. Needed for the same kinds. The Earth has 5.972e24, the Sun 1.989e30."),
    ("spin", "How it turns: see `spin`."),
    ("color", "\"#rrggbb\"."),
    ("star", "Only for a star: see `star`."),
    ("surface", "Only for a planet or a moon: see `surface`."),
    ("rock", "Only for an asteroid or a comet: see `rock`."),
    ("field", "Only for a field: see `field`."),
    ("marker", "Only for a marker: see `marker`."),
    ("jump", "Makes a marker or a structure a jump point: see `jump`."),
    ("cloud", "Only for a cloud: see `cloud`."),
    ("structure", "Only for a structure: see `structure`."),
    ("type_name", "What a structure is called as a type, such as \"Shipyard\"."),
    ("values", "The game's own values by name: true or false, a number or text. At most 32. A name has lower case letters, digits and _."),
    ("content", "A level or a class of the project that stands in the game in place of the body, by its path."),
    ("look", "A model, a planet file or materials of the project: see `look`. Not used while there is `content`."),
    ("tags", "A list of words that the game can look for."),
    ("notes", "The designer's own notes."),
    ("locked", "true: nothing may change the body. Do not change one that is locked."),
    ("hidden_in_editor", "true: the map does not show it."),
    ("locked_values", "Keys of values that Generate leaves as they are."),
    ("intended", "Warnings that the designer accepted. Leave it as it is."),
];

const ORBIT: Lines = &[
    ("mode", "Needed. One of `choices.mode`: moving goes round as time passes, held stays where it is at time zero, fixed has no orbit but a place."),
    ("average_distance_km", "Halfway between the nearest and the farthest point, from the middle of the parent. Needed, more than 0. The Earth has 149600000."),
    ("roundness", "0 is a circle. Always below 1. Default 0."),
    ("tilt_deg", "0 to 180. Above 90 it goes round backwards. Default 0."),
    ("tilt_direction_deg", "Where the orbit climbs through the flat plane. Default 0."),
    ("orbit_direction_deg", "Which way the nearest point lies. Default 0."),
    ("phase_deg", "How far round the body is at time zero. Default 0."),
    ("orbit_time_days", "Only to have another time than the one that follows from the masses."),
    ("fixed_position_km", "[x, y, z] from the parent, for the mode fixed. Y is up."),
];

const SPIN: Lines = &[
    (
        "day_hours",
        "One full turn. Needed. Below 0 it turns backwards.",
    ),
    (
        "axial_tilt_deg",
        "0 to 180. It makes the seasons. Default 0.",
    ),
    ("start_deg", "How far it is turned at time zero. Default 0."),
    (
        "tidally_locked",
        "true: it always shows its parent the same side, and day_hours is not used.",
    ),
];

const STAR: Lines = &[
    (
        "temperature_k",
        "Needed. It gives the colour. The Sun has 5772.",
    ),
    (
        "brightness_suns",
        "The light it gives off, compared with the Sun. Needed.",
    ),
    (
        "color_override",
        "\"#rrggbb\" in place of the colour of its temperature.",
    ),
];

const SURFACE: Lines = &[
    ("class", "Needed. One of `choices.class`."),
    (
        "pressure_bar",
        "Of the air at the ground. The Earth has 1, no air is 0. Default 0.",
    ),
    ("air", "What the air is, in words. Only for show."),
    (
        "reflectivity",
        "The share of light it throws back, 0 to 1. Default 0. The Earth has 0.3.",
    ),
    ("cloud_cover", "0 to 1. Default 0."),
    ("ocean_cover", "0 to 1. Default 0."),
];

const ROCK: Lines = &[
    (
        "stretch",
        "Its length compared with its width. 1 is round, and the default.",
    ),
    ("wobble_deg", "How far its axis swings. Default 0."),
    ("tail", "true: it has a comet's tail."),
];

const FIELD: Lines = &[
    ("shape", "Needed. One of `choices.field_shape`. A belt and a ring lie round the parent, a cluster round its own place."),
    ("inner_km", "Where it begins, from the middle of the parent. Not used for a cluster. Default 0."),
    ("outer_km", "Where it ends. Needed, and more than inner_km."),
    ("thickness_km", "From its lower to its upper side. Default 0."),
    ("tilt_deg", "Default 0."),
    ("tilt_direction_deg", "Default 0."),
    ("amount", "How many rocks the whole field has. Needed, a whole number."),
    ("smallest_rock_m", "Needed."),
    ("largest_rock_m", "Needed."),
    ("gaps_km", "Bands without rocks: a list of [inner, outer]."),
    ("materials", "What the rocks are made of: names with their shares."),
    ("seed", "Needed, a whole number. The same one always gives the same rocks."),
];

const MARKER: Lines = &[
    ("icon", "Needed. One of `choices.icon`."),
    (
        "capture_radius_km",
        "How near a ship has to be to have arrived. Default 0.",
    ),
];

const JUMP: Lines = &[
    ("to_system_id", "The id of the system at the far end."),
    (
        "to_system_asset",
        "Its file, from the project's folder. Needed.",
    ),
    ("to_body", "The id of the jump point there. Needed."),
    (
        "two_way",
        "Whether the far end leads back. Default true. Then that point has to name this one too.",
    ),
    (
        "mouth_m",
        "How wide the opening is that a ship flies into. Default 200.",
    ),
    (
        "tunnel_seconds",
        "How long a ship is in the tunnel. Default 12.",
    ),
    (
        "start",
        "One of `choices.jump_start`: by flying in, or when the game says so. Default fly_in.",
    ),
    (
        "exit_speed_m_s",
        "The fastest a ship comes out. Default 500.",
    ),
    (
        "exit_turn_deg",
        "Which way a ship comes out, to the side from facing the middle of the system. Default 0.",
    ),
    ("exit_tilt_deg", "The same, up or down. Default 0."),
    ("hidden_at_first", "true: the game has to reveal it first."),
    ("color", "\"#rrggbb\" in place of the star's."),
    (
        "cloud_scale",
        "How large its cloud of gas is. 0 is none. Default 1.",
    ),
    (
        "opening",
        "How the opening looks. One of `choices.opening`. Default clear_glass.",
    ),
    (
        "buoys",
        "Pairs of buoys that lead to it, 0 to 12. Default 5.",
    ),
    ("open_sound_asset", "A sound of the project, by its path."),
    ("tunnel_sound_asset", "The same, heard in the tunnel."),
    (
        "unstable",
        "true: it opens and shuts, and its tunnel is dangerous.",
    ),
    ("instability", "How dangerous, 0 to 100. Default 50."),
    (
        "open_seconds",
        "How long an unstable one stays open. Default 20.",
    ),
    ("shut_seconds", "And shut. Default 8."),
    (
        "on_shut",
        "What happens to a ship inside then. One of `choices.on_shut`. Default off_course.",
    ),
    (
        "hit_damage",
        "Of one hit, of 100. 0 follows from the instability, and is the default.",
    ),
];

const CLOUD: Lines = &[
    ("size_km", "Needed."),
    ("density", "0 is empty, 1 as thick as it gets. Needed."),
];

const STRUCTURE: Lines = &[
    (
        "facing",
        "Where its front points. One of `choices.facing`. Default parent.",
    ),
    (
        "turn_seconds",
        "Seconds of the game for one turn, with facing itself.",
    ),
    (
        "longest_side_m",
        "Makes its look this long. Left out: as it was made.",
    ),
    ("height_radii", "Only for presets."),
    (
        "ground",
        "Where it stands on what it goes round: see `ground`. Left out: it is in orbit.",
    ),
    (
        "seen_within_km",
        "In the game it is there only when the camera is this near.",
    ),
];

const GROUND: Lines = &[
    ("latitude_deg", "-90 to 90, north is above 0. Default 0."),
    ("longitude_deg", "East is above 0. Default 0."),
    (
        "height_m",
        "From the ground to the middle of the model. Default 0.",
    ),
    (
        "heading_deg",
        "Where its front points: 0 is north, 90 is east. Default 0.",
    ),
];

const LOOK: Lines = &[
    (
        "mesh_asset",
        "A model, by its path. It is made as large as the body.",
    ),
    (
        "planet_asset",
        "A .planet file, by its path, for ground with climates and biomes.",
    ),
    (
        "planet_seed",
        "Other land from the same planet file. 0 is the file's own.",
    ),
    (
        "material_assets",
        "Materials, by their paths, for the parts of the model in their order.",
    ),
    (
        "shape",
        "For a structure without a model. One of `choices.structure_shape`.",
    ),
    ("turn_deg", "[x, y, z], to turn the model upright."),
    (
        "move_m",
        "[x, y, z], for a model that is not in its own middle.",
    ),
];

const INTENDED: Lines = &[
    ("mark", "Made by the editor."),
    ("reason", "Why the designer keeps it like this."),
];

/// Every object of the file, with the lines that say what is in it.
const PARTS: [(&str, Lines); 15] = [
    ("file", FILE),
    ("body", BODY),
    ("orbit", ORBIT),
    ("spin", SPIN),
    ("star", STAR),
    ("surface", SURFACE),
    ("rock", ROCK),
    ("field", FIELD),
    ("marker", MARKER),
    ("jump", JUMP),
    ("cloud", CLOUD),
    ("structure", STRUCTURE),
    ("ground", GROUND),
    ("look", LOOK),
    ("intended", INTENDED),
];

const NOTES: &str = "Real units everywhere: kilometres, kilograms, days. The scales make \
    the game's sizes from them. A field that is not needed can be left out. What Cosmos does not know \
    is kept. A body can only go round one that is in the file, and never round itself. A system needs \
    one body without a parent: a star, or a barycentre with a pair.";

/// What the inspector offers for the field with this key.
fn choices(key: &str) -> Vec<&'static str> {
    let field = fields::all().find(|field| field.key == key);
    match field.map(|field| field.control) {
        Some(Control::Choice(choices)) => choices.to_vec(),
        _ => Vec::new(),
    }
}

/// The lists of words: what each is called, and where the words are in a body.
fn words() -> Vec<(&'static str, &'static str, &'static str, Vec<&'static str>)> {
    let kinds = Kind::ALL.iter().map(Kind::as_str).collect();
    let modes = OrbitMode::ALL.iter().map(OrbitMode::as_str).collect();
    let shapes = FieldShape::ALL.iter().map(FieldShape::as_str).collect();
    let facings = Facing::ALL.iter().map(Facing::as_str).collect();
    vec![
        ("kind", "", "kind", kinds),
        ("mode", "/orbit", "mode", modes),
        ("class", "/surface", "class", choices("class")),
        ("field_shape", "/field", "shape", shapes),
        ("icon", "/marker", "icon", choices("icon")),
        ("facing", "/structure", "facing", facings),
        ("structure_shape", "/look", "shape", choices("shape")),
        ("jump_start", "/jump", "start", choices("jump_start")),
        ("opening", "/jump", "opening", choices("jump_opening")),
        ("on_shut", "/jump", "on_shut", choices("jump_on_shut")),
    ]
}

/// How the file is laid out.
pub fn describe() -> Value {
    let mut out = Map::new();
    for (part, lines) in PARTS {
        let lines = lines.iter().map(|(key, is)| ((*key).to_owned(), json!(is)));
        out.insert(part.to_owned(), Value::Object(lines.collect()));
    }
    let words = words().into_iter();
    let choices = words.map(|(name, _, _, words)| (name.to_owned(), json!(words)));
    out.insert("choices".to_owned(), Value::Object(choices.collect()));
    out.insert("notes".to_owned(), json!(NOTES));
    out.insert("example".to_owned(), example());
    out.into()
}

fn example() -> Value {
    json!({
        "format": 1,
        "name": "Halden",
        "size_scale": 1.0,
        "distance_scale": 1.0,
        "bodies": [
            {
                "id": "halden",
                "name": "Halden",
                "kind": "star",
                "radius_km": 695700.0,
                "mass_kg": 1.989e30,
                "star": { "temperature_k": 5772.0, "brightness_suns": 1.0 }
            },
            {
                "id": "nim",
                "name": "Nim",
                "kind": "planet",
                "parent": "halden",
                "order": 1.0,
                "orbit": { "mode": "moving", "average_distance_km": 149600000.0, "roundness": 0.02 },
                "radius_km": 6371.0,
                "mass_kg": 5.972e24,
                "spin": { "day_hours": 24.0, "axial_tilt_deg": 23.0 },
                "surface": { "class": "earthlike", "pressure_bar": 1.0, "ocean_cover": 0.7 }
            }
        ]
    })
}

type Ranges = &'static [(&'static str, [f64; 2])];

const SHARE: [f64; 2] = [0.0, 1.0];
const NOT_BELOW_0: [f64; 2] = [0.0, f64::MAX];

/// The objects of a body, where they are in it, what is in them and how large it
/// may be. What the checks of the Problems panel find is not here.
const IN_BODY: [(&str, Lines, Ranges); 13] = [
    ("", BODY, &[]),
    ("/orbit", ORBIT, &[("tilt_deg", [0.0, 180.0])]),
    ("/spin", SPIN, &[("axial_tilt_deg", [0.0, 180.0])]),
    (
        "/star",
        STAR,
        &[
            ("temperature_k", NOT_BELOW_0),
            ("brightness_suns", NOT_BELOW_0),
        ],
    ),
    (
        "/surface",
        SURFACE,
        &[
            ("pressure_bar", NOT_BELOW_0),
            ("reflectivity", SHARE),
            ("cloud_cover", SHARE),
            ("ocean_cover", SHARE),
        ],
    ),
    ("/rock", ROCK, &[("stretch", NOT_BELOW_0)]),
    (
        "/field",
        FIELD,
        &[
            ("thickness_km", NOT_BELOW_0),
            ("smallest_rock_m", NOT_BELOW_0),
            ("largest_rock_m", NOT_BELOW_0),
        ],
    ),
    ("/marker", MARKER, &[("capture_radius_km", NOT_BELOW_0)]),
    (
        "/jump",
        JUMP,
        &[
            ("mouth_m", NOT_BELOW_0),
            ("tunnel_seconds", NOT_BELOW_0),
            ("exit_speed_m_s", NOT_BELOW_0),
            ("cloud_scale", NOT_BELOW_0),
            ("buoys", [0.0, Jump::MOST_BUOYS as f64]),
            ("instability", [0.0, 100.0]),
            ("open_seconds", NOT_BELOW_0),
            ("shut_seconds", NOT_BELOW_0),
            ("hit_damage", [0.0, 100.0]),
        ],
    ),
    (
        "/cloud",
        CLOUD,
        &[("size_km", NOT_BELOW_0), ("density", SHARE)],
    ),
    (
        "/structure",
        STRUCTURE,
        &[
            ("longest_side_m", NOT_BELOW_0),
            ("seen_within_km", NOT_BELOW_0),
        ],
    ),
    (
        "/structure/ground",
        GROUND,
        &[("latitude_deg", [-90.0, 90.0])],
    ),
    ("/look", LOOK, &[]),
];

/// The words of a system that Cosmos does not know, and numbers that cannot be
/// meant. They do no harm to the file, but nothing else would say so.
fn odd(system: &System) -> Vec<Odd> {
    let mut odd = Vec::new();
    let file = serde_json::to_value(system).unwrap_or_default();
    strange_fields(&file, FILE, "", &mut odd);
    let words = words();
    for body in file["bodies"].as_array().into_iter().flatten() {
        let at = body["id"].as_str().unwrap_or_default();
        for (place, lines, ranges) in IN_BODY {
            let Some(object) = body.pointer(place) else {
                continue;
            };
            strange_fields(object, lines, at, &mut odd);
            out_of_range(object, ranges, at, &mut odd);
            for (_, _, key, known) in words.iter().filter(|word| word.1 == place) {
                strange_word(object, key, known, at, &mut odd);
            }
        }
        let zero = body.pointer("/spin/day_hours").and_then(Value::as_f64) == Some(0.0);
        if zero && body["spin"]["tidally_locked"] != true {
            odd.push(Odd {
                at: at.to_owned(),
                message: "day_hours is 0, so it does not turn.".to_owned(),
            });
        }
        let values = body["values"].as_object();
        for name in values.into_iter().flat_map(Map::keys) {
            if !values::is_good_name(name) {
                odd.push(Odd {
                    at: at.to_owned(),
                    message: format!("The game cannot ask for the value \"{name}\": a name has at most {} lower case letters, digits and _.", values::LETTERS),
                });
            }
        }
        if values.is_some_and(|all| all.len() > values::MOST) {
            odd.push(Odd {
                at: at.to_owned(),
                message: format!("It has more than {} values.", values::MOST),
            });
        }
    }
    odd
}

/// Something in a file that is kept as it is, and most likely not what was meant.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Odd {
    /// The id of the body. Empty: the system itself.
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

/// A text that is a system.
#[derive(Clone, Debug)]
pub struct Checked {
    /// The file as Cosmos saves it, with what it does not know.
    pub text: String,
    pub system: System,
    /// The worst first.
    pub found: Vec<Finding>,
    /// Words and numbers that are most likely not meant.
    pub odd: Vec<Odd>,
    /// The format of a file that a newer version made.
    pub newer: Option<u32>,
}

/// Reads a text as a system and says what is wrong with it. `exists` says whether
/// the project has a level, class or other file of this name. The far ends of jump
/// points and planet files are not looked at. `Err` when it is no system at all.
pub fn check(text: &str, exists: &dyn Fn(&str) -> bool) -> Result<Checked, String> {
    let loaded = from_text(text).map_err(|error| error.to_string())?;
    let system = loaded.system;
    let mut links = BTreeSet::new();
    for body in system.bodies.values() {
        let content = body.content.iter().map(|link| link.trim());
        let look = body.look.iter().flat_map(|look| look.files());
        links.extend(content.chain(look).filter(|link| !link.is_empty()));
    }
    let missing = links.into_iter().filter(|link| !exists(link));
    let missing: BTreeSet<String> = missing.map(str::to_owned).collect();
    let newer = loaded.notes.iter().find_map(|note| match note {
        FileNote::Newer { format } => Some(*format),
        _ => None,
    });
    Ok(Checked {
        text: to_text(&system).map_err(|error| error.to_string())?,
        found: checks::check(&system, &missing),
        odd: odd(&system),
        newer,
        system,
    })
}

/// Whether nobody can work with a system that has this problem. A file that is
/// missing can still be made, and what stands too near still works, but nobody can
/// place a body without a parent.
fn ruins(check: Check) -> bool {
    matches!(
        check,
        Check::Value | Check::Lost | Check::Loop | Check::Widow
    )
}

/// The problems for which `now` is not to be written over `before`, the file as it
/// is. What was wrong there already stops nothing, or a file with two mistakes could
/// not be put right one after the other.
pub fn stops(before: Option<&Checked>, now: &Checked) -> Vec<Finding> {
    let before = before.map_or(&[][..], |before| &before.found);
    // Not by which value it is: of several bad ones of a body only the first is told,
    // and the next one shows up when that is right.
    let same = |a: &Finding, b: &Finding| (a.check, &a.body) == (b.check, &b.body);
    let is_new = |one: &&Finding| !before.iter().any(|old| same(old, one));
    let bad = now.found.iter().filter(|finding| ruins(finding.check));
    bad.filter(is_new).cloned().collect()
}

#[cfg(test)]
#[path = "layout/tests.rs"]
mod tests;
