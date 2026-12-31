//! What time it is for a solar system in a level that is played.

use std::time::Duration;

use cosmos_system_component::StarSystemComponent;
use cosmos_system_component::sync::{days, seconds, tick};
use pulsar_scene_model::attachments::{NewInstance, spawn_instance};
use pulsar_scene_model::frames::pass_time;
use pulsar_scene_model::world_ext::{SceneWorldExt, SpawnObject};
use pulsar_scenedb::{Entity, World};

/// A level with a solar system in it, as a game has it before its first step.
fn level(chosen: StarSystemComponent) -> (World, Entity) {
    let mut world = World::new();
    let owner = world
        .spawn_object(SpawnObject::new("System"))
        .expect("an object");
    let component = spawn_instance(&mut world, owner, NewInstance::new("StarSystemComponent"))
        .expect("a component");
    world.insert(component, chosen);
    (world, component)
}

fn moving(days_per_second: f32) -> StarSystemComponent {
    StarSystemComponent {
        planets_move: true,
        days_per_second,
        ..StarSystemComponent::default()
    }
}

/// One step of a game, in the engine's order.
fn step(world: &mut World, length: Duration) {
    assert!(pass_time(world, length).is_empty());
    tick(world);
}

#[test]
fn a_level_follows_the_time_of_the_engine() {
    let (mut world, component) = level(moving(2.0));
    // Another level was played for an hour.
    assert!(pass_time(&mut world, Duration::from_secs(3_600)).is_empty());
    assert_eq!(days(&world, component), 0.0);
    tick(&mut world);
    assert_eq!(days(&world, component), 0.0);
    for _ in 0..1_000 {
        step(&mut world, Duration::from_millis(16));
    }
    assert_eq!(days(&world, component), 32.0);
    assert_eq!(seconds(&world, component), 16.0);
    // A paused game: the engine's time stands still.
    tick(&mut world);
    assert_eq!(days(&world, component), 32.0);
}

#[test]
fn another_speed_moves_no_planet_at_once() {
    let (mut world, component) = level(moving(10.0));
    tick(&mut world);
    step(&mut world, Duration::from_secs(3));
    world
        .get_mut::<StarSystemComponent>(component)
        .expect("it is there")
        .days_per_second = 1.0;
    step(&mut world, Duration::from_secs(1));
    assert_eq!(days(&world, component), 31.0);
    world
        .get_mut::<StarSystemComponent>(component)
        .expect("it is there")
        .planets_move = false;
    step(&mut world, Duration::from_secs(5));
    assert_eq!(days(&world, component), 31.0);
    assert_eq!(seconds(&world, component), 9.0);
}

#[test]
fn planets_stand_still_unless_the_level_says_otherwise() {
    let (mut world, component) = level(StarSystemComponent::default());
    tick(&mut world);
    step(&mut world, Duration::from_secs(60));
    assert_eq!(days(&world, component), 0.0);
    assert_eq!(seconds(&world, component), 60.0);
}
