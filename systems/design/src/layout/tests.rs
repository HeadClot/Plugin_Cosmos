use super::*;
use cosmos_system::model::*;
use cosmos_system::{BodyId, OwnValue};

/// A system with a body that has everything, and nothing at its default, which is
/// left out of files. All fields are named here, so a new one has to be added, and
/// then the test wants its line.
fn full() -> System {
    let other = Map::new;
    let body = Body {
        id: BodyId::new("all"),
        name: "All".to_owned(),
        kind: Kind::Structure,
        parent: Some(BodyId::new("star")),
        order: 1.0,
        pair_with: Some(BodyId::new("star")),
        orbit: Some(Orbit {
            mode: OrbitMode::Fixed,
            average_distance_km: 1.0,
            roundness: 0.1,
            tilt_deg: 1.0,
            tilt_direction_deg: 1.0,
            orbit_direction_deg: 1.0,
            phase_deg: 1.0,
            orbit_time_days: Some(1.0),
            fixed_position_km: Some([1.0; 3]),
            other: other(),
        }),
        radius_km: Some(1.0),
        mass_kg: Some(1.0),
        spin: Some(Spin {
            day_hours: 1.0,
            axial_tilt_deg: 1.0,
            start_deg: 1.0,
            tidally_locked: true,
            other: other(),
        }),
        color: Some("#ffffff".to_owned()),
        star: Some(Star {
            temperature_k: 1.0,
            brightness_suns: 1.0,
            color_override: Some("#ffffff".to_owned()),
            other: other(),
        }),
        surface: Some(Surface {
            class: SurfaceClass::Ice,
            pressure_bar: 1.0,
            air: "Air".to_owned(),
            reflectivity: 0.1,
            cloud_cover: 0.1,
            ocean_cover: 0.1,
            other: other(),
        }),
        rock: Some(Rock {
            stretch: 2.0,
            wobble_deg: 1.0,
            tail: true,
            other: other(),
        }),
        field: Some(Field {
            shape: FieldShape::Belt,
            inner_km: 1.0,
            outer_km: 2.0,
            thickness_km: 1.0,
            tilt_deg: 1.0,
            tilt_direction_deg: 1.0,
            amount: 1,
            smallest_rock_m: 1.0,
            largest_rock_m: 2.0,
            gaps_km: vec![[1.0, 2.0]],
            materials: [("iron".to_owned(), 1.0)].into(),
            seed: 1,
            other: other(),
        }),
        marker: Some(Marker {
            icon: "beacon".to_owned(),
            capture_radius_km: 1.0,
            other: other(),
        }),
        jump: Some(Jump {
            to_system_id: "other".to_owned(),
            to_system_asset: "other.starsystem".to_owned(),
            to_body: BodyId::new("gate"),
            two_way: false,
            mouth_m: 1.0,
            tunnel_seconds: 1.0,
            start: JumpStart::Ask,
            exit_speed_m_s: 1.0,
            exit_turn_deg: 1.0,
            exit_tilt_deg: 1.0,
            hidden_at_first: true,
            color: Some("#ffffff".to_owned()),
            cloud_scale: 2.0,
            opening: Opening::NoBall,
            buoys: 1,
            open_sound_asset: "a.wav".to_owned(),
            tunnel_sound_asset: "b.wav".to_owned(),
            unstable: true,
            instability: 1.0,
            open_seconds: 1.0,
            shut_seconds: 1.0,
            on_shut: OnShut::Normal,
            hit_damage: 1.0,
            other: other(),
        }),
        cloud: Some(Cloud {
            size_km: 1.0,
            density: 0.5,
            other: other(),
        }),
        structure: Some(Structure {
            facing: Some(Facing::Star),
            turn_seconds: Some(1.0),
            longest_side_m: Some(1.0),
            height_radii: Some(1.0),
            ground: Some(Ground {
                latitude_deg: 1.0,
                longitude_deg: 1.0,
                height_m: 1.0,
                heading_deg: 1.0,
                other: other(),
            }),
            seen_within_km: Some(1.0),
            other: other(),
        }),
        type_name: Some("Gate".to_owned()),
        values: [("docks".to_owned(), OwnValue::Number(4.0))].into(),
        content: Some("a.level".to_owned()),
        look: Some(OwnLook {
            mesh_asset: Some("a.mesh".to_owned()),
            planet_asset: Some("a.planet".to_owned()),
            planet_seed: 1,
            material_assets: vec!["a.material".to_owned()],
            shape: Some("gate".to_owned()),
            turn_deg: [1.0; 3],
            move_m: [1.0; 3],
            other: other(),
        }),
        tags: vec!["tag".to_owned()],
        notes: "Notes".to_owned(),
        locked: true,
        hidden_in_editor: true,
        locked_values: ["radius".to_owned()].into(),
        intended: [(
            "far".to_owned(),
            Intended {
                mark: "mark".to_owned(),
                reason: "Because".to_owned(),
                other: other(),
            },
        )]
        .into(),
        other: other(),
    };
    System {
        format: 1,
        id: "system".to_owned(),
        name: "Full".to_owned(),
        epoch: "2950-01-01".to_owned(),
        size_scale: 1.0,
        distance_scale: 1.0,
        cruise_speed_km_s: 1.0,
        orbits_on: Some(false),
        bodies: [(body.id.clone(), body)].into(),
        other: other(),
    }
}

