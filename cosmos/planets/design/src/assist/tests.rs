use super::*;
use crate::starts::Start;
use crate::weather::{Around, conditions};
use cosmos_planet::Biome;
use cosmos_weather::{Ground as Type, Kind};

fn temperate() -> Recipe {
    Start::Temperate.recipe(0)
}

fn preset(name: &str) -> Option<Biome> {
    let mut all = crate::presets::built_in().iter();
    all.find(|preset| preset.name == name)
        .map(|preset| (**preset).clone())
}

fn run(recipe: &mut Recipe, wanted: Value) -> Result<Value, String> {
    let mut count = recipe.biomes.len();
    let mut new_id = || {
        count += 1;
        format!("new{count}")
    };
    steps(recipe, &wanted, &preset, &mut new_id)
}

fn asked(value: Value) -> Map<String, Value> {
    value.as_object().cloned().unwrap_or_default()
}

#[test]
fn everything_that_is_told_can_be_written_back() {
    let mut recipe = temperate();
    let mut all = vec![json!({ "set": describe(&recipe)["values"] })];
    for (id, biome) in edits::known(&recipe) {
        let told = describe_biome(&recipe, biome.slot);
        all.push(json!({ "set": told["values"], "biome": id }));
        for (layer, told) in told["layers"].as_array().unwrap().iter().enumerate() {
            all.push(json!({ "set": told["values"], "biome": id, "layer": layer }));
        }
    }
    let before = recipe.clone();
    run(&mut recipe, all.into()).expect("its own values fit");
    // And nothing is rounded by it.
    assert_eq!(recipe, before);
}

#[test]
fn steps_see_what_the_ones_before_them_did() {
    let mut recipe = temperate();
    let known = recipe.biomes.len();
    let name = crate::presets::built_in()[0].name.clone();
    let done = run(
        &mut recipe,
        json!([
            { "add_biome": name, "name": "Glass" },
            { "set": { "map_color": "#102030" }, "biome": "glass" },
            { "add_layer": "Glass", "name": "Cliff" },
            { "lock": ["map_color"], "biome": "Glass" },
            { "copy_biome": "Glass", "name": "Mirror" },
            { "set": { "planet_name": "Nim" } },
        ]),
    )
    .expect("they fit");
    assert_eq!(recipe.biomes.len(), known + 2);
    assert_eq!(done["steps"][0]["biome"]["values"]["map_color"], "#102030");
    assert_eq!(done["steps"][0]["biome"]["locked"], json!(["map_color"]));
    assert_eq!(done["planet"]["planet_name"], "Nim");
    let mirror = find(&recipe, "Mirror").expect("it is there");
    let mirror = edits::biome(&recipe, mirror).unwrap().1;
    assert_eq!(
        mirror.layers.last().map(|layer| layer.name.as_str()),
        Some("Cliff")
    );
    run(
        &mut recipe,
        json!([{ "remove_biome": "Mirror" }, { "remove_biome": "Glass" }]),
    )
    .unwrap();
    assert_eq!(recipe.biomes.len(), known);
}

#[test]
fn one_wrong_step_undoes_all_and_is_named() {
    let mut recipe = temperate();
    let before = recipe.clone();
    for wrong in [
        json!({ "set": { "equator": 1.0e9 } }),
        json!({ "set": { "equator": "warm" } }),
        json!({ "set": { "equator": null } }),
        json!({ "set": { "no_such": 1 } }),
        json!({ "set": { "land_style": "odd" } }),
        json!({ "set": {}, "biome": "Nowhere" }),
        json!({ "set": {}, "layer": 0 }),
        json!({ "set": {}, "lock": [] }),
        json!({ "set": {}, "bioem": "Grass" }),
        json!({ "add_biome": "No such preset" }),
        json!({ "lock": ["planet_name"] }),
        json!({ "remove_layer": "Grass" }),
        json!([]),
    ] {
        let list = json!([{ "set": { "planet_name": "Nim" } }, wrong]);
        let why = run(&mut recipe, list).expect_err("it is wrong");
        assert!(why.starts_with("Step 2"), "{why}");
        assert_eq!(recipe, before, "{why}");
    }
    let why = run(&mut recipe, json!([{ "set": { "equator": 1.0e9 } }])).unwrap_err();
    assert!(why.contains("\"equator\" must be from"), "{why}");
    // The last biome stays.
    let names: Vec<Value> = edits::known(&recipe)
        .map(|(id, _)| json!({ "remove_biome": id }))
        .collect();
    let why = run(&mut recipe, names.into()).unwrap_err();
    assert!(why.contains("last biome"), "{why}");
    assert_eq!(recipe, before);
}

