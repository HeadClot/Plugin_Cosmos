use std::collections::BTreeSet;

use cosmos_planet::{Biome, Stroke, to_text};
use rayon::prelude::*;

use super::*;
use crate::fields::{FIELDS, Field, Value, Whose};
use crate::locks::{self, can_lock, is_locked, set};
use crate::starts::Start;

fn settings(amount: Amount, seed: u64) -> Settings {
    Settings {
        amount,
        seed,
        clear_painting: false,
    }
}

fn made(recipe: &Recipe, amount: Amount, seed: u64) -> Recipe {
    randomise(recipe, &settings(amount, seed), &|| true).expect("it was wanted")
}

fn temperate() -> Recipe {
    Start::Temperate.recipe(0)
}

/// Every value that can be locked, and whose it is by its id.
fn values(recipe: &Recipe) -> Vec<(String, &'static Field, Value)> {
    let planet = [(String::new(), Whose::Planet)];
    let biomes = edits::known(recipe).map(|(id, biome)| (id.clone(), Whose::Biome(biome.slot)));
    let all = planet.into_iter().chain(biomes);
    all.flat_map(|(id, whose)| {
        let fields = FIELDS.iter().filter(|field| can_lock(field));
        let read =
            move |field: &'static Field| Some((id.clone(), field, field.read(recipe, whose)?));
        fields.filter_map(read).collect::<Vec<_>>()
    })
    .collect()
}

fn whose(recipe: &Recipe, id: &str) -> Whose {
    let biome = recipe.biomes.get(id);
    biome.map_or(Whose::Planet, |biome| Whose::Biome(biome.slot))
}

fn painted(biome: &str) -> Stroke {
    let text = format!(
        r#"{{ "id": "s1", "kind": "biome", "biome": "{biome}", "radius_m": 200000.0,
             "path": [[1073741824, 0, 0]] }}"#
    );
    serde_json::from_str(&text).expect("a stroke")
}

#[test]
fn the_same_seed_and_locks_give_the_same_file_twice() {
    let mut recipe = temperate();
    set(&mut recipe, Whose::Planet, &["sea_level", "equator"], true);
    set(&mut recipe, Whose::Biome(3), &[locks::BIOME], true);
    for amount in Amount::ALL {
        let text = |seed| to_text(&made(&recipe, amount, seed)).expect("writes");
        assert_eq!(text(5), text(5), "{amount:?}");
        assert_ne!(text(5), text(6), "{amount:?}");
    }
}

#[test]
fn what_is_not_locked_does_not_count_for_a_whole_new_planet() {
    let named = |start: Start| Recipe {
        id: "mine".to_owned(),
        name: "Home".to_owned(),
        design_radius_m: 900_000.0,
        ..start.recipe(0)
    };
    let new = made(&named(Start::Ocean), Amount::Everything, 11);
    assert_eq!(new, made(&named(Start::BarrenMoon), Amount::Everything, 11));
    assert_eq!((&*new.id, &*new.name), ("mine", "Home"));
    assert_eq!(new, made(&new, Amount::Everything, 11), "once more");
}

/// Locks one after the other, so that no lock can lean on another.
#[test]
fn every_lock_holds_by_itself() {
    let recipes = [temperate(), Start::Volcanic.recipe(0)];
    for recipe in recipes {
        let all = values(&recipe);
        // `vary` and `fresh` are what a lock has to hold against. Judging them
        // changes nothing.
        all.par_iter().for_each(|(id, field, value)| {
            let whose = whose(&recipe, id);
            let mut locked = recipe.clone();
            set(&mut locked, whose, &[field.key], true);
            let chance = Chance::new(3);
            for new in [
                vary::vary(&locked, &chance, 1.0, true),
                fresh::fresh(&locked, &chance).recipe,
            ] {
                let now = field.read(&new, whose);
                assert_eq!(now.as_ref(), Some(value), "{id} {}", field.key);
            }
        });
    }
}

