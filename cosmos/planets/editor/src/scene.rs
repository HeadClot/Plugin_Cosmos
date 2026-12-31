//! What the engine's renderer is given to draw the globe: a scene of the tab's
//! own with one planet, a sun and a sky. No level holds any of it.
//!
//! The camera stands still at the middle of the scene and the planet moves in
//! front of it (`cosmos_planet_design::camera`), so every number is small where the
//! eye is, at any size of planet.

use std::any::Any;
use std::sync::{Arc, Mutex};

use cosmos_planet_component::{PlacedPlanet, Planet};
use engine_backend::scene::components::TransformValue;
use engine_backend::scene::{
    SceneWorldExt as _, SharedScene, SpawnObject, hierarchy_transform, new_scene,
};
use engine_backend::services::gpu_renderer::{GpuRenderer, GpuRendererBuilder};
use engine_backend::subsystems::render::EditorCameraState;
use engine_backend::subsystems::render::helio_renderer::pipelines;
use glam::DVec3;
use pulsar_scene_model::attachments::NewInstance;
use pulsar_scenedb::{Entity, World};
use pulsar_world_registry::{
    ComponentPayload, attach_component, components_with_method, get_component_property,
    set_component_property,
};
use serde_json::{Value, json};

const SKY: &str = "AtmosphereComponent";
/// The method by which a sky takes on a planet's air, as in any level.
const FOLLOW_GROUND: &str = "follow_ground";

/// The highest the air of the globe goes, in sizes of the planet.
const MOST_AIR: f64 = 0.5;
/// The sky takes no layer of air thinner than this.
const LEAST_LAYER_KM: f64 = 0.01;
const THICKNESS: &str = "thickness_km";
/// The layers of the air: how high each reaches, and what fills it.
const LAYERS: [(&str, &[&str]); 3] = [
    ("rayleigh_scale_height_km", &["rayleigh_scattering"]),
    ("mie_scale_height_km", &["mie_scattering", "mie_absorption"]),
    ("ozone_width_km", &["ozone_absorption"]),
];

/// Lowers the air of a small planet, so that the whole planet is seen from
/// outside of it. Air is as high on every planet, 100 km for most kinds, which
/// is far out for a planet of 20 km. Each layer keeps as much air as it had, so
/// the planet looks like a larger one of the same kind. `None` leaves the air as
/// it is.
fn lowered(
    radius_m: f64,
    read: impl Fn(&str) -> Result<Value, String>,
) -> Result<Option<Vec<(&'static str, Value)>>, String> {
    let number = |name: &str| {
        let value = read(name)?;
        value.as_f64().ok_or(format!("{name} is no number"))
    };
    let thickness = number(THICKNESS)?;
    let most = radius_m / 1000.0 * MOST_AIR;
    if thickness <= most {
        return Ok(None);
    }
    let by = most / thickness;
    let middle = "ozone_center_km";
    let mut out = vec![
        (THICKNESS, json!(most)),
        (middle, json!(number(middle)? * by)),
    ];
    for (height, contents) in LAYERS {
        let before = number(height)?;
        if before <= 0.0 {
            continue;
        }
        let after = (before * by).max(LEAST_LAYER_KM);
        out.push((height, json!(after)));
        for name in contents {
            let channels = read(name)?;
            let channels = channels.as_array().ok_or(format!("{name} is no list"))?;
            let denser = channels.iter().map(|channel| {
                let channel = channel.as_f64().unwrap_or_default();
                channel * before / after
            });
            out.push((*name, denser.collect()));
        }
    }
    Ok(Some(out))
}

/// The air round a planet.
#[derive(Clone, Debug, PartialEq)]
pub struct Sky {
    /// From the planet's middle to the lowest ground, where the air begins.
    radius_m: f64,
    /// As the sky's plugin names it.
    air: String,
}

impl Sky {
    /// `None` for a planet without air.
    pub fn of(planet: &Planet) -> Option<Self> {
        let air = &planet.recipe.air;
        let ground = &planet.ground;
        (!air.is_empty() && air != "None").then(|| Self {
            radius_m: (ground.radius() + ground.range()[0]).max(1.0),
            air: air.clone(),
        })
    }

