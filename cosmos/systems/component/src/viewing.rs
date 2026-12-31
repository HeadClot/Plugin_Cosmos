//! *Play* in a level that is edited: its bodies move, and the level stays as it is.
//!
//! The bodies are objects that no level file has, so moving them changes nothing in
//! it. What a designer put under a body is saved by its place in the world, though: so
//! the bodies stand at time zero whenever a level is saved or played ([`stand_back`]).
//!
//! There is never a `LevelClock` here, for that one means that a game runs. Which time
//! it is and what stays under the camera is worked out in [`cosmos_system::viewing`].

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use cosmos_system::clock::LevelClock;
use cosmos_system::viewing::{Pose, Ride, Shown, ViewClock};
use cosmos_system::{BodyId, System};
use glam::{DMat4, DVec3};
use pulsar_class::world::is_generated_child;
use pulsar_scene_model::attachments::enabled_components;
use pulsar_scene_model::hierarchy_transform::world_matrix_of;
use pulsar_scene_model::level_instances::is_member;
use pulsar_scene_model::world_ext::SceneWorldExt;
use pulsar_scene_model::{Transform, TransformValue};
use pulsar_scenedb::{Entity, World};
use pulsar_world_registry::{PreviewClock, SystemContext};

use crate::sync::{self, BodyObject};
use crate::wanted::{Choices, Wanted, bodies, turn_of, turned_deg};
use crate::{StarSystemComponent, easy, library, models};

/// What runs in every frame that a level is drawn in while it is edited.
pub const SYSTEM: pulsar_world_registry::System =
    pulsar_world_registry::System::new("headclot.cosmos.viewing", run).while_editing(|_| false);

/// How long the bodies stand at time zero for whoever asked: a level is read a moment
/// after that, and frames are drawn meanwhile.
const STAND_BACK: Duration = Duration::from_millis(500);
/// Seconds that a camera may take to the body it was sent to.
const ARRIVE_SECONDS: f64 = 1.0;
/// How many objects above a selected one are looked at.
const DEEPEST: usize = 256;

/// The time that is shown of a system, in place of that of a game.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Times {
    pub days: f64,
    pub seconds: f64,
}

/// On a solar system component while its bodies are shown at another time than zero.
#[derive(Clone, Default, PartialEq)]
struct Viewed {
    times: Times,
    ride: Ride,
    /// What was selected at the last look.
    selected: Option<Entity>,
    /// Time by *Run time* of the level editor alone, when no map plays.
    own: ViewClock,
}

/// On a solar system component whose bodies stand at time zero for a moment.
struct StandsBack {
    since: Instant,
    then: Viewed,
}

/// On the object of a body that moves: where it is at time zero, in which system.
struct AtZero {
    place: TransformValue,
    system: Arc<System>,
}

/// On a solar system component: how the camera has to move to stay at the body it rode
/// with, now that this one is back at its place.
struct CameraBack(DMat4);

/// Whether any level has a [`CameraBack`], so that asking costs nothing.
static CAMERA_WAITS: AtomicBool = AtomicBool::new(false);

fn clocks() -> MutexGuard<'static, BTreeMap<String, ViewClock>> {
    static CLOCKS: Mutex<BTreeMap<String, ViewClock>> = Mutex::new(BTreeMap::new());
    CLOCKS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Seconds since somebody first asked.
fn now() -> f64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_secs_f64()
}

/// The time bar of the system file at `path`, for its map and every level that shows it.
pub fn clock<T>(path: &Path, ask: impl FnOnce(&mut ViewClock) -> T) -> T {
    ask(clocks().entry(library::plain(path)).or_default())
}

/// Lets the time of `path` go on to now. Returns its day, and whether it still runs.
pub fn look(path: &Path) -> (f64, bool) {
    let now = now();
    clock(path, |clock| {
        let runs = clock.look(now);
        (clock.days(), runs)
    })
}

/// The map of `path` was closed: its time is over.
pub fn forget(path: &Path) {
    clocks().remove(&library::plain(path));
}

/// The full path of the system file that a level names `asset`, without looking on the
/// disk.
pub fn path_of(asset: &str) -> PathBuf {
    let project = engine_state::get_project_path().unwrap_or_default();
    Path::new(&project).join(asset)
}

