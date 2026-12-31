//! A level that works out only the bodies somebody could tell apart.

use cosmos_system::constants::*;
use cosmos_system::model::{Ground, Spin, Structure};
use cosmos_system::needed::{Left, Times, Watch, LARGE, OFF};
use cosmos_system::{Body, BodyId, Kind, Orbit, System};
use glam::DVec3;
use std::collections::{BTreeMap, BTreeSet};

fn id(text: &str) -> BodyId {
    BodyId::new(text)
}

/// A star with 10 planets of 30 moons each: 311 bodies.
fn large_system() -> System {
    let mut system = System::with_one_star("Large", id("sun"));
    for planet in 0..10 {
        let name = format!("p{planet}");
        let far = 0.4 * 1.7f64.powi(planet);
        let mut body = Body::new(id(&name), &name, Kind::Planet);
        body.parent = Some(id("sun"));
        body.orbit = Some(Orbit::circle(far * AU_KM, 137.5 * f64::from(planet)));
        body.radius_km = Some(6_000.0 + 6_000.0 * f64::from(planet));
        body.mass_kg = Some(EARTH_MASS_KG * 3f64.powi(planet.min(5)));
        system.insert(body);
        for moon in 0..30 {
            let own = format!("{name}m{moon}");
            let mut body = Body::new(id(&own), &own, Kind::Moon);
            body.parent = Some(id(&name));
            let mut orbit = Orbit::circle(2.0e5 + 5.0e4 * f64::from(moon), 77.0 * f64::from(moon));
            orbit.roundness = 0.2;
            body.orbit = Some(orbit);
            body.radius_km = Some(300.0);
            body.mass_kg = Some(1e20);
            system.insert(body);
        }
    }
    system
}

/// A level that shows `system` round the star and is asked frame by frame, as
/// `systems/component/src/sync.rs` does it.
struct Level {
    system: System,
    watch: Watch,
    shown: BTreeMap<BodyId, (DVec3, DVec3, f64)>,
    days_per_second: f64,
    asked: BTreeSet<BodyId>,
}

impl Level {
    fn new(system: System, days_per_second: f64) -> Self {
        let watch = Watch::new(&system, system.body(&id("sun")).unwrap(), |_| false);
        Self {
            watch,
            system,
            shown: BTreeMap::new(),
            days_per_second,
            asked: BTreeSet::new(),
        }
    }

    fn exact(&self, body: &BodyId, seconds: f64) -> (DVec3, DVec3) {
        let days = seconds * self.days_per_second;
        let state = self.system.state(body, days).unwrap();
        // Speeds in the game are as much faster as its time is.
        let faster = self.days_per_second * SECONDS_PER_DAY;
        (
            state.position_km * 1000.0,
            state.velocity_km_s * 1000.0 * faster,
        )
    }

    fn step(&mut self, eyes: &[DVec3], seconds: f64) -> BTreeSet<BodyId> {
        let now = Times {
            days: seconds * self.days_per_second,
            seconds,
            ..Times::default()
        };
        let needed = self.watch.needed(eyes, now, &self.asked);
        for one in &needed {
            let (place_m, speed) = self.exact(one, seconds);
            self.shown.insert(one.clone(), (place_m, speed, seconds));
            let radius_m = self.system.body(one).unwrap().radius_km.unwrap_or(0.0) * 1000.0;
            let coasts_m_s = speed.length();
            let left = Left {
                place_m,
                radius_m,
                coasts_m_s,
            };
            self.watch.worked_out(one, left, now);
        }
        needed
    }

    /// Where the engine shows a body: it goes on by itself since it was put.
    fn shown_at(&self, body: &BodyId, seconds: f64) -> DVec3 {
        let (place, speed, at) = self.shown[body];
        place + speed * (seconds - at)
    }
}

const REAL_TIME: f64 = 1.0 / SECONDS_PER_DAY;

/// Runs ten seconds near a planet and says how many bodies were worked out in a frame.
/// Nobody may see that others were not.
fn play(days_per_second: f64) -> f64 {
    let mut level = Level::new(large_system(), days_per_second);
    let near = id("p2");
    let mut worked = 0;
    for frame in 0..600 {
        let seconds = f64::from(frame) / 60.0;
        let eye = level.exact(&near, seconds).0 + DVec3::Y * 3.0e7;
        let needed = level.step(&[eye], seconds);
        worked += if frame == 0 { 0 } else { needed.len() };
        assert!(needed.contains(&near));
        for body in level.system.bodies.keys() {
            let exact = level.exact(body, seconds).0;
            let (away, off) = (
                exact.distance(eye),
                exact.distance(level.shown_at(body, seconds)),
            );
            assert!(off <= OFF * away, "{body}: {off} m off, {away} m away");
            let radius_m = level.system.body(body).unwrap().radius_km.unwrap_or(0.0) * 1000.0;
            assert!(
                off == 0.0 || radius_m <= LARGE * away,
                "{body} is large and not exact"
            );
        }
    }
    f64::from(worked as u32) / 599.0
}

