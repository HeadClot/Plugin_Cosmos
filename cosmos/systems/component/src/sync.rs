//! Makes the level match its solar systems, in the editor and in the game.
//!
//! Looked at every frame, and done with quickly while nothing changed. When a
//! file is saved or a choice changes, only the bodies that differ are touched,
//! so linked content that stays the same keeps running.
//!
//! While a game runs and nothing but the time changes, only the bodies that somebody
//! could tell apart are worked out ([`cosmos_system::needed`]). The others go on by
//! themselves, as the engine's frames do.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::sync::{Arc, Mutex, PoisonError};

use cosmos_system::clock::{LevelClock, Speeds};
use cosmos_system::needed::Watch;
use cosmos_system::{BodyId, System};
use glam::DVec3;
use helio_component::components::highest_priority_camera;
use pulsar_class::replication::{Owner, has_authority};
use pulsar_class::world::is_generated_child;
use pulsar_scene_model::attachments::enabled_components;
use pulsar_scene_model::frames::{FramePose, RigidFrame, frame_time, make_frame, set_pose};
use pulsar_scene_model::hierarchy_transform::{reparent_keeping_world, world_matrix_of};
use pulsar_scene_model::level_instances::{is_member, mark_member};
use pulsar_scene_model::world_ext::{SceneWorldExt, SpawnObject};
use pulsar_scene_model::{Name, Parent, Transform, TransformValue};
use pulsar_scenedb::phase::SimulateA;
use pulsar_scenedb::{Entity, Subsystem, World};

use crate::component::StarSystemPath;
use crate::wanted::{Ahead, Choices, Plan, Wanted, find};
use crate::{StarSystemComponent, jump, library, models, parts, viewing};

/// How many objects above a solar system are looked at, so that parents that go
/// round in a circle cannot stop the editor.
const DEEPEST: usize = 256;

/// How far ahead the speed of a body is measured, in nanoseconds of the game: a step
/// at 60 a second.
const AHEAD: i64 = 16_666_667;

/// How many bodies of a level are frames at most. The engine draws 255 of them with
/// one matrix each, and ships and rooms are among those.
const MOST_FRAMES: usize = 200;

/// On the object of a body: which solar system made it, and how.
pub struct BodyObject {
    /// The solar system component, as an entity.
    pub system: Entity,
    /// As it was when it was last worked out. In a game that can be a while ago.
    pub body: Wanted,
}

/// On a solar system component: what the level shows of it now.
struct Shown {
    system: Arc<System>,
    choices: Choices,
    /// What was known of the models: see [`models::revision`].
    models: u64,
    /// How many objects without a parent the level had at the last look for
    /// strays. See [`remove_strays`].
    tops: usize,
    /// Only while a game runs.
    kept: Option<Kept>,
}

/// What need not be worked out again while nothing but time goes by.
struct Kept {
    plan: Plan,
    watch: Watch,
    objects: BTreeMap<BodyId, Entity>,
}

/// The bodies whose objects game code asked for. It may do anything with them, so they
/// are always where they belong.
#[derive(Default)]
struct Asked(Mutex<HashSet<(Entity, BodyId)>>);

/// A solar system component that wants its bodies in the level.
struct Placed {
    component: Entity,
    owner: Entity,
    file: String,
    choices: Choices,
}

/// Runs [`sync`] for every scene.
#[derive(Default)]
pub struct StarSystems;

impl StarSystems {
    pub const NAME: &'static str = "headclot.cosmos.star_systems";
}

impl Subsystem for StarSystems {
    fn name(&self) -> &'static str {
        Self::NAME
    }

    fn simulate_a(&mut self, world: &mut World, _witness: &SimulateA) {
        sync(world);
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }
}

/// Points a solar system at its file again after that was renamed or moved, and
/// remembers which file it is for the next time.
fn follow_file(world: &mut World, placed: &Placed) {
    let known = |world: &World| {
        let chosen = world.get::<StarSystemComponent>(placed.component);
        chosen.map_or_else(String::new, |chosen| chosen.system_id.clone())
    };
    let known = known(world);
    let moved = library::moved_to(&placed.file, &known);
    let id = library::id(&placed.file).filter(|id| moved.is_none() && *id != known);
    if moved.is_none() && id.is_none() {
        return;
    }
    if let Some(mut chosen) = world.get_mut::<StarSystemComponent>(placed.component) {
        if let Some(moved) = moved {
            chosen.system_asset = StarSystemPath(moved);
        }
        if let Some(id) = id {
            chosen.system_id = id;
        }
    }
}

