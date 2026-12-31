//! The table of the spec, planet by planet, and what must never be.

use cosmos_weather::*;
use std::collections::BTreeSet;

fn on(at: &Conditions) -> Vec<&'static str> {
    let all = forecast(at, &Wishes::default()).into_iter();
    all.filter(|(_, outcome)| matches!(outcome, Outcome::Happens { .. }))
        .map(|(kind, _)| kind.key())
        .collect()
}

#[test]
fn each_kind_of_planet_has_the_weather_of_the_table() {
    let table: [(Ground, &str); 12] = [
        (Ground::Barren, "flare meteors"),
        (Ground::Rocky, "haze dust_storm dust_devils flare meteors"),
        (
            Ground::Desert,
            "haze fair_clouds dust_storm dust_devils sandstorm aurora flare meteors",
        ),
        (
            Ground::Ocean,
            "haze fair_clouds rain thunderstorm snow blizzard hail hurricane fog aurora flare meteors",
        ),
        (
            Ground::Earthlike,
            "haze fair_clouds rain thunderstorm snow blizzard hail hurricane fog aurora flare meteors",
        ),
        (
            Ground::Ice,
            "haze fair_clouds snow blizzard fog geysers aurora flare meteors",
        ),
        (
            Ground::Lava,
            "haze acid_clouds ash_fall aurora flare meteors",
        ),
        (Ground::GasGiant, "haze giant_bands aurora flare meteors"),
        (Ground::IceGiant, "haze methane_bands aurora flare meteors"),
        (Ground::Dwarf, "geysers frost_haze flare meteors"),
        (
            Ground::WaterWorld,
            "haze fair_clouds rain thunderstorm hail hurricane fog aurora flare meteors",
        ),
        (
            Ground::City,
            "haze fair_clouds rain thunderstorm snow blizzard hail fog aurora flare meteors smog",
        ),
    ];
    for (ground, wanted) in table {
        assert_eq!(
            on(&Conditions::usual(ground)).join(" "),
            wanted,
            "{ground:?}"
        );
    }
}

#[test]
fn special_worlds_have_their_own() {
    let titan = Conditions {
        coldest_c: -182.0,
        warmest_c: -178.0,
        pressure_bar: 1.45,
        gas: Gas::Nitrogen,
        ..Conditions::usual(Ground::Ice)
    };
    assert!(on(&titan).contains(&"methane_rain"));
    assert!(!on(&titan).contains(&"rain") && !on(&titan).contains(&"snow"));
    let venus = Conditions {
        coldest_c: 440.0,
        warmest_c: 470.0,
        pressure_bar: 92.0,
        gas: Gas::CarbonDioxide,
        volcanoes: 0.1,
        ..Conditions::usual(Ground::Lava)
    };
    assert!(on(&venus).contains(&"acid_clouds"));
    let melted = Conditions {
        warmest_c: 2300.0,
        gas: Gas::Rock,
        one_face: true,
        ..Conditions::usual(Ground::Lava)
    };
    assert!(on(&melted).contains(&"rock_rain") && on(&melted).contains(&"twilight_storms"));
}

/// Thousands of planets, most of them absurd.
fn any(seed: u64) -> Conditions {
    let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    let mut unit = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 11) as f64 / (1u64 << 53) as f64
    };
    let coldest_c = -270.0 + 1500.0 * unit() * unit();
    let gases = [Gas::Nitrogen, Gas::CarbonDioxide, Gas::Hydrogen, Gas::Rock];
    Conditions {
        coldest_c,
        warmest_c: coldest_c + 300.0 * unit(),
        pressure_bar: (unit() - 0.2).max(0.0) * 3.0,
        gas: gases[(unit() * 4.0) as usize],
        moisture: {
            let driest = unit();
            [driest, driest + (1.0 - driest) * unit()]
        },
        sea: (unit() * 1.3).min(1.0),
        loose_ground: unit(),
        wind_m_s: 60.0 * unit(),
        radius_km: 20_000.0 * unit(),
        storm_size_km: 100.0 + 3000.0 * unit(),
        one_face: unit() > 0.5,
        volcanoes: unit(),
        ice_over_water: unit(),
        magnetic_field: unit(),
        star_activity: unit(),
        rubble: unit(),
        city: unit(),
    }
}