#[test]
fn few_bodies_are_worked_out_and_nobody_can_tell() {
    let real = play(REAL_TIME);
    // The planet, its star, and the moons that are near or large.
    println!("real time: {real:.1} of 311 bodies in a frame");
    assert!(real < 20.0, "{real}");
}

#[test]
fn fast_time_saves_less_and_is_as_right() {
    let fast = play(1.0);
    println!("a day a second: {fast:.1} of 311 bodies in a frame");
    assert!(fast < 311.0 * 0.6, "{fast}");
}

#[test]
fn a_body_is_exact_the_moment_somebody_is_there() {
    let mut level = Level::new(large_system(), REAL_TIME);
    let here = level.exact(&id("p1"), 0.0).0 + DVec3::Y * 2.0e7;
    let all = level.step(&[here], 0.0);
    assert_eq!(all.len(), level.system.bodies.len());
    // Ten hours pass at once, and a ship comes out beside another planet's moon.
    let (moon, seconds) = (id("p7m3"), 36_000.0);
    assert!(!level.step(&[here], 1.0).contains(&moon));
    let there = level.exact(&moon, seconds).0 + DVec3::X * 1.0e6;
    let needed = level.step(&[there], seconds);
    assert!(needed.contains(&moon) && needed.contains(&id("p7")) && needed.contains(&id("sun")));
    assert_eq!(
        level.shown_at(&moon, seconds),
        level.exact(&moon, seconds).0
    );
    // Another player counts as much as the first.
    let both = level.step(&[here, there], seconds + 1.0);
    assert!(both.contains(&moon) && both.contains(&id("p1")));
}

#[test]
fn what_is_asked_for_comes_with_its_parents() {
    let mut level = Level::new(large_system(), REAL_TIME);
    let eye = [level.exact(&id("p1"), 0.0).0];
    level.step(&eye, 0.0);
    assert!(!level.step(&eye, 1.0).contains(&id("p8m1")));
    level.asked.insert(id("p8m1"));
    let needed = level.step(&eye, 2.0);
    assert!(needed.contains(&id("p8m1")) && needed.contains(&id("p8")));
    assert!(!needed.contains(&id("p8m2")));
}

#[test]
fn without_anybody_who_looks_all_are_needed() {
    let mut level = Level::new(large_system(), REAL_TIME);
    level.step(&[], 0.0);
    assert_eq!(level.step(&[], 1.0).len(), 311);
}

#[test]
fn what_stands_on_a_planet_goes_with_it() {
    let mut system = large_system();
    for (name, on, content) in [
        ("base", "p7", None),
        ("town", "p5", Some("scene/town.level")),
    ] {
        let mut body = Body::new(id(name), name, Kind::Structure);
        body.parent = Some(id(on));
        body.structure = Some(Structure {
            ground: Some(Ground::default()),
            ..Structure::default()
        });
        body.content = content.map(str::to_owned);
        system.insert(body);
    }
    let mut level = Level::new(system, REAL_TIME);
    let at = |level: &Level, body: &str| level.exact(&id(body), 0.0).0 + DVec3::Y * 1.0e8;
    let (far, near) = (at(&level, "p1"), at(&level, "p7"));
    level.step(&[far], 0.0);
    let needed = level.step(&[far], 1.0);
    assert!(!needed.contains(&id("base")));
    // Nobody knows how large a linked level is, so it and its planet always count.
    assert!(needed.contains(&id("town")) && needed.contains(&id("p5")));
    assert!(level.step(&[near], 2.0).contains(&id("base")));
}

#[test]
fn the_turning_ground_under_the_middle_moves_everything_else() {
    let mut system = large_system();
    let mut base = Body::new(id("base"), "Base", Kind::Structure);
    base.parent = Some(id("p2"));
    base.structure = Some(Structure {
        ground: Some(Ground::default()),
        ..Structure::default()
    });
    system.insert(base);
    let planet = system.bodies.get_mut(&id("p2")).unwrap();
    // The orbits say nothing here: only the turning moves what is seen.
    planet.spin = Some(Spin {
        day_hours: 10.0,
        axial_tilt_deg: 0.0,
        start_deg: 0.0,
        tidally_locked: false,
        other: Default::default(),
    });
    let far = id("p8");
    let is_needed = |turns: bool, hours: f64| {
        let origin = system.body(&id("base")).unwrap();
        let mut watch = Watch::new(&system, origin, |_| turns);
        for body in system.bodies.keys() {
            let seen = system.game_position_m(body, &origin.id, 0.0).unwrap();
            let left = Left {
                place_m: seen,
                radius_m: 1.0,
                coasts_m_s: 0.0,
            };
            watch.worked_out(body, left, Times::default());
        }
        let now = Times {
            turn_hours: hours,
            ..Times::default()
        };
        let needed = watch.needed(&[DVec3::ZERO], now, &BTreeSet::new());
        needed.contains(&far)
    };
    // 18,000 km to the middle: a quarter turn moves p8 by 25,000 km, at 27 AU nothing.
    assert!(!is_needed(true, 2.5));
    assert!(is_needed(true, 500.0));
    assert!(!is_needed(false, 500.0));
}
