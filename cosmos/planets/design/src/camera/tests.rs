use std::time::Instant;

use cosmos_planet::Recipe;

use super::*;

const LENS: Lens = Lens {
    fov_y: PI / 4.0,
    aspect: 1.6,
};
const RADII: [f64; 4] = [1e3, 5e4, 1.2e6, 6.4e6];

fn temperate(radius: f64) -> Ground {
    let text = include_str!("../../../world/starts/temperate.planet");
    let mut recipe = cosmos_planet::from_text(text).unwrap().recipe;
    // As a designer of a small planet has it.
    let share = (radius / 1.2e6).min(1.0);
    recipe.land.relief_m *= share;
    for biome in recipe.biomes.values_mut() {
        biome.ground.height_m *= share.max(0.01);
        biome.ground.size_m *= share.max(0.01);
    }
    Ground::new(&recipe, radius, None)
}

fn smooth(radius: f64) -> Ground {
    Ground::new(&Recipe::bare(), radius, None)
}

/// Places all over the planet.
fn places(count: usize) -> impl Iterator<Item = DVec3> {
    (0..count).map(move |n| {
        let y = 1.0 - 2.0 * (n as f64 + 0.5) / count as f64;
        let (sin, cos) = (n as f64 * 2.399963).sin_cos();
        let level = (1.0 - y * y).sqrt();
        DVec3::new(sin * level, y, cos * level)
    })
}

/// Eye height to far away.
fn heights(ground: &Ground) -> impl Iterator<Item = f64> {
    let times = ground.radius() * 4.0 / EYE;
    (0..=8).map(move |n| EYE * times.powf(f64::from(n) / 8.0))
}

fn cameras(ground: &Ground) -> Vec<Camera> {
    let mut out = Vec::new();
    for (n, height) in heights(ground).enumerate() {
        for (m, up) in places(12).enumerate() {
            let mut camera = Camera::seen_from(up, height);
            camera.heading = (n * 5 + m) as f64 * 0.7 - 3.0;
            camera.lean = [0.0, -0.6, 0.5, 1.0][(n + m) % 4];
            out.push(camera);
        }
    }
    out
}

fn picture() -> impl Iterator<Item = [f64; 2]> {
    let steps = || [0.02, 0.3, 0.5, 0.65, 0.95].into_iter();
    steps().flat_map(move |x| steps().map(move |y| [x, y]))
}

