//! *Play* in a level that is edited: the bodies move, and the level stays as it is.

use std::path::PathBuf;

use cosmos_system::clock::LevelClock;
use cosmos_system::{Body, BodyId, Kind, Orbit, System};
use cosmos_system_component::component::StarSystemPath;
use cosmos_system_component::sync::{objects_of, sync};
use cosmos_system_component::{StarSystemComponent, library, viewing};
use glam::DVec3;
use pulsar_scene_model::attachments::{NewInstance, spawn_instance};
use pulsar_scene_model::hierarchy_transform::world_transform_of;
use pulsar_scene_model::world_ext::{SceneWorldExt, SpawnObject};
use pulsar_scene_model::{Transform, TransformValue};
use pulsar_scenedb::{Entity, World};

/// Metres from the star to the planet, and the radius of the planet.
const AWAY: f64 = 1.0e9;
const RADIUS: f64 = 2_000.0;

struct Level {
    world: World,
    component: Entity,
    file: PathBuf,
}

/// A star with a planet that goes round it once in 10 days, in a level that is edited.
fn level(name: &str) -> Level {
    let mut system = System::with_one_star("System", BodyId::new("sun"));
    let mut home = Body::new(BodyId::new("home"), "Home", Kind::Planet);
    home.parent = Some(BodyId::new("sun"));
    home.radius_km = Some(RADIUS / 1000.0);
    home.orbit = Some(Orbit {
        orbit_time_days: Some(10.0),
        ..Orbit::circle(AWAY / 1000.0, 0.0)
    });
    system.insert(home);
    let name = format!("cosmos_viewing_{name}_{}.starsystem", std::process::id());
    let file = std::env::temp_dir().join(name);
    std::fs::write(&file, cosmos_system::to_text(&system).expect("text")).expect("a file");
    let asset = file.to_string_lossy().replace('\\', "/");
    library::now(&asset).expect("the system");

    let mut world = World::new();
    let owner = world.spawn_object(SpawnObject::new("System"));
    let owner = owner.expect("an object");
    let component = spawn_instance(&mut world, owner, NewInstance::new("StarSystemComponent"));
    let component = component.expect("a component");
    let chosen = StarSystemComponent {
        system_asset: StarSystemPath(asset),
        planets_move: true,
        days_per_second: 1.0,
        ..StarSystemComponent::default()
    };
    world.insert(component, chosen);
    sync(&mut world);
    Level {
        world,
        component,
        file,
    }
}

impl Drop for Level {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.file);
    }
}

impl Level {
    fn body(&self, id: &str) -> Entity {
        objects_of(&self.world, self.component)[&BodyId::new(id)]
    }

    fn place(&self, object: Entity) -> DVec3 {
        let place = world_transform_of(&self.world, object).expect("a place");
        DVec3::from_array(place.position)
    }

    /// Something of the designer's, 10 m above the planet's middle.
    fn hut(&mut self) -> Entity {
        let place = TransformValue {
            position: [0.0, 10.0, 0.0],
            ..TransformValue::default()
        };
        let hut = SpawnObject::new("Hut")
            .with_transform(place)
            .with_parent(Some(self.body("home")));
        self.world.spawn_object(hut).expect("a hut")
    }

    fn frame(&mut self, seconds: f64) {
        viewing::step(&mut self.world, Some(1.0), seconds);
        sync(&mut self.world);
    }

    /// Everything that a level file or a step to undo could take from here.
    fn numbers(&self) -> Vec<(String, TransformValue)> {
        let mut all: Vec<_> = self
            .world
            .query::<&Transform>()
            .map(|(object, place)| {
                let id = self.world.stable_id_of(object).unwrap_or_default();
                (id.to_owned(), place.load())
            })
            .collect();
        all.sort_by(|a, b| a.0.cmp(&b.0));
        all
    }

    fn component_text(&self) -> String {
        let chosen = self.world.get::<StarSystemComponent>(self.component);
        serde_json::to_string(&*chosen.expect("one")).expect("text")
    }
}

#[test]
fn bodies_move_and_come_back_to_the_same_numbers() {
    let mut level = level("back");
    level.hut();
    let (before, text) = (level.numbers(), level.component_text());
    let home = level.place(level.body("home"));
    for _ in 0..25 {
        level.frame(0.1);
    }
    let away = level.place(level.body("home")).distance(home);
    // A quarter of the way round.
    assert!(
        (away / (AWAY * 2.0_f64.sqrt()) - 1.0).abs() < 1.0e-6,
        "{away}"
    );
    assert!(level.world.get::<LevelClock>(level.component).is_none());
    assert_eq!(level.component_text(), text);

    viewing::stop(&mut level.world);
    assert_eq!(level.numbers(), before);
    assert!(!viewing::is_moved(&level.world));
}