/// Two locks can lean on each other: a height, and the shape that has one.
#[test]
fn every_two_locks_of_a_biome_hold_together() {
    for (start, id) in [
        (Start::Temperate, "grass"),
        (Start::Temperate, "beach"),
        (Start::Ice, "open"),
        (Start::Ocean, "shelf"),
    ] {
        let recipe = start.recipe(0);
        let all: Vec<_> = values(&recipe)
            .into_iter()
            .filter(|it| it.0 == id)
            .collect();
        let whose = whose(&recipe, id);
        for (i, (_, a, _)) in all.iter().enumerate() {
            all[i + 1..].par_iter().for_each(|(_, b, _)| {
                let mut locked = recipe.clone();
                set(&mut locked, whose, &[a.key, b.key], true);
                for seed in 0..3 {
                    let chance = Chance::new(seed);
                    let new = fresh::fresh(&locked, &chance).recipe;
                    for new in [new, vary::vary(&locked, &chance, 1.0, true)] {
                        for field in [a, b] {
                            let [was, now] = [&recipe, &new].map(|it| field.read(it, whose));
                            assert_eq!(was, now, "{id}: {} and {}", a.key, b.key);
                        }
                        let rules = new.biomes[id].special.as_ref();
                        for range in rules.iter().flat_map(|it| [it.altitude_m, it.latitude_deg]) {
                            let sound = range.is_none_or(|[from, to]| from < to);
                            assert!(sound, "{id}: {} and {}: {range:?}", a.key, b.key);
                        }
                    }
                }
            });
        }
    }
}

#[test]
fn special_biomes_that_stay_keep_their_order() {
    let mut recipe = Start::Ocean.recipe(0);
    let deep = whose(&recipe, "deep");
    let reef = whose(&recipe, "reef");
    set(&mut recipe, deep, &[locks::BIOME], true);
    let rules = locks::section(&recipe, reef, crate::fields::Group::Rules);
    set(&mut recipe, reef, &rules, true);
    for seed in 0..12 {
        let new = fresh::fresh(&recipe, &Chance::new(seed)).recipe;
        let order = edits::specials(&new);
        let at = |whose: Whose| order.iter().position(|slot| Some(*slot) == whose.slot());
        assert!(at(reef) < at(deep), "{seed}");
        // Nothing is hidden for good below the deep sea.
        let lower = order[at(deep).unwrap() + 1..].iter();
        for slot in lower {
            let rules = edits::biome(&new, *slot)
                .unwrap()
                .1
                .special
                .as_ref()
                .unwrap();
            let heights = rules.altitude_m.unwrap_or([0.0, 1.0]);
            assert!(
                heights[1] > 0.0 || heights[0] < -50_000.0,
                "{seed}: {heights:?}"
            );
        }
    }
}

#[test]
fn a_biome_with_a_taken_slot_is_kept_when_it_is_locked_or_painted() {
    let mut recipe = temperate();
    let mut twin = recipe.biomes["grass"].clone();
    recipe.biomes.insert("zz1".to_owned(), twin.clone());
    recipe.biomes.insert("zz2".to_owned(), twin.clone());
    twin.locked.push(locks::BIOME.to_owned());
    recipe.biomes.insert("zz3".to_owned(), twin);
    recipe.strokes.push(painted("zz2"));
    let new = made(&recipe, Amount::Everything, 1);
    assert!(!new.biomes.contains_key("zz1"));
    assert_eq!(new.biomes["zz2"], recipe.biomes["zz2"]);
    assert_eq!(new.biomes["zz3"], recipe.biomes["zz3"]);
}

#[test]
fn a_moisture_curve_of_its_own_can_be_locked() {
    let mut recipe = temperate();
    recipe.climate.moisture = vec![[0.0, 80.0], [0.9, 30.0]];
    let climate = locks::section(&recipe, Whose::Planet, crate::fields::Group::Climate);
    set(&mut recipe, Whose::Planet, &climate, true);
    for amount in Amount::ALL {
        assert_eq!(made(&recipe, amount, 4).climate, recipe.climate);
    }
}

