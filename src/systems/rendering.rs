//! What the plugin registers for a game that draws (and the editor).

use cosmos_system_component::draw;
use engine_backend::subsystems::render::RenderFeatureRegistration;
use pulsar_world_registry::ScenePayloadRegistration;

pub(crate) fn build(p: &mut pulsar_plugins::PluginBuilder) {
    // Stars and far bodies, a jump point from outside, and the tunnel of a jump.
    p.add(RenderFeatureRegistration {
        origin: p.origin(),
        features: draw::features,
        configure: |config| config,
    });
    p.add(ScenePayloadRegistration {
        origin: p.origin(),
        key: draw::TUNNEL.key(),
        publish: |world, _| draw::publish_tunnel(world),
        settling: draw::tunnel_shows,
    });
    p.add(ScenePayloadRegistration {
        origin: p.origin(),
        key: draw::PORTAL.key(),
        publish: |world, _| draw::publish_portal(world),
        settling: draw::portal_shows,
    });
    // Stars, and bodies that are only points.
    p.add(ScenePayloadRegistration {
        origin: p.origin(),
        key: draw::FAR_BODIES.key(),
        publish: |world, _| draw::publish_far(world),
        // They only change when the level does.
        settling: |_| false,
    });
}