#[test]
fn whoever_saves_finds_everything_at_its_place() {
    let mut level = level("save");
    let hut = level.hut();
    let at = level.place(hut);
    let before = level.numbers();
    level.frame(0.2);
    assert!(level.place(hut).distance(at) > 1.0e6);
    viewing::stand_back(&mut level.world);
    assert_eq!(level.numbers(), before);
    assert_eq!(level.place(hut), at);
    // A frame that is drawn while the file is written.
    level.frame(0.2);
    assert_eq!(level.place(hut), at);
    // And on from where it was.
    std::thread::sleep(std::time::Duration::from_millis(600));
    level.frame(0.2);
    assert!(level.place(hut).distance(at) > 1.0e6);
}

#[test]
fn what_stood_on_a_body_that_goes_stays_at_its_place() {
    let mut level = level("gone");
    let hut = level.hut();
    let at = level.place(hut);
    level.frame(0.2);
    level
        .world
        .get_mut::<StarSystemComponent>(level.component)
        .expect("the component")
        .enabled = false;
    level.frame(0.2);
    assert!(level.place(hut).distance(at) < 0.001);
}

#[test]
fn the_ground_stays_under_a_camera_that_is_near() {
    let mut level = level("ride");
    let home = level.place(level.body("home"));
    let eye = home + DVec3::Y * (2.0 * RADIUS);
    level.world.set_asset_focus(eye.to_array());
    let sun = level.place(level.body("sun"));
    for _ in 0..20 {
        level.frame(0.1);
        assert_eq!(level.place(level.body("home")), home);
    }
    assert!(level.place(level.body("sun")).distance(sun) > 0.5 * AWAY);
    viewing::stop(&mut level.world);
    assert_eq!(level.place(level.body("sun")), sun);
    // The body never left, so neither does the camera.
    assert!(viewing::take_camera_back(&mut level.world).is_none());
}

#[test]
fn a_camera_that_was_sent_to_a_body_goes_home_with_it() {
    let mut level = level("sent");
    let start = level.place(level.body("home"));
    for _ in 0..10 {
        level.frame(0.1);
    }
    let there = level.place(level.body("home"));
    viewing::send_camera(&mut level.world, level.component, &BodyId::new("home"));
    let above = DVec3::Y * (4.0 * RADIUS);
    level.world.set_asset_focus((there + above).to_array());
    for _ in 0..10 {
        level.frame(0.1);
        assert!(level.place(level.body("home")).distance(there) < 0.001);
    }
    viewing::stop(&mut level.world);
    let back = viewing::take_camera_back(&mut level.world).expect("a way back");
    let camera = back.transform_point3(there + above);
    assert!(camera.distance(start + above) < 0.001, "{camera}");
    assert!(viewing::take_camera_back(&mut level.world).is_none());
}

#[test]
fn selecting_something_on_a_body_pauses() {
    let mut level = level("select");
    let hut = level.hut();
    let home = level.body("home");
    let moves = |level: &mut Level| {
        let before = level.place(level.body("home"));
        level.frame(0.1);
        level.frame(0.1);
        level.place(level.body("home")).distance(before) > 1.0
    };
    level.world.select(Some(hut));
    assert!(moves(&mut level), "it was selected before");
    level.world.select(Some(home));
    assert!(moves(&mut level), "the body itself is not something on it");
    level.world.select(Some(hut));
    level.frame(0.1);
    assert!(!moves(&mut level));
    level.world.select(None);
    level.frame(0.1);
    assert!(moves(&mut level));
}

#[test]
fn the_time_bar_of_the_map_moves_the_level() {
    let mut level = level("map");
    let home = level.place(level.body("home"));
    let file = level.file.clone();
    assert!(viewing::played_files(&level.world).is_empty());
    viewing::clock(&file, |clock| {
        clock.play(1);
        clock.play(0);
        clock.go_to(5.0);
    });
    assert_eq!(viewing::played_files(&level.world).len(), 1);
    level.frame(0.1);
    let there = level.place(level.body("home"));
    // The other side of the star.
    assert!((there.distance(home) / (2.0 * AWAY) - 1.0).abs() < 1.0e-6);

    // Selecting something there stops the map too.
    let hut = level.hut();
    viewing::clock(&file, |clock| clock.play(1));
    level.world.select(Some(hut));
    level.frame(0.1);
    assert_eq!(viewing::clock(&file, |clock| clock.way()), 0);
    viewing::clock(&file, |clock| clock.go_back());
    assert!(viewing::played_files(&level.world).is_empty());
    viewing::forget(&file);
}