    /// Gives the sky at `instance` this air. What the air is made of is the
    /// sky plugin's to say.
    fn fill(&self, world: &mut World, instance: Entity) -> Result<(), String> {
        let whole = || Box::new(1.0f64) as Box<dyn Any>;
        for sky in components_with_method(FOLLOW_GROUND) {
            if !world.has_component(instance, sky) {
                continue;
            }
            let mut arguments: Vec<Box<dyn Any>> = vec![
                Box::new(true),
                Box::new(self.radius_m),
                Box::new(self.air.clone()),
                // Its density, its tint, and its haze.
                whole(),
                whole(),
                whole(),
                whole(),
                whole(),
            ];
            world
                .call_component_method(instance, sky, FOLLOW_GROUND, &mut arguments)
                .map_err(|error| format!("{error:?}"))?;
        }
        Ok(())
    }

    /// See [`lowered`]. `object` has the sky.
    fn lower(&self, world: &mut World, object: Entity) -> Result<(), String> {
        let read = |name: &str| {
            get_component_property(world, object, SKY, 0, name).map_err(|error| error.to_string())
        };
        for (name, value) in lowered(self.radius_m, read)?.unwrap_or_default() {
            set_component_property(world, object, SKY, 0, name, value)
                .map_err(|error| error.to_string())?;
        }
        Ok(())
    }
}

/// What the globe shows.
#[derive(Clone)]
pub struct Shown {
    /// Where it is in front of the camera.
    pub planet: Planet,
    pub sky: Option<Sky>,
    /// The way to the sun, for the camera.
    pub sun: DVec3,
}

/// The parts of the scene that change.
pub struct Stage {
    planet: Entity,
    sun: Entity,
    sky: Entity,
    air: Option<Sky>,
}

fn attach(world: &mut World, object: Entity, class: &str, data: Value) -> Result<Entity, String> {
    attach_component(
        world,
        object,
        NewInstance::new(class),
        ComponentPayload::Json(data),
    )
    .map_err(|error| error.to_string())
}

/// The turn, in degrees, of a light that shines from `toward`. A light shines
/// down its own -Y.
fn shining_from(toward: DVec3) -> [f32; 3] {
    let toward = toward.try_normalize().unwrap_or(DVec3::Z);
    let (y, x) = (toward.x.atan2(toward.z), toward.y.clamp(-1.0, 1.0).acos());
    [x.to_degrees() as f32, y.to_degrees() as f32, 0.0]
}

fn spawn_sky(world: &mut World, sky: Option<&Sky>, centre: DVec3) -> Result<Entity, String> {
    let mut object = SpawnObject::new("sky");
    object.transform.position = centre.to_array();
    let object = world
        .spawn_object(object)
        .map_err(|error| error.to_string())?;
    let space = json!({ "placement": "OpenSpace", "clouds_enabled": false });
    // Air of a name that nobody knows leaves the stars.
    let filled = attach(world, object, SKY, space).and_then(|instance| {
        sky.map_or(Ok(()), |sky| {
            sky.fill(world, instance)?;
            sky.lower(world, object)
        })
    });
    if let Err(error) = filled {
        tracing::warn!("the globe has no air: {error}");
    }
    Ok(object)
}

impl Stage {
    fn new(world: &mut World, shown: Shown) -> Result<Self, String> {
        let mut sun = SpawnObject::new("sun");
        sun.transform.rotation = shining_from(shown.sun);
        let sun = world.spawn_object(sun).map_err(|error| error.to_string())?;
        let light = json!({
            "general": { "light_type": "Directional" },
            "intensity": { "intensity": 6.0 },
            // Hills shade themselves. A shadow map has no reach from orbit.
            "shadows": { "cast_shadows": false },
        });
        // Without the lights' or the sky's plugin there is still a planet to see.
        if let Err(error) = attach(world, sun, "LightComponent", light) {
            tracing::warn!("the globe has no sun: {error}");
        }
        let sky = spawn_sky(world, shown.sky.as_ref(), shown.planet.centre)?;
        let planet = world.spawn();
        world.insert(planet, PlacedPlanet(shown.planet));
        Ok(Self {
            planet,
            sun,
            sky,
            air: shown.sky,
        })
    }

    /// Shows `shown` instead, all of it in one frame.
    pub fn show(&mut self, world: &mut World, shown: Shown) {
        let centre = shown.planet.centre;
        world.insert(self.planet, PlacedPlanet(shown.planet));
        if self.air != shown.sky {
            world.despawn_tree(self.sky);
            match spawn_sky(world, shown.sky.as_ref(), centre) {
                Ok(sky) => self.sky = sky,
                Err(error) => tracing::warn!("the globe has no sky: {error}"),
            }
            self.air = shown.sky;
        }
        let sun = TransformValue {
            rotation: shining_from(shown.sun),
            ..TransformValue::default()
        };
        let sky = TransformValue {
            position: centre.to_array(),
            ..TransformValue::default()
        };
        hierarchy_transform::write_transforms(world, &[(self.sun, sun), (self.sky, sky)]);
    }
}