/// Tells every solar system what time it is in the game, by the engine's frame
/// time. Never runs while a level is edited, so a [`LevelClock`] on a component
/// means that a game runs.
///
/// The server decides how fast time goes. On a player's machine the clock stands at
/// time zero until the server's numbers are there ([`crate::online`]).
pub fn tick(world: &mut World) {
    let time = frame_time(world).0;
    let decides = has_authority(world);
    let running: Vec<(Entity, Speeds, bool)> = enabled_components::<StarSystemComponent>(world)
        .map(|(component, _, chosen)| {
            let system = chosen
                .orbits_from_system
                .then(|| library::peek(&chosen.system_asset.0));
            let system = system.flatten();
            let is_known = !chosen.orbits_from_system || system.is_some();
            let speeds = if decides {
                speeds(chosen, system.as_deref())
            } else {
                Speeds::default()
            };
            (component, speeds, decides && is_known)
        })
        .collect();
    for (component, speeds, is_known) in running {
        if world.get::<LevelClock>(component).is_none() {
            let kept = world.get::<StarSystemComponent>(component);
            // From a saved game.
            let kept = kept.and_then(|chosen| LevelClock::from_numbers(&chosen.clock, time));
            world.insert(
                component,
                kept.unwrap_or_else(|| LevelClock::new(time, speeds)),
            );
        }
        let Some(mut clock) = world.get_mut::<LevelClock>(component) else {
            continue;
        };
        if is_known {
            clock.step(time, speeds);
        } else {
            clock.wait(time);
        }
        if decides {
            let numbers = clock.numbers();
            drop(clock);
            keep(world, component, numbers);
        }
    }
}

/// Writes the numbers of the clock on the component, when they are new: a component
/// that is written to counts as changed.
pub(crate) fn keep(world: &mut World, component: Entity, numbers: String) {
    let chosen = world.get::<StarSystemComponent>(component);
    if chosen.is_none_or(|chosen| chosen.clock == numbers) {
        return;
    }
    if let Some(mut chosen) = world.get_mut::<StarSystemComponent>(component) {
        chosen.clock = numbers;
    }
}

/// How fast time goes in `system`, the file of `chosen`. Until that has been read,
/// bodies that it decides about wait at their place.
pub fn speeds(chosen: &StarSystemComponent, system: Option<&System>) -> Speeds {
    let when = |on: bool, speed: f32| on.then(|| f64::from(speed));
    let moves = if chosen.orbits_from_system {
        system.is_some_and(System::orbits_run)
    } else {
        chosen.planets_move
    };
    Speeds {
        days: when(moves, chosen.days_per_second),
        turn_hours: when(chosen.planets_turn, chosen.turn_hours_per_second),
    }
}

/// How many days after time zero the bodies of `component` are shown.
pub fn days(world: &World, component: Entity) -> f64 {
    let clock = world.get::<LevelClock>(component);
    clock.map_or_else(
        || viewing::times(world, component).days,
        |clock| clock.days(),
    )
}

/// How many seconds the game of `component` has run.
pub fn seconds(world: &World, component: Entity) -> f64 {
    let clock = world.get::<LevelClock>(component);
    clock.map_or_else(
        || viewing::times(world, component).seconds,
        |clock| clock.seconds(),
    )
}

/// How many hours of their own days have gone by, when planets turn.
fn turn_hours(world: &World, component: Entity, chosen: &StarSystemComponent) -> Option<f64> {
    let clock = world.get::<LevelClock>(component);
    chosen.planets_turn.then(|| match clock {
        Some(clock) => clock.turn_hours(),
        None => {
            let seconds = viewing::times(world, component).seconds;
            seconds * f64::from(chosen.turn_hours_per_second)
        }
    })
}

/// The times of a running game a moment later.
fn ahead(world: &World, component: Entity, chosen: &StarSystemComponent) -> Option<Ahead> {
    let clock = world.get::<LevelClock>(component)?.ahead(AHEAD);
    Some(Ahead {
        after_s: AHEAD as f64 / 1e9,
        days: clock.days(),
        seconds: clock.seconds(),
        turn_hours: chosen.planets_turn.then(|| clock.turn_hours()),
    })
}

/// Brings every solar system up to date.
pub fn sync(world: &mut World) {
    let placed = placed(world);
    remove_left_overs(world, &placed);
    for mut star_system in placed {
        follow_file(world, &star_system);
        // Not read yet: what is shown stays until it is.
        let Some(system) = library::peek(&star_system.file) else {
            continue;
        };
        complete(world, &mut star_system, &system);
        if !is_shown(world, &star_system, &system) {
            // Asked first: what arrives from here on makes it look again.
            let models = models::revision();
            if !models::are_ready(&system) {
                continue;
            }
            let kept = take_kept(world, &star_system, &system, models);
            let kept = show(world, &star_system, &system, kept);
            let shown = Shown {
                system,
                choices: star_system.choices.clone(),
                models,
                tops: 0,
                kept,
            };
            world.insert(star_system.component, shown);
        }
        remove_strays(world, &star_system);
    }
}

