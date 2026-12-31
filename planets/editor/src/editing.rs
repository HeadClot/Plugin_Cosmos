//! Changing the planet from the panels. Every change goes through here, so each
//! is one step to undo and shows in all panels at once.

use cosmos_planet::{Biome, Recipe};
use cosmos_planet_design::edits;
use gpui::{Context, SharedString};

use crate::panel::PlanetEditor;

/// An id for a new biome. Two people who add one at the same time get two.
pub(crate) fn new_id() -> String {
    let mut id = uuid::Uuid::new_v4().simple().to_string();
    id.truncate(8);
    id.insert(0, 'b');
    id
}

impl PlanetEditor {
    /// The selected biome and its id.
    pub(crate) fn chosen_biome(&self) -> Option<(&str, &Biome)> {
        edits::biome(self.recipe()?, self.chosen?)
    }

    /// Changes the planet, as one step to undo that is called `what`.
    pub(crate) fn edit<T>(
        &mut self,
        what: impl Into<SharedString>,
        cx: &mut Context<Self>,
        with: impl FnOnce(&mut Recipe) -> T,
    ) -> Option<T> {
        self.end_drag(cx);
        self.change(what.into(), None, cx, with)
    }

    /// Changes the planet while something is dragged. All changes until
    /// [`Self::end_drag`] with the same `value` are one step to undo. Until then
    /// the globe and the map are drawn coarser, to keep up with the hand.
    pub(crate) fn drag_edit<T>(
        &mut self,
        what: impl Into<SharedString>,
        value: impl Into<SharedString>,
        cx: &mut Context<Self>,
        with: impl FnOnce(&mut Recipe) -> T,
    ) -> Option<T> {
        self.dragging = true;
        self.change(what.into(), Some(value.into()), cx, with)
    }

    /// The hand let go: the planet is drawn in full again.
    pub(crate) fn end_drag(&mut self, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.dragging) {
            self.document.update(cx, |document, _| document.end_merge());
            self.refresh(cx);
        }
    }

    /// The document tells every panel, this tab among them.
    fn change<T>(
        &mut self,
        what: SharedString,
        merge: Option<SharedString>,
        cx: &mut Context<Self>,
        with: impl FnOnce(&mut Recipe) -> T,
    ) -> Option<T> {
        self.document.update(cx, |document, cx| {
            if !document.is_ready() {
                return None;
            }
            let mut recipe = (**document.recipe()).clone();
            let said = with(&mut recipe);
            document.change(what, recipe, merge, cx);
            Some(said)
        })
    }
}
