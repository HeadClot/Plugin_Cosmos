use super::*;
use cosmos_system::clock::Speeds;
use cosmos_system::Random;

fn open(text: &str) -> System {
    cosmos_system::from_text(text).unwrap().system
}

fn broken() -> System {
    open(include_str!("../../../samples/broken.starsystem"))
}

fn missing() -> BTreeSet<String> {
    let mut missing =
        BTreeSet::from(["scene/not_there.level", "assets/not_there.mesh"].map(str::to_owned));
    // What would be found on reading the far ends of the jump points.
    let system = broken();
    for body in system.bodies.values() {
        let Some(jump) = &body.jump else { continue };
        let fault = match body.name.as_str() {
            "Nowhere" => FarEnd::Gone,
            "No return" => FarEnd::OneWay,
            _ => continue,
        };
        missing.insert(far_end_key(fault, body, jump));
    }
    missing
}

fn name<'a>(system: &'a System, id: &BodyId) -> &'a str {
    &system.body(id).unwrap().name
}

/// Success measure SC-008.
#[test]
fn every_planted_problem_is_found_once() {
    let system = broken();
    let found = check(&system, &missing());
    let mut found: Vec<(Check, &str)> = found
        .iter()
        .map(|finding| (finding.check, name(&system, &finding.body)))
        .collect();
    found.sort_unstable();
    let loops = if system.children(None).is_empty() {
        ""
    } else {
        found[2].1
    };
    let mut planted = vec![
        (Check::Value, "Speck"),
        (Check::Lost, "Orphan"),
        (Check::Loop, loops),
        (Check::Widow, "Widow"),
        (Check::Content, "Base"),
        (Check::Look, "One"),
        (Check::Hit, "Diver"),
        (Check::Touch, "Scrape"),
        (Check::Far, "Runaway"),
        (Check::Near, "Crumbler"),
        (Check::OneOfPair, "Torn"),
        (Check::BothOfPair, "Tossed"),
        (Check::Cross, "Weft"),
        (Check::Crowded, "Push"),
        (Check::Heavy, "Bully"),
        (Check::Close, "Cosy"),
        (Check::Name, "Twin"),
        (Check::Inside, "Cellar"),
        (Check::SamePlace, "Double"),
        (Check::SharedLevel, "Second hall"),
        (Check::Loose, "Adrift"),
        (Check::JumpGone, "Nowhere"),
        (Check::JumpOneWay, "No return"),
        (Check::JumpInside, "Sunken"),
        (Check::JumpMoving, "Drifter"),
        (Check::OutOfReach, "Adrift"),
        (Check::TooFast, "Diver"),
    ];
    planted.sort_unstable();
    assert_eq!(found, planted);
}

/// Times real time, for the orbits and for the days.
fn speeds(orbits: f64, turning: f64) -> Speeds {
    Speeds {
        days: Some(orbits / 86_400.0),
        turn_hours: Some(turning / 3600.0),
    }
}

/// What only a level can make wrong, for the file knows no speed.
#[test]
fn time_that_runs_too_fast_is_found_once_with_the_value_to_set() {
    let system = broken();
    assert_eq!(fast_time(&system, speeds(1.0, 1.0)), None);
    assert_eq!(fast_time(&system, Speeds::default()), None);

    let found = fast_time(&system, speeds(1.0, 360.0)).unwrap();
    assert_eq!(name(&system, &found.body), "Whirl");
    assert_eq!(
        (found.check, found.level()),
        (Check::FastTime, Level::Warning)
    );
    assert!((found.now_km - 360.0).abs() < 1e-9);
    assert_eq!(found.km, 60.0);
    assert_eq!(found.what, "Turn Hours Per Second = 0.01667");
    // The value that is told is a good one.
    let told = Speeds {
        turn_hours: Some(0.01667),
        ..speeds(1.0, 0.0)
    };
    assert_eq!(fast_time(&system, told), None);

    let day_a_second = Speeds {
        days: Some(1.0),
        turn_hours: None,
    };
    let found = fast_time(&system, day_a_second).unwrap();
    assert_eq!(name(&system, &found.body), "Diver");
    assert_eq!(found.what, "Days Per Second = 0.0006944");
}

