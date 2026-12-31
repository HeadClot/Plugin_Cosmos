use super::*;
use crate::checks;
use crate::presets;
use std::collections::BTreeSet;

fn halcyon() -> System {
    let text = include_str!("../../../samples/halcyon.starsystem");
    cosmos_system::from_text(text).expect("a sample").system
}

fn preset(name: &str) -> Option<Preset> {
    presets::named(name).cloned()
}

fn run(system: &mut System, wanted: Value) -> Result<Value, String> {
    steps(system, &wanted, &preset, 0.0, &mut Random::new(3))
}

#[test]
fn steps_see_what_the_ones_before_them_did() {
    let mut system = halcyon();
    let done = run(
        &mut system,
        json!([
            { "add": "Icy moon", "around": "Veyra", "values": { "name": "Nim" } },
            { "change": "Nim", "values": { "planet": "assets/planets/Nim.planet" } },
            { "system": { "size_scale": 0.5 } },
        ]),
    )
    .expect("they fit");
    // The first step tells of the body as it is after the last one.
    let nim = &done["steps"][0];
    assert_eq!(nim["did"], "added");
    assert_eq!(nim["body"]["values"]["planet"], "assets/planets/Nim.planet");
    let id = find(&system, "Nim").expect("it is there");
    let parent = system.body(&id).and_then(|body| body.parent.clone());
    assert_eq!(parent, find(&system, "Veyra").ok());
    assert_eq!(system.size_scale, 0.5);
}

#[test]
fn one_wrong_step_undoes_all_and_is_named() {
    let mut system = halcyon();
    let before = system.clone();
    for wrong in [
        json!({ "change": "Nobody", "values": {} }),
        json!({ "change": "Veyra", "values": { "radius": "blue" } }),
        json!({ "change": "Veyra", "valeus": {} }),
        json!({ "change": "Veyra", "delete": "Veyra" }),
        json!({ "add": "No such preset" }),
        json!({ "delete": "Veyra", "keep_children": "yes" }),
        json!({}),
        json!("delete everything"),
    ] {
        let list = json!([{ "add": "Icy moon", "around": "Veyra" }, wrong]);
        let why = run(&mut system, list).expect_err("it is wrong");
        assert!(why.starts_with("Step 2"), "{why}");
        assert_eq!(system, before, "{why}");
    }
    assert!(run(&mut system, json!([])).is_err());
    assert!(run(&mut system, json!({ "add": "Icy moon" })).is_err());
}

#[test]
fn a_body_that_a_later_step_deletes_is_told_as_gone() {
    let mut system = halcyon();
    let before = system.bodies.len();
    let made = json!([
        { "add": "Icy moon", "around": "Veyra", "values": { "name": "Nim" } },
        { "delete": "Nim" },
    ]);
    let done = run(&mut system, made).expect("they fit");
    assert_eq!(done["steps"][0]["body"], Value::Null);
    assert_eq!(done["steps"][1]["deleted"][0]["name"], "Nim");
    assert_eq!(system.bodies.len(), before);
}

#[test]
fn a_typo_is_answered_with_the_name_that_was_meant() {
    let system = halcyon();
    let why = find(&system, "Vyera").expect_err("there is none");
    assert!(why.contains("\"Veyra\""), "{why}");
    let why = find(&system, "Something else").expect_err("there is none");
    assert!(!why.contains("mean"), "{why}");
}

#[test]
fn generating_is_the_same_for_a_seed_and_keeps_what_was_built() {
    let asked = |value: Value| value.as_object().cloned().unwrap_or_default();
    let mut system = System::with_one_star("Test", BodyId::new("sun"));
    let mut other = system.clone();
    let wild = asked(json!({ "seed": 7, "count": 5, "style": "wild" }));
    let made = generate(&mut system, &wild).expect("a star holds planets");
    assert_eq!(
        made["there_are"],
        json!(5 - made["no_room_for"].as_u64().unwrap())
    );
    generate(&mut other, &wild).expect("again");
    assert_eq!(system, other);

    for wrong in [
        json!({ "count": 5 }),
        json!({ "seed": 1, "count": 500 }),
        json!({ "seed": 1, "style": "odd" }),
        json!({ "seed": 1, "star": "Icy moon" }),
        json!({ "seed": 1, "arround": "Sun" }),
    ] {
        assert!(generate(&mut system, &asked(wrong)).is_err());
        assert_eq!(system, other);
    }

    // Round a planet that is made again, so that it would go along.
    let planet = made["bodies"][0]["id"].as_str().expect("a planet");
    let station = json!([
        { "add": "Orbital station", "around": planet, "values": { "name": "Home base" } },
    ]);
    run(&mut system, station).expect("a planet holds a station");
    let before = system.clone();
    let why = generate(&mut system, &asked(json!({ "seed": 8 }))).expect_err("it would go");
    assert!(why.contains("Home base"), "{why}");
    assert_eq!(system, before);
    let all = asked(json!({ "seed": 8, "replace_structures": true }));
    generate(&mut system, &all).expect("it was allowed");
    assert!(find(&system, "Home base").is_err());
}

