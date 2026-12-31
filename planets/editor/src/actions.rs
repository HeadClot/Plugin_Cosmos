//! The commands of the tab. Each can have keys, which the designer can change in
//! the editor's keyboard shortcuts.

use gpui::{App, Context, Div, Global, InteractiveElement as _, KeyBinding, actions};
use plugin_editor_api::{Redo, Undo};

use crate::panel::PlanetEditor;

actions!(
    planet,
    [
        /// Saves the planet to its file.
        Save,
        /// Goes on to the next view.
        NextView,
        /// Lands at eye height.
        Land,
        /// Shows the whole planet.
        WholePlanet,
        /// Turns the sun on, or lights the planet evenly.
        ToggleSun,
        /// Closes the card for variations, or selects no biome and no place.
        SelectNothing,
        /// Takes the selected biome out of the planet.
        RemoveBiome,
        /// Adds a copy of the selected biome.
        DuplicateBiome,
        /// Opens the card for variations, and makes one when it is open.
        Randomise,
        /// Puts the panels back where they were at first.
        ResetLayout,
    ]
);

/// The tab.
pub const CONTEXT: &str = "PlanetEditor";
/// The tab, while no text is typed.
const NOT_TYPING: &str = "PlanetEditor && !Input";

struct Bound;

impl Global for Bound {}

/// Gives the commands their keys, the first time a tab opens. Keys the designer
/// chose come before these.
pub fn bind_keys(cx: &mut App) {
    if cx.has_global::<Bound>() {
        return;
    }
    cx.set_global(Bound);
    let here = Some(NOT_TYPING);
    cx.bind_keys([
        KeyBinding::new("secondary-s", Save, Some(CONTEXT)),
        KeyBinding::new("v", NextView, here),
        KeyBinding::new("g", Land, here),
        KeyBinding::new("home", WholePlanet, here),
        KeyBinding::new("space", ToggleSun, here),
        KeyBinding::new("escape", SelectNothing, here),
        KeyBinding::new("delete", RemoveBiome, here),
        KeyBinding::new("r", Randomise, here),
        KeyBinding::new("secondary-d", DuplicateBiome, here),
    ]);
}

impl PlanetEditor {
    /// Lets every command reach the tab.
    pub fn with_actions(tab: Div, cx: &mut Context<Self>) -> Div {
        tab.key_context(CONTEXT)
            .on_action(cx.listener(|this, _: &Save, window, cx| this.save(window, cx)))
            .on_action(cx.listener(|this, _: &Undo, _, cx| this.undo(cx)))
            .on_action(cx.listener(|this, _: &Redo, _, cx| this.redo(cx)))
            .on_action(cx.listener(|this, _: &NextView, _, cx| {
                this.set_view(this.view.next(), cx);
            }))
            .on_action(cx.listener(|this, _: &Land, _, cx| this.land(cx)))
            .on_action(cx.listener(|this, _: &WholePlanet, _, cx| {
                this.globe.update(cx, |globe, cx| globe.show_whole(cx));
            }))
            .on_action(cx.listener(|this, _: &ToggleSun, _, cx| this.toggle_sun(cx)))
            .on_action(cx.listener(|this, _: &SelectNothing, _, cx| {
                // What lies on top goes first.
                if !this.close_randomise(cx) {
                    this.ask(None, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &Randomise, window, cx| {
                this.randomise_key(window, cx);
            }))
            .on_action(cx.listener(|this, _: &RemoveBiome, window, cx| {
                if let Some(slot) = this.chosen {
                    this.remove_biome(slot, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &DuplicateBiome, window, cx| {
                if let Some(slot) = this.chosen {
                    this.duplicate_biome(slot, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &ResetLayout, window, cx| {
                this.reset_layout(window, cx);
            }))
    }
}
