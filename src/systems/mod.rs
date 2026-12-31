//! What the plugin registers for solar systems: the `.starsystem` file, its tab
//! and the systems in levels.

#[cfg(feature = "editor")]
mod editor;
mod events;
#[cfg(feature = "editor")]
// The tool takes one argument for each thing it can do, and its macro drops an
// allow on the function itself.
#[allow(clippy::too_many_arguments)]
mod probe;
#[cfg(feature = "gpu")]
mod rendering;
mod runtime;

pub(crate) fn build(p: &mut pulsar_plugins::PluginBuilder) {
    runtime::build(p);
    #[cfg(feature = "gpu")]
    rendering::build(p);
    #[cfg(feature = "editor")]
    editor::build(p);
    #[cfg(feature = "editor")]
    probe::build(p);
}