/// What the last look kept, if it still holds: nothing changed but the time, and every
/// object is still there.
fn take_kept(
    world: &mut World,
    placed: &Placed,
    system: &Arc<System>,
    models: u64,
) -> Option<Kept> {
    let mut shown = world.get_mut::<Shown>(placed.component)?;
    let kept = shown.kept.take()?;
    let holds = Arc::ptr_eq(&shown.system, system)
        && shown.models == models
        && placed.choices.only_time_went_by(&shown.choices);
    drop(shown);
    let is_there = |object: &Entity| world.get::<BodyObject>(*object).is_some();
    (holds && kept.objects.values().all(is_there)).then_some(kept)
}

/// Where somebody is who could see or touch a body, in metres from the solar system's
/// object: the camera, whoever takes jump points, and on a server every player.
fn eyes(world: &World, placed: &Placed) -> Vec<DVec3> {
    let Some(owner) = world_matrix_of(world, placed.owner) else {
        return Vec::new();
    };
    let inverse = owner.inverse();
    let camera = highest_priority_camera(world).map(|camera| camera.owner);
    let traveller = jump::traveller(world, placed.component);
    let players = world.query::<&Owner>().map(|(object, _)| object);
    let objects = camera.into_iter().chain(traveller).chain(players);
    objects
        .filter_map(|object| world_matrix_of(world, object))
        .map(|matrix| inverse.transform_point3(matrix.transform_point3(DVec3::ZERO)))
        .collect()
}

/// The bodies that are needed whoever looks: with something of the designer's or the
/// game's under them, shown only from near, or asked for by game code.
fn asked(world: &World, placed: &Placed) -> BTreeSet<BodyId> {
    let mut asked = if placed.choices.turn_hours.is_some() {
        placed.choices.still.clone()
    } else {
        carrying(world, placed.component)
    };
    asked.extend(placed.choices.near.iter().cloned());
    let by_code = world.extension::<Asked>();
    let by_code = by_code.0.lock().unwrap_or_else(PoisonError::into_inner);
    let ours = by_code.iter().filter(|(of, _)| *of == placed.component);
    asked.extend(ours.map(|(_, body)| body.clone()));
    asked
}

/// The object of `body` for game code. From now on it is worked out in every frame.
pub(crate) fn ask_for(world: &World, component: Entity, body: &BodyId) -> Option<Entity> {
    let object = objects_of(world, component).remove(body)?;
    let asked = world.extension::<Asked>();
    let mut asked = asked.0.lock().unwrap_or_else(PoisonError::into_inner);
    asked.insert((component, body.clone()));
    Some(object)
}

/// Fills in the choices that depend on what is in the file and in the level.
fn complete(world: &World, placed: &mut Placed, system: &System) {
    if placed.choices.turn_hours.is_some() {
        placed.choices.still = carrying(world, placed.component);
    }
    let running = world.get::<LevelClock>(placed.component).is_some();
    if !running || !system.has_far_structures() {
        return;
    }
    let camera = highest_priority_camera(world)
        .and_then(|camera| world_matrix_of(world, camera.owner))
        .zip(world_matrix_of(world, placed.owner));
    // Without a camera of its own the game looks from anywhere: all is shown.
    let Some((camera, owner)) = camera else {
        return;
    };
    let eye = owner
        .inverse()
        .transform_point3(camera.transform_point3(DVec3::ZERO));
    placed.choices.eye = Some(eye.to_array());
    placed.choices.near = objects_of(world, placed.component)
        .into_iter()
        .filter(|(id, object)| {
            system.seen_within_m(id).is_some()
                && world.get::<BodyObject>(*object).is_some_and(|made| {
                    made.body.look.ball.is_some() || made.body.look.content.is_some()
                })
        })
        .map(|(id, _)| id)
        .collect();
}

/// What of the choices says how planets have turned, for questions about places.
pub(crate) fn turning(world: &World, component: Entity, chosen: &StarSystemComponent) -> Choices {
    let turns = chosen.planets_turn;
    Choices {
        origin: chosen.origin_body.clone(),
        star_light: chosen.star_light,
        light_strength: chosen.light_strength,
        night_light: chosen.night_light,
        easy: false,
        days: days(world, component),
        seconds: seconds(world, component),
        turn_hours: turn_hours(world, component, chosen),
        still: if turns {
            carrying(world, component)
        } else {
            BTreeSet::new()
        },
        eye: None,
        near: BTreeSet::new(),
        ahead: None,
    }
}