#[test]
fn a_locked_climate_gets_biomes_that_suit_it() {
    let mut recipe = temperate();
    (recipe.climate.equator_c, recipe.climate.pole_c) = (80.0, 40.0);
    set(&mut recipe, Whose::Planet, &["equator", "pole"], true);
    for seed in 0..40 {
        let new = fresh::fresh(&recipe, &Chance::new(seed)).recipe;
        let has = |name: &str| new.biomes.values().any(|biome| biome.name == name);
        assert!(!has("Ice cap") && !has("High peaks"), "{seed}");
    }
}

#[test]
fn a_locked_biome_stays_as_it_is() {
    let mut recipe = temperate();
    for id in ["grass", "beach"] {
        let whose = whose(&recipe, id);
        set(&mut recipe, whose, &[locks::BIOME], true);
    }
    let pine = whose(&recipe, "pine");
    set(&mut recipe, pine, &[locks::LAYERS], true);
    for amount in Amount::ALL {
        let new = made(&recipe, amount, 8);
        for id in ["grass", "beach"] {
            assert_eq!(new.biomes[id], recipe.biomes[id], "{amount:?}");
        }
        assert_eq!(new.biomes["pine"].layers, recipe.biomes["pine"].layers);
        assert_ne!(new.biomes["pine"], recipe.biomes["pine"]);
    }
}

#[test]
fn locking_a_value_leaves_the_others_as_the_seed_had_them() {
    let recipe = temperate();
    let chance = Chance::new(4);
    let free = vary::vary(&recipe, &chance, 1.0, true);
    let mut locked = recipe.clone();
    set(&mut locked, Whose::Planet, &["equator"], true);
    let mut new = vary::vary(&locked, &chance, 1.0, true);
    assert_ne!(new.climate.equator_c, free.climate.equator_c);
    new.climate.equator_c = free.climate.equator_c;
    new.locked.clear();
    assert_eq!(new, free);
}

#[test]
fn with_everything_locked_nothing_changes() {
    let mut recipe = temperate();
    let keys: Vec<_> = FIELDS.iter().map(|field| field.key).collect();
    set(&mut recipe, Whose::Planet, &keys, true);
    let slots: Vec<u8> = recipe.biomes.values().map(|biome| biome.slot).collect();
    for slot in slots {
        set(&mut recipe, Whose::Biome(slot), &[locks::BIOME], true);
    }
    for amount in [Amount::Little, Amount::Lot] {
        assert_eq!(made(&recipe, amount, 2), recipe);
    }
    let new = made(&recipe, Amount::Everything, 2);
    assert_eq!((new.land, new.climate), (recipe.land, recipe.climate));
    for (id, biome) in &recipe.biomes {
        assert_eq!(&new.biomes[id], biome);
    }
}

#[test]
fn painting_stays_until_it_is_to_go() {
    let mut recipe = temperate();
    recipe.strokes.push(painted("leaf"));
    for amount in Amount::ALL {
        let new = made(&recipe, amount, 9);
        assert_eq!(new.strokes, recipe.strokes, "{amount:?}");
        assert_eq!(new.biomes["leaf"].slot, recipe.biomes["leaf"].slot);
        let clear = Settings {
            clear_painting: true,
            ..settings(amount, 9)
        };
        let new = randomise(&recipe, &clear, &|| true).unwrap();
        assert!(new.strokes.is_empty());
    }
}

#[test]
fn a_little_is_less_than_a_lot() {
    let recipe = temperate();
    let far = |new: &Recipe| {
        let (a, b) = (&recipe.climate, &new.climate);
        (a.equator_c - b.equator_c).abs() + (a.pole_c - b.pole_c).abs()
    };
    let sum = |amount| -> f64 {
        let seeds = (0..8).into_par_iter();
        seeds.map(|seed| far(&made(&recipe, amount, seed))).sum()
    };
    assert!(sum(Amount::Little) * 2.0 < sum(Amount::Lot));
    let little = made(&recipe, Amount::Little, 1);
    assert_eq!(little.seed, recipe.seed, "the land stays where it is");
    assert_ne!(made(&recipe, Amount::Lot, 1).seed, recipe.seed);
}