#[test]
fn a_problem_is_put_right_by_its_key() {
    let text = include_str!("../../../samples/broken.starsystem");
    let system = cosmos_system::from_text(text).expect("a sample").system;
    let none = BTreeSet::new();
    let found = checks::check(&system, &none);
    let mut fixed = 0;
    for finding in found.iter().filter(|finding| finding.fix.is_some()) {
        let mut next = system.clone();
        let (key, body) = (finding.check.key(), finding.body.as_str());
        let shown = problem(&system, finding);
        assert!(shown["key"] == key && shown["can_be_fixed"] == true);
        match fix(&mut next, key, body, &none, &mut Random::new(1)) {
            Ok(done) => {
                assert!(done["problems_gone"].as_u64() > Some(0), "{key}: {done}");
                fixed += 1;
            }
            Err(_) => assert_eq!(next, system, "{key}"),
        }
    }
    assert!(fixed > 5, "only {fixed}");
    let mut next = system.clone();
    assert!(fix(
        &mut next,
        "no_such",
        found[0].body.as_str(),
        &none,
        &mut Random::new(1)
    )
    .is_err());
    assert!(new_problems(&found, &found).is_empty());
}

#[test]
fn places_and_seasons_are_told_for_a_time() {
    let system = halcyon();
    let now = places(&system, &["Veyra"], None, 0.0).expect("it is there");
    let later = places(&system, &["Veyra"], None, 40.0).expect("it is there");
    assert_ne!(now[0]["position_km"], later[0]["position_km"]);
    let own = places(&system, &["Veyra"], Some("Veyra"), 40.0).expect("it is there");
    assert_eq!(own[0]["distance_km"], 0.0);
    let all = places(&system, &[], None, 0.0).expect("all");
    assert_eq!(all.len(), system.bodies.len());
    assert!(places(&system, &["Veyra"], None, f64::NAN).is_err());

    let told = season(&system, "Veyra", Some(12.0), 0.0).expect("a sun");
    assert_eq!(told["mean_c"], 12.0);
    assert!(told["year_days"].as_f64() > Some(0.0), "{told}");
    assert!(season(&system, "Veyra", None, f64::INFINITY).is_err());
}

#[test]
fn a_long_list_comes_in_parts_that_leave_nothing_out() {
    let all: Vec<Value> = (0..5000).map(|k| json!({ "number": k })).collect();
    let mut got = Vec::new();
    let mut from = Some(0);
    while let Some(at) = from {
        let (shown, next) = part(all.clone(), at);
        assert!(json!(shown).to_string().len() < MOST_BYTES * 2);
        got.extend(shown);
        from = next;
    }
    assert_eq!(got, all);
    let long = vec![json!("x".repeat(MOST_BYTES * 2)); 2];
    assert_eq!(part(long, 0).1, Some(1));
    assert_eq!(part(all, 9999), (Vec::new(), None));
}

#[test]
fn many_steps_give_a_short_answer_that_names_every_one() {
    let mut system = halcyon();
    let again: Vec<Value> = (0..MOST_STEPS)
        .map(|k| json!({ "change": "Veyra", "values": { "notes": format!("Try {k}") } }))
        .collect();
    let done = run(&mut system, again.into()).expect("they fit");
    // Whole once, as it is at the end, and then by its id.
    assert_eq!(done["steps"][0]["body"]["name"], "Veyra");
    assert_eq!(done["steps"][0]["body"]["values"]["notes"], "Try 199");
    assert_eq!(done["steps"][1]["id"], done["steps"][0]["body"]["id"]);
    assert!(done.to_string().len() < MOST_BYTES);

    let many: Vec<Value> = (0..MOST_STEPS)
        .map(|_| json!({ "add": "Icy moon", "around": "Veyra" }))
        .collect();
    run(&mut system, many.clone().into()).expect("they fit");
    let done = run(&mut system, many.into()).expect("they fit");
    assert!(
        done.to_string().len() < MOST_BYTES,
        "{}",
        done.to_string().len()
    );
    let steps = done["steps"].as_array().expect("a list");
    assert_eq!(steps.len(), MOST_STEPS);
    assert!(steps[MOST_STEPS - 1]["id"].is_string() && done["shortened"].is_string());
    let gone = run(&mut system, json!([{ "delete": "Veyra" }])).expect("it goes");
    assert!(gone.to_string().len() < MOST_BYTES);
    let count = gone["steps"][0]["deleted_count"].as_u64();
    assert!(count > Some(2 * MOST_STEPS as u64), "{gone}");
}