/// The files in `world` whose time bar moves its bodies.
pub fn played_files(world: &World) -> Vec<PathBuf> {
    // Asked all the time, and mostly there is none.
    if !clocks().values().any(ViewClock::is_in_levels) {
        return Vec::new();
    }
    enabled_components::<StarSystemComponent>(world)
        .map(|(_, _, chosen)| path_of(&chosen.system_asset))
        .filter(|path| clock(path, |clock| clock.is_in_levels()))
        .collect()
}

/// The time that `component` is shown at, while it is not zero.
pub(crate) fn times(world: &World, component: Entity) -> Times {
    let viewed = world.get::<Viewed>(component);
    viewed.map_or_else(Times::default, |viewed| viewed.times)
}

fn run(cx: &mut SystemContext<'_>) {
    let editing = cx.runtime.kind().is_editor();
    let speed = cx.runtime.scope().resource::<PreviewClock>();
    let speed = speed.map(|clock| f64::from(clock.speed));
    step(cx.world, speed.filter(|_| editing), cx.delta_seconds.into());
}

/// One frame of a level. `speed` is how fast its time runs, in times real time; `None`
/// while it stands still, and in a game.
pub fn step(world: &mut World, speed: Option<f64>, seconds: f64) {
    let Some(speed) = speed else {
        end(world);
        return;
    };
    let placed: Vec<(Entity, Entity)> = enabled_components::<StarSystemComponent>(world)
        .filter(|(_, _, chosen)| chosen.enabled && !chosen.system_asset.is_empty())
        .map(|(component, owner, _)| (component, owner))
        .collect();
    for (component, owner) in placed {
        if world.get::<LevelClock>(component).is_none() {
            go_on(world, component, owner, speed, seconds);
        }
    }
}

/// Brings one system to the time that is shown now.
fn go_on(world: &mut World, component: Entity, owner: Entity, speed: f64, seconds: f64) {
    let back = world.get::<StandsBack>(component);
    if back.is_some_and(|back| back.since.elapsed() < STAND_BACK) {
        return;
    }
    let was = back
        .map(|back| back.then.clone())
        .or_else(|| world.get::<Viewed>(component).cloned());
    let Some(chosen) = world.get::<StarSystemComponent>(component) else {
        return;
    };
    let Some(system) = library::peek(&chosen.system_asset) else {
        return;
    };
    let path = path_of(&chosen.system_asset);
    let speeds = sync::speeds(chosen, Some(&system));
    let easy = chosen.easy_to_see_in_editor;

    let selected = world.selected_entity();
    let is_new = was.is_none();
    let mut next = was.clone().unwrap_or_default();
    let changed = !is_new && selected != next.selected;
    let on_body = selected.is_some_and(|object| is_on_body(world, object, component));
    next.selected = selected;

    let by_map = clock(&path, |clock| {
        if !clock.is_in_levels() {
            return None;
        }
        if changed && on_body {
            clock.play(0);
        }
        clock.look(now());
        Some(Times {
            days: clock.days(),
            seconds: clock.seconds(),
        })
    });
    next.times = by_map.unwrap_or_else(|| {
        // What the level itself says, as in the game.
        if changed {
            next.own.hold(on_body);
        }
        next.own.set_speed(speeds.days.unwrap_or(0.0));
        next.own.play(1);
        next.own.step(seconds * speed);
        Times {
            days: next.own.days(),
            seconds: next.own.seconds(),
        }
    });

    if let Some(eye) = eye(world, owner) {
        let shown = shown(world, component, &system, easy);
        next.ride.follow(eye, &shown, now());
    }
    remember_zero(world, component, &system);
    world.remove::<StandsBack>(component);
    if world.get::<Viewed>(component) != Some(&next) {
        world.insert(component, next);
    }
}

/// Where the viewport's camera is, seen from the system's own object.
fn eye(world: &World, owner: Entity) -> Option<DVec3> {
    let to_owner = world_matrix_of(world, owner)?.inverse();
    let eye = to_owner.transform_point3(DVec3::from_array(world.asset_focus()));
    eye.is_finite().then_some(eye)
}

