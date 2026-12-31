use super::*;
use crate::starts::Start;
use cosmos_planet::*;
use std::collections::BTreeSet;

/// A planet that has everything, and nothing at a value that is left out of files.
/// All fields are named here, so a new one has to be added, and then the test wants
/// its line.
fn full() -> Recipe {
    let other = Map::new;
    let color = Color([1, 2, 3]);
    let biome = Biome {
        slot: 1,
        name: "All".to_owned(),
        map_color: color,
        place: Some(Place {
            temperature_c: 1.0,
            moisture: 1.0,
            reach: 1.0,
            other: other(),
        }),
        special: Some(Special {
            order: 1,
            altitude_m: Some([0.0, 1.0]),
            soft_m: 1.0,
            latitude_deg: Some([0.0, 1.0]),
            patches: Some(Patches {
                size_m: 1.0,
                amount: 0.5,
            }),
            other: other(),
        }),
        ground: Shape {
            shape: ShapeKind::Dunes,
            height_m: 1.0,
            size_m: 1.0,
            mountains: 1.0,
            other: other(),
        },
        layers: vec![Layer {
            name: "Layer".to_owned(),
            color,
            material_asset: "a.material".to_owned(),
            slope_deg: Some([0.0, 1.0]),
            other: other(),
        }],
        locked: vec!["shape".to_owned()],
        other: other(),
    };
    let stroke = Stroke {
        id: "stroke".to_owned(),
        kind: StrokeKind::Biome,
        amount: 1.0,
        biome: "all".to_owned(),
        radius_m: 1.0,
        soft: 0.5,
        path: vec![[0, 1, 0]],
        hidden: true,
        other: other(),
    };
    let wish = cosmos_weather::Wish {
        forbidden: true,
        often: Some(2.0),
        strength: Some(2.0),
        other: other(),
    };
    let mut weather = cosmos_weather::Wishes::default();
    weather.set(Kind::Fog, wish);
    Recipe {
        format: FORMAT,
        generator: GENERATOR,
        id: "planet".to_owned(),
        name: "Full".to_owned(),
        seed: 1,
        design_radius_m: 1.0e6,
        land: Land {
            style: LandStyle::Islands,
            sea_level_m: 1.0,
            relief_m: 1.0,
            other: other(),
        },
        climate: Climate {
            equator_c: 1.0,
            pole_c: 1.0,
            lapse_c_per_km: 1.0,
            moisture: vec![[0.0, 1.0]],
            sea_influence: 0.5,
            roughness: 0.5,
            other: other(),
        },
        blend: 1.0,
        biomes: [("all".to_owned(), biome)].into(),
        strokes: vec![stroke],
        air: "Thin".to_owned(),
        gravity_m_s2: 1.0,
        volcanoes: 0.5,
        ice_over_water: 0.5,
        weather,
        locked: vec!["seed".to_owned()],
        other: other(),
    }
}

fn keys(of: &Value) -> BTreeSet<String> {
    let object = of.as_object().expect("an object");
    object.keys().cloned().collect()
}

#[test]
fn every_field_of_the_files_has_its_line_and_no_line_is_of_nothing() {
    let file = serde_json::to_value(full()).unwrap();
    let biome = &file["biomes"]["all"];
    let layout = describe_planet();
    for (part, _) in OF_PLANET.iter().chain(&OF_BIOME) {
        let there = match *part {
            "file" => &file,
            "stroke" => &file["strokes"][0],
            "wish" => &file["weather"]["fog"],
            "biome" => biome,
            "layer" => &biome["layers"][0],
            part @ ("place" | "special" | "ground") => &biome[part],
            part => &file[part],
        };
        assert_eq!(keys(there), keys(&layout[part]), "{part}");
    }
    let alone = describe_biome();
    assert_eq!(alone["file"], layout["biome"]);
    assert_eq!(alone["layer"], layout["layer"]);
}