#[test]
fn nothing_happens_where_it_cannot_be() {
    let mut seen = BTreeSet::new();
    for seed in 0..20_000 {
        let at = any(seed);
        for (kind, outcome) in forecast(&at, &Wishes::default()) {
            let Outcome::Happens { strength, .. } = outcome else {
                continue;
            };
            seen.insert(kind);
            assert!(strength > 0.0 && strength <= 1.0, "{kind:?} {strength}");
            assert!(at.has_air() || kind.needs_no_air(), "{kind:?} without air");
            if matches!(
                kind,
                Kind::Rain | Kind::Thunderstorm | Kind::Hail | Kind::Hurricane
            ) {
                let boils = boiling_c(at.pressure_bar).expect("liquid");
                assert!(
                    at.warmest_c > 0.0 && at.coldest_c < boils,
                    "{kind:?} {at:?}"
                );
            }
            if matches!(kind, Kind::DustStorm | Kind::DustDevils | Kind::Sandstorm) {
                assert!(at.sea < 1.0, "{kind:?} over a sea");
            }
            if kind == Kind::Hurricane {
                assert!(at.radius_km > at.storm_size_km);
            }
        }
    }
    // The other way round: each type happens somewhere.
    let never: Vec<_> = Kind::ALL
        .iter()
        .filter(|kind| !seen.contains(kind))
        .collect();
    assert!(
        never
            .iter()
            .all(|kind| **kind == Kind::RockRain || **kind == Kind::FrostHaze),
        "{never:?}"
    );
}

#[test]
fn rain_never_falls_without_clouds() {
    let happens = |kind, at: &Conditions| {
        let outcome = outcome(kind, at, &Wishes::default());
        matches!(outcome, Outcome::Happens { .. })
    };
    let hot = Conditions {
        coldest_c: 50.0,
        warmest_c: 80.0,
        moisture: [0.5, 0.8],
        ..Conditions::usual(Ground::Ocean)
    };
    assert!(happens(Kind::Rain, &hot) && happens(Kind::FairClouds, &hot));
    for at in (0..20_000).map(any) {
        if happens(Kind::Rain, &at) || happens(Kind::Snow, &at) {
            assert!(happens(Kind::FairClouds, &at), "{at:?}");
        }
    }
}

#[test]
fn a_giant_of_any_warmth_has_bands() {
    for tenth in -2600..15_000 {
        let c = f64::from(tenth) / 10.0;
        let at = Conditions {
            coldest_c: c,
            warmest_c: c,
            ..Conditions::usual(Ground::GasGiant)
        };
        let on = on(&at);
        let bands = |key| on.contains(&key);
        assert!(bands("giant_bands") || bands("methane_bands"), "{c}");
    }
}

#[test]
fn air_and_a_magnetic_field_keep_flares_off() {
    let radiation = |ground| {
        let at = Conditions::usual(ground);
        Kind::Flare.effects(1.0, &at).radiation
    };
    assert!(radiation(Ground::Barren) == 1.0);
    let mars = radiation(Ground::Rocky);
    assert!((0.8..1.0).contains(&mars), "{mars}");
    assert!(radiation(Ground::Earthlike) < 0.01);
    let field = Conditions {
        magnetic_field: 1.0,
        ..Conditions::usual(Ground::Barren)
    };
    let field = Kind::Flare.effects(1.0, &field).radiation;
    assert!(field > 0.0 && field < 0.5, "{field}");
}

#[test]
fn everything_that_is_missing_is_said() {
    let mars = Conditions::usual(Ground::Rocky);
    let Outcome::Cannot { missing } = outcome(Kind::Hurricane, &mars, &Wishes::default()) else {
        panic!("no hurricanes there");
    };
    assert_eq!(
        missing,
        [
            Need::Air(0.3),
            Need::Moisture(0.5),
            Need::Sea(0.4),
            Need::Warmth {
                from: 26.0,
                to: 60.0
            }
        ]
    );
    // Each of them is really in the way.
    for need in missing {
        assert!(need.met(&mars) == 0.0);
    }
}

#[test]
fn a_small_planet_has_weaker_storms() {
    let strength = |radius_km: f64| {
        let at = Conditions {
            radius_km,
            ..Conditions::usual(Ground::Ocean)
        };
        match outcome(Kind::Thunderstorm, &at, &Wishes::default()) {
            Outcome::Happens { strength, .. } => strength,
            _ => 0.0,
        }
    };
    assert!(strength(900.0) == 0.0);
    assert!(strength(1500.0) > 0.0 && strength(1500.0) < strength(3000.0));
    assert_eq!(strength(4000.0), strength(9000.0));
}