/// The bodies a camera can ride with, where they are shown now.
fn shown(world: &World, component: Entity, system: &System, easy: bool) -> Vec<Shown> {
    let objects = world.query::<&BodyObject>();
    objects
        .filter(|(_, made)| made.system == component)
        .filter_map(|(_, made)| {
            Some(Shown {
                id: made.body.id.clone(),
                pose: pose_of(&made.body),
                radius_m: radius_m(system, &made.body, easy)?,
            })
        })
        .collect()
}

fn pose_of(body: &Wanted) -> Pose {
    Pose {
        at: DVec3::from_array(body.place),
        turn: turn_of(body.turn_deg.map(f64::from)),
    }
}

fn radius_m(system: &System, body: &Wanted, easy: bool) -> Option<f64> {
    if let Some(ball) = &body.look.ball {
        return Some(f64::from(ball.radius_m));
    }
    // Its linked content stands for it.
    let body = system.body(&body.id)?;
    let real = system.game_radius_km(body)? * 1000.0;
    Some(if easy { easy::radius_m(body) } else { real }).filter(|radius| *radius > 0.0)
}

/// Whether `object` is something on a body of `component`: the designer's own, or part
/// of the linked level or class. Neither the body, nor what draws it.
fn is_on_body(world: &World, object: Entity, component: Entity) -> bool {
    let above = std::iter::successors(Some(object), |object| world.parent_of(*object));
    let mut ours = true;
    for one in above.take(DEEPEST) {
        if let Some(made) = world.get::<BodyObject>(one) {
            let linked = made.body.look.content.is_some();
            return made.system == component && one != object && (linked || !ours);
        }
        ours &= is_member(world, one) || is_generated_child(world, one);
    }
    false
}

/// Keeps where every body is at time zero, for what is removed meanwhile.
fn remember_zero(world: &mut World, component: Entity, system: &Arc<System>) {
    let objects = sync::objects_of(world, component);
    let is_known = |object: &Entity| {
        let zero = world.get::<AtZero>(*object);
        zero.is_some_and(|zero| Arc::ptr_eq(&zero.system, system))
    };
    if objects.values().all(is_known) {
        return;
    }
    let Some(chosen) = world.get::<StarSystemComponent>(component) else {
        return;
    };
    let choices = Choices {
        easy: chosen.easy_to_see_in_editor,
        days: 0.0,
        seconds: 0.0,
        turn_hours: chosen.planets_turn.then_some(0.0),
        ..sync::turning(world, component, chosen)
    };
    for body in bodies(system, &choices, &models::peek) {
        if let Some(object) = objects.get(&body.id) {
            let zero = AtZero {
                place: sync::at(&body),
                system: Arc::clone(system),
            };
            world.insert(*object, zero);
        }
    }
}

/// Moves everything of `component` so that the body the camera rides with stays where
/// it is shown. `wanted` is where the bodies truly are.
pub(crate) fn carry(world: &mut World, component: Entity, wanted: &mut [Wanted]) {
    let Some(viewed) = world.get::<Viewed>(component) else {
        return;
    };
    let mut ride = viewed.ride.clone();
    let place = |id: &BodyId| wanted.iter().find(|body| body.id == *id).map(pose_of);
    let moved = ride.moves(place);
    if ride != viewed.ride {
        let next = Viewed {
            ride: ride.clone(),
            ..viewed.clone()
        };
        world.insert(component, next);
    }
    let Some(moved) = moved else {
        return;
    };
    for body in wanted {
        match ride.on() {
            Some((id, held)) if *id == body.id => {
                body.place = held.at.to_array();
                body.turn_deg = turned_deg(held.turn, [0.0; 3]);
            }
            _ => {
                let pose = moved.around(&pose_of(body));
                body.place = pose.at.to_array();
                body.turn_deg = turned_deg(moved.turn, body.turn_deg.map(f64::from));
            }
        }
    }
}

/// `body` is about to be removed. What a designer put on it stays in the level, where
/// it is then: so the body goes back to its place at time zero first.
pub(crate) fn before_removing(world: &mut World, body: Entity) {
    let zero = world.get::<AtZero>(body).map(|zero| zero.place);
    if let Some(place) = zero {
        world.insert(body, Transform::new(place));
    }
}