#[test]
fn every_field_of_the_file_has_its_line_and_no_line_is_of_nothing() {
    let file = serde_json::to_value(full()).unwrap();
    let body = &file["bodies"][0];
    let layout = describe();
    let keys = |of: &Value| -> BTreeSet<String> {
        let object = of.as_object().expect("an object");
        object.keys().cloned().collect()
    };
    for (part, _) in PARTS {
        let there = match part {
            "file" => &file,
            "body" => body,
            "ground" => &body["structure"]["ground"],
            "intended" => &body["intended"]["far"],
            part => &body[part],
        };
        assert_eq!(keys(there), keys(&layout[part]), "{part}");
    }
}

#[test]
fn the_choices_it_names_are_there_and_the_file_takes_them() {
    let layout = describe();
    let choices = layout["choices"].as_object().unwrap();
    for (key, names) in choices {
        assert!(names.as_array().is_some_and(|all| all.len() > 1), "{key}");
    }
    for (part, _) in PARTS {
        for (key, is) in layout[part].as_object().unwrap() {
            let mut named = is.as_str().unwrap().split("`choices.");
            named.next();
            for named in named {
                let named = named.split('`').next().unwrap();
                assert!(choices.contains_key(named), "{part}.{key}: {named}");
            }
        }
    }
    // Where a wrong word makes the file unreadable.
    for (of, key) in [
        ("jump_start", "start"),
        ("opening", "opening"),
        ("on_shut", "on_shut"),
    ] {
        for name in choices[of].as_array().unwrap() {
            let mut file = serde_json::to_value(full()).unwrap();
            file["bodies"][0]["jump"][key] = name.clone();
            assert!(from_text(&file.to_string()).is_ok(), "{key} {name}");
        }
    }
    for name in choices["class"].as_array().unwrap() {
        let class = SurfaceClass::from(name.as_str().unwrap().to_owned());
        assert!(SurfaceClass::ALL.contains(&class), "{name}");
    }
    assert_eq!(
        choices["class"].as_array().unwrap().len(),
        SurfaceClass::ALL.len()
    );
}

#[test]
fn the_example_is_a_system_without_a_mistake() {
    let text = describe()["example"].to_string();
    let checked = check(&text, &|_| false).unwrap();
    assert!(checked.found.is_empty(), "{:?}", checked.found);
    assert!(checked.odd.is_empty(), "{:?}", checked.odd);
    // What is saved is the same file again.
    let again = check(&checked.text, &|_| false).unwrap();
    assert_eq!(again.text, checked.text);
    assert!(checked.newer.is_none());
}

#[test]
fn a_mistake_that_ruins_the_file_stops_it_and_a_missing_file_does_not() {
    let mut file = describe()["example"].clone();
    let stopping = |file: &Value| {
        let checked = check(&file.to_string(), &|file| file == "there.level").unwrap();
        let found = checked.found.iter().map(|it| it.check);
        found.partition::<Vec<_>, _>(|check| ruins(*check))
    };
    file["bodies"][1]["content"] = json!("there.level");
    assert_eq!(stopping(&file), (vec![], vec![]));
    file["bodies"][1]["content"] = json!("gone.level");
    assert_eq!(stopping(&file), (vec![], vec![Check::Content]));
    file["bodies"][1]["content"] = Value::Null;
    file["bodies"][1]["parent"] = json!("nobody");
    assert_eq!(stopping(&file).0, [Check::Lost]);
    file["bodies"][1]["parent"] = json!("nim");
    assert_eq!(stopping(&file).0, [Check::Loop]);
    file["bodies"][1]["parent"] = json!("halden");
    file["bodies"][1]["radius_km"] = json!(0.0);
    assert_eq!(stopping(&file).0, [Check::Value]);
}