#[test]
fn time_may_run_faster_where_nothing_gets_away() {
    let (mut system, [planet, moon]) = close_in(149.6e6);
    assert_eq!(fast_time(&system, speeds(60.0, 0.0)), None);
    let found = fast_time(&system, speeds(61.0, 0.0)).unwrap();
    assert_eq!((&found.body, found.km), (&moon, 60.0));

    // Kept as it is, until the level goes at another speed.
    accept(&mut system, &found, "A film");
    let intended = |orbits: f64| fast_time(&system, speeds(orbits, 0.0)).unwrap().intended;
    assert_eq!(intended(61.0).as_deref(), Some("A film"));
    assert_eq!(intended(80.0), None);

    // At a thousandth of the size the two go at 34 m/s: 100 km/s are 2,950 times that.
    system.distance_scale = 0.001;
    assert_eq!(fast_time(&system, speeds(2_900.0, 0.0)), None);
    let found = fast_time(&system, speeds(3_100.0, 0.0)).unwrap();
    assert!((2_900.0..3_000.0).contains(&found.km), "{}", found.km);

    // What is held does not get away, however fast the time is.
    let both = [&planet, &moon];
    for id in both {
        let body = system.bodies.get_mut(id).unwrap();
        body.orbit.as_mut().unwrap().mode = OrbitMode::Held;
    }
    assert_eq!(fast_time(&system, speeds(1e6, 0.0)), None);
}

/// Success measure SC-008.
#[test]
fn the_real_sun_has_neither_errors_nor_warnings() {
    let system = open(include_str!("../../../samples/real_sun.starsystem"));
    let found = check(&system, &BTreeSet::new());
    let bad: Vec<_> = found.iter().filter(|f| f.level() != Level::Info).collect();
    assert!(bad.is_empty(), "{bad:?}");
    // Nor in a level that runs in real time, or at the highest speed that is fine.
    assert_eq!(fast_time(&system, speeds(1.0, 1.0)), None);
    assert_eq!(fast_time(&system, speeds(60.0, 60.0)), None);
    assert!(fast_time(&system, speeds(86_400.0, 1.0)).is_some());
}

#[test]
fn every_fix_puts_its_finding_right() {
    let start = broken();
    for finding in check(&start, &missing()) {
        if finding.fix.is_none() {
            continue;
        }
        let mut system = start.clone();
        assert_eq!(fix(&mut system, &finding, &mut Random::new(1)), Ok(()));
        let same = |f: &Finding| f.check == finding.check && f.body == finding.body;
        let left = check(&system, &missing());
        assert!(!left.iter().any(same), "{finding:?}");
    }
}

#[test]
fn a_locked_body_is_not_moved() {
    let mut system = broken();
    let found = check(&system, &missing());
    let far = found.iter().find(|f| f.check == Check::Far).unwrap();
    system.bodies.get_mut(&far.body).unwrap().locked = true;
    let before = system.clone();
    let stuck = fix(&mut system, far, &mut Random::new(1));
    assert_eq!(stuck, Err(Stuck::Locked("Runaway".to_owned())));
    assert_eq!(system, before);
}

#[test]
fn an_accepted_warning_stays_quiet_until_the_orbit_changes() {
    let mut system = broken();
    let far = |system: &System| {
        let found = check(system, &missing());
        found.into_iter().find(|f| f.check == Check::Far).unwrap()
    };
    let finding = far(&system);
    accept(&mut system, &finding, " A lost moon ");
    assert_eq!(far(&system).intended.as_deref(), Some("A lost moon"));
    let text = cosmos_system::to_text(&system).unwrap();
    assert_eq!(open(&text), system);

    // Along its orbit it may move.
    let body = system.bodies.get_mut(&finding.body).unwrap();
    body.orbit.as_mut().unwrap().phase_deg = 5.0;
    assert!(far(&system).intended.is_some());
    let body = system.bodies.get_mut(&finding.body).unwrap();
    body.orbit.as_mut().unwrap().average_distance_km *= 1.01;
    assert_eq!(far(&system).intended, None);
}

#[test]
fn an_error_cannot_be_accepted() {
    let mut system = broken();
    let found = check(&system, &missing());
    let before = system.clone();
    accept(&mut system, &found[0], "");
    assert_eq!(system, before);
}

