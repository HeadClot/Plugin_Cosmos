use std::collections::BTreeSet;

use super::*;
use crate::starts::Start;

/// Everything of a planet that has values.
fn all(recipe: &Recipe) -> Vec<Whose> {
    let mut all = vec![Whose::Planet];
    for biome in recipe.biomes.values() {
        all.push(Whose::Biome(biome.slot));
        let layers = 0..biome.layers.len() as u8;
        all.extend(layers.map(|layer| Whose::Layer(biome.slot, layer)));
    }
    all
}

type Shown = Vec<(&'static str, Whose, Value)>;

fn shown(recipe: &Recipe) -> Shown {
    let of = |whose| rows(recipe, whose).map(move |row| (row.field.key, whose, row.value));
    all(recipe).into_iter().flat_map(of).collect()
}

/// Calls `with` for every value of every starting planet.
fn each(mut with: impl FnMut(&Recipe, &'static Field, Whose, Value)) {
    for start in Start::ALL {
        let recipe = start.recipe(1);
        for whose in all(&recipe) {
            for Row { field, value } in rows(&recipe, whose) {
                with(&recipe, field, whose, value);
            }
        }
    }
}

/// Some other values that a field takes.
fn others(recipe: &Recipe, field: &Field, whose: Whose, now: &Value) -> Vec<Value> {
    let all = match field.control {
        Control::Number(number) => {
            let [least, most] = field.limits(recipe, whose).expect("a number");
            let half = (least + most) / 2.0;
            let half: f64 = plain(half, number.decimals).parse().expect("a number");
            vec![
                Value::Number(least),
                Value::Number(half),
                Value::Number(most),
            ]
        }
        Control::Whole => vec![Value::Whole(0), Value::Whole(u64::MAX)],
        Control::Choice(choices) => {
            let all = choices.iter();
            all.map(|choice| Value::Text((*choice).to_owned()))
                .collect()
        }
        Control::Color => vec![Value::Color(Color([1, 2, 3]))],
        Control::Text(_) | Control::Asset => vec![Value::Text("Some words".to_owned())],
        Control::Flag => vec![Value::Flag(false), Value::Flag(true)],
    };
    let text = field.text(now);
    all.into_iter()
        .filter(|value| field.text(value) != text)
        .collect()
}

fn is_near(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(a), Value::Number(b)) => (a - b).abs() <= 1e-6 * a.abs().max(1.0),
        _ => a == b,
    }
}

fn temperate() -> Recipe {
    Start::Temperate.recipe(0)
}

fn field(key: &str) -> &'static Field {
    Field::by_key(key).expect("a row")
}

fn set(recipe: &mut Recipe, key: &str, whose: Whose, value: f64) -> Result<Wrote, Problem> {
    write(recipe, field(key), whose, &Value::Number(value))
}

#[test]
fn every_key_is_used_once_and_every_row_has_a_value_somewhere() {
    let keys: BTreeSet<_> = FIELDS.iter().map(|field| field.key).collect();
    assert_eq!(keys.len(), FIELDS.len());
    let mut seen = BTreeSet::new();
    each(|_, field, _, _| {
        seen.insert(field.key);
    });
    assert_eq!(seen, keys);
}

#[test]
fn every_starting_planet_is_within_the_ranges() {
    each(|recipe, field, whose, value| {
        if let (Value::Number(value), Some([least, most])) = (value, field.limits(recipe, whose)) {
            assert!((least..=most).contains(&value), "{} {value}", field.key);
        }
    });
}

#[test]
fn every_value_reads_back_as_it_was_written() {
    each(|recipe, field, whose, now| {
        for value in others(recipe, field, whose, &now) {
            let mut changed = recipe.clone();
            let wrote = write(&mut changed, field, whose, &value);
            assert_eq!(wrote, Ok(Wrote::Done), "{} {value:?}", field.key);
            let read = field.read(&changed, whose).expect("still there");
            assert!(is_near(&read, &value), "{} {value:?} {read:?}", field.key);
        }
    });
}