/// Rides with `body` from now on, for a camera that is on its way there. Does nothing
/// while time stands still.
pub fn send_camera(world: &mut World, component: Entity, body: &BodyId) {
    let (Some(viewed), Some(chosen)) = (
        world.get::<Viewed>(component),
        world.get::<StarSystemComponent>(component),
    ) else {
        return;
    };
    let Some(system) = library::peek(&chosen.system_asset) else {
        return;
    };
    let shown = shown(world, component, &system, chosen.easy_to_see_in_editor);
    if let Some(body) = shown.iter().find(|one| one.id == *body) {
        let mut next = viewed.clone();
        next.ride.wait_at(body, now() + ARRIVE_SECONDS);
        world.insert(component, next);
    }
}

/// Every body back to time zero for a moment, before the level is saved or played.
/// After that they go on where they were.
pub fn stand_back(world: &mut World) {
    let viewed: Vec<(Entity, Viewed)> = world
        .query::<&Viewed>()
        .map(|(component, viewed)| (component, viewed.clone()))
        .collect();
    if viewed.is_empty() {
        return;
    }
    for (component, then) in viewed {
        world.remove::<Viewed>(component);
        let since = Instant::now();
        world.insert(component, StandsBack { since, then });
    }
    sync::sync(world);
}

/// Whether [`stand_back`] or [`stop`] would do anything.
pub fn is_moved(world: &World) -> bool {
    world.query::<&Viewed>().next().is_some()
}

/// Every body back to time zero, and for good.
pub fn stop(world: &mut World) {
    end(world);
    sync::sync(world);
}

fn end(world: &mut World) {
    let viewed: Vec<(Entity, Option<DMat4>)> = world
        .query::<&Viewed>()
        .map(|(component, viewed)| (component, way_back(world, component, viewed)))
        .collect();
    for (component, back) in viewed {
        world.remove::<Viewed>(component);
        if let Some(back) = back {
            world.insert(component, CameraBack(back));
            CAMERA_WAITS.store(true, Ordering::Release);
        }
    }
    let resting: Vec<Entity> = world.query::<&StandsBack>().map(|(it, _)| it).collect();
    for component in resting {
        world.remove::<StandsBack>(component);
    }
    // The bodies themselves are put back by `sync`, which works their places out anew.
    // Nobody needs to remember them any more.
    let objects: Vec<Entity> = world.query::<&AtZero>().map(|(it, _)| it).collect();
    for object in objects {
        before_removing(world, object);
        world.remove::<AtZero>(object);
    }
}

/// How a camera that rides with a body moves with it when that goes back to its place at
/// time zero. `None` when it can stay.
fn way_back(world: &World, component: Entity, viewed: &Viewed) -> Option<DMat4> {
    let (id, held) = viewed.ride.on()?;
    let object = *sync::objects_of(world, component).get(id)?;
    let zero = &world.get::<AtZero>(object)?.place;
    let zero = Pose {
        at: DVec3::from_array(zero.position),
        turn: turn_of(zero.rotation.map(f64::from)),
    };
    let back = zero.since(held);
    let stays = back.at.length() < 0.001 && back.turn.angle_between(Pose::NONE.turn) < 1.0e-6;
    if stays {
        return None;
    }
    let owner = world_matrix_of(world, world.parent_of(object)?)?;
    let back = DMat4::from_rotation_translation(back.turn, back.at);
    Some(owner * back * owner.inverse())
}

/// Whether a camera in some level has to go back with its body.
pub fn camera_waits() -> bool {
    CAMERA_WAITS.load(Ordering::Acquire)
}

/// How the camera of this level has to move, once.
pub fn take_camera_back(world: &mut World) -> Option<DMat4> {
    let waits: Vec<(Entity, DMat4)> = world
        .query::<&CameraBack>()
        .map(|(component, back)| (component, back.0))
        .collect();
    for (component, _) in &waits {
        world.remove::<CameraBack>(*component);
    }
    if !waits.is_empty() {
        CAMERA_WAITS.store(false, Ordering::Release);
    }
    waits.first().map(|(_, back)| *back)
}