/// The bodies with something of the designer's under them.
pub fn carrying(world: &World, component: Entity) -> BTreeSet<BodyId> {
    objects_of(world, component)
        .into_iter()
        .filter(|(_, object)| {
            let own =
                |child: &Entity| !is_member(world, *child) && !is_generated_child(world, *child);
            world.children_of(Some(*object)).iter().any(own)
        })
        .map(|(id, _)| id)
        .collect()
}

/// Removes what the engine leaves of a linked level that it could not load to
/// the end: objects with no parent and no mark, which would be saved with this
/// level. Looks only when the number of objects without a parent changed.
fn remove_strays(world: &mut World, placed: &Placed) {
    let tops = world.children_of(None);
    let seen = world.get::<Shown>(placed.component).map(|shown| shown.tops);
    if seen == Some(tops.len()) {
        return;
    }
    let start = id_start(world, placed.owner);
    let mut left = tops.len();
    for object in tops {
        let is_stray = world
            .stable_id_of(object)
            .is_some_and(|id| id.starts_with(&start));
        if is_stray {
            world.despawn_tree(object);
            left -= 1;
        }
    }
    if let Some(mut shown) = world.get_mut::<Shown>(placed.component) {
        shown.tops = left;
    }
}

/// Whether a solar system is not in the level as it should be yet. The editor
/// looks at a level only when it changes; this makes it look again when a file
/// has been read.
pub fn needs_steps(world: &World) -> bool {
    placed(world).into_iter().any(|mut star_system| {
        if library::is_waiting(&star_system.file) {
            return true;
        }
        library::peek(&star_system.file).is_some_and(|system| {
            complete(world, &mut star_system, &system);
            !is_shown(world, &star_system, &system)
        })
    })
}

fn is_shown(world: &World, placed: &Placed, system: &Arc<System>) -> bool {
    world.get::<Shown>(placed.component).is_some_and(|shown| {
        Arc::ptr_eq(&shown.system, system)
            && shown.choices == placed.choices
            && shown.models == models::revision()
    })
}

fn placed(world: &World) -> Vec<Placed> {
    enabled_components::<StarSystemComponent>(world)
        .filter(|(_, owner, chosen)| {
            chosen.enabled
                && !chosen.system_asset.is_empty()
                && !is_inside_itself(world, *owner, chosen)
        })
        .map(|(component, owner, chosen)| Placed {
            component,
            owner,
            file: chosen.system_asset.to_string(),
            choices: Choices {
                origin: chosen.origin_body.clone(),
                star_light: chosen.star_light,
                light_strength: chosen.light_strength,
                night_light: chosen.night_light,
                easy: chosen.easy_to_see_in_editor && world.get::<LevelClock>(component).is_none(),
                days: days(world, component),
                seconds: seconds(world, component),
                turn_hours: turn_hours(world, component, chosen),
                still: BTreeSet::new(),
                eye: None,
                near: BTreeSet::new(),
                ahead: ahead(world, component, chosen),
            },
        })
        .collect()
}

/// Whether the solar system `chosen` on `owner` is part of what is linked to one
/// of its own bodies. Showing it would go on without end.
fn is_inside_itself(world: &World, owner: Entity, chosen: &StarSystemComponent) -> bool {
    let above = std::iter::successors(Some(owner), |object| {
        world.get::<Parent>(*object).map(|parent| parent.0)
    });
    above.take(DEEPEST).any(|object| {
        world
            .get::<BodyObject>(object)
            .and_then(|made| world.get::<StarSystemComponent>(made.system))
            .is_some_and(|around| *around.system_asset == *chosen.system_asset)
    })
}

/// Removes the bodies of solar systems that were switched off or taken away.
fn remove_left_overs(world: &mut World, placed: &[Placed]) {
    let gone: Vec<(Entity, Entity)> = world
        .query::<&BodyObject>()
        .filter(|(_, made)| placed.iter().all(|one| one.component != made.system))
        .map(|(object, made)| (object, made.system))
        .collect();
    for (object, component) in gone {
        if world.is_alive(object) {
            remove(world, object);
        }
        if world.is_alive(component) {
            world.remove::<Shown>(component);
        }
    }
}

/// Removes bodies of `owner` that lost their marks. When Play stops, the editor
/// brings back every object as an ordinary one, ours too: they would stand in
/// the way of the new ones, and be saved with the level.
fn remove_unmarked(world: &mut World, owner: Entity) {
    let start = id_start(world, owner);
    let unmarked = |object: &Entity| {
        let ours = |id: &str| id.starts_with(&start);
        world.stable_id_of(*object).is_some_and(ours) && world.get::<BodyObject>(*object).is_none()
    };
    let objects: Vec<Entity> = world
        .children_of(Some(owner))
        .into_iter()
        .filter(unmarked)
        .collect();
    for object in objects {
        remove(world, object);
    }
}