/// The words for a planet in the plan: three biomes with 3% of the land each,
/// and neither errors nor warnings.
#[test]
fn nearly_every_new_planet_is_a_good_one() {
    let recipe = Recipe {
        design_radius_m: 1_000_000.0,
        ..cosmos_planet::Recipe::bare()
    };
    let faults: Vec<(u64, usize, Recipe)> = (0..40)
        .into_par_iter()
        .map(|seed| {
            let new = made(&recipe, Amount::Everything, seed);
            (seed, judge(&new, &|| true).unwrap().0, new)
        })
        .collect();
    for (seed, faults, new) in &faults {
        let biomes: Vec<_> = new.biomes.values().map(|it| &*it.name).collect();
        println!("{seed}: {faults} {biomes:?}");
        assert!(*faults < 10, "{seed}: an error or a warning");
        let slots: BTreeSet<u8> = new.biomes.values().map(|biome| biome.slot).collect();
        assert_eq!(slots.len(), new.biomes.len());
        assert!(new.seed < SEEDS);
        let text = to_text(new).unwrap();
        let read = cosmos_planet::from_text(&text).unwrap();
        assert_eq!((&read.recipe, read.notes.len()), (new, 0));
    }
    let good = faults.iter().filter(|(_, faults, _)| *faults == 0).count();
    assert!(good >= 34, "{good} of 40");
    let looks: BTreeSet<_> = faults
        .iter()
        .map(|(_, _, new)| {
            new.biomes
                .values()
                .map(|it| it.name.clone())
                .collect::<Vec<_>>()
        })
        .collect();
    assert!(looks.len() > 30, "{} that differ", looks.len());
}

#[test]
fn a_start_varied_a_lot_has_no_new_problems() {
    let starts = [
        Start::Temperate,
        Start::Desert,
        Start::Ice,
        Start::Ocean,
        Start::Volcanic,
        Start::BarrenMoon,
    ];
    let mut worse = 0;
    for start in starts {
        let recipe = start.recipe(0);
        let before = judge(&recipe, &|| true).unwrap().0;
        for seed in 0..4 {
            let after = judge(&made(&recipe, Amount::Lot, seed), &|| true)
                .unwrap()
                .0;
            assert!(after < before + 10, "{start:?} {seed}: a new warning");
            worse += usize::from(after > before);
        }
    }
    assert!(worse <= 3, "{worse} of 24");
}

#[test]
fn it_stops_when_it_is_not_wanted_and_takes_odd_planets() {
    let recipe = temperate();
    assert!(randomise(&recipe, &settings(Amount::Lot, 1), &|| false).is_none());
    let mut odd = Recipe::bare();
    odd.climate.moisture.clear();
    odd.land.relief_m = 0.0;
    odd.biomes.insert("twin".to_owned(), Biome::default());
    set(&mut odd, Whose::Planet, &["wet_pole", "relief"], true);
    for amount in Amount::ALL {
        let new = made(&odd, amount, 1);
        assert!(!new.biomes.is_empty(), "{amount:?}");
        assert!(is_locked(&new, Whose::Planet, "relief"));
        to_text(&new).expect("only numbers");
    }
}

#[test]
#[ignore = "it measures"]
fn how_long_it_takes() {
    let recipe = temperate();
    for amount in Amount::ALL {
        let mut times: Vec<_> = (0..12)
            .map(|seed| {
                let start = std::time::Instant::now();
                made(&recipe, amount, seed);
                start.elapsed().as_millis()
            })
            .collect();
        times.sort();
        println!("{amount:?}: {times:?} ms");
    }
}