#[test]
fn a_smaller_system_is_in_reach_again_and_looks_the_same() {
    let mut system = open(include_str!("../../../samples/real_sun.starsystem"));
    let out = |system: &System| {
        let found = check(system, &BTreeSet::new());
        found.into_iter().find(|f| f.check == Check::OutOfReach)
    };
    let sizes = system.size_scale / system.distance_scale;
    let neptune = system
        .bodies
        .values_mut()
        .find(|body| body.name == "Neptune");
    let orbit = neptune.unwrap().orbit.as_mut().unwrap();
    orbit.average_distance_km = 300.0 * cosmos_system::constants::AU_KM;
    let finding = out(&system).unwrap();
    let others = check(&system, &BTreeSet::new()).len();
    fix(&mut system, &finding, &mut Random::new(1)).unwrap();
    assert_eq!(out(&system), None);
    assert!(system.distance_scale > 0.15, "{}", system.distance_scale);
    assert!((system.size_scale / system.distance_scale - sizes).abs() < 1e-12);
    assert_eq!(check(&system, &BTreeSet::new()).len(), others - 1);
}

/// Two stations that have room at real scale, and a body far out.
fn far_with_stations() -> (System, [BodyId; 2]) {
    let mut system = open(include_str!("../../../samples/outpost.starsystem"));
    let named = |system: &System, name: &str| {
        let mut bodies = system.bodies.values();
        bodies.find(|body| body.name == name).unwrap().id.clone()
    };
    let ids = ["Tessaly Orbital station", "Tessaly Shipyard"].map(|name| named(&system, name));
    let place = system.body(&ids[0]).unwrap().orbit.clone().unwrap();
    // A little further along: room enough for two of a kilometre.
    let mut beside = place.clone();
    beside.phase_deg += (4.0 / place.average_distance_km).to_degrees();
    for (id, orbit) in ids.iter().zip([place, beside]) {
        let body = system.bodies.get_mut(id).unwrap();
        body.orbit = Some(orbit);
        body.structure.as_mut().unwrap().longest_side_m = Some(1000.0);
    }
    let brask = named(&system, "Brask");
    let orbit = system.bodies.get_mut(&brask).unwrap().orbit.as_mut();
    orbit.unwrap().average_distance_km = 700.0 * cosmos_system::constants::AU_KM;
    (system, ids)
}

#[test]
fn a_smaller_system_leaves_its_stations_room_and_trips_as_long() {
    let (mut system, ids) = far_with_stations();
    let before = system.clone();
    let find = |system: &System| {
        let found = check(system, &BTreeSet::new());
        found.into_iter().find(|f| f.check == Check::OutOfReach)
    };
    // Only the scale would leave the two in each other.
    let mut scaled = system.clone();
    crate::simple::scale::set_scales(&mut scaled, 0.08, 0.08);
    let crowded = crowded_since(&before, &scaled);
    assert!(crowded
        .iter()
        .any(|f| f.check == Check::SamePlace && ids.contains(&f.body)));
    let finding = find(&system).unwrap();
    fix(&mut system, &finding, &mut Random::new(1)).unwrap();
    assert_eq!(find(&system), None);
    assert_eq!(crowded_since(&before, &system), []);
    let [now, then] = [&system, &before].map(|system| system.travel_seconds(1e8).unwrap());
    assert!((now / then - 1.0).abs() < 1e-6);
}

#[test]
fn locks_do_not_stop_a_change_of_scale() {
    let (mut system, _) = far_with_stations();
    for body in system.bodies.values_mut() {
        body.locked = true;
    }
    let bodies = system.bodies.clone();
    let found = check(&system, &BTreeSet::new());
    let finding = found.iter().find(|f| f.check == Check::OutOfReach);
    fix(&mut system, finding.unwrap(), &mut Random::new(1)).unwrap();
    assert!(system.distance_scale < 0.1);
    assert_eq!(system.bodies, bodies, "what is locked stays");
}

#[test]
fn game_scales_count_for_what_touches() {
    let mut system = open(include_str!("../../../samples/real_sun.starsystem"));
    system.size_scale = 100.0;
    let found = check(&system, &BTreeSet::new());
    let hit = found.iter().find(|f| f.check == Check::Hit).unwrap();
    assert_eq!(name(&system, &hit.body), "Mercury");
}