/// Removes the object of a body with all we made under it. What a designer put
/// there moves to the solar system's own object, and stays where it is.
fn remove(world: &mut World, body: Entity) {
    viewing::before_removing(world, body);
    let owner = world.parent_of(body);
    let start = id_start(world, body);
    let mut waiting = vec![body];
    while let Some(object) = waiting.pop() {
        for child in world.children_of(Some(object)) {
            let ours = is_member(world, child)
                || is_generated_child(world, child)
                || world
                    .stable_id_of(child)
                    .is_some_and(|id| id.starts_with(&start));
            if ours {
                waiting.push(child);
            } else if let Err(error) = {
                tracing::warn!(
                    "an object placed under a body stays when the body goes: give it to the \
                     body as a linked class or level instead"
                );
                reparent_keeping_world(world, child, owner)
            } {
                tracing::warn!("an object could not leave a body that is removed: {error}");
            }
        }
    }
    world.despawn_tree(body);
}

/// What the ids of everything we make under `object` start with.
fn id_start(world: &World, object: Entity) -> String {
    format!("{}/", world.stable_id_of(object).unwrap_or("star_system"))
}

/// Brings the bodies of `system` up to date: all of them, or with what was `kept` those
/// that are needed. Returns what to keep for the next time.
fn show(world: &mut World, placed: &Placed, system: &System, kept: Option<Kept>) -> Option<Kept> {
    profiling::profile_scope!("Orrery::show");
    let times = placed.choices.times();
    if let Some(mut kept) = kept {
        let needed = kept
            .watch
            .needed(&eyes(world, placed), times, &asked(world, placed));
        let wanted = kept
            .plan
            .bodies(system, &placed.choices, &models::peek, Some(&needed));
        for body in wanted {
            put_body(world, placed, body, &mut kept);
        }
        return Some(kept);
    }
    let origin = &placed.choices.origin;
    if !origin.trim().is_empty() && find(system, origin).is_none() {
        tracing::warn!(
            "'{origin}' is not in '{}', so the middle of the system is at its place",
            placed.file
        );
    }
    let plan = Plan::new(system, &placed.choices);
    let mut wanted = plan.as_ref().map_or_else(Vec::new, |plan| {
        plan.bodies(system, &placed.choices, &models::peek, None)
    });
    viewing::carry(world, placed.component, &mut wanted);
    remove_unmarked(world, placed.owner);
    let mut there = objects_of(world, placed.component);
    let stay: BTreeSet<&BodyId> = wanted.iter().map(|body| &body.id).collect();
    there.retain(|id, object| {
        let stays = stay.contains(id);
        if !stays {
            remove(world, *object);
        }
        stays
    });
    let plan = plan?;
    let mut kept = Kept {
        watch: plan.watch(system, &placed.choices)?,
        plan,
        objects: there,
    };
    for body in wanted {
        put_body(world, placed, body, &mut kept);
    }
    placed.choices.ahead.is_some().then_some(kept)
}

/// Makes or changes the object of a body, and remembers how it was left.
fn put_body(world: &mut World, placed: &Placed, body: Wanted, kept: &mut Kept) {
    let id = body.id.clone();
    let (still, moving) = (body.left(false), body.left(true));
    let object = match kept.objects.remove(&id) {
        Some(object) => update(world, placed, object, body),
        None => add(world, placed, body),
    };
    let coasts = object.is_some_and(|object| world.get::<RigidFrame>(object).is_some());
    let left = if coasts { moving } else { still };
    kept.watch.worked_out(&id, left, placed.choices.times());
    if let Some(object) = object {
        kept.objects.insert(id, object);
    }
}

/// Removes every body of `component`, so that the next look makes all of them
/// anew. What a designer put under a body moves to the solar system's own
/// object.
pub(crate) fn clear(world: &mut World, component: Entity) {
    for (_, object) in objects_of(world, component) {
        if world.is_alive(object) {
            remove(world, object);
        }
    }
    world.remove::<Shown>(component);
}

/// The object of each body the component made.
pub fn objects_of(world: &World, component: Entity) -> BTreeMap<BodyId, Entity> {
    world
        .query::<&BodyObject>()
        .filter(|(_, made)| made.system == component)
        .map(|(object, made)| (made.body.id.clone(), object))
        .collect()
}

