//! What randomising leaves alone. A lock is the key of a row of the table of
//! [`fields`](crate::fields), or the name of something larger, in the list that
//! the planet and each biome have in the file.

use cosmos_planet::Recipe;

use crate::edits;
use crate::fields::{FIELDS, Field, Group, Of, Whose, hidden_points};

/// Locks everything of a biome: where it grows, its look and its shape.
pub const BIOME: &str = "biome";
/// Locks all ground layers of a biome.
pub const LAYERS: &str = "layers";
/// Locks a moisture curve that has points no row shows.
pub const CURVE: &str = "moisture_curve";

/// Whether randomising could change it at all. The name and the size of the
/// planet are only the designer's, the order of special biomes follows from the
/// others, and ground layers are locked together.
pub fn can_lock(field: &Field) -> bool {
    let is_free = matches!(field.key, "planet_name" | "design_radius" | "position");
    field.of != Of::Layer && !is_free
}

fn list(recipe: &Recipe, whose: Whose) -> &[String] {
    match whose.slot() {
        None => &recipe.locked,
        Some(slot) => edits::biome(recipe, slot).map_or(&[], |(_, biome)| &biome.locked),
    }
}

/// Whether randomising leaves the value with this key alone.
pub fn is_locked(recipe: &Recipe, whose: Whose, key: &str) -> bool {
    let list = list(recipe, whose);
    let key = if matches!(whose, Whose::Layer(..)) {
        LAYERS
    } else {
        key
    };
    let whole = whose.slot().is_some().then_some(BIOME);
    list.iter()
        .any(|lock| *lock == key || Some(lock.as_str()) == whole)
}

/// Locks these or unlocks them. A biome that is locked as a whole stays so until
/// [`BIOME`] itself is unlocked.
pub fn set(recipe: &mut Recipe, whose: Whose, keys: &[&str], on: bool) {
    let list = match whose.slot() {
        None => &mut recipe.locked,
        Some(slot) => match edits::biome_mut(recipe, slot) {
            Some(biome) => &mut biome.locked,
            None => return,
        },
    };
    list.retain(|lock| !keys.contains(&lock.as_str()));
    if on {
        list.extend(keys.iter().map(|key| (*key).to_owned()));
    }
    // The same locks are the same file, in whatever order they were set.
    list.sort();
    list.dedup();
}

/// The values of a part of the inspector that can be locked, those that are
/// folded away among them.
pub fn section(recipe: &Recipe, whose: Whose, group: Group) -> Vec<&'static str> {
    let mut keys = all_of(whose, group);
    keys.retain(|key| has(recipe, whose, key));
    keys
}

/// Like [`section`], with the values there are not now: a lock of one that is
/// gone has no button of its own.
pub fn all_of(whose: Whose, group: Group) -> Vec<&'static str> {
    let of = if whose.slot().is_some() {
        Of::Biome
    } else {
        Of::Planet
    };
    let fields = FIELDS
        .iter()
        .filter(|field| field.group == group && field.of == of && can_lock(field))
        .map(|field| field.key);
    let curve = (whose, group) == (Whose::Planet, Group::Climate);
    fields.chain(curve.then_some(CURVE)).collect()
}

/// Whether there is what this lock would hold. Hills have a height, for example,
/// and flat ground has none.
fn has(recipe: &Recipe, whose: Whose, key: &str) -> bool {
    match key {
        BIOME | LAYERS => whose.slot().is_some(),
        CURVE => hidden_points(&recipe.climate.moisture) > 0,
        key => Field::by_key(key).is_some_and(|field| field.read(recipe, whose).is_some()),
    }
}

/// The locks that hold something.
pub fn held(recipe: &Recipe, whose: Whose) -> impl Iterator<Item = &str> {
    let list = list(recipe, whose).iter().map(String::as_str);
    list.filter(move |key| has(recipe, whose, key))
}

/// How many locks of the planet hold something.
pub fn count(recipe: &Recipe) -> usize {
    let biomes = edits::known(recipe).map(|(_, biome)| Whose::Biome(biome.slot));
    let all = biomes.chain([Whose::Planet]);
    all.map(|whose| held(recipe, whose).count()).sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::starts::Start;

    #[test]
    fn a_lock_is_kept_in_the_file_and_changes_no_ground() {
        let mut recipe = Start::Temperate.recipe(0);
        let ground = |recipe: &Recipe| {
            cosmos_planet::Ground::new(recipe, recipe.design_radius_m, None).fingerprint()
        };
        let before = ground(&recipe);
        let old = cosmos_planet::to_text(&recipe).unwrap();
        assert!(!old.contains("locked"));
        set(&mut recipe, Whose::Planet, &["relief", "equator"], true);
        set(&mut recipe, Whose::Biome(3), &["temperature"], true);
        set(&mut recipe, Whose::Planet, &["relief"], true);
        assert_eq!(recipe.locked, ["equator", "relief"]);
        assert_eq!(count(&recipe), 3);
        assert_eq!(ground(&recipe), before);
        let text = cosmos_planet::to_text(&recipe).unwrap();
        assert_eq!(cosmos_planet::from_text(&text).unwrap().recipe, recipe);
        set(&mut recipe, Whose::Planet, &["relief", "equator"], false);
        set(&mut recipe, Whose::Biome(3), &["temperature"], false);
        assert_eq!(cosmos_planet::to_text(&recipe).unwrap(), old);
    }

    #[test]
    fn a_locked_biome_has_every_value_locked() {
        let mut recipe = Start::Temperate.recipe(0);
        let (biome, layer) = (Whose::Biome(3), Whose::Layer(3, 1));
        assert!(!is_locked(&recipe, biome, "shape"));
        set(&mut recipe, biome, &[LAYERS], true);
        assert!(is_locked(&recipe, layer, "layer_color"));
        assert!(!is_locked(&recipe, biome, "shape"));
        set(&mut recipe, biome, &[BIOME], true);
        assert!(is_locked(&recipe, biome, "shape"));
        assert!(!is_locked(&recipe, Whose::Biome(4), "shape"));
        assert!(!is_locked(&recipe, Whose::Planet, "relief"));
    }

    #[test]
    fn a_section_has_what_is_folded_away_and_only_what_there_is() {
        let recipe = Start::Temperate.recipe(0);
        let climate = section(&recipe, Whose::Planet, Group::Climate);
        assert!(climate.contains(&"equator") && climate.contains(&"roughness"));
        assert!(!climate.contains(&"wet_between"));
        assert!(section(&recipe, Whose::Biome(3), Group::Rules).is_empty());
        let origin = section(&recipe, Whose::Planet, Group::Origin);
        assert_eq!(origin, ["seed"]);
    }

    #[test]
    fn a_lock_of_what_is_gone_does_not_count_and_can_be_opened() {
        let mut recipe = Start::Temperate.recipe(0);
        let whose = Whose::Biome(3);
        set(&mut recipe, whose, &["shape_height", "shape"], true);
        recipe.biomes.get_mut("grass").unwrap().ground.shape = cosmos_planet::ShapeKind::Flat;
        assert_eq!(count(&recipe), 1);
        assert!(!section(&recipe, whose, Group::Shape).contains(&"shape_height"));
        set(&mut recipe, whose, &all_of(whose, Group::Shape), false);
        assert!(recipe.biomes["grass"].locked.is_empty());
    }
}