#[test]
fn water_boils_where_it_should() {
    let near = |bar: f64, c: f64| {
        let boils = boiling_c(bar).expect("liquid");
        assert!((boils - c).abs() < 3.0, "{bar} bar: {boils}");
    };
    near(1.0, 100.0);
    near(0.337, 71.0); // Mount Everest
    near(2.0, 120.2);
    assert_eq!(boiling_c(0.001), None);
    assert_eq!(boiling_c(f64::NAN), None);
    assert_eq!(boiling_c(1000.0), Some(374.0));
}

#[test]
fn wishes_change_what_happens_but_not_what_can() {
    let mut wishes = Wishes::default();
    let twice = Wish {
        often: Some(2.0),
        strength: Some(0.5),
        ..Wish::default()
    };
    wishes.set(Kind::Rain, twice);
    wishes.set(
        Kind::Snow,
        Wish {
            forbidden: true,
            ..Wish::default()
        },
    );
    wishes.set(
        Kind::Sandstorm,
        Wish {
            strength: Some(4.0),
            ..Wish::default()
        },
    );
    let earth = Conditions::usual(Ground::Earthlike);
    assert_eq!(
        outcome(Kind::Rain, &earth, &wishes),
        Outcome::Happens {
            strength: 0.5,
            often: 2.0
        }
    );
    assert_eq!(outcome(Kind::Snow, &earth, &wishes), Outcome::Forbidden);
    assert!(matches!(
        outcome(Kind::Sandstorm, &earth, &wishes),
        Outcome::Cannot { .. }
    ));
    wishes.set(Kind::Rain, Wish::default());
    assert_eq!(wishes.len(), 2);
}

#[test]
fn a_file_keeps_what_this_version_does_not_know() {
    let text = r#"{"plasma_rain":{"often":3.0},"rain":{"forbidden":true,"color":"red"}}"#;
    let wishes: Wishes = serde_json::from_str(text).unwrap();
    assert!(wishes.of(Kind::Rain).forbidden);
    assert_eq!(serde_json::to_string(&wishes).unwrap(), text);
    let wild: Wishes = serde_json::from_str(r#"{"rain":{"often":1e9,"strength":-2.0}}"#).unwrap();
    assert_eq!(
        [wild.of(Kind::Rain).often(), wild.of(Kind::Rain).strength()],
        [4.0, 0.0]
    );
}

#[test]
fn names_are_unique_and_lead_back() {
    let keys: BTreeSet<_> = Kind::ALL.iter().map(|kind| kind.key()).collect();
    assert_eq!(keys.len(), Kind::ALL.len());
    assert!(
        Kind::ALL
            .iter()
            .all(|kind| Kind::named(kind.key()) == Some(*kind))
    );
    assert!(
        Ground::ALL
            .iter()
            .all(|ground| Ground::named(ground.key()) == Some(*ground))
    );
}

#[test]
fn effects_grow_with_the_strength_and_stay_in_bounds() {
    let moon = Conditions::usual(Ground::Barren);
    for kind in Kind::ALL {
        let [none, some, wild] = [0.0, 0.5, 4.0].map(|strength| kind.effects(strength, &moon));
        assert_eq!(none, Effects::default());
        assert!(some.blind <= wild.blind && some.push_m_s <= wild.push_m_s);
        for share in [wild.blind, wild.slip, wild.damage, wild.radiation] {
            assert!((0.0..=1.0).contains(&share), "{kind:?}");
        }
    }
}

#[test]
fn never_is_the_same_as_forbidden() {
    let earth = Conditions::usual(Ground::Earthlike);
    for [often, strength] in [[Some(0.0), None], [None, Some(0.0)]] {
        let mut wishes = Wishes::default();
        let wish = Wish {
            often,
            strength,
            ..Wish::default()
        };
        wishes.set(Kind::Rain, wish);
        assert_eq!(outcome(Kind::Rain, &earth, &wishes), Outcome::Forbidden);
    }
}

#[test]
fn what_is_no_wish_is_kept_and_harms_nothing() {
    let text = r#"{"rain":[1,2],"snow":{"often":"rarely"},"storms":3,"wind":null}"#;
    let mut wishes: Wishes = serde_json::from_str(text).unwrap();
    assert_eq!(serde_json::to_string(&wishes).unwrap(), text);
    assert_eq!(wishes.of(Kind::Snow), Wish::default());
    assert!(wishes.are_finite());
    let wish = Wish {
        forbidden: true,
        ..Wish::default()
    };
    wishes.set(Kind::Rain, wish);
    assert!(wishes.of(Kind::Rain).forbidden);
    assert!(
        serde_json::to_string(&wishes)
            .unwrap()
            .contains("\"storms\":3")
    );
}