#[test]
fn a_text_that_is_no_system_says_why() {
    let why = |text: &str| check(text, &|_| true).unwrap_err();
    assert!(!why("nonsense").is_empty());
    assert!(why("{\"format\": 1}").contains("name"));
    let mut file = describe()["example"].clone();
    file["bodies"][1]["id"] = json!("halden");
    assert!(why(&file.to_string()).contains("halden"));
}

#[test]
fn unknown_fields_and_newer_files_are_kept() {
    let mut file = describe()["example"].clone();
    file["format"] = json!(99);
    file["bodies"][0]["frogs"] = json!([1, 2]);
    let checked = check(&file.to_string(), &|_| true).unwrap();
    assert!(checked.text.contains("frogs"));
    assert_eq!(checked.newer, Some(99));
    assert_eq!(checked.odd.len(), 1);
    assert!(checked.odd[0].message.contains("frogs"));
}

#[test]
fn a_file_with_two_mistakes_can_be_put_right_one_after_the_other() {
    let look = |file: &Value| check(&file.to_string(), &|_| true).unwrap();
    let mut good = describe()["example"].clone();
    let mut moon = good["bodies"][1].clone();
    (moon["id"], moon["name"]) = (json!("moon"), json!("Moon"));
    good["bodies"].as_array_mut().unwrap().push(moon);
    let mut two = good.clone();
    two["bodies"][1]["parent"] = json!("nobody");
    two["bodies"][2]["parent"] = json!("nobody");
    assert_eq!(stops(None, &look(&two)).len(), 2);
    assert_eq!(stops(Some(&look(&good)), &look(&two)).len(), 2);
    let mut one = two.clone();
    one["bodies"][1]["parent"] = json!("halden");
    assert!(stops(Some(&look(&two)), &look(&one)).is_empty());
    // Another mistake is still a mistake.
    one["bodies"][1]["mass_kg"] = json!(0.0);
    let new = stops(Some(&look(&two)), &look(&one));
    assert_eq!(new.len(), 1);
    assert_eq!(new[0].check, Check::Value);
    // Of one body only the first bad value is told.
    let mut both = good.clone();
    both["bodies"][1]["radius_km"] = json!(0.0);
    both["bodies"][1]["mass_kg"] = json!(0.0);
    let mut half = both.clone();
    half["bodies"][1]["radius_km"] = json!(6000.0);
    assert!(stops(Some(&look(&both)), &look(&half)).is_empty());
}

#[test]
fn words_and_numbers_that_cannot_be_meant_are_told() {
    let told = |place: &str, value: Value| {
        let mut file = describe()["example"].clone();
        let (of, key) = place.rsplit_once('/').unwrap();
        file["bodies"][1].pointer_mut(of).unwrap()[key] = value;
        check(&file.to_string(), &|_| true).unwrap().odd
    };
    for (place, value, says) in [
        ("/kind", json!("plannet"), "planet, moon"),
        ("/radius", json!(5), "radius_km"),
        ("/orbit/mode", json!("round"), "moving"),
        ("/surface/class", json!("earth"), "earthlike"),
        ("/surface/ocean_cover", json!(70), "from 0 to 1"),
        ("/spin/day_hours", json!(0), "does not turn"),
        ("/values", json!({ "Docks": 4 }), "Docks"),
        (
            "/structure",
            json!({ "facing": "up", "ground": { "latitude_deg": 100 } }),
            "itself",
        ),
    ] {
        let odd = told(place, value);
        assert!(!odd.is_empty(), "{place}");
        assert!(odd.iter().all(|it| it.at == "nim"), "{place}");
        assert!(odd.iter().any(|it| it.message.contains(says)), "{odd:?}");
    }
}

#[test]
fn nothing_is_odd_in_the_samples_and_starts() {
    for text in [
        include_str!("../../../samples/real_sun.starsystem"),
        include_str!("../../../samples/halcyon.starsystem"),
        include_str!("../../../samples/outpost.starsystem"),
        include_str!("../../../samples/sol.starsystem"),
        include_str!("../../../samples/alpha_centauri.starsystem"),
        include_str!("../../../samples/twin_suns.starsystem"),
        include_str!("../../starts/quiet_family.starsystem"),
        include_str!("../../starts/ringed_giant.starsystem"),
    ] {
        let checked = check(text, &|_| true).unwrap();
        assert!(checked.odd.is_empty(), "{:?}", checked.odd);
        assert!(stops(None, &checked).is_empty());
    }
}
