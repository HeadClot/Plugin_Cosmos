//! What the plugin registers for planets: the `.planet` file, its tab and the
//! ground of planets in levels.

#[cfg(feature = "editor")]
mod editor;
#[cfg(feature = "gpu")]
mod rendering;
mod runtime;

pub(crate) fn build(p: &mut pulsar_plugins::PluginBuilder) {
    runtime::build(p);
    #[cfg(feature = "editor")]
    editor::build(p);
}
