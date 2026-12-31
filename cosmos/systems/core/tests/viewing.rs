//! Time and places while somebody looks at a system that is not played.

use cosmos_system::viewing::{Pose, Ride, Shown, ViewClock, MOST_DAYS};
use cosmos_system::BodyId;
use glam::{DQuat, DVec3};

#[test]
fn a_second_is_a_second_however_many_look() {
    let mut clock = ViewClock::default();
    clock.play(1);
    clock.look(5.0);
    // The map and two viewports.
    for frame in 1..=30 {
        clock.look(5.0 + f64::from(frame) / 30.0);
    }
    assert!((clock.days() - 10.0).abs() < 1e-9);
    assert!((clock.seconds() - 1.0).abs() < 1e-9);
    // Nobody looked for an hour.
    clock.look(3_600.0);
    assert!(clock.days() < 13.0);
    clock.play(-1);
    clock.look(3_600.2);
    assert!((clock.days() - 10.5).abs() < 1e-6);
}

#[test]
fn levels_show_the_time_from_play_until_the_way_back() {
    let mut clock = ViewClock::default();
    clock.go_to(40.0);
    clock.play(0);
    assert!(!clock.is_in_levels(), "only the map was moved to a day");
    clock.play(1);
    clock.step(0.1);
    clock.play(0);
    assert!(clock.is_in_levels(), "a pause leaves it as it is");
    clock.leave_levels();
    assert!(!clock.is_in_levels() && clock.days() == 41.0);
    clock.play(1);
    clock.step(0.1);
    clock.go_back();
    assert!(!clock.is_in_levels() && !clock.runs());
    assert_eq!((clock.days(), clock.seconds()), (0.0, 0.0));
}

#[test]
fn time_stands_still_while_held_and_ends_somewhere() {
    let mut clock = ViewClock::default();
    clock.play(1);
    clock.hold(true);
    assert!(!clock.step(0.1));
    assert_eq!(clock.days(), 0.0);
    clock.hold(false);
    clock.set_speed(f64::NAN);
    assert_eq!(clock.speed(), 10.0);
    clock.set_speed(1e12);
    assert!(!clock.step(1.0));
    assert_eq!((clock.days(), clock.way()), (MOST_DAYS, 0));
    clock.go_to(f64::INFINITY);
    assert_eq!(clock.days(), MOST_DAYS);
}

fn id(name: &str) -> BodyId {
    BodyId::new(name)
}

/// A planet of 10 m that goes round in 100 s and turns in 7 s, with a moon of 1 m.
fn truth(name: &str, time: f64) -> Pose {
    let round = |away: f64, seconds: f64| {
        DQuat::from_rotation_y(std::f64::consts::TAU * time / seconds) * (DVec3::X * away)
    };
    let planet = round(1_000.0, 100.0);
    match name {
        "planet" => Pose {
            at: planet,
            turn: DQuat::from_rotation_y(std::f64::consts::TAU * time / 7.0),
        },
        "moon" => Pose {
            at: planet + round(60.0, 9.0),
            turn: DQuat::IDENTITY,
        },
        _ => Pose::NONE,
    }
}

struct Level {
    ride: Ride,
    moved: Option<Pose>,
    time: f64,
}

impl Level {
    fn shown(&self, name: &str) -> Pose {
        let truth = truth(name, self.time);
        self.moved.map_or(truth, |moved| moved.around(&truth))
    }

    /// One frame: the camera is looked at in what is shown, and then time goes on.
    fn frame(&mut self, eye: DVec3, time: f64) {
        let body = |name: &str, radius_m: f64| Shown {
            id: id(name),
            pose: self.shown(name),
            radius_m,
        };
        let bodies = [body("star", 100.0), body("planet", 10.0), body("moon", 1.0)];
        self.ride.follow(eye, &bodies, time);
        self.time = time;
        self.moved = self.ride.moves(|id| Some(truth(id.as_str(), time)));
    }
}

fn level() -> Level {
    Level {
        ride: Ride::default(),
        moved: None,
        time: 0.0,
    }
}

fn close(a: &Pose, b: &Pose) -> bool {
    a.at.distance(b.at) < 1e-6 && a.turn.angle_between(b.turn) < 1e-6
}