#[test]
fn changing_a_value_changes_no_other() {
    // These bring other values with them, or take them away.
    let brings = |field: &Field| {
        field.control == Control::Flag || matches!(field.key, "biome_kind" | "shape")
    };
    each(|recipe, field, whose, now| {
        let before = shown(recipe);
        for value in others(recipe, field, whose, &now) {
            let mut changed = recipe.clone();
            write(&mut changed, field, whose, &value).expect("is taken");
            let after = shown(&changed);
            if !brings(field) {
                assert_eq!(before.len(), after.len(), "{}", field.key);
            }
            for (key, of, value) in &before {
                // One special biome takes the place of another.
                if (*key, *of) == (field.key, whose) || *key == "position" {
                    continue;
                }
                let new = after.iter().find(|new| (new.0, new.1) == (*key, *of));
                match new {
                    Some(new) => assert!(is_near(&new.2, value), "{} {key}", field.key),
                    None => assert!(brings(field) && *of == whose, "{} {key}", field.key),
                }
            }
            // Written back, the file is as it was.
            if !brings(field) && field.key != "position" && !field.key.starts_with("wet_") {
                write(&mut changed, field, whose, &now).expect("is taken");
                assert_eq!(changed, *recipe, "{}", field.key);
            }
        }
    });
}

#[test]
fn writing_what_is_there_changes_nothing() {
    each(|recipe, field, whose, now| {
        let mut same = recipe.clone();
        assert_eq!(write(&mut same, field, whose, &now), Ok(Wrote::Same));
        // Also as it is shown, which may have fewer digits.
        if let Ok(typed) = read_text(field, &field.text(&now)) {
            assert_eq!(write(&mut same, field, whose, &typed), Ok(Wrote::Same));
        }
        assert_eq!(same, *recipe, "{}", field.key);
    });
    // Even what is too much or has more digits than are shown.
    let mut recipe = temperate();
    (recipe.blend, recipe.gravity_m_s2) = (55.0, 9.80665);
    let old = recipe.clone();
    let shown = [("blend", 55.0), ("gravity", 9.81)];
    for (key, value) in shown {
        let wrote = set(&mut recipe, key, Whose::Planet, value);
        assert_eq!(wrote, Ok(Wrote::Same));
    }
    assert_eq!(recipe, old);
}

#[test]
fn nonsense_is_refused_and_too_much_is_stopped() {
    let mut recipe = temperate();
    let old = recipe.clone();
    for text in ["", "warm", "NaN", "inf", "1,5"] {
        let read = read_text(field("equator"), text);
        assert_eq!(read, Err(Problem::NotANumber), "{text}");
    }
    let wrote = set(&mut recipe, "equator", Whose::Planet, f64::NAN);
    assert_eq!(wrote, Err(Problem::NotANumber));
    assert_eq!(read_text(field("seed"), "-3"), Err(Problem::NotWhole));
    assert_eq!(read_text(field("biome_name"), "  "), Err(Problem::Empty));
    let grass = Whose::Biome(recipe.biomes["grass"].slot);
    let reef = Value::Text("reef".to_owned());
    assert_eq!(
        write(&mut recipe, field("shape"), grass, &reef),
        Err(Problem::NoChoice)
    );
    assert_eq!(
        write(&mut recipe, field("shape"), grass, &Value::Flag(true)),
        Err(Problem::NoChoice)
    );
    let gone = set(&mut recipe, "temperature", Whose::Biome(31), 4.0);
    assert_eq!(gone, Err(Problem::Gone));
    assert_eq!(recipe, old);

    let wrote = set(&mut recipe, "sea_influence", Whose::Planet, 250.0);
    assert_eq!(wrote, Ok(Wrote::Stopped([0.0, 100.0])));
    assert_eq!(recipe.climate.sea_influence, 1.0);
}