#[test]
fn both_ends_of_a_range_can_move_at_once() {
    let mut recipe = temperate();
    let (id, _) = edits::known(&recipe).next().unwrap();
    let id = id.clone();
    let to = |from: f64, to: f64| {
        json!([{ "biome": id, "set": {
            "biome_kind": "rules", "altitude": true, "altitude_from": from, "altitude_to": to,
        } }])
    };
    for [low, high] in [[100.0, 200.0], [900.0, 1500.0], [-300.0, -200.0]] {
        run(&mut recipe, to(low, high)).expect("they fit together");
        let told = describe_biome(&recipe, find(&recipe, &id).unwrap());
        assert_eq!(told["values"]["altitude_from"], low, "{told}");
        assert_eq!(told["values"]["altitude_to"], high, "{told}");
    }
    let before = recipe.clone();
    assert!(run(&mut recipe, to(500.0, 400.0)).is_err());
    assert_eq!(recipe, before);
}

#[test]
fn places_are_counted_as_on_the_ground_of_a_system() {
    // As `cosmos_system::ground::up`: east of longitude 0 is towards -Z.
    assert!(up(0.0, 0.0).distance(DVec3::X) < 1e-12);
    assert!(up(0.0, 90.0).distance(DVec3::NEG_Z) < 1e-12);
    assert!(up(90.0, 0.0).distance(DVec3::Y) < 1e-12);
    let recipe = temperate();
    let ground = Ground::new(&recipe, recipe.design_radius_m, None);
    let told = places(&recipe, &ground, &json!([[0.0, 10.0], [89.0, 10.0]])).unwrap();
    let warmth = |at: usize| told[at]["temperature_c"].as_f64().unwrap();
    assert!(warmth(0) > warmth(1) && told[0]["biome"].is_string());
    for wrong in [
        json!([]),
        json!([[91.0, 0.0]]),
        json!("here"),
        json!([[1.0]]),
    ] {
        assert!(places(&recipe, &ground, &wrong).is_err());
    }
}

#[test]
fn a_problem_is_put_right_by_its_key() {
    let mut recipe = temperate();
    recipe.land.relief_m = recipe.design_radius_m;
    let always = || true;
    let found = look(&recipe, &|_| true, &always).unwrap();
    let relief = found
        .iter()
        .find(|one| one.problem.key() == "high_relief")
        .unwrap();
    let told = problem(&recipe, relief);
    assert!(told["can_be_fixed"] == true && told["numbers"]["most_m"].is_number());
    assert!(fix(&mut recipe, &found, "no_such", None).is_err());
    fix(&mut recipe, &found, "high_relief", None).unwrap();
    let left = look(&recipe, &|_| true, &always).unwrap();
    assert!(left.iter().all(|one| one.problem.key() != "high_relief"));
}

#[test]
fn weather_says_why_not_and_refuses_what_cannot_be() {
    let mut recipe = temperate();
    let ground = Ground::new(&recipe, recipe.design_radius_m, None);
    let at = conditions(&recipe, &ground, 6.0e6, &Around::usual(Type::Earthlike));
    let told = weather(&recipe, &at);
    let all = told["weather"].as_array().unwrap().clone();
    assert_eq!(all.len(), Kind::ALL.len());
    for one in &all {
        let says_why = one["missing"].as_array().is_some_and(|why| !why.is_empty());
        assert!(one["happens"] == true || says_why, "{one}");
    }

    let before = recipe.clone();
    let geysers = asked(json!({ "type": "geysers", "strength": 2.0 }));
    let why = set_weather(&mut recipe, &at, &geysers).unwrap_err();
    assert!(why.contains("ice over something warmer"), "{why}");
    for wrong in [
        json!({ "type": "rain" }),
        json!({ "type": "rain", "often": 40 }),
        json!({ "type": "rain", "forbidden": true, "offten": 2 }),
        json!({ "type": "rain", "forbidden": "yes" }),
        json!({ "type": "frogs", "often": 1 }),
        json!({ "often": 1 }),
    ] {
        assert!(set_weather(&mut recipe, &at, &asked(wrong)).is_err());
    }
    assert_eq!(recipe, before);

    let more = asked(json!({ "type": "rain", "often": 2.0 }));
    assert_eq!(set_weather(&mut recipe, &at, &more).unwrap()["often"], 2.0);
    let none = asked(json!({ "type": "rain", "forbidden": true }));
    assert_eq!(
        set_weather(&mut recipe, &at, &none).unwrap()["forbidden"],
        true
    );
    // What is not named stays.
    assert_eq!(recipe.weather.of(Kind::Rain).often, Some(2.0));
    let back = json!({ "type": "rain", "forbidden": null, "often": null });
    set_weather(&mut recipe, &at, &asked(back)).unwrap();
    assert_eq!(recipe, before);
}