/// Returns the object of the body, which is another one when it looks different now.
fn update(world: &mut World, placed: &Placed, object: Entity, body: Wanted) -> Option<Entity> {
    let old = world.get::<BodyObject>(object).map(|made| &made.body)?;
    if *old == body {
        return Some(object);
    }
    if old.look != body.look {
        remove(world, object);
        return add(world, placed, body);
    }
    world.insert(object, Name(body.name.clone()));
    put(world, object, &body);
    let system = placed.component;
    world.insert(object, BodyObject { system, body });
    Some(object)
}

fn add(world: &mut World, placed: &Placed, body: Wanted) -> Option<Entity> {
    let id = id_start(world, placed.owner) + body.id.as_str();
    let mut spawn = SpawnObject::new(body.name.clone()).with_id(id.clone());
    spawn.parent = Some(placed.owner);
    spawn.transform = at(&body);
    let object = match world.spawn_object(spawn) {
        Ok(object) => object,
        Err(error) => {
            tracing::warn!("'{}' could not be placed: {error}", body.name);
            return None;
        }
    };
    mark_member(world, placed.owner, object);
    if body.moves.is_some() {
        put(world, object, &body);
    }
    parts::fill(world, placed.owner, object, &id, &body.look);
    let system = placed.component;
    world.insert(object, BodyObject { system, body });
    Some(object)
}

/// Puts the object of a body where it is now. One that moves is a rigid frame, so
/// that what stands on it goes with it, and what lands there meets its speed.
fn put(world: &mut World, object: Entity, body: &Wanted) {
    let frame = body.moves.filter(|moves| {
        world.get::<RigidFrame>(object).is_some()
            || (!moves.is_still() && world.query::<&RigidFrame>().count() < MOST_FRAMES)
    });
    let Some(moves) = frame else {
        world.insert(object, Transform::new(at(body)));
        return;
    };
    let pose = FramePose {
        position: DVec3::from_array(body.place),
        rotation: moves.turn,
        velocity: moves.velocity,
        spin: moves.spin,
        at: frame_time(world),
    };
    // Asked first, for making one looks at every frame there is.
    let made = match world.get::<RigidFrame>(object) {
        Some(_) => Ok(()),
        None => make_frame(world, object),
    };
    let done = made.and_then(|()| set_pose(world, object, pose));
    if let Err(error) = done {
        tracing::warn!("'{}' cannot move: {error}", body.name);
    }
}

