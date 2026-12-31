//! Changes to a planet's biomes. Each keeps the rules of the file: a slot and an
//! id never change while a biome exists, and strokes only name biomes there are.

use cosmos_planet::{
    Biome, Color, LAYERS, Layer, Patches, Place, Recipe, SLOTS, Special, StrokeKind,
};

use crate::chart::{Climate, Scale, dots};

/// Moisture at the ends of the climate chart.
pub const MOISTURE: [f64; 2] = [0.0, 100.0];
/// Temperature at the ends of the climate chart, as in the view of temperature.
pub const TEMPERATURE_C: [f64; 2] = [-50.0, 50.0];
/// The slopes a layer for steep ground lies on at first.
pub const STEEP_DEG: [f64; 2] = [35.0, 90.0];
/// How much of the ground new patches cover.
pub const PATCH_AMOUNT: f64 = 0.2;

/// The biomes the ground knows: of two with one slot only the first.
pub fn known(recipe: &Recipe) -> impl Iterator<Item = (&String, &Biome)> {
    let mut taken = [false; SLOTS];
    recipe.biomes.iter().filter(move |(_, biome)| {
        let slot = taken.get_mut(usize::from(biome.slot));
        slot.is_some_and(|slot| !std::mem::replace(slot, true))
    })
}

/// The biome with this slot, and its id.
pub fn biome(recipe: &Recipe, slot: u8) -> Option<(&str, &Biome)> {
    let found = recipe.biomes.iter().find(|(_, biome)| biome.slot == slot);
    found.map(|(id, biome)| (id.as_str(), biome))
}

pub fn biome_mut(recipe: &mut Recipe, slot: u8) -> Option<&mut Biome> {
    recipe.biomes.values_mut().find(|biome| biome.slot == slot)
}

/// A slot no biome has, unless there are as many as there can be.
pub fn free_slot(recipe: &Recipe) -> Option<u8> {
    let taken = |slot: &u8| biome(recipe, *slot).is_some();
    (0..SLOTS as u8).find(|slot| !taken(slot))
}

/// Adds a biome under `id`, which nothing in the planet may have yet, and gives
/// it a slot. A special one goes on top of the others. `None` when the planet is
/// full or the id is taken.
pub fn add(recipe: &mut Recipe, id: &str, mut new: Biome) -> Option<u8> {
    let slot = free_slot(recipe).filter(|_| !recipe.biomes.contains_key(id))?;
    new.slot = slot;
    new.name = free_name(recipe, &new.name);
    let top = specials(recipe)
        .first()
        .and_then(|slot| order(recipe, *slot));
    if let (Some(special), Some(top)) = (&mut new.special, top) {
        special.order = top.saturating_sub(1);
    }
    recipe.biomes.insert(id.to_owned(), new);
    Some(slot)
}

/// Adds a copy of a biome, which gets `id`. A dot is put a little beside the
/// first, so that both can be seen.
pub fn duplicate(recipe: &mut Recipe, slot: u8, id: &str) -> Option<u8> {
    let mut copy = biome(recipe, slot)?.1.clone();
    if let Some(place) = &mut copy.place {
        let to = |value: f64, by: f64, [_, end]: [f64; 2]| {
            if value + by > end {
                value - by
            } else {
                value + by
            }
        };
        place.temperature_c = to(place.temperature_c, 4.0, TEMPERATURE_C);
        place.moisture = to(place.moisture, 4.0, MOISTURE);
    }
    copy.locked.clear();
    add(recipe, id, copy)
}

/// Takes a biome out, and the strokes that paint it.
pub fn remove(recipe: &mut Recipe, slot: u8) -> Option<Biome> {
    let id = biome(recipe, slot)?.0.to_owned();
    recipe
        .strokes
        .retain(|stroke| stroke.kind != StrokeKind::Biome || stroke.biome != id);
    recipe.biomes.remove(&id)
}

