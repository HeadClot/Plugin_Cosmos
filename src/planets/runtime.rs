//! What the terrain plugin registers for a game (and the editor).

use cosmos_planet_component::{PlanetTerrainComponent, library};
use engine_backend::scene::game_hooks::AssetChangedRegistration;
use engine_backend::scene::{ClassSpec, ComponentsBuilder};
use engine_fs::watchers::AssetChangeKind;
use ui_types_common::AssetKind;

/// The kind of asset a planet file is.
const PLANET_FILES: &str = "terrain.planet";

pub(crate) fn build(p: &mut pulsar_plugins::PluginBuilder) {
    p.components()
        .class::<PlanetTerrainComponent>(ClassSpec::default());

    // A saved file reaches every open level that shows it.
    p.add(AssetChangeKind {
        origin: p.origin(),
        id: "terrain.planet_files",
        kind_of: |path| {
            library::is_planet_file(path).then(|| AssetKind::Custom(PLANET_FILES.into()))
        },
    });
    p.add(AssetChangedRegistration {
        origin: p.origin(),
        name: "terrain.planets.reload",
        on_changed: |_, path| {
            if library::is_planet_file(path) {
                library::changed(path)
            } else {
                0
            }
        },
    });

    // Only views have to draw again. Whoever asks for a planet's ground always
    // gets the newest.
    #[cfg(feature = "gpu")]
    {
        use cosmos_planet_component::PlanetVersions;
        use pulsar_world_registry::SceneSubsystemRegistration;

        p.add(SceneSubsystemRegistration {
            origin: p.origin(),
            name: PlanetVersions::NAME,
            install: |scene| scene.register_subsystem(PlanetVersions),
        });
        super::rendering::build(p);
    }
}

#[cfg(all(test, feature = "gpu"))]
mod tests {
    #[test]
    fn registers_its_feature() {
        let features =
            engine_backend::subsystems::render::helio_renderer::render_features::plugin_features();
        assert!(
            features.ids().contains(&"headclot.cosmos"),
            "features: {:?}",
            features.ids()
        );
    }
}