#[test]
fn the_choices_it_names_are_there() {
    for layout in [describe_planet(), describe_biome()] {
        let choices = layout["choices"].as_object().unwrap();
        for (key, names) in choices {
            assert!(names.as_array().is_some_and(|all| all.len() > 1), "{key}");
        }
        let text = layout.to_string();
        for named in text.split("`choices.").skip(1) {
            let named = named.split('`').next().unwrap();
            assert!(choices.contains_key(named), "{named}");
        }
    }
    let layout = describe_planet();
    for name in layout["choices"]["style"].as_array().unwrap() {
        let style: LandStyle = serde_json::from_value(name.clone()).unwrap();
        assert!(!matches!(style, LandStyle::Other(_)), "{name}");
    }
    for name in layout["choices"]["shape"].as_array().unwrap() {
        let shape: ShapeKind = serde_json::from_value(name.clone()).unwrap();
        assert!(!matches!(shape, ShapeKind::Other(_)), "{name}");
    }
    for name in layout["choices"]["stroke"].as_array().unwrap() {
        let kind: StrokeKind = serde_json::from_value(name.clone()).unwrap();
        assert!(!matches!(kind, StrokeKind::Other(_)), "{name}");
    }
}

#[test]
fn the_examples_have_no_mistake_and_are_saved_as_they_are() {
    let text = describe_planet()["example"].to_string();
    let checked = check_planet(&text, &|_| false, &|| true).unwrap();
    assert!(checked.found.is_empty(), "{:?}", checked.found);
    assert!(checked.notes.is_empty(), "{:?}", checked.notes);
    assert!(checked.odd.is_empty(), "{:?}", checked.odd);
    assert_eq!(from_text(&checked.text).unwrap().recipe, checked.recipe);

    let text = describe_biome()["example"].to_string();
    let checked = check_biome(&text, &|_| false).unwrap();
    assert!(checked.missing.is_empty() && checked.odd.is_empty());
    let again = check_biome(&checked.text, &|_| false).unwrap();
    assert_eq!(again.text, checked.text);
}

#[test]
fn two_biomes_in_one_slot_stop_the_file_and_a_missing_material_does_not() {
    let mut file = describe_planet()["example"].clone();
    file["biomes"]["dunes"]["layers"][0]["material_asset"] = json!("sand.material");
    let look = |file: &Value| check_planet(&file.to_string(), &|_| false, &|| true).unwrap();
    let checked = look(&file);
    assert_eq!(checked.found.len(), 1);
    assert!(stops(None, &checked).is_empty());
    assert_eq!(place(&checked.recipe, &checked.found[0]), "/biomes/dunes");

    file["biomes"]["a/b~c"] = file["biomes"]["dunes"].take();
    file["biomes"].as_object_mut().unwrap().remove("dunes");
    file["biomes"]["a/b~c"]["slot"] = json!(0);
    let checked = look(&file);
    let bad = stops(None, &checked);
    assert_eq!(bad.len(), 1);
    // It was there already: another change can be written.
    assert!(stops(Some(&checked), &checked).is_empty());
    let at = place(&checked.recipe, &bad[0]);
    assert!(file.pointer(&at).is_some(), "{at}");
}

#[test]
fn every_start_passes_and_nobody_waits_for_a_stopped_check() {
    for start in Start::ALL {
        let text = to_text(&start.recipe(1)).unwrap();
        let checked = check_planet(&text, &|_| true, &|| true).unwrap();
        assert!(stops(None, &checked).is_empty());
        assert!(checked.odd.is_empty(), "{:?}", checked.odd);
        assert_eq!(checked.text, text, "{start:?}");
    }
    assert!(check_planet("{}", &|_| true, &|| false).is_err());
    assert!(check_planet("[1]", &|_| true, &|| true).is_err());
}

#[test]
fn a_biome_tells_each_missing_material_once_and_keeps_what_it_does_not_know() {
    let mut file = meadow();
    file["frogs"] = json!(3);
    file["layers"][0]["material_asset"] = json!("a.material");
    file["layers"][1]["material_asset"] = json!("a.material");
    let checked = check_biome(&file.to_string(), &|_| false).unwrap();
    assert!(checked.text.contains("frogs"));
    assert_eq!(checked.missing, ["a.material"]);
    assert_eq!(checked.odd.len(), 1);
    assert!(check_biome("{\"map_color\": \"red\"}", &|_| true).is_err());
}

