//! Another solver can take over, and then everything goes by it. Alone in its file,
//! for a solver is chosen for the whole program.

use cosmos_system::clock::{Clock, GameTime};
use cosmos_system::constants::AU_KM;
use cosmos_system::model::{Spin, Structure};
use cosmos_system::orbit::State;
use cosmos_system::solver::{choose, Ellipses, Solver, Time};
use cosmos_system::{Body, BodyId, Facing, Kind, Orbit, System};
use glam::DVec3;

/// Everything is where the ellipses say, but 1,000 km higher.
struct Higher;

const UP: DVec3 = DVec3::new(0.0, 1_000.0, 0.0);

impl Solver for Higher {
    fn state(&self, system: &System, body: &Body, time: Time) -> State {
        let state = Ellipses.state(system, body, time);
        State {
            position_km: state.position_km + UP,
            ..state
        }
    }
}

#[test]
fn everything_goes_by_the_solver_that_was_chosen() {
    assert!(choose(&Higher));
    assert!(!choose(&Ellipses), "only once");

    let [sun, home, moon, eye] = ["sun", "home", "moon", "eye"].map(BodyId::new);
    let mut system = System::with_one_star("System", sun.clone());
    for (id, kind, parent, km) in [
        (&home, Kind::Planet, &sun, AU_KM),
        (&moon, Kind::Moon, &home, 4.0e5),
        (&eye, Kind::Structure, &home, 1.0e4),
    ] {
        let mut body = Body::new(id.clone(), id.as_str(), kind);
        body.parent = Some(parent.clone());
        body.orbit = Some(Orbit::circle(km, 0.0));
        body.radius_km = Some(1_000.0);
        system.insert(body);
    }
    let body = system.bodies.get_mut(&eye).unwrap();
    body.structure = Some(Structure {
        facing: Some(Facing::Parent),
        ..Structure::default()
    });
    let body = system.bodies.get_mut(&moon).unwrap();
    body.spin = Some(Spin {
        day_hours: 0.0,
        axial_tilt_deg: 0.0,
        start_deg: 0.0,
        tidally_locked: true,
        other: Default::default(),
    });

    let height = |id: &BodyId, days: f64| system.position_km(id, days).unwrap().y;
    assert_eq!(height(&home, 3.0), 1_000.0);
    assert_eq!(height(&moon, 3.0), 2_000.0);
    let clock = Clock::default();
    let now = clock.at(1_000_000_000 as GameTime);
    assert_eq!(
        system.state_now(&moon, &now).unwrap().position_km.y,
        2_000.0
    );
    let place = system.game_position_m(&moon, &sun, 0.0).unwrap();
    assert_eq!(place.y, 2.0e6 * system.distance_scale);
    // It looks down at its planet.
    let front = system.facing(system.body(&eye).unwrap(), 0.0, 0.0) * DVec3::NEG_Z;
    assert!(
        (front.y + 1.0e3 / 1.0e3f64.hypot(1.0e4)).abs() < 1e-9,
        "{front}"
    );
}