#[test]
fn randomising_needs_a_seed_and_repeats_itself() {
    let mut recipe = temperate();
    run(&mut recipe, json!([{ "lock": ["equator"] }])).unwrap();
    let always = || true;
    let go = |value: Value| randomise(&recipe, &asked(value), &always);
    let one = go(json!({ "seed": 5, "amount": "little" })).unwrap();
    assert_eq!(one, go(json!({ "seed": 5, "amount": "little" })).unwrap());
    assert!(one != recipe && one.climate.equator_c == recipe.climate.equator_c);
    for wrong in [
        json!({}),
        json!({ "seed": -1 }),
        json!({ "seed": 1, "amount": "some" }),
        json!({ "seed": 1, "clear_painting": 1 }),
        json!({ "seed": 1, "ammount": "little" }),
    ] {
        assert!(go(wrong).is_err());
    }
}

#[test]
fn shares_begin_with_the_largest_biome() {
    let recipe = temperate();
    let ground = Ground::new(&recipe, recipe.design_radius_m, None);
    let of = Shares::of(&Flat::new(&ground, [64, 32]));
    let told = shares(&recipe, &of);
    let told = told.as_array().unwrap();
    assert_eq!(told.len(), recipe.biomes.len());
    let share = |one: &Value| {
        let slot = find(&recipe, one["biome"].as_str().unwrap()).unwrap();
        of.of_planet(slot)
    };
    assert!(told.windows(2).all(|two| share(&two[0]) >= share(&two[1])));
}

#[test]
fn a_wish_can_be_taken_back_where_it_cannot_happen_any_more() {
    let mut recipe = temperate();
    let ground = Ground::new(&recipe, recipe.design_radius_m, None);
    let warm = conditions(&recipe, &ground, 6.0e6, &Around::usual(Type::Earthlike));
    let wish = asked(json!({ "type": "rain", "often": 2, "strength": 2 }));
    set_weather(&mut recipe, &warm, &wish).unwrap();
    let cold = cosmos_weather::Conditions {
        coldest_c: -90.0,
        warmest_c: -50.0,
        ..warm
    };
    for back in [
        json!({ "type": "rain", "forbidden": false }),
        json!({ "type": "rain", "strength": null }),
        json!({ "type": "rain", "often": 0 }),
    ] {
        set_weather(&mut recipe, &cold, &asked(back)).expect("it is taken back");
    }
    assert_eq!(recipe.weather.of(Kind::Rain).strength, None);
    let more = asked(json!({ "type": "rain", "often": 1.5 }));
    assert!(set_weather(&mut recipe, &cold, &more).is_err());
}

#[test]
fn a_name_that_was_asked_for_is_the_one_it_gets() {
    let mut recipe = temperate();
    let old = edits::known(&recipe).next().unwrap().1.name.clone();
    let next = format!("{old} 2");
    // What a copy would be called by itself is no name of another one.
    let copy = json!([
        { "copy_biome": old, "name": next },
        { "set": { "map_color": "#102030" }, "biome": next },
    ]);
    run(&mut recipe, copy).expect("they fit");
    let before = recipe.clone();
    let preset = crate::presets::built_in()[0].name.clone();
    for step in [
        json!({ "add_biome": preset, "name": old.to_uppercase() }),
        json!({ "copy_biome": old, "name": old }),
    ] {
        let why = run(&mut recipe, json!([step])).expect_err("it is taken");
        assert!(why.contains(&old), "{why}");
        assert_eq!(recipe, before);
    }
}

#[test]
fn the_last_layer_stays() {
    let mut recipe = temperate();
    let (id, biome) = edits::known(&recipe).next().unwrap();
    let (id, layers) = (id.clone(), biome.layers.len());
    let away = json!({ "remove_layer": id, "layer": 0 });
    for _ in 1..layers {
        run(&mut recipe, json!([away])).expect("one is left");
    }
    let why = run(&mut recipe, json!([away])).expect_err("nothing would be left");
    assert!(why.contains("last layer"), "{why}");
    assert_eq!(recipe.biomes[&id].layers.len(), 1);
}

#[test]
fn many_steps_give_a_short_answer_that_names_every_one() {
    let mut recipe = temperate();
    let ids: Vec<String> = edits::known(&recipe).map(|(id, _)| id.clone()).collect();
    let list: Vec<Value> = (0..MOST_STEPS)
        .map(|k| json!({ "set": { "map_color": "#102030" }, "biome": ids[k % ids.len()] }))
        .collect();
    let done = run(&mut recipe, list.into()).expect("they fit");
    assert!(
        done.to_string().len() < MOST_BYTES,
        "{}",
        done.to_string().len()
    );
    let steps = done["steps"].as_array().unwrap();
    assert_eq!(steps.len(), MOST_STEPS);
    assert_eq!(steps[0]["biome"]["id"], json!(ids[0]));
    assert_eq!(
        steps[MOST_STEPS - 1]["id"],
        json!(ids[(MOST_STEPS - 1) % ids.len()])
    );
}
