//! What the plugin registers for a game, and for the editor's level.

use cosmos_system_component::sync::{StarSystems, needs_steps, tick};
use cosmos_system_component::{
    StarSystemComponent, galaxy, jump, library, models, online, scripts, viewing,
};
use engine_backend::scene::game_hooks::{
    AssetChangedRegistration, AssetLinksChangedRegistration, GameSessionRegistration, Pieces,
    TickPhaseRegistration,
};
use engine_backend::scene::{ClassSpec, ComponentsBuilder};
use engine_fs::watchers::AssetChangeKind;
use pulsar_class::replication::ReplicatedStateRegistration;
use pulsar_scenedb::World;
use pulsar_world_registry::{
    ScenePayloadRegistration, SceneSubsystemRegistration, ScriptFunctionsRegistration,
};
use std::ops::ControlFlow;
use ui_types_common::AssetKind;

/// The kind of asset a solar system file is.
const SYSTEM_FILES: &str = "orrery.system";

/// A step that is short enough to be done in one piece.
fn at_once(step: fn(&mut World, f32), seconds: f32) -> Pieces {
    Box::new(move |world| {
        step(world, seconds);
        ControlFlow::Break(())
    })
}

pub(crate) fn build(p: &mut pulsar_plugins::PluginBuilder) {
    p.components().class::<StarSystemComponent>(ClassSpec {
        systems: &[viewing::SYSTEM],
        ..ClassSpec::default()
    });

    // Jump points work only in a game. What happened is told after the scripts.
    p.add(TickPhaseRegistration {
        origin: p.origin(),
        name: "orrery.jump",
        before_systems: Some(|seconds| at_once(jump::tick, seconds)),
        after_scripts: Some(super::events::publish),
    });

    // Jump points watch what the player possesses.
    p.add(GameSessionRegistration {
        origin: p.origin(),
        name: "orrery.traveller",
        begin: None,
        possess: Some(|world, pawn, _| {
            jump::possessed(world, pawn);
            Ok(None)
        }),
        end: None,
    });

    // Time goes by only in a game.
    p.add(TickPhaseRegistration {
        origin: p.origin(),
        name: "orrery.time",
        before_systems: Some(|seconds| at_once(|world, _| tick(world), seconds)),
        after_scripts: None,
    });

    // The server's time is that of its players.
    p.add(ReplicatedStateRegistration {
        origin: p.origin(),
        name: online::STATE,
        news: online::news,
        hear: online::hear,
    });

    // Keeps the bodies in the level, while editing and in the game.
    p.add(SceneSubsystemRegistration {
        origin: p.origin(),
        name: StarSystems::NAME,
        install: |scene| scene.register_subsystem(StarSystems),
    });

    // Nothing is handed to the renderer: this is how content asks for another
    // step when nothing in the level itself changes.
    p.add(ScenePayloadRegistration {
        origin: p.origin(),
        key: StarSystems::NAME,
        publish: |_, _| None,
        settling: needs_steps,
    });

    // A saved file reaches every open level that shows it.
    p.add(AssetChangeKind {
        origin: p.origin(),
        id: "orrery.system_files",
        kind_of: |path| {
            (library::is_system_file(path) || galaxy::is_galaxy_file(path))
                .then(|| AssetKind::Custom(SYSTEM_FILES.into()))
        },
    });
    p.add(AssetChangedRegistration {
        origin: p.origin(),
        name: "orrery.systems.reload",
        on_changed: |_, path| usize::from(library::is_system_file(path) && library::changed(path)),
    });

    p.add(AssetChangedRegistration {
        origin: p.origin(),
        name: "orrery.galaxy.reload",
        on_changed: |_, path| {
            if !galaxy::is_galaxy_file(path) {
                return 0;
            }
            galaxy::changed();
            1
        },
    });

    // The size of a model may be another one now.
    p.add(AssetChangedRegistration {
        origin: p.origin(),
        name: "orrery.models.reload",
        on_changed: |_, path| usize::from(models::changed(path)),
    });

    // A renamed file is found again.
    p.add(AssetLinksChangedRegistration {
        origin: p.origin(),
        name: "orrery.systems.relink",
        relink: |_| {
            library::places_changed();
            models::places_changed();
            0
        },
    });

    // The `orrery::` functions of scripts and Blueprints.
    p.add(ScriptFunctionsRegistration {
        origin: p.origin(),
        namespace: scripts::NAMESPACE,
        functions: scripts::all,
    });
}