#[test]
fn the_ground_under_a_near_camera_stands_still() {
    let mut level = level();
    let eye = DVec3::new(1_000.0, 0.0, 15.0);
    for frame in 0..5_000 {
        level.frame(eye, f64::from(frame) * 0.016);
        assert!(close(&level.shown("planet"), &truth("planet", 0.0)));
    }
    // The rest is where it is seen from the turning ground.
    let from_ground = |level: &Level, a: &str| {
        let ground = level.shown("planet");
        ground.turn.inverse() * (level.shown(a).at - ground.at)
    };
    let (now, planet) = (level.time, truth("planet", level.time));
    let star = planet.turn.inverse() * (truth("star", now).at - planet.at);
    assert!(from_ground(&level, "star").distance(star) < 1e-6);
}

#[test]
fn a_far_camera_moves_nothing() {
    let mut level = level();
    level.frame(DVec3::new(0.0, 500.0, 0.0), 30.0);
    assert!(level.moved.is_none() && level.ride.on().is_none());
}

#[test]
fn nothing_jumps_when_a_ride_begins_or_ends() {
    let mut level = level();
    level.frame(DVec3::Y * 500.0, 20.0);
    let before = level.shown("planet");
    let near = before.at + DVec3::Y * 20.0;
    level.frame(near, 20.0);
    assert_eq!(level.ride.on().unwrap().0, &id("planet"));
    assert!(close(&level.shown("planet"), &before));
    level.frame(near, 33.0);
    assert!(close(&level.shown("planet"), &before));
    // A little too far is not far yet.
    level.frame(before.at + DVec3::Y * 32.0, 33.0);
    assert!(level.ride.on().is_some());
    let star = level.shown("star");
    level.frame(before.at + DVec3::Y * 34.0, 33.0);
    assert!(level.ride.on().is_none());
    assert!(close(&level.shown("star"), &star));
    assert!(close(&level.shown("planet"), &before));
}

#[test]
fn a_moon_takes_over_when_it_is_clearly_nearer() {
    let mut level = level();
    let planet = level.shown("planet").at;
    level.frame(planet + DVec3::X * 29.0, 0.0);
    assert_eq!(level.ride.on().unwrap().0, &id("planet"));
    let moon = level.shown("moon").at;
    level.frame(moon + DVec3::Y * 2.0, 0.0);
    assert_eq!(level.ride.on().unwrap().0, &id("moon"));
}

#[test]
fn the_nearest_ground_counts_and_not_the_largest_body() {
    let body = |name: &str, at: DVec3, radius_m: f64| Shown {
        id: id(name),
        pose: Pose { at, ..Pose::NONE },
        radius_m,
    };
    let bodies = [
        body("star", DVec3::ZERO, 700.0),
        body("planet", DVec3::X * 1_000.0, 2.0),
    ];
    let mut ride = Ride::default();
    // 1.4 radii from the star, and 2.5 from the planet.
    ride.follow(DVec3::new(1_000.0, 5.0, 0.0), &bodies, 0.0);
    assert_eq!(ride.on().unwrap().0, &id("planet"));
}

#[test]
fn a_body_waits_for_a_camera_that_was_sent_there() {
    let mut level = level();
    let far = DVec3::Y * 5_000.0;
    level.frame(far, 10.0);
    let there = level.shown("planet");
    let body = Shown {
        id: id("planet"),
        pose: there,
        radius_m: 10.0,
    };
    level.ride.wait_at(&body, 11.0);
    level.frame(far, 10.5);
    assert!(close(&level.shown("planet"), &there));
    // It looks from 4 radii, farther than a camera that came by itself could.
    for time in [10.9, 11.5, 40.0] {
        level.frame(there.at + DVec3::Y * 40.0, time);
        assert!(close(&level.shown("planet"), &there), "at {time}");
    }
    level.frame(there.at + DVec3::Y * 50.0, 41.0);
    assert!(level.ride.on().is_none());

    // One that never comes.
    level.ride.wait_at(&body, 42.0);
    level.frame(far, 43.0);
    assert!(level.ride.on().is_none());
}

#[test]
fn a_ride_ends_with_its_body() {
    let mut level = level();
    level.frame(DVec3::new(1_000.0, 0.0, 15.0), 5.0);
    let moved = level.moved;
    assert_eq!(level.ride.moves(|_| None), moved);
    assert!(level.ride.on().is_none());
}
