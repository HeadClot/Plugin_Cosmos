//! What the terrain plugin registers for a game that draws.

use engine_backend::subsystems::render::RenderFeatureRegistration;
use pulsar_world_registry::scene_payloads::ScenePayloadRegistration;

fn render_features() -> helio_feature_api::FeatureSet {
    helio_feature_api::FeatureSet::new().with(cosmos_planet_pass::TerrainFeature)
}

pub(crate) fn build(p: &mut pulsar_plugins::PluginBuilder) {
    // The scene's planets, handed to the terrain pass every frame.
    p.add(ScenePayloadRegistration {
        origin: p.origin(),
        key: cosmos_planet_component::PLANETS_KEY,
        publish: cosmos_planet_component::publish_planets,
        settling: cosmos_planet_component::settling,
    });
    p.add(RenderFeatureRegistration {
        origin: p.origin(),
        features: render_features,
        configure: |config| config,
    });
}