/// A star like the Sun with an earth at `km`, and a moon round that.
fn close_in(km: f64) -> (System, [BodyId; 2]) {
    let mut system = System::empty("Hot");
    let ids = ["star", "planet", "moon"].map(BodyId::new);
    let mut star = Body::new(ids[0].clone(), "Star", Kind::Star);
    (star.radius_km, star.mass_kg) = (Some(695_700.0), Some(1.989e30));
    system.insert(star);
    for (at, kind, km, mass) in [
        (1, Kind::Planet, km, 5.97e24),
        (2, Kind::Moon, 30_000.0, 7e20),
    ] {
        let mut body = Body::new(ids[at].clone(), format!("Body {at}"), kind);
        (body.radius_km, body.mass_kg) = (Some(6371.0 / at as f64), Some(mass));
        body.parent = Some(ids[at - 1].clone());
        body.orbit = Some(cosmos_system::Orbit::circle(km, 0.0));
        system.insert(body);
    }
    let [_, planet, moon] = ids;
    (system, [planet, moon])
}

fn fast(system: &System) -> Vec<Finding> {
    let mut found = check(system, &BTreeSet::new());
    found.retain(|finding| finding.check == Check::TooFast);
    found
}

#[test]
fn what_nobody_could_land_on_is_told_with_its_speed() {
    // The Earth's 29.8 km/s are fine. At a hundredth of the distance they are 298.
    assert!(fast(&close_in(149.6e6).0).is_empty());
    let (mut system, [planet, moon]) = close_in(1.496e6);
    let found = fast(&system);
    // The moon is fast only because of its planet.
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].body, planet);
    assert!((found[0].now_km - 297.8).abs() < 0.5, "{}", found[0].now_km);

    // Accepted, until something changes how fast it is.
    accept(&mut system, &found[0], "A dare");
    assert!(fast(&system)[0].intended.is_some());
    system.distance_scale = 0.5;
    assert!(fast(&system)[0].intended.is_none());
    // In a small system everything is as much slower.
    system.distance_scale = 0.1;
    assert!(fast(&system).is_empty());

    // Nobody lands on gas, but on its moon, which only its planet could slow down.
    system.distance_scale = 1.0;
    let body = system.bodies.get_mut(&planet).unwrap();
    let halcyon = open(include_str!("../../../samples/halcyon.starsystem"));
    body.surface = halcyon.bodies.values().find_map(|body| {
        let surface = body.surface.clone()?;
        (surface.class == SurfaceClass::GasGiant).then_some(surface)
    });
    let found = fast(&system);
    assert_eq!((&found[0].body, found[0].fix), (&moon, None));
    assert_eq!(found.len(), 1);
}

#[test]
fn a_long_orbit_counts_where_it_is_fastest() {
    let (mut system, [planet, _]) = close_in(20.0e6);
    assert!(fast(&system).is_empty());
    let body = system.bodies.get_mut(&planet).unwrap();
    body.orbit.as_mut().unwrap().roundness = 0.5;
    // 81.5 km/s on the average, and 1.73 times that at the near end.
    let speed = fast(&system)[0].now_km;
    assert!((speed - 141.0).abs() < 1.0, "{speed}");
    let state = system.state(&planet, 0.0).unwrap();
    assert!((state.velocity_km_s.length() - speed).abs() < 1e-6);
}

#[test]
fn more_moving_bodies_than_there_are_spaces_are_counted() {
    let (mut system, [planet, moon]) = close_in(149.6e6);
    let count = |system: &System| {
        let found = check(system, &BTreeSet::new());
        let many = found.into_iter().find(|f| f.check == Check::TooMany);
        many.map(|finding| (finding.now_km, finding.level()))
    };
    let one = system.body(&moon).unwrap().clone();
    // With the planet and its moon: 255.
    for at in 0..253 {
        let mut more = one.clone();
        more.id = BodyId::new(format!("more{at}"));
        // What stands still beside a planet that moves is moved as well.
        more.orbit.as_mut().unwrap().mode = OrbitMode::Held;
        system.insert(more);
    }
    assert_eq!(count(&system), None);
    let mut last = one;
    last.id = BodyId::new("last");
    system.insert(last);
    assert_eq!(count(&system), Some((256.0, Level::Info)));
    // What stands on the ground is carried and needs no space.
    let mut based = system.clone();
    let id = BodyId::new("last");
    let mut base = Body::new(id.clone(), "Base", Kind::Structure);
    base.parent = Some(planet.clone());
    base.structure = Some(cosmos_system::Structure {
        ground: Some(Default::default()),
        ..Default::default()
    });
    based.insert(base);
    assert!(based.stands_on(based.body(&id).unwrap()).is_some());
    assert_eq!(count(&based), None);
    let body = system.bodies.get_mut(&planet).unwrap();
    body.orbit.as_mut().unwrap().mode = OrbitMode::Held;
    assert_eq!(count(&system), None);
}
