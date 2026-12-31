//! The planet component, and the planets it publishes for drawing.

use std::any::Any;
use std::sync::Arc;

use engine_class_derive::{engine_class, world_component};
use glam::DQuat;
use pulsar_scene_model::attachments::{self, ComponentOwner};
use pulsar_scene_model::hierarchy_transform::world_matrix_of;
use pulsar_scenedb::phase::SimulateA;
use pulsar_scenedb::{Entity, Subsystem, World};

pub mod library;

pub use cosmos_planet;
pub use cosmos_planet_api::{PLANETS_KEY, Planet};
use library::Answer;

pulsar_world_registry::asset_path_type! {
    /// A planet file, project-relative.
    pub PlanetPath,
    empty = "Smooth ball",
    extensions = ["planet"]
}

/// A planet's ground. The object's place and turn are the planet's middle and
/// turn; its scale is not used.
#[engine_class(category = "Rendering", clone, debug, serialize, deserialize)]
#[serde(default)]
pub struct PlanetTerrainComponent {
    #[property]
    pub enabled: bool,
    /// Metres from the middle to the ground.
    #[property]
    pub radius_m: f64,
    /// The planet: its land, climate and biomes. Without one it is a smooth
    /// ball.
    // Ends in `_asset`, by which packaging knows the game needs the file.
    #[property]
    pub planet_asset: PlanetPath,
    /// Gives this planet other land than the file's, so that one file serves
    /// several. 0 is the file's own.
    #[property]
    pub seed: u32,
}

impl Default for PlanetTerrainComponent {
    fn default() -> Self {
        Self {
            enabled: true,
            radius_m: 1000.0,
            planet_asset: PlanetPath::default(),
            seed: 0,
        }
    }
}

// A world class, registered by the plugin's root (not here).
#[world_component]
impl PlanetTerrainComponent {}

impl PlanetTerrainComponent {
    /// Its ground, to ask for heights, climate and biomes. `None` while its
    /// file is being read, and when it is off.
    pub fn ground(&self) -> Option<Arc<cosmos_planet::Ground>> {
        match self.answer()? {
            Answer::Ready(_, ground) | Answer::Failed(_, ground, _) => Some(ground),
            Answer::Waiting => None,
        }
    }

    fn is_shown(&self) -> bool {
        self.enabled && self.radius_m.is_finite() && self.radius_m > 0.0
    }

    fn answer(&self) -> Option<Answer> {
        let seed = (self.seed != 0).then_some(u64::from(self.seed));
        self.is_shown()
            .then(|| library::ground(&self.planet_asset.0, self.radius_m, seed))
    }
}

/// A planet that code puts into a scene, such as the globe of the planet
/// editor. It is drawn exactly as given, on an entity that needs nothing else.
/// Insert it again to change it. Its `id` is not used: [`planets`] names it by
/// its entity.
#[derive(Clone, Debug)]
pub struct PlacedPlanet(pub Planet);

/// Every planet of `world` there is to draw. What is wrong with the others'
/// files goes into `problems`.
pub fn planets(world: &World, problems: &mut Vec<String>) -> Vec<Planet> {
    let placed = world
        .query::<&PlacedPlanet>()
        .map(|(entity, planet)| Planet {
            id: entity.0,
            ..planet.0.clone()
        });
    world
        .query::<(&PlanetTerrainComponent, &ComponentOwner)>()
        .filter_map(|(instance, (planet, owner))| {
            if !planet.is_shown() || !attachments::is_enabled(world, instance) {
                return None;
            }
            let at = world_matrix_of(world, owner.entity())?;
            let (_, rotation, centre) = at.to_scale_rotation_translation();
            let (recipe, ground) = match planet.answer()? {
                Answer::Ready(recipe, ground) => (recipe, ground),
                Answer::Failed(recipe, ground, problem) => {
                    problems.push(problem);
                    (recipe, ground)
                }
                Answer::Waiting => return None,
            };
            Some(Planet {
                id: instance.0,
                centre,
                rotation: if rotation.is_finite() {
                    rotation
                } else {
                    DQuat::IDENTITY
                },
                ground,
                recipe,
                coarse: false,
            })
        })
        .chain(placed)
        .collect()
}

/// The scene's payload (`ScenePayloadRegistration`).
pub fn publish_planets(
    world: &World,
    problems: &mut Vec<String>,
) -> Option<Arc<dyn Any + Send + Sync>> {
    let planets = planets(world, problems);
    (!planets.is_empty()).then(|| Arc::new(planets) as Arc<dyn Any + Send + Sync>)
}

/// On a planet component: the version of its file the level was last told of.
struct Told(Option<Arc<cosmos_planet::Recipe>>);

fn is_told(world: &World, instance: Entity, planet: &PlanetTerrainComponent) -> bool {
    let told = world.get::<Told>(instance);
    let told = told.as_ref().and_then(|told| told.0.as_ref());
    library::is_same(told, library::recipe(&planet.planet_asset.0).as_ref())
}

/// Whether a planet's file is still being read, or the level has not been told
/// of its newest version. The renderer then steps and draws a level in which
/// nothing moves.
pub fn settling(world: &World) -> bool {
    world
        .query::<&PlanetTerrainComponent>()
        .filter(|(_, planet)| planet.is_shown())
        .any(|(instance, planet)| {
            library::is_waiting(&planet.planet_asset.0) || !is_told(world, instance, planet)
        })
}