/// A renderer and the scene it draws.
pub struct Built {
    pub engine: Arc<Mutex<GpuRenderer>>,
    pub scene: SharedScene,
    pub stage: Stage,
}

/// Makes them. It takes a while, so it runs in a task.
pub fn build(shown: Shown) -> Result<Built, String> {
    profiling::profile_scope!("Terrain::editor_scene");
    let scene: SharedScene = Arc::new(parking_lot::RwLock::new(new_scene()));
    let stage = Stage::new(&mut scene.write().world, shown)?;
    let engine = GpuRendererBuilder::new(1, 1)
        .scene_db(scene.clone())
        .build();
    pipelines::ensure_project_pipelines();
    if let Some(mailbox) = engine.editor_mailbox() {
        let shipped = pipelines::LEGACY_DEFAULT_PIPELINE.to_string();
        mailbox.set_render_pipeline(Some(pipelines::migrate_pipeline_id(shipped)));
        // Nothing in the scene moves by itself, so nothing is drawn for it.
        mailbox.set_viewport_realtime(false);
        mailbox.set_viewport_grid(false);
        mailbox.queue_camera(EditorCameraState {
            position: [0.0; 3],
            yaw: 0.0,
            pitch: 0.0,
        });
    }
    Ok(Built {
        engine: Arc::new(Mutex::new(engine)),
        scene,
        stage,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_whole_of_a_small_planet_is_seen_from_outside_its_air() {
        use cosmos_planet_design::camera::{Camera, Lens};
        use std::collections::BTreeMap;

        let earth = BTreeMap::from([
            (THICKNESS, json!(100.0)),
            ("rayleigh_scale_height_km", json!(8.0)),
            ("rayleigh_scattering", json!([0.005, 0.013, 0.033])),
            ("mie_scale_height_km", json!(1.2)),
            ("mie_scattering", json!([0.004, 0.004, 0.004])),
            ("mie_absorption", json!([0.0004, 0.0004, 0.0004])),
            ("ozone_center_km", json!(25.0)),
            ("ozone_width_km", json!(15.0)),
            ("ozone_absorption", json!([0.0006, 0.0018, 0.0])),
        ]);
        let lower = |radius_m: f64| {
            let read = |name: &str| earth.get(name).cloned().ok_or(name.to_owned());
            lowered(radius_m, read).expect("reads")
        };
        assert_eq!(lower(200_000.0), None, "a large one keeps its air");
        for radius_m in [1000.0, 20_000.0, 45_000.0, 199_000.0] {
            let mut air = earth.clone();
            air.extend(lower(radius_m).expect("a small one"));
            let recipe = cosmos_planet_component::cosmos_planet::Recipe::bare();
            let ground =
                cosmos_planet_component::cosmos_planet::Ground::new(&recipe, radius_m, None);
            for (fov_y, aspect) in [(0.8, 0.5), (0.8, 2.0), (1.2, 1.0)] {
                let height = Camera::whole(&ground, Lens { fov_y, aspect }).height();
                let top = air[THICKNESS].as_f64().expect("a number") * 1000.0;
                assert!(height > top, "{radius_m}: {height} m is below {top} m");
            }
            // As much of everything above each place as before.
            for (height, contents) in LAYERS {
                let much = |air: &BTreeMap<&str, Value>, name: &str| {
                    air[name][1].as_f64().expect("a number")
                        * air[height].as_f64().expect("a number")
                };
                for name in contents {
                    let (now, before) = (much(&air, name), much(&earth, name));
                    assert!((now - before).abs() < 1.0e-9, "{name} at {radius_m}");
                }
            }
        }
    }

    #[test]
    fn light_shines_away_from_the_sun() {
        for toward in [
            DVec3::new(0.0, 0.0, 1.0),
            DVec3::new(0.3, 0.8, -0.5).normalize(),
            DVec3::new(-0.9, -0.2, 0.1).normalize(),
        ] {
            let [x, y, _] = shining_from(toward).map(|degrees| f64::from(degrees).to_radians());
            let turn = glam::DQuat::from_rotation_y(y) * glam::DQuat::from_rotation_x(x);
            assert!((turn * DVec3::NEG_Y + toward).length() < 1.0e-6);
        }
    }
}
