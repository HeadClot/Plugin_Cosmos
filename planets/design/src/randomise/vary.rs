//! Other values for the same planet and the same biomes.

use cosmos_planet::{Color, Recipe};

use super::chance::Chance;
use crate::edits;
use crate::fields::{FIELDS, Field, Value, Whose, write};
use crate::locks::{LAYERS, can_lock, is_locked};

/// How strong *a little* is, *a lot* being 1.
pub const LITTLE: f64 = 0.2;
/// A height that means "as far as there is", in metres.
pub const NO_END: f64 = 50_000.0;
/// Below this part of the relief there is no sea, and none is to come.
const DRY: f64 = -0.4;
/// The most a colour turns, in degrees, and gets lighter or darker, in parts.
const TINT: [f64; 2] = [26.0, 0.12];

/// How a value changes, at a strength of 1.
enum How {
    /// By up to this much, up or down, in the unit that is shown.
    By(f64),
    /// Up to this many times doubled or halved.
    Times(f64),
}

/// `None`: it is not a number that changes by itself.
fn how(key: &str) -> Option<How> {
    use How::{By, Times};
    Some(match key {
        "equator" | "pole" => By(16.0),
        "wet_equator" | "wet_dry_belt" | "wet_between" | "wet_temperate" | "wet_pole" => By(28.0),
        "gravity" => Times(0.5),
        "colder_with_height" => By(1.5),
        "sea_influence" | "roughness" => By(25.0),
        "blend" => Times(0.6),
        // None stays none: a buried sea is no matter of a little more or less.
        "volcanoes" | "ice_over_water" => Times(0.8),
        "temperature" => By(9.0),
        "moisture" => By(15.0),
        "reach" => By(0.3),
        "altitude_soft" => Times(0.6),
        "patches_size" => Times(1.0),
        "patches_amount" => By(8.0),
        "shape_height" => Times(1.0),
        "shape_size" => Times(0.8),
        "mountains" => By(30.0),
        _ => return None,
    })
}

/// The number of a value. Not of a text or a switch.
fn number(recipe: &Recipe, key: &str, whose: Whose) -> Option<f64> {
    match Field::by_key(key)?.read(recipe, whose)? {
        Value::Number(value) if value.is_finite() => Some(value),
        _ => None,
    }
}

/// Writes a value, unless it is locked. One that is not there stays away.
pub fn put(recipe: &mut Recipe, key: &str, whose: Whose, value: Value) {
    if !is_locked(recipe, whose, key)
        && let Some(field) = Field::by_key(key)
    {
        // A number past what it may be is stopped there, which is as good.
        let _ = write(recipe, field, whose, &value);
    }
}

/// `new_land`: the continents are others too.
pub fn vary(old: &Recipe, chance: &Chance, strength: f64, new_land: bool) -> Recipe {
    let mut new = old.clone();
    if new_land {
        let seed = chance.of("", "seed").next() % super::SEEDS;
        put(&mut new, "seed", Whose::Planet, Value::Whole(seed));
    }
    let higher = land(&mut new, chance, strength);
    numbers(&mut new, "", Whose::Planet, chance, strength);
    let biomes: Vec<(String, u8)> = edits::known(old)
        .map(|(id, biome)| (id.clone(), biome.slot))
        .collect();
    for (id, slot) in biomes {
        let whose = Whose::Biome(slot);
        numbers(&mut new, &id, whose, chance, strength);
        ends(&mut new, &id, whose, chance, strength, higher);
        let mut chance = chance.of(&id, "color");
        let turn = [chance.swing(), chance.swing()];
        tint(&mut new, slot, [0, 1].map(|i| turn[i] * TINT[i] * strength));
    }
    new
}

/// The relief, and a sea that goes with it. Tells how many times higher the
/// mountains are.
fn land(recipe: &mut Recipe, chance: &Chance, strength: f64) -> f64 {
    let (relief, sea) = (recipe.land.relief_m, recipe.land.sea_level_m);
    if !(relief > 0.0 && relief.is_finite() && sea.is_finite()) {
        return 1.0;
    }
    let to = relief * (chance.of("", "relief").swing() * 0.7 * strength).exp2();
    put(recipe, "relief", Whose::Planet, Value::Number(to.round()));
    let higher = recipe.land.relief_m / relief;
    let mut by = chance.of("", "sea_level").swing() * 0.12 * strength;
    if sea / relief < DRY {
        by = by.min(0.0);
    }
    let sea = (sea / relief + by) * recipe.land.relief_m;
    put(
        recipe,
        "sea_level",
        Whose::Planet,
        Value::Number(sea.round()),
    );
    higher
}