pub(crate) fn at(body: &Wanted) -> TransformValue {
    TransformValue {
        position: body.place,
        rotation: body.turn_deg,
        ..TransformValue::default()
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use cosmos_system::model::Spin;
    use cosmos_system::{Body, Kind, Orbit};
    use pulsar_scene_model::attachments::{NewInstance, spawn_instance};
    use pulsar_scene_model::frames::{pass_time, pose_of};

    use super::*;
    use crate::component::CLASS_NAME;

    #[test]
    fn a_level_moves_its_bodies_itself_or_leaves_it_to_the_system() {
        let mut system = System::empty("System");
        let mut level = StarSystemComponent {
            days_per_second: 2.0,
            ..StarSystemComponent::default()
        };
        // As levels were before a system could say it.
        assert_eq!(speeds(&level, Some(&system)).days, None);
        level.planets_move = true;
        system.set_orbits_run(false);
        assert_eq!(speeds(&level, Some(&system)).days, Some(2.0));

        level.orbits_from_system = true;
        assert_eq!(speeds(&level, Some(&system)).days, None);
        system.set_orbits_run(true);
        assert_eq!(speeds(&level, Some(&system)).days, Some(2.0));
        assert_eq!(speeds(&level, None).days, None, "not read yet");
    }

    /// A star with a planet that goes round it once in 10 days and turns once in 24
    /// hours.
    fn planet() -> System {
        let mut system = System::with_one_star("System", BodyId::new("sun"));
        let mut home = Body::new(BodyId::new("home"), "Home", Kind::Planet);
        home.parent = Some(BodyId::new("sun"));
        home.radius_km = Some(2.0);
        home.orbit = Some(Orbit {
            orbit_time_days: Some(10.0),
            ..Orbit::circle(1.0e6, 0.0)
        });
        home.spin = Some(Spin {
            day_hours: 24.0,
            axial_tilt_deg: 0.0,
            start_deg: 0.0,
            tidally_locked: false,
            other: serde_json::Map::new(),
        });
        system.insert(home);
        system
    }

    #[test]
    fn a_saved_game_goes_on_with_the_time_it_had() {
        let level = |chosen: StarSystemComponent| {
            let mut world = World::new();
            let owner = world.spawn_object(SpawnObject::new("System"));
            let owner = owner.expect("an object");
            let component = spawn_instance(&mut world, owner, NewInstance::new(CLASS_NAME));
            let component = component.expect("a component");
            world.insert(component, chosen);
            (world, component)
        };
        let step = |world: &mut World| {
            pass_time(world, Duration::from_secs(1));
            tick(world);
        };
        let (mut world, component) = level(StarSystemComponent {
            planets_move: true,
            days_per_second: 2.0,
            ..StarSystemComponent::default()
        });
        tick(&mut world);
        step(&mut world);
        world
            .get_mut::<StarSystemComponent>(component)
            .expect("the component")
            .days_per_second = 10.0;
        step(&mut world);
        step(&mut world);
        assert_eq!(days(&world, component), 22.0);

        // What a saved game writes and reads. The engine puts its own time back.
        let chosen = world.get::<StarSystemComponent>(component).expect("one");
        let text = serde_json::to_string(&*chosen).expect("text");
        let (mut again, there) = level(serde_json::from_str(&text).expect("the component"));
        pass_time(&mut again, Duration::from_secs(3));
        tick(&mut again);
        assert_eq!(days(&again, there), 22.0);
        assert_eq!(seconds(&again, there), 3.0);
        step(&mut again);
        assert_eq!(days(&again, there), 32.0);
        // A level that is edited says nothing of a clock.
        let edited = serde_json::to_string(&StarSystemComponent::default()).expect("text");
        assert!(!edited.contains("clock"));
    }

    /// A star with 10 planets of 30 moons each: 311 bodies.
    fn large_system() -> System {
        let mut system = System::with_one_star("Large", BodyId::new("sun"));
        let mut add = |name: String, kind: Kind, parent: &str, orbit: Orbit, sizes: [f64; 2]| {
            let mut body = Body::new(BodyId::new(&name), &name, kind);
            body.parent = Some(BodyId::new(parent));
            body.orbit = Some(orbit);
            [body.radius_km, body.mass_kg] = sizes.map(Some);
            system.insert(body);
        };
        for planet in 0..10 {
            let name = format!("p{planet}");
            let orbit = Orbit::circle(6.0e7 * 1.7f64.powi(planet), 137.5 * f64::from(planet));
            add(name.clone(), Kind::Planet, "sun", orbit, [6.0e3, 6.0e24]);
            for moon in 0..30 {
                let km = 2.0e5 + 5.0e4 * f64::from(moon);
                let orbit = Orbit::circle(km, 77.0 * f64::from(moon));
                add(
                    format!("{name}m{moon}"),
                    Kind::Moon,
                    &name,
                    orbit,
                    [300.0, 1.0e20],
                );
            }
        }
        system
    }

    /// Also says how long it takes, which a build on another machine is asked for.
    #[test]
    fn only_bodies_that_somebody_could_tell_apart_are_worked_out() {
        let system = large_system();
        let mut world = World::new();
        let owner = world.spawn_object(SpawnObject::new("System"));
        let owner = owner.expect("an object");
        let component = spawn_instance(&mut world, owner, NewInstance::new(CLASS_NAME));
        let component = component.expect("a component");
        let chosen = StarSystemComponent {
            planets_move: true,
            days_per_second: 1.0 / 86_400.0,
            ..StarSystemComponent::default()
        };
        world.insert(component, chosen.clone());
        let player = world.spawn_object(SpawnObject::new("Player"));
        let player = player.expect("an object");
        jump::possessed(&mut world, player);

        let exact = |world: &World, name: &str| {
            let (body, sun) = (BodyId::new(name), BodyId::new("sun"));
            let place = system.game_position_m(&body, &sun, days(world, component));
            place.expect("the body")
        };
        let stand_beside = |world: &mut World, name: &str| {
            let position = (exact(world, name) + DVec3::Y * 3.0e7).to_array();
            let there = TransformValue {
                position,
                ..TransformValue::default()
            };
            world.insert(player, Transform::new(there));
        };
        let look = |world: &mut World, kept: Option<Kept>| {
            let placed = Placed {
                component,
                owner,
                file: String::new(),
                choices: Choices {
                    ahead: ahead(world, component, &chosen),
                    ..turning(world, component, &chosen)
                },
            };
            let start = std::time::Instant::now();
            let kept = show(world, &placed, &system, kept);
            (kept, start.elapsed())
        };
        let worked_out = |world: &World| {
            let made = world.query::<&BodyObject>().map(|(_, made)| &made.body);
            made.filter(|body| DVec3::from_array(body.place) == exact(world, body.id.as_str()))
                .count()
        };
        let shown = |world: &World, name: &str| {
            let object = objects_of(world, component)[&BodyId::new(name)];
            let matrix = world_matrix_of(world, object).expect("a place");
            matrix.transform_point3(DVec3::ZERO)
        };

        tick(&mut world);
        stand_beside(&mut world, "p2");
        let (mut kept, _) = look(&mut world, None);
        assert_eq!(worked_out(&world), 311);
        let mut some = Duration::ZERO;
        for _ in 0..60 {
            assert!(pass_time(&mut world, Duration::from_nanos(AHEAD as u64)).is_empty());
            tick(&mut world);
            stand_beside(&mut world, "p2");
            let took;
            (kept, took) = look(&mut world, kept);
            some += took;
        }
        // The planet, its star, and at the most some of its moons.
        let count = worked_out(&world);
        assert!((2..=32).contains(&count), "{count}");
        assert_eq!(shown(&world, "p2"), exact(&world, "p2"));
        let eye = exact(&world, "p2") + DVec3::Y * 3.0e7;
        for body in system.bodies.keys().map(BodyId::as_str) {
            let place = exact(&world, body);
            let off = shown(&world, body).distance(place);
            let half_a_pixel = cosmos_system::needed::OFF * place.distance(eye);
            assert!(off <= half_a_pixel, "{body}: {off} m off");
        }

        // Game code gets an object that is always right.
        let far = BodyId::new("p6");
        assert!(ask_for(&world, component, &far).is_some());
        pass_time(&mut world, Duration::from_secs(60));
        tick(&mut world);
        stand_beside(&mut world, "p2");
        (kept, _) = look(&mut world, kept);
        assert_eq!(shown(&world, "p6"), exact(&world, "p6"));
        assert_ne!(shown(&world, "p8m3"), exact(&world, "p8m3"));
        // And whoever comes out beside a moon finds it where it belongs.
        stand_beside(&mut world, "p8m3");
        (kept, _) = look(&mut world, kept);
        assert_eq!(shown(&world, "p8m3"), exact(&world, "p8m3"));
        assert!(kept.is_some());

        // Written past the test's own output, which is shown only when it fails.
        let mut all = Duration::ZERO;
        for _ in 0..60 {
            pass_time(&mut world, Duration::from_nanos(AHEAD as u64));
            tick(&mut world);
            all += look(&mut world, None).1;
        }
        let line = format!(
            "a frame of 311 bodies: all {:?}, needed {:?}\n",
            all / 60,
            some / 60
        );
        let _ = std::io::Write::write_all(&mut std::io::stderr(), line.as_bytes());
    }

    #[test]
    fn a_body_that_moves_is_a_frame_with_its_speed() {
        let system = planet();
        let mut world = World::new();
        let owner = world
            .spawn_object(SpawnObject::new("System"))
            .expect("an object");
        let component =
            spawn_instance(&mut world, owner, NewInstance::new(CLASS_NAME)).expect("a component");
        let chosen = StarSystemComponent {
            planets_move: true,
            days_per_second: 0.1,
            planets_turn: true,
            turn_hours_per_second: 0.6,
            ..StarSystemComponent::default()
        };
        world.insert(component, chosen.clone());
        let look = |world: &mut World| {
            let placed = Placed {
                component,
                owner,
                file: String::new(),
                choices: Choices {
                    ahead: ahead(world, component, &chosen),
                    ..turning(world, component, &chosen)
                },
            };
            show(world, &placed, &system, None);
        };
        // While the level is edited, bodies are ordinary objects.
        look(&mut world);
        let object = |world: &World| objects_of(world, component)[&BodyId::new("home")];
        assert!(pose_of(&world, object(&world)).is_none());

        tick(&mut world);
        look(&mut world);
        let start = pose_of(&world, object(&world)).expect("a frame");
        // Round once in 100 seconds, and a turn in 40.
        let round = std::f64::consts::TAU;
        let speed = round * 1.0e9 / 100.0;
        assert!((start.velocity.length() / speed - 1.0).abs() < 1.0e-6);
        assert!((start.spin.length() / (round / 40.0) - 1.0).abs() < 1.0e-6);

        // The frame goes to where the system says, but for the bend of its way.
        assert!(pass_time(&mut world, Duration::from_nanos(AHEAD as u64)).is_empty());
        let went = pose_of(&world, object(&world)).expect("a frame");
        tick(&mut world);
        look(&mut world);
        let now = pose_of(&world, object(&world)).expect("a frame");
        assert!(now.position.distance(went.position) < 0.001);
        assert!(now.position.distance(start.position) > 0.9 * speed / 60.0);
        assert!(now.rotation.angle_between(went.rotation) < 1.0e-6);
        // The star in the middle does not move, so it needs no frame.
        let sun = objects_of(&world, component)[&BodyId::new("sun")];
        assert!(pose_of(&world, sun).is_none());
    }
}
