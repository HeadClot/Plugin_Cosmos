//! What the plugin adds to the editor (the `editor` feature).

use ui_common::asset_thumbnails::ThumbnailRendererRegistration;

pub(crate) fn build(p: &mut pulsar_plugins::PluginBuilder) {
    // The tab that opens planet files and presets.
    p.add(plugin_manager::PluginEditorProvider {
        origin: p.origin(),
        id: cosmos_planet_editor::PROVIDER_ID,
        create: cosmos_planet_editor::PlanetEditorProvider::create,
    });
    // What other plugins and assistants can ask for by name.
    for tool in cosmos_planet_editor::tools::all(p.origin()) {
        p.add(tool);
    }
    // The files that an assistant can read, check and write.
    for format in cosmos_planet_editor::formats::all(p.origin()) {
        p.add(format);
    }
    // The pictures of planets and presets in the content browser.
    for extension in cosmos_planet_editor::EXTENSIONS {
        p.add(ThumbnailRendererRegistration {
            origin: p.origin(),
            extension,
            render: cosmos_planet_editor::thumbnail::of_file,
        });
    }
}