/// The slots of the special biomes, the topmost first.
pub fn specials(recipe: &Recipe) -> Vec<u8> {
    let mut found: Vec<(i32, &String, u8)> = known(recipe)
        .filter_map(|(id, biome)| Some((biome.special.as_ref()?.order, id, biome.slot)))
        .collect();
    found.sort();
    found.into_iter().map(|(_, _, slot)| slot).collect()
}

/// Puts a special biome at a place in their list, 0 being the top.
pub fn reorder(recipe: &mut Recipe, slot: u8, to: usize) {
    let mut slots = specials(recipe);
    let Some(from) = slots.iter().position(|other| *other == slot) else {
        return;
    };
    slots.remove(from);
    slots.insert(to.min(slots.len()), slot);
    for (at, slot) in slots.into_iter().enumerate() {
        if let Some(Special { order, .. }) =
            biome_mut(recipe, slot).and_then(|biome| biome.special.as_mut())
        {
            *order = at as i32 * 10;
        }
    }
}

/// A climate that the planet is likely to have, as far as can be from those of
/// its biomes. A biome put there takes a good share and leaves the others theirs.
pub fn free_climate(recipe: &Recipe) -> Climate {
    const PARTS: usize = 12;
    // A step of the chart is as much of either.
    const STEP: f64 = 10.0;
    let climate = &recipe.climate;
    let ends = |values: &mut dyn Iterator<Item = f64>, [low, high]: [f64; 2]| {
        let sound = values.filter(|value| value.is_finite());
        let [from, to] = sound.fold([f64::MAX, f64::MIN], |[from, to], value| {
            [from.min(value), to.max(value)]
        });
        if from > to {
            [low, high]
        } else {
            [from.clamp(low, high), to.clamp(low, high)]
        }
    };
    let warm = ends(
        &mut [climate.equator_c, climate.pole_c].into_iter(),
        Scale::of(recipe).ends(),
    );
    let mut moisture = climate.moisture.iter().map(|point| point[1]);
    let wet = ends(&mut moisture, MOISTURE);
    let dots = dots(recipe);
    // Not at the very ends, which only a pole or the equator has.
    let on = |[from, to]: [f64; 2], part: usize| {
        from + (to - from) * (part as f64 + 1.0) / (PARTS as f64 + 1.0)
    };
    let room = |at: &Climate| {
        let steps = dots.iter().map(|dot| {
            let warmer = (dot.climate.temperature_c - at.temperature_c) / STEP;
            let wetter = (dot.climate.moisture - at.moisture) / STEP;
            warmer.hypot(wetter) - dot.reach
        });
        steps.fold(f64::MAX, f64::min)
    };
    (0..PARTS * PARTS)
        .map(|at| Climate {
            temperature_c: on(warm, at % PARTS),
            moisture: on(wet, at / PARTS),
        })
        .max_by(|a, b| room(a).total_cmp(&room(b)))
        .expect("there are parts")
        .rounded()
}

/// How large new patches are: so that a few of them are in sight from orbit.
pub fn patch_size(recipe: &Recipe) -> f64 {
    let size = (recipe.design_radius_m / 10.0).round();
    if size.is_finite() {
        size.max(1000.0)
    } else {
        100_000.0
    }
}

/// Takes a biome off the chart and gives it a rule instead: it covers some
/// patches, so that it is still there to be seen. It goes on top of the others.
pub fn make_special(recipe: &mut Recipe, slot: u8) {
    let top = specials(recipe)
        .first()
        .and_then(|slot| order(recipe, *slot));
    let size_m = patch_size(recipe);
    if let Some(biome) = biome_mut(recipe, slot)
        && biome.special.is_none()
    {
        biome.place = None;
        biome.special = Some(Special {
            order: top.map_or(0, |top| top.saturating_sub(1)),
            patches: Some(Patches {
                size_m,
                amount: PATCH_AMOUNT,
            }),
            ..Special::default()
        });
    }
}