#[test]
fn a_biome_file_is_what_its_tab_holds() {
    let mut file = meadow();
    file["special"] = json!({ "order": 20, "altitude_m": [0.0, 90.0] });
    file.as_object_mut().unwrap().remove("place");
    file["slot"] = json!(3);
    file["locked"] = json!(["layers"]);
    let checked = check_biome(&file.to_string(), &|_| true).unwrap();
    let told: Vec<&str> = checked.odd.iter().map(|odd| &*odd.at).collect();
    assert_eq!(told, ["", "/special", ""]);

    // The tab shows it on a planet of its own and saves the biome from there.
    let read = presets::from_text(&file.to_string()).unwrap();
    let planet = presets::planet_of(&read);
    let tab = presets::of(presets::on_planet(&planet).unwrap());
    assert_eq!(checked.text, presets::to_text(&tab).unwrap());
    let again = check_biome(&checked.text, &|_| true).unwrap();
    assert!(again.odd.is_empty(), "{:?}", again.odd);
    assert_eq!(again.text, checked.text);
}

#[test]
fn words_and_numbers_that_cannot_be_meant_are_told() {
    let told = |place: &str, value: Value| {
        let mut file = describe_planet()["example"].clone();
        let (of, key) = place.rsplit_once('/').unwrap();
        file.pointer_mut(of).unwrap()[key] = value;
        let checked = check_planet(&file.to_string(), &|_| true, &|| true);
        checked.unwrap().odd
    };
    for (place, value, at, says) in [
        ("/volcanoes", json!(40), "", "from 0 to 1"),
        ("/air", json!("Thick"), "", "Dense"),
        ("/relief", json!(5), "", "gravity_m_s2"),
        ("/land/style", json!("island"), "/land", "islands"),
        (
            "/climate/moisture",
            json!([[0.0, 5.0], [90.0, 5.0]]),
            "/climate/moisture/1",
            "0 to 100",
        ),
        ("/weather/foggy", json!({}), "/weather/foggy", "fog"),
        (
            "/weather/fog",
            json!({ "often": "twice" }),
            "/weather/fog",
            "does nothing",
        ),
        (
            "/weather/fog",
            json!({ "often": 9 }),
            "/weather/fog",
            "from 0 to 4",
        ),
        (
            "/biomes/dunes/ground/shape",
            json!("dune"),
            "/biomes/dunes/ground",
            "dunes",
        ),
        (
            "/biomes/dunes/place/moisture",
            json!(-3),
            "/biomes/dunes/place",
            "from 0 to 100",
        ),
        (
            "/biomes/meadow/layers/1/slope_deg",
            json!([35, 120]),
            "/biomes/meadow/layers/1",
            "120",
        ),
    ] {
        let odd = told(place, value);
        assert_eq!(odd.len(), 1, "{place}: {odd:?}");
        assert_eq!(odd[0].at, at);
        assert!(odd[0].message.contains(says), "{odd:?}");
    }
    assert!(told("/air", json!("Custom")).is_empty());
}

#[test]
fn layers_that_are_not_shown_are_told() {
    let mut file = meadow();
    let layer = file["layers"][0].clone();
    file["layers"] = json!(vec![layer; LAYERS]);
    let look = |file: &Value| check_biome(&file.to_string(), &|_| true).unwrap();
    assert!(look(&file).odd.is_empty());
    let more = file["layers"][0].clone();
    file["layers"].as_array_mut().unwrap().push(more);
    let checked = look(&file);
    assert_eq!(checked.odd.len(), 1);
    assert_eq!(checked.odd[0].at, "/layers/4");
    let line = describe_biome()["file"]["layers"].to_string();
    assert!(line.contains(&format!("At most {LAYERS}")));
}