fn off(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

#[test]
fn a_picked_place_is_seen_where_it_was_picked() {
    for ground in RADII.iter().flat_map(|r| [smooth(*r), temperate(*r)]) {
        let mut hits = 0;
        for camera in cameras(&ground) {
            for at in picture() {
                let Some(up) = camera.pick(&ground, at, LENS) else {
                    continue;
                };
                hits += 1;
                let back = camera.project(&ground, up, LENS);
                let back = back.unwrap_or_else(|| panic!("hidden: {camera:?} {at:?}"));
                assert!(off(back, at) < 1e-5, "{at:?} {back:?} {camera:?}");
            }
        }
        assert!(hits > 800, "{hits}");
    }
}

#[test]
fn a_place_below_is_straight_ahead() {
    for radius in RADII {
        let ground = temperate(radius);
        for up in places(20) {
            let camera = Camera::seen_from(up, radius * 2.0);
            let pose = camera.pose(&ground);
            let place = pose.centre + pose.rotation * (up * radius);
            assert!(place.x.hypot(place.y) < radius * 1e-9, "{place}");
            assert!(place.z < 0.0);
            let above = pose.rotation * DVec3::Y;
            assert!(above.y > 0.0 && above.x.abs() < 1e-9, "north is up");
        }
    }
}

#[test]
fn the_horizon_is_level() {
    let ground = smooth(1e6);
    let mut camera = Camera::landed(DVec3::new(0.3, 0.5, 0.2));
    camera.turn(&ground, [1.0, 0.1]);
    let up = {
        let pose = camera.pose(&ground);
        pose.rotation * camera.above()
    };
    assert!(up.x.abs() < 1e-12 && up.y > 0.9);
}

#[test]
fn the_whole_planet_is_in_the_picture() {
    for aspect in [0.5, 1.0, 2.5] {
        let lens = Lens { aspect, ..LENS };
        let ground = temperate(1.2e6);
        let camera = Camera::whole(&ground, lens);
        assert!(camera.pick(&ground, [0.5, 0.5], lens).is_some());
        for edge in [[0.0, 0.5], [1.0, 0.5], [0.5, 0.0], [0.5, 1.0]] {
            assert_eq!(camera.pick(&ground, edge, lens), None);
        }
    }
}

#[test]
fn a_dragged_place_is_under_the_pointer() {
    for ground in RADII.iter().flat_map(|r| [smooth(*r), temperate(*r)]) {
        let (mut held, mut lost) = (0, 0);
        for camera in cameras(&ground) {
            if camera.above().y.abs() > 0.8 {
                continue;
            }
            for [from, to] in [
                [[0.5, 0.6], [0.52, 0.63]],
                [[0.4, 0.8], [0.45, 0.72]],
                [[0.6, 0.55], [0.5, 0.75]],
            ] {
                let both = [from, to].map(|at| camera.held(&ground, at, LENS));
                let [Some(place), Some(_)] = both else {
                    continue;
                };
                let mut after = camera;
                after.drag(&ground, from, to, LENS);
                assert_eq!(
                    (after.heading, after.height),
                    (camera.heading, camera.height)
                );
                // Without asking whether a hill hides it now.
                let eye = after.place * after.eye(&ground);
                let [right, up, look] = after.axes(&ground);
                let way = place - eye;
                let [side, high] = LENS.reach();
                let at = [
                    0.5 + way.dot(right) / way.dot(look) / side * 0.5,
                    0.5 - way.dot(up) / way.dot(look) / high * 0.5,
                ];
                if off(at, to) < 1e-5 {
                    held += 1;
                } else {
                    lost += 1;
                }
            }
        }
        println!(
            "{} {:?}: {held} held, {lost} not",
            ground.radius(),
            ground.range()
        );
        assert!(held > 60 && lost * 25 <= held, "{held} {lost}");
    }
}

#[test]
fn a_drag_past_the_edge_still_turns_the_planet() {
    let ground = temperate(1.2e6);
    let start = Camera::whole(&ground, LENS);
    let mut camera = start;
    camera.drag(&ground, [0.02, 0.5], [0.07, 0.5], LENS);
    // To the right in the picture, so the eye goes west.
    let [east, _] = compass(start.place);
    assert!(
        (-0.8..-0.05).contains(&camera.place.dot(east)),
        "{camera:?}"
    );
}

#[test]
fn a_drag_does_not_spin_at_a_pole() {
    for height in [2.0, 1e3, 1e5, 3e6] {
        let ground = temperate(1.2e6);
        for start in [DVec3::Y, DVec3::NEG_Y, DVec3::new(0.02, 1.0, 0.01)] {
            let mut camera = Camera::seen_from(start, height);
            for n in 0..60 {
                let before = camera;
                let x = 0.3 + 0.01 * f64::from(n % 40);
                camera.drag(&ground, [x, 0.6], [x + 0.01, 0.63], LENS);
                let spin = wrapped(longitude(camera.place) - longitude(before.place));
                let far = before.place.distance(camera.place);
                assert!(spin.abs() < 0.5, "{spin} at {height}");
                assert!(far < 0.3 && camera.place.is_normalized());
            }
        }
    }
}

fn longitude(up: DVec3) -> f64 {
    up.x.atan2(up.z)
}

#[test]
fn in_and_out_again_returns() {
    for ground in [smooth(1.2e6), temperate(1.2e6), temperate(6.4e6)] {
        for up in places(9).chain([DVec3::Y]) {
            for at in [[0.5, 0.5], [0.4, 0.62]] {
                // North stays up, so it cannot hold a place beside a pole.
                if up.y == 1.0 && at != [0.5, 0.5] {
                    continue;
                }
                let start = Camera::seen_from(up, ground.radius());
                let mut camera = start;
                for _ in 0..30 {
                    camera.zoom(&ground, 1.0, at, LENS);
                }
                assert!(camera.height < start.height * 0.002);
                for _ in 0..30 {
                    camera.zoom(&ground, -1.0, at, LENS);
                }
                assert!((camera.height / start.height - 1.0).abs() < 1e-9);
                let far = camera.place.distance(start.place);
                assert!(far < 1e-3, "{far} {at:?} {up}");
            }
        }
    }
}

#[test]
fn the_place_under_the_pointer_stays_there_on_the_way_down() {
    let ground = temperate(1.2e6);
    for up in places(10).filter(|up| up.y.abs() < 0.9) {
        let mut camera = Camera::seen_from(up, 1e6);
        let at = [0.45, 0.7];
        let place = camera.pick(&ground, at, LENS).unwrap();
        while camera.height > 1e4 {
            camera.zoom(&ground, 1.0, at, LENS);
            let now = camera.project(&ground, place, LENS).unwrap();
            assert!(off(now, at) < 1e-3, "{now:?} at {}", camera.height);
        }
        camera.zoom(&ground, 100.0, at, LENS);
        assert_eq!(camera.height, EYE);
    }
}

#[test]
fn the_eye_is_above_the_ground_around_it() {
    let ground = temperate(1.2e6);
    let radius = ground.radius();
    let all = ground.near(DVec3::ZERO, 2.0);
    let mut high = 0;
    let lands = places(3000).filter(|up| surface(&ground, &all, *up) > radius + 2500.0);
    for up in lands.take(60) {
        high += 1;
        let mut camera = Camera::landed(up);
        for _ in 0..20 {
            camera.drag(&ground, [0.5, 0.7], [0.52, 0.9], LENS);
            let eye = camera.eye(&ground);
            let [east, north] = compass(camera.place);
            for n in 0..40 {
                let (sin, cos) = f64::from(n).sin_cos();
                let by = (east * sin + north * cos) * (f64::from(n) / 40.0 / radius);
                let there = (camera.place + by).normalize();
                let free = eye - surface(&ground, &all, there);
                assert!(free > 0.4, "{free}");
            }
        }
    }
    assert!(high > 20, "{high} mountains");
}

#[test]
fn it_looks_down_from_far_and_ahead_on_the_ground() {
    for radius in RADII {
        let ground = smooth(radius);
        let tilt = |height, lean| {
            let camera = Camera::seen_from(DVec3::X, height);
            Camera { lean, ..camera }.tilt(&ground).to_degrees()
        };
        assert!((80.0..85.0).contains(&tilt(EYE, 0.0)));
        assert!(tilt(EYE, 1.0) < 106.0 && tilt(EYE, -1.0) == 0.0);
        let mut last = 90.0;
        for height in heights(&ground) {
            let now = tilt(height, 0.0);
            assert!(now <= last);
            last = now;
        }
        assert!(last < 1e-9 && tilt(radius * 3.0, 1.0) < 1e-9);
    }
}

#[test]
fn turning_up_and_down_has_no_dead_way() {
    let ground = smooth(1.2e6);
    let mut camera = Camera::landed(DVec3::X);
    camera.turn(&ground, [0.0, -9.0]);
    let most = camera.tilt(&ground);
    camera.turn(&ground, [0.0, 0.1]);
    assert!((most - camera.tilt(&ground) - 0.1).abs() < 1e-3);
    // Nothing that cannot be seen is kept for later.
    let far = Camera::seen_from(DVec3::X, 4e6);
    let mut turned = far;
    turned.turn(&ground, [0.0, 0.5]);
    assert_eq!(turned, far);
}

#[test]
fn a_flight_begins_and_ends_where_it_should() {
    for ground in RADII.map(temperate) {
        let all = cameras(&ground);
        for (n, from) in all.iter().enumerate() {
            let to = all[(n * 31 + 17) % all.len()];
            let flight = Flight::new(&ground, *from, to);
            assert_eq!(flight.at(0.0), (*from, false));
            assert_eq!(flight.at(flight.seconds), (to, true));
            assert!((0.6..=1.8).contains(&flight.seconds));
            let near = |a: Camera, b: Camera, what| {
                let low = a.height.min(b.height);
                let far = a.place.distance(b.place) * ground.radius();
                assert!(far < low * 0.05, "{what}: {far} m of {low}, {a:?} {b:?}");
                assert!(
                    (a.height / b.height).ln().abs() < 0.05,
                    "{what} {a:?} {b:?}"
                );
                assert!(
                    wrapped(a.heading - b.heading).abs() < 0.05,
                    "{what} {a:?} {b:?}"
                );
            };
            near(flight.at(1e-5).0, *from, "start");
            near(flight.at(flight.seconds - 1e-5).0, to, "end");
        }
    }
}

#[test]
fn a_long_flight_rises_and_does_not_spin_at_a_pole() {
    let ground = temperate(1.2e6);
    let from = Camera::landed(DVec3::new(0.01, 1.0, 1.0));
    let to = Camera::landed(DVec3::new(0.0, 1.0, -1.0));
    let flight = Flight::new(&ground, from, to);
    let (mut last, mut top) = (from, 0.0f64);
    let mut right = last.axes(&ground)[0];
    for n in 1..=1000 {
        let (now, _) = flight.at(flight.seconds * f64::from(n) / 1000.0);
        let axis = now.axes(&ground)[0];
        assert!(axis.angle_between(right) < 0.05, "{n}");
        let gone = now.place.distance(last.place) * ground.radius();
        assert!(
            gone < 0.05 * now.height.max(last.height) + 1.0,
            "{n} {gone} {now:?}"
        );
        top = top.max(now.height);
        (last, right) = (now, axis);
    }
    assert!(top > 5e5, "{top}");
}

#[test]
fn a_flight_to_the_same_place_only_changes_the_height() {
    let ground = temperate(1.2e6);
    let from = Camera::seen_from(DVec3::X, 1e6);
    let flight = Flight::new(&ground, from, Camera::landed(DVec3::X));
    let mut last = from.height;
    for n in 1..100 {
        let (now, _) = flight.at(flight.seconds * f64::from(n) / 100.0);
        assert!(now.height < last && now.place.distance(DVec3::X) < 1e-9);
        last = now.height;
    }
}

#[test]
fn odd_numbers_do_no_harm() {
    let odd = [
        0.0,
        -1.0,
        0.5,
        1e-300,
        1e300,
        -1e300,
        f64::NAN,
        f64::INFINITY,
    ];
    let text = include_str!("../../../world/starts/temperate.planet");
    let tall = cosmos_planet::from_text(text).unwrap().recipe;
    // Mountains higher than the planet is wide.
    let grounds = [Ground::new(&tall, 1e3, None), temperate(6.4e6)];
    for ground in &grounds {
        let sound = |camera: &Camera| {
            let pose = camera.pose(ground);
            assert!(pose.centre.is_finite() && pose.rotation.is_normalized());
            assert!(camera.place.is_normalized() && camera.height >= EYE);
            assert!(camera.heading.is_finite() && camera.lean.abs() <= 1.0);
        };
        for a in odd {
            for b in odd {
                for up in [
                    DVec3::new(a, b, 0.5),
                    DVec3::splat(a),
                    DVec3::new(0.0, a, 0.0),
                ] {
                    let mut camera = Camera::seen_from(up, b);
                    sound(&camera);
                    let lens = Lens {
                        fov_y: a,
                        aspect: b,
                    };
                    sound(&Camera::whole(ground, lens));
                    let seen = camera.pick(ground, [a, b], LENS);
                    assert!(seen.is_none_or(|up| up.is_normalized()));
                    camera.pick(ground, [0.5, 0.4], lens);
                    let at = camera.project(ground, up, lens);
                    assert!(at.is_none_or(|at| at.iter().all(|v| v.is_finite())));
                    camera.turn(ground, [a, b]);
                    sound(&camera);
                    camera.drag(ground, [0.5, a], [b, 0.5], LENS);
                    sound(&camera);
                    camera.zoom(ground, a, [0.4, b], lens);
                    sound(&camera);
                    let flight = Flight::new(ground, camera, Camera::landed(up));
                    for seconds in [a, b, 0.3, 0.6] {
                        sound(&flight.at(seconds).0);
                    }
                }
            }
        }
    }
}

#[test]
#[ignore = "a measurement"]
fn how_long_it_takes() {
    let ground = temperate(1.2e6);
    for height in [EYE, 100.0, 1e4, 3e5, 3e6] {
        let all: Vec<_> = places(200)
            .map(|up| Camera::seen_from(up, height))
            .collect();
        let time = |what: &str, run: &dyn Fn(&Camera)| {
            let mut each: Vec<f64> = all
                .iter()
                .map(|camera| {
                    // The best of a few: the computer does other things too.
                    let once = |_| {
                        let since = Instant::now();
                        run(camera);
                        since.elapsed().as_secs_f64() * 1e6
                    };
                    (0..5).map(once).fold(f64::MAX, f64::min)
                })
                .collect();
            each.sort_by(f64::total_cmp);
            print!("  {what} {:.0}/{:.0}", each[100], each[198]);
        };
        print!("{height:>8} m, µs median/worst:");
        let hint = std::hint::black_box::<Option<DVec3>>;
        time("pose", &|c| {
            std::hint::black_box(c.pose(&ground));
        });
        time("pick", &|c| {
            hint(c.pick(&ground, [0.4, 0.6], LENS));
        });
        time("pick high", &|c| {
            hint(c.pick(&ground, [0.4, 0.33], LENS));
        });
        time("drag", &|c| {
            let mut c = *c;
            c.drag(&ground, [0.4, 0.6], [0.41, 0.62], LENS);
            hint(Some(c.place));
        });
        time("zoom", &|c| {
            let mut c = *c;
            c.zoom(&ground, 1.0, [0.41, 0.62], LENS);
            hint(Some(c.place));
        });
        time("flight", &|c| {
            let flight = Flight::new(&ground, *c, Camera::landed(DVec3::X));
            hint(Some(flight.at(0.5).0.place));
        });
        println!();
    }
}