/// Puts a biome on the chart, where there is room, and takes its rules away.
pub fn make_chart(recipe: &mut Recipe, slot: u8) {
    let free = free_climate(recipe);
    if let Some(biome) = biome_mut(recipe, slot) {
        biome.special = None;
        biome.place.get_or_insert_with(|| Place {
            temperature_c: free.temperature_c,
            moisture: free.moisture,
            ..Place::default()
        });
    }
}

/// Adds a ground layer on top of a biome's others, for its steep places, and
/// gives back which one it is. The first one lies everywhere. `None` when the
/// biome has as many as it can have.
pub fn add_layer(recipe: &mut Recipe, slot: u8, name: String) -> Option<usize> {
    let layers = &mut biome_mut(recipe, slot)?.layers;
    let at = layers.len();
    (at < LAYERS).then(|| {
        layers.push(Layer {
            name,
            color: Color([0x77, 0x70, 0x6a]),
            slope_deg: (at > 0).then_some(STEEP_DEG),
            ..Layer::default()
        });
        at
    })
}

pub fn remove_layer(recipe: &mut Recipe, slot: u8, layer: usize) -> Option<Layer> {
    let layers = &mut biome_mut(recipe, slot)?.layers;
    (layer < layers.len()).then(|| layers.remove(layer))
}

/// Puts a ground layer at another place in the list. A later one covers an
/// earlier one.
pub fn move_layer(recipe: &mut Recipe, slot: u8, from: usize, to: usize) {
    if let Some(biome) = biome_mut(recipe, slot)
        && from.max(to) < biome.layers.len()
    {
        let layer = biome.layers.remove(from);
        biome.layers.insert(to, layer);
    }
}

fn order(recipe: &Recipe, slot: u8) -> Option<i32> {
    Some(biome(recipe, slot)?.1.special.as_ref()?.order)
}