/// Tells a level that a planet file has another version, saved or not. That is
/// a change of the level, so every view of it draws again, and not only the one
/// that looked first.
#[derive(Default)]
pub struct PlanetVersions;

impl PlanetVersions {
    pub const NAME: &'static str = "headclot.cosmos.planet_versions";
}

impl Subsystem for PlanetVersions {
    fn name(&self) -> &'static str {
        Self::NAME
    }

    fn simulate_a(&mut self, world: &mut World, _witness: &SimulateA) {
        let news: Vec<_> = world
            .query::<&PlanetTerrainComponent>()
            .filter(|(instance, planet)| planet.is_shown() && !is_told(world, *instance, planet))
            .map(|(instance, planet)| (instance, library::recipe(&planet.planet_asset.0)))
            .collect();
        for (instance, recipe) in news {
            world.insert(instance, Told(recipe));
        }
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

#[cfg(test)]
mod tests {
    use cosmos_planet::{Ground, Recipe};
    use glam::DVec3;
    use pulsar_scene_model::attachments::{NewInstance, spawn_instance};
    use pulsar_scene_model::{Transform, TransformValue};
    use pulsar_scenedb::{SceneDb, SharedChangeTracker};

    use super::*;

    /// A scene that counts its changes, as the engine makes them.
    fn scene() -> SceneDb {
        let mut scene = SceneDb::new();
        let tracker = SharedChangeTracker::counting();
        scene.world.attach_change_tracker(tracker);
        scene
    }

    fn placed(radius: f64) -> PlacedPlanet {
        let recipe = Arc::new(Recipe::bare());
        PlacedPlanet(Planet {
            id: 0,
            centre: DVec3::new(1.0, 2.0, 3.0),
            rotation: DQuat::from_rotation_y(0.5),
            ground: Arc::new(Ground::new(&recipe, radius, None)),
            recipe,
            coarse: false,
        })
    }

    /// Puts a planet component on an object, and returns the component's entity.
    fn attach(world: &mut World, planet: PlanetTerrainComponent) -> Entity {
        let object = world.spawn();
        world.insert(object, Transform::new(TransformValue::default()));
        let new = NewInstance::new("PlanetTerrainComponent");
        let instance = spawn_instance(world, object, new).expect("the object is alive");
        world.insert(instance, planet);
        instance
    }

    #[test]
    fn a_placed_planet_is_listed_as_given_beside_the_others() {
        let mut scene = scene();
        let globe = scene.world.spawn();
        let given = placed(5000.0);
        scene.world.insert(globe, given.clone());
        let other = attach(&mut scene.world, PlanetTerrainComponent::default());

        let listed = planets(&scene.world, &mut Vec::new());
        assert_eq!(listed.len(), 2);
        assert_ne!(globe.0, other.0);
        assert!(listed.iter().any(|planet| planet.id == other.0));
        let ours = listed.iter().find(|planet| planet.id == globe.0);
        let ours = ours.expect("it is listed under its entity");
        assert_eq!(
            (ours.centre, ours.rotation),
            (given.0.centre, given.0.rotation)
        );
        assert!(Arc::ptr_eq(&ours.ground, &given.0.ground));
        assert!(Arc::ptr_eq(&ours.recipe, &given.0.recipe));
    }

    #[test]
    fn replacing_a_placed_planet_changes_the_level() {
        let mut scene = scene();
        let globe = scene.world.spawn();
        scene.world.insert(globe, placed(5000.0));
        let before = scene.world.revision();
        scene.world.insert(globe, placed(6000.0));
        assert!(scene.world.revision() > before);
        let listed = planets(&scene.world, &mut Vec::new());
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].ground.radius(), 6000.0);
    }

    #[test]
    fn a_still_level_is_told_of_every_new_version_once() {
        // No such file, so that only the unsaved version can be shown.
        let path = std::env::temp_dir().join("terrain_component_told/none.planet");
        let mut scene = scene();
        scene.register_subsystem(PlanetVersions);
        let planet = PlanetTerrainComponent {
            planet_asset: PlanetPath(path.to_string_lossy().into_owned()),
            ..PlanetTerrainComponent::default()
        };
        attach(&mut scene.world, planet);
        // The first look starts to read the file. It ends in a problem.
        while settling(&scene.world) {
            planets(&scene.world, &mut Vec::new());
            std::thread::yield_now();
        }

        let shown = |scene: &SceneDb| planets(&scene.world, &mut Vec::new())[0].recipe.clone();
        let told = |scene: &mut SceneDb| {
            assert!(settling(&scene.world), "it has to look again");
            let before = scene.world.revision();
            scene.simulate();
            let after = scene.world.revision();
            assert!(after > before, "every view of the level draws");
            assert!(!settling(&scene.world));
            scene.simulate();
            assert_eq!(scene.world.revision(), after, "and then it is still");
        };
        for _ in 0..2 {
            let unsaved = Arc::new(Recipe::bare());
            library::show_unsaved(&path, unsaved.clone());
            told(&mut scene);
            assert!(Arc::ptr_eq(&shown(&scene), &unsaved));
        }
        library::drop_unsaved(&path);
        told(&mut scene);
    }
}
