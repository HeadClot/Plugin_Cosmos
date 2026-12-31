//! The climate that the engine gets for each kind of planet.

use cosmos_weather::{Base, Climate, Conditions, Gas, Ground, Kind, Today, Wish, Wishes};

const TODAY: Today = Today {
    day_hours: 24.0,
    sun_latitude_deg: 10.0,
    warmer_c: 2.0,
};

fn of(at: &Conditions) -> Option<Climate> {
    Climate::of(at, &Wishes::default(), 9.8, &TODAY)
}

#[test]
fn each_kind_of_planet_gets_the_nearest_climate() {
    let table = [
        (Ground::Barren, None),
        (Ground::Dwarf, None),
        (Ground::Rocky, Some(Base::Desert)),
        (Ground::Desert, Some(Base::Earth)),
        (Ground::Ocean, Some(Base::Earth)),
        (Ground::Earthlike, Some(Base::Earth)),
        (Ground::WaterWorld, Some(Base::Earth)),
        (Ground::City, Some(Base::Earth)),
        (Ground::Ice, Some(Base::Earth)),
        (Ground::Lava, Some(Base::Acid)),
        (Ground::GasGiant, Some(Base::GasGiant)),
        (Ground::IceGiant, Some(Base::GasGiant)),
    ];
    for (ground, base) in table {
        let climate = of(&Conditions::usual(ground));
        assert_eq!(climate.map(|climate| climate.base), base, "{ground:?}");
    }
    let titan = Conditions {
        coldest_c: -182.0,
        warmest_c: -178.0,
        pressure_bar: 1.45,
        gas: Gas::Nitrogen,
        ..Conditions::usual(Ground::Ice)
    };
    assert_eq!(of(&titan).unwrap().base, Base::Methane);
    let eyeball = Conditions {
        one_face: true,
        ..Conditions::usual(Ground::Earthlike)
    };
    let eyeball = of(&eyeball).unwrap();
    assert!(eyeball.base == Base::OneFace && eyeball.one_face);
}

#[test]
fn numbers_are_those_of_the_planet_today() {
    let earth = of(&Conditions::usual(Ground::Earthlike)).unwrap();
    assert_eq!(earth.warmest_c, Some(40.0));
    assert_eq!(earth.sun_latitude_deg, 10.0);
    assert!((earth.wet_ground - 0.7).abs() < 1e-9 && !earth.add_dust);
    // Sand blows in real air too, which the engine's Earth does not carry.
    assert!(of(&Conditions::usual(Ground::Desert)).unwrap().add_dust);
    assert!(!of(&Conditions::usual(Ground::Rocky)).unwrap().add_dust);
    // Its weather is in the clouds, not on the glowing ground.
    assert_eq!(
        of(&Conditions::usual(Ground::Lava)).unwrap().warmest_c,
        None
    );
}

#[test]
fn a_season_does_not_begin_the_weather_anew_and_a_new_day_length_does() {
    let at = Conditions::usual(Ground::Earthlike);
    let now = of(&at).unwrap();
    let later = |today: Today| Climate::of(&at, &Wishes::default(), 9.8, &today).unwrap();
    let winter = later(Today {
        sun_latitude_deg: -20.0,
        warmer_c: -3.0,
        ..TODAY
    });
    assert!(winter != now && !winter.begins_anew(&now));
    let slow = later(Today {
        day_hours: 90.0,
        ..TODAY
    });
    assert!(slow.begins_anew(&now));
}

#[test]
fn whatever_comes_in_the_engine_can_take() {
    let wild = [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1.0, 0.0, 1e30];
    for value in wild {
        let at = Conditions {
            warmest_c: value,
            sea: value,
            loose_ground: value,
            radius_km: value,
            ..Conditions::usual(Ground::Earthlike)
        };
        let today = Today {
            day_hours: value,
            sun_latitude_deg: value,
            warmer_c: value,
        };
        let climate = Climate::of(&at, &Wishes::default(), value, &today).unwrap();
        assert!((1000.0..=1e6).contains(&climate.radius_km), "{climate:?}");
        assert!((-90.0..=90.0).contains(&climate.sun_latitude_deg));
        assert!((0.0..=1.0).contains(&climate.wet_ground));
        assert!((0.01..=1000.0).contains(&climate.gravity_m_s2));
        assert!(climate.day_hours.is_finite());
        assert!(climate.warmest_c.is_none_or(f64::is_finite));
    }
    let airless = Conditions {
        pressure_bar: f64::NAN,
        ..Conditions::usual(Ground::Earthlike)
    };
    assert_eq!(of(&airless), None);
}

#[test]
fn dust_that_nobody_wants_does_not_blow() {
    let forbidden = Wish {
        forbidden: true,
        ..Wish::default()
    };
    let never = Wish {
        often: Some(0.0),
        ..Wish::default()
    };
    let at = Conditions::usual(Ground::Desert);
    for wish in [forbidden, never] {
        let mut wishes = Wishes::default();
        wishes.set(Kind::DustStorm, wish.clone());
        wishes.set(Kind::Sandstorm, wish);
        let climate = Climate::of(&at, &wishes, 9.8, &TODAY).unwrap();
        assert!(climate.loose_ground == 0.0 && !climate.add_dust);
    }
}
