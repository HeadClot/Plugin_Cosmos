use super::*;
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
    ];
    planted.sort_unstable();
    assert_eq!(found, planted);
}

/// Success measure SC-008.
#[test]
fn the_real_sun_has_neither_errors_nor_warnings() {
    let system = open(include_str!("../../../samples/real_sun.starsystem"));
    let found = check(&system, &BTreeSet::new());
    let bad: Vec<_> = found.iter().filter(|f| f.level() != Level::Info).collect();
    assert!(bad.is_empty(), "{bad:?}");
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
