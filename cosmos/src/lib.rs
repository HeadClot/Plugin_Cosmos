//! Cosmos (`headclot.cosmos`): solar systems and the planets in them. The
//! plugin's root crate, the one place it registers what it contributes.
//!
//! `systems/` and `planets/` each hold the crates of one side, in the same
//! order: the file and its maths (no engine, no UI), the rules of editing (no
//! engine, no UI), what games link, and the tab of the editor.

// The descriptor and the build: linking the root installs the plugin.
pulsar_plugins::installed!("pulsar-plugin.toml", build);

// The level editor's text (`locales/`).
#[cfg(feature = "editor")]
rust_i18n::i18n!("locales", fallback = "en");

mod planets;
#[cfg(feature = "editor")]
mod rivals;
mod systems;

/// Everything the plugin registers.
pub fn build(p: &mut pulsar_plugins::PluginBuilder) {
    systems::build(p);
    planets::build(p);
    #[cfg(feature = "editor")]
    rivals::build(p);
}

// Hosts and tests reach the plugin's crates through its root. Game code asks
// about solar systems through `cosmos_system_component`.
pub use cosmos_planet_component;
pub use cosmos_system;
pub use cosmos_system_component;
#[cfg(feature = "editor")]
pub use cosmos_system_editor;

// The plugin as a library of its own, which the editor loads.
#[cfg(feature = "dll")]
plugin_editor_api::export_library_plugin!();

#[cfg(test)]
mod tests {
    /// Every registration names this root, so it resolves to the plugin's id.
    #[test]
    fn every_registration_resolves_to_the_plugin() {
        let ours: Vec<_> = pulsar_plugins::contributions()
            .into_iter()
            .filter(|summary| summary.origin == pulsar_plugins::origin!())
            .collect();
        let classes = ours
            .iter()
            .filter(|summary| summary.category == "component.class");
        assert_eq!(classes.count(), 2, "{ours:?}");
        for summary in &ours {
            assert_eq!(
                pulsar_plugins::plugin_of(summary.origin).map(|plugin| plugin.id.as_str()),
                Some("headclot.cosmos"),
                "{summary:?}"
            );
        }
    }
}