#[test]
fn a_range_is_never_turned_round() {
    let mut recipe = temperate();
    let beach = Whose::Biome(recipe.biomes["beach"].slot);
    let wrote = set(&mut recipe, "altitude_from", beach, 50.0);
    assert!(matches!(wrote, Ok(Wrote::Stopped([_, most])) if most == 8.0));
    set(&mut recipe, "altitude_from", beach, -5.0).unwrap();
    set(&mut recipe, "altitude_to", beach, -90.0).unwrap();
    let range = recipe.biomes["beach"].special.as_ref().unwrap().altitude_m;
    assert_eq!(range, Some([-5.0, -5.0]));
    // One that a file has the wrong way round can be put right.
    let special = recipe.biomes.get_mut("beach").unwrap().special.as_mut();
    special.unwrap().altitude_m = Some([90.0, 10.0]);
    set(&mut recipe, "altitude_to", beach, 200.0).unwrap();
    let range = recipe.biomes["beach"].special.as_ref().unwrap().altitude_m;
    assert_eq!(range, Some([90.0, 200.0]));
}

#[test]
fn a_unit_may_be_typed_and_files_stay_tidy() {
    let read = |key: &str, text: &str| read_text(field(key), text);
    assert_eq!(read("equator", " -4.5 °C "), Ok(Value::Number(-4.5)));
    assert_eq!(read("equator", "\u{2212}4"), Ok(Value::Number(-4.0)));
    assert_eq!(read("blend", "0.5"), Ok(Value::Number(0.5)));
    // Another unit is not taken for this one.
    assert_eq!(read("sea_level", "2 km"), Err(Problem::NotANumber));
    let path = Value::Text("materials/sand.material".to_owned());
    assert_eq!(read("material", r"materials\sand.material"), Ok(path));
    let mut recipe = temperate();
    set(&mut recipe, "roughness", Whose::Planet, 7.0).unwrap();
    set(&mut recipe, "design_radius", Whose::Planet, 1234.567).unwrap();
    assert_eq!(recipe.climate.roughness, 0.07);
    assert_eq!(recipe.design_radius_m, 1_234_567.0);
}

#[test]
fn a_drag_goes_there_and_back() {
    let sea = field("shape_size");
    let there = pull(sea, 900.0, 40.0);
    assert!(there > 900.0);
    assert_eq!(pull(sea, 900.0, 0.0), 900.0);
    assert!(pull(sea, 90_000.0, 1.0) - 90_000.0 > pull(sea, 900.0, 1.0) - 900.0);
    // From nothing it gets somewhere too.
    assert!(pull(field("shape_height"), 0.0, 10.0) > 0.0);
    assert_eq!(pull(field("map_color"), 3.0, 10.0), 3.0);
}

#[test]
fn a_flat_moisture_curve_gets_points_and_others_keep_theirs() {
    let mut recipe = Start::BarrenMoon.recipe(0);
    assert_eq!(recipe.climate.moisture.len(), 2);
    set(&mut recipe, "wet_dry_belt", Whose::Planet, 10.0).unwrap();
    let points = [[0.0, 50.0], [0.45, 10.0], [0.8, 50.0], [1.0, 50.0]];
    assert_eq!(recipe.climate.moisture, points);

    let many: Vec<[f64; 2]> = (0..=5).map(|at| [f64::from(at) / 5.0, 40.0]).collect();
    recipe.climate.moisture.clone_from(&many);
    assert_eq!(hidden_points(&many), 4);
    assert_eq!(field("wet_dry_belt").read(&recipe, Whose::Planet), None);
    set(&mut recipe, "wet_pole", Whose::Planet, 5.0).unwrap();
    assert_eq!(recipe.climate.moisture[..5], many[..5]);
    assert_eq!(recipe.climate.moisture[5], [1.0, 5.0]);
    // One that is not in order has no names at all.
    recipe.climate.moisture.reverse();
    assert_eq!(field("wet_pole").read(&recipe, Whose::Planet), None);
    assert_eq!(hidden_points(&recipe.climate.moisture), 6);
}

#[test]
fn what_a_newer_version_wrote_is_kept_until_another_is_chosen() {
    let mut recipe = temperate();
    let air = |name: &str| Value::Text(name.to_owned());
    recipe.air = "Custom".to_owned();
    let same = write(&mut recipe, field("air"), Whose::Planet, &air("Custom"));
    assert_eq!(same, Ok(Wrote::Same));
    write(&mut recipe, field("air"), Whose::Planet, &air("Thin")).unwrap();
    assert_eq!(recipe.air, "Thin");
}
