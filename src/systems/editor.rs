//! What the plugin adds to the editor (the `editor` feature).

use rust_i18n::t;
use ui_common::asset_thumbnails::ThumbnailRendererRegistration;
use ui_common::editor_tools::StatusBarItemRegistration;
use ui_level_editor::extend::{CameraFraming, CreateEntry, Interaction};

pub(crate) fn build(p: &mut pulsar_plugins::PluginBuilder) {
    // The icon the editor shows beside this plugin (Extensions window).
    p.add(pulsar_plugins::PluginIcon {
        origin: p.origin(),
        format: pulsar_plugins::IconFormat::Png,
        bytes: include_bytes!("../../icon.png"),
    });
    p.add(plugin_manager::PluginEditorProvider {
        origin: p.origin(),
        id: cosmos_system_editor::PROVIDER_ID,
        create: cosmos_system_editor::StarSystemEditorProvider::create,
    });
    // Reaches the window before any of our tabs is open. It shows nothing.
    p.add(StatusBarItemRegistration {
        origin: p.origin(),
        id: "orrery.bridge",
        order: 1000,
        build: cosmos_planet_editor::open::bridge,
    });
    p.add(CreateEntry {
        origin: p.origin(),
        id: "star_system",
        menu_label: Some(label),
        environment_label: None,
        quick_add: None,
        offered: None,
        order: 350,
        create: cosmos_system_editor::level::create_solar_system,
    });
    // The planet button in the header of the Hierarchy: always in view, for a
    // planet's inspector can only show one after scrolling. The engine has buttons
    // there only as create entries; this one makes nothing.
    p.add(CreateEntry {
        origin: p.origin(),
        id: "orrery_open",
        menu_label: None,
        environment_label: None,
        quick_add: Some((|| ui::IconName::PlanetSat, open_label)),
        offered: None,
        order: 351,
        create: cosmos_system_editor::level::open_selected,
    });
    // The picture of a solar system in the content browser.
    p.add(ThumbnailRendererRegistration {
        origin: p.origin(),
        extension: cosmos_system::EXTENSION,
        render: cosmos_system_editor::pictures::of_file,
    });
    // Reaches the open levels. The editor asks it about each of them all the time.
    p.add(Interaction {
        origin: p.origin(),
        id: "orrery.levels",
        in_progress: cosmos_system_editor::level::has_work,
        finish: cosmos_system_editor::level::do_work,
    });
    // How Focus, and "Show in the level", look at a planet.
    p.add(CameraFraming {
        origin: p.origin(),
        id: "orrery.bodies",
        frame: cosmos_system_editor::level::frame,
    });
}

fn label() -> String {
    t!("Orrery.Create.StarSystem").to_string()
}

fn open_label() -> String {
    t!("Orrery.Open.Selected").to_string()
}