/// Every number that changes by itself.
fn numbers(recipe: &mut Recipe, id: &str, whose: Whose, chance: &Chance, strength: f64) {
    for field in FIELDS.iter().filter(|field| can_lock(field)) {
        let (Some(how), Some(now)) = (how(field.key), number(recipe, field.key, whose)) else {
            continue;
        };
        let swing = chance.of(id, field.key).swing() * strength;
        let to = match how {
            How::By(most) => now + swing * most,
            How::Times(most) => now * (swing * most).exp2(),
        };
        put(recipe, field.key, whose, Value::Number(neat(to)));
    }
}

/// The heights and latitudes a special biome is between. Both ends move alike, or
/// it could be gone.
fn ends(recipe: &mut Recipe, id: &str, whose: Whose, chance: &Chance, strength: f64, higher: f64) {
    let times = higher * (chance.of(id, "altitude").swing() * 0.25 * strength).exp2();
    let by = chance.of(id, "latitude").swing() * 8.0 * strength;
    move_ends(recipe, whose, ["altitude_from", "altitude_to"], &|at| {
        if at.abs() < NO_END { at * times } else { at }
    });
    // The equator and the poles are ends that stay.
    move_ends(recipe, whose, ["latitude_from", "latitude_to"], &|at| {
        if at > 0.0 && at < 90.0 { at + by } else { at }
    });
}

/// Moves both ends of a range, or none: with one of them locked, the other could
/// come to lie on it.
pub fn move_ends(recipe: &mut Recipe, whose: Whose, keys: [&str; 2], to: &dyn Fn(f64) -> f64) {
    if keys.iter().any(|key| is_locked(recipe, whose, key)) {
        return;
    }
    let [Some(from), Some(end)] = keys.map(|key| number(recipe, key, whose)) else {
        return;
    };
    let mut both = [(keys[0], neat(to(from))), (keys[1], neat(to(end)))];
    // No end may pass the other, so the one in front goes first.
    if both[1].1 > end {
        both.reverse();
    }
    for (key, at) in both {
        put(recipe, key, whose, Value::Number(at));
    }
}

/// Three digits are enough for a number nobody typed.
pub fn neat(value: f64) -> f64 {
    let size = value.abs();
    let step = match size {
        _ if size >= 10_000.0 => 100.0,
        _ if size >= 1000.0 => 10.0,
        _ if size >= 100.0 => 1.0,
        _ if size >= 3.0 => 0.1,
        _ => 0.01,
    };
    // Divided, because 0.1 is not exactly a tenth.
    (value / step).round() * step
}

/// Turns the colours of a biome, all by the same: `[degrees, lighter]`.
pub fn tint(recipe: &mut Recipe, slot: u8, by: [f64; 2]) {
    let whose = Whose::Biome(slot);
    let is_free = |key| !is_locked(recipe, whose, key);
    let [map, layers] = [is_free("map_color"), is_free(LAYERS)];
    let Some(biome) = edits::biome_mut(recipe, slot) else {
        return;
    };
    if map {
        biome.map_color = turned(biome.map_color, by);
    }
    if layers {
        for layer in &mut biome.layers {
            layer.color = turned(layer.color, by);
        }
    }
}

/// A colour with another hue, and lighter or darker. Grey has no hue to turn.
fn turned(Color(old): Color, [degrees, lighter]: [f64; 2]) -> Color {
    let [r, g, b] = old.map(f64::from);
    let (most, least) = (r.max(g).max(b), r.min(g).min(b));
    let range = most - least;
    let hue = if range == 0.0 {
        0.0
    } else if most == r {
        (g - b) / range
    } else if most == g {
        (b - r) / range + 2.0
    } else {
        (r - g) / range + 4.0
    };
    let hue = (hue + degrees / 60.0).rem_euclid(6.0);
    // How much of each primary there is at a hue, 0 to 1.
    let part = |at: f64| {
        let away = (hue - at).rem_euclid(6.0);
        (2.0 - away.min(6.0 - away)).clamp(0.0, 1.0)
    };
    Color([0.0, 2.0, 4.0].map(|at| {
        let value = (least + range * part(at)) * (1.0 + lighter);
        value.round().clamp(0.0, 255.0) as u8
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_colour_turns_round_and_comes_back() {
        let grass = Color([0x6d, 0x8a, 0x3e]);
        assert_eq!(turned(grass, [0.0, 0.0]), grass);
        assert_eq!(turned(grass, [360.0, 0.0]), grass);
        assert_eq!(turned(Color([200, 0, 0]), [120.0, 0.0]), Color([0, 200, 0]));
        let grey = Color([90, 90, 90]);
        assert_eq!(turned(grey, [77.0, 0.0]), grey);
        assert_eq!(turned(grey, [0.0, 0.1]), Color([99, 99, 99]));
    }
}