/// `name`, or with a number if another biome has it.
pub(crate) fn free_name(recipe: &Recipe, name: &str) -> String {
    let taken = |name: &str| recipe.biomes.values().any(|biome| biome.name == name);
    if !taken(name) {
        return name.to_owned();
    }
    let numbered = (2..).map(|number| format!("{name} {number}"));
    numbered
        .into_iter()
        .find(|name| !taken(name))
        .expect("one of all numbers is free")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temperate() -> Recipe {
        let text = include_str!("../../world/starts/temperate.planet");
        cosmos_planet::from_text(text).unwrap().recipe
    }

    fn slot(recipe: &Recipe, id: &str) -> u8 {
        recipe.biomes[id].slot
    }

    #[test]
    fn a_copy_has_a_slot_and_a_name_of_its_own() {
        let mut recipe = temperate();
        let old = recipe.clone();
        let grass = slot(&recipe, "grass");
        let copy = duplicate(&mut recipe, grass, "copy").unwrap();
        assert!(biome(&old, copy).is_none());
        assert_eq!(
            recipe.biomes["copy"].name,
            format!("{} 2", old.biomes["grass"].name)
        );
        assert_ne!(recipe.biomes["copy"].place, old.biomes["grass"].place);
        assert!(
            duplicate(&mut recipe, grass, "copy").is_none(),
            "the id is taken"
        );
        remove(&mut recipe, copy).unwrap();
        assert_eq!(recipe, old);
    }

    #[test]
    fn a_biome_with_a_taken_slot_is_in_no_list() {
        let mut recipe = temperate();
        let before = specials(&recipe);
        let mut twin = recipe.biomes["peaks"].clone();
        recipe.biomes.insert("zz".to_owned(), twin.clone());
        twin.slot = SLOTS as u8;
        recipe.biomes.insert("zzz".to_owned(), twin);
        assert_eq!(specials(&recipe), before);
        assert!(known(&recipe).all(|(id, _)| !id.starts_with("zz")));
        let slots = known(&recipe).map(|(_, biome)| biome.slot);
        assert!(slots.eq(known(&temperate()).map(|(_, biome)| biome.slot)));
    }

    #[test]
    fn a_planet_holds_no_more_than_its_slots() {
        let mut recipe = temperate();
        let grass = slot(&recipe, "grass");
        let added = (0..SLOTS).filter_map(|n| duplicate(&mut recipe, grass, &format!("n{n}")));
        assert_eq!(added.count(), SLOTS - temperate().biomes.len());
        let slots: std::collections::HashSet<u8> =
            recipe.biomes.values().map(|biome| biome.slot).collect();
        assert_eq!(slots.len(), SLOTS);
    }

    #[test]
    fn special_biomes_change_places_and_new_ones_go_on_top() {
        let mut recipe = temperate();
        let first = specials(&recipe);
        let last = *first.last().unwrap();
        reorder(&mut recipe, last, 0);
        let mut wanted = first.clone();
        wanted.rotate_right(1);
        assert_eq!(specials(&recipe), wanted);
        let copy = duplicate(&mut recipe, first[0], "copy").unwrap();
        assert_eq!(specials(&recipe)[0], copy);
    }

    #[test]
    fn a_free_climate_is_one_the_planet_has_and_no_biome_is_near() {
        for start in crate::starts::Start::ALL {
            let recipe = start.recipe(0);
            let free = free_climate(&recipe);
            let mut warm = [recipe.climate.pole_c, recipe.climate.equator_c];
            warm.sort_by(f64::total_cmp);
            assert!(
                (warm[0]..=warm[1]).contains(&free.temperature_c),
                "{start:?}"
            );
            assert!((0.0..=100.0).contains(&free.moisture), "{start:?}");
            assert!(dots(&recipe).iter().all(|dot| dot.climate != free));
        }
        // Without anything to go by there is still one.
        let mut recipe = Recipe::default();
        recipe.climate.moisture.clear();
        recipe.climate.equator_c = f64::NAN;
        assert!(free_climate(&recipe).moisture.is_finite());
    }

    #[test]
    fn a_biome_goes_off_the_chart_and_back() {
        let mut recipe = temperate();
        let grass = slot(&recipe, "grass");
        make_special(&mut recipe, grass);
        assert_eq!(recipe.biomes["grass"].place, None);
        assert_eq!(specials(&recipe)[0], grass);
        let once = recipe.clone();
        make_special(&mut recipe, grass);
        assert_eq!(recipe, once);
        make_chart(&mut recipe, grass);
        assert!(recipe.biomes["grass"].place.is_some());
        assert_eq!(recipe.biomes["grass"].special, None);
    }

    #[test]
    fn layers_are_added_moved_and_removed() {
        let mut recipe = temperate();
        let grass = slot(&recipe, "grass");
        let old = recipe.clone();
        let count = recipe.biomes["grass"].layers.len();
        let new = add_layer(&mut recipe, grass, "Rock".to_owned()).unwrap();
        move_layer(&mut recipe, grass, new, 0);
        assert_eq!(recipe.biomes["grass"].layers[0].name, "Rock");
        move_layer(&mut recipe, grass, 0, 99);
        assert_eq!(recipe.biomes["grass"].layers[0].name, "Rock");
        remove_layer(&mut recipe, grass, 0).unwrap();
        assert_eq!(recipe, old);
        assert!(remove_layer(&mut recipe, grass, 9).is_none());
        let added = (0..9).filter_map(|_| add_layer(&mut recipe, grass, String::new()));
        assert_eq!(added.count(), LAYERS - count);
    }

    #[test]
    fn strokes_go_with_the_biome_they_paint() {
        let mut recipe = temperate();
        let stroke = |biome: &str| -> cosmos_planet::Stroke {
            let text = format!(
                r#"{{"id":"{biome}","kind":"biome","biome":"{biome}","radius_m":9.0,"path":[]}}"#
            );
            serde_json::from_str(&text).unwrap()
        };
        recipe.strokes = vec![stroke("grass"), stroke("beach")];
        let grass = slot(&recipe, "grass");
        remove(&mut recipe, grass);
        assert_eq!(recipe.strokes, vec![stroke("beach")]);
    }
}
