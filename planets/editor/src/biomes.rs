//! The list of the planet's biomes, on the left: search, add, copy, sort and
//! remove them.

use cosmos_planet::{Biome, Color, SLOTS};
use cosmos_planet_design::shares::Share;
use cosmos_planet_design::{chart, edits, locks};
use gpui::{
    AnyElement, AppContext as _, ClickEvent, Context, Corner, Div, ElementId, Entity, EntityId,
    Focusable as _, Hsla, InteractiveElement as _, IntoElement, ParentElement as _, Render, Rgba,
    ScrollHandle, SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, Window,
    div, px,
};
use rust_i18n::t;
use ui::button::{Button, ButtonVariants as _};
use ui::context_menu::ContextMenuExt as _;
use ui::input::{Escape, InputEvent, InputState, TextInput};
use ui::menu::PopupMenuItem;
use ui::notification::Notification;
use ui::{
    ActiveTheme as _, ContextModal as _, Disableable as _, Icon, IconName, Root, Sizable as _,
    h_flex, v_flex,
};

use crate::actions::{CONTEXT, DuplicateBiome, RemoveBiome};
use crate::editing::new_id;
use crate::panel::PlanetEditor;

/// What this panel remembers.
#[derive(Default)]
pub(crate) struct ListState {
    /// The search field, made when the list is first shown.
    search: Option<(Entity<InputState>, Subscription)>,
    scroll: ScrollHandle,
    /// The selected biome the list was last scrolled to.
    seen: Option<u8>,
}

/// A special biome on its way to another place in the list.
struct Carried {
    /// The tab it is from: biomes of another planet have the same slots.
    editor: EntityId,
    slot: u8,
    name: SharedString,
}

/// The name that goes with the pointer.
struct CarriedName(SharedString);

impl Render for CarriedName {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .px_2()
            .py_1()
            .rounded_sm()
            .text_sm()
            .bg(cx.theme().popover)
            .child(self.0.clone())
    }
}

pub fn color(Color([r, g, b]): Color) -> Hsla {
    let [r, g, b] = [r, g, b].map(|part| f32::from(part) / 255.0);
    Rgba { r, g, b, a: 1.0 }.into()
}

/// A share as text. A biome that exists never reads as nothing.
pub(crate) fn percent(share: f64) -> String {
    let percent = share * 100.0;
    if percent <= 0.0 {
        "0%".to_owned()
    } else if percent < 1.0 {
        "<1%".to_owned()
    } else {
        format!("{percent:.0}%")
    }
}

/// Whether every one of the typed `words` is somewhere in `name`.
fn matches(name: &str, words: &str) -> bool {
    let name = name.to_lowercase();
    let words = words.to_lowercase();
    words.split_whitespace().all(|word| name.contains(word))
}

/// Says why nothing happened.
fn say(text: String, window: &mut Window, cx: &mut gpui::App) {
    // Only a window of this kind can show messages.
    if window.window_handle().downcast::<Root>().is_some() {
        window.push_notification(Notification::warning(text), cx);
    }
}

impl PlanetEditor {
    /// The biomes: those on the climate chart by name, then the special ones in
    /// their order, for the topmost wins.
    pub fn biomes(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(recipe) = self.recipe().cloned() else {
            return div().into_any_element();
        };
        let search = self.search_field(window, cx);
        let words = search.read(cx).value();
        // One with a slot that is taken has no row: a row is about a slot. The
        // problems tell of it.
        let mut chart: Vec<&Biome> = edits::known(&recipe)
            .map(|(_, biome)| biome)
            .filter(|biome| biome.special.is_none())
            .collect();
        chart.sort_by(|a, b| a.name.cmp(&b.name));
        let order = edits::specials(&recipe);
        let special: Vec<&Biome> = order
            .iter()
            .filter_map(|slot| Some(edits::biome(&recipe, *slot)?.1))
            .collect();

        let faint = cx.theme().muted_foreground;
        let heading = |text: String| {
            let line = div().px_2().pt_2().pb_1().text_xs().text_color(faint);
            line.child(text)
        };
        let mut list = v_flex()
            .id("planet-biomes")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.biome_list.scroll)
            .pb_1();
        // How many lines are above the selected one.
        let mut lines = 0;
        let mut chosen = None;
        if words.trim().is_empty() {
            let whole = row("planet-all-biomes".into(), self.chosen.is_none(), cx)
                .child(div().flex_1().child(t!("Terrain.Biomes.Whole").to_string()))
                .on_click(cx.listener(|this, _, _, cx| this.choose(None, cx)));
            list = list.child(whole);
            lines += 1;
        }
        let mut found = false;
        for (title, biomes) in [
            (t!("Terrain.Biomes.Climate"), chart),
            (t!("Terrain.Biomes.Special"), special),
        ] {
            let rows: Vec<_> = biomes
                .into_iter()
                .filter(|biome| matches(&biome.name, &words))
                .enumerate()
                .map(|(at, biome)| {
                    if self.chosen == Some(biome.slot) {
                        // One is the heading.
                        chosen = Some(lines + 1 + at);
                    }
                    self.biome(biome, &order, cx)
                })
                .collect();
            if !rows.is_empty() {
                found = true;
                lines += 1 + rows.len();
                list = list.child(heading(title.to_string())).children(rows);
            }
        }
        if !found {
            list = list.child(heading(t!("Terrain.Biomes.NotFound").to_string()));
        }
        // One that was selected on the globe or just added may be out of sight.
        if self.biome_list.seen != self.chosen {
            self.biome_list.seen = self.chosen;
            if let Some(line) = chosen {
                self.biome_list.scroll.scroll_to_item(line);
            }
        }
        let bar = h_flex()
            .flex_none()
            .p_1()
            .gap_1()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .on_action(cx.listener(|this, _: &Escape, window, cx| {
                        this.end_search(window, cx);
                    }))
                    .child(TextInput::new(&search).small().cleanable()),
            )
            .child(self.add_menu(cx));
        v_flex()
            .size_full()
            .child(bar)
            .child(list)
            .into_any_element()
    }

    fn search_field(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<InputState> {
        let (field, _) = self.biome_list.search.get_or_insert_with(|| {
            let hint = t!("Terrain.Biomes.Search").to_string();
            let field = cx.new(|cx| InputState::new(window, cx).placeholder(hint));
            let events = cx.subscribe(&field, |_, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            });
            (field, events)
        });
        field.clone()
    }

    /// Shows all biomes again, and gives the keys back to the tab.
    fn end_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((field, _)) = &self.biome_list.search {
            field.update(cx, |field, cx| field.set_value("", window, cx));
        }
        window.focus(&self.focus_handle(cx), cx);
        cx.notify();
    }

    /// The + button.
    fn add_menu(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let editor = cx.weak_entity();
        Button::new("planet-add-biome")
            .icon(IconName::Plus)
            .small()
            .ghost()
            .tooltip(t!("Terrain.Biomes.Add").to_string())
            .dropdown_menu_with_anchor(Corner::TopRight, move |menu, _, _| {
                let item = |label: String, is_special: bool| {
                    let editor = editor.clone();
                    PopupMenuItem::new(label).on_click(move |_, window, cx| {
                        // The tab may be closed by now.
                        let _ = editor.update(cx, |this, cx| {
                            this.add_biome(is_special, window, cx);
                        });
                    })
                };
                menu.item(item(t!("Terrain.Biomes.AddClimate").to_string(), false))
                    .item(item(t!("Terrain.Biomes.AddSpecial").to_string(), true))
            })
    }

    fn biome(&self, biome: &Biome, order: &[u8], cx: &mut Context<Self>) -> AnyElement {
        let slot = biome.slot;
        let selected = self.chosen == Some(slot);
        let share = self.shares().map(|shares| shares.share(slot));
        let (text, tip) = match share {
            Some(Share::OfLand(share)) => (percent(share), t!("Terrain.Biomes.OfLand")),
            Some(Share::OfPlanet(share)) => (percent(share), t!("Terrain.Biomes.OfPlanet")),
            None => (String::new(), t!("Terrain.Biomes.OfLand")),
        };
        let grows = share.is_none_or(|share| match share {
            Share::OfLand(share) | Share::OfPlanet(share) => share > 0.0,
        });
        let theme = cx.theme();
        let (faint, target) = (theme.muted_foreground, theme.drop_target);
        let tip: SharedString = tip.to_string().into();
        let share = div()
            .id(ElementId::Name(format!("planet-share-{slot}").into()))
            .text_xs()
            .text_color(faint)
            .tooltip(move |window, cx| ui::tooltip::Tooltip::new(tip.clone()).build(window, cx))
            .child(text);
        let name = div()
            .flex_1()
            .min_w_0()
            .truncate()
            .child(biome.name.clone());
        let is_locked = biome.locked.iter().any(|lock| lock == locks::BIOME);
        let place = order.iter().position(|other| *other == slot);
        let mut line = row(format!("planet-biome-{slot}").into(), selected, cx)
            .child(
                div()
                    .flex_none()
                    .size_3()
                    .rounded_full()
                    .bg(color(biome.map_color)),
            )
            .child(if grows { name } else { name.text_color(faint) })
            .children(is_locked.then(|| Icon::new(IconName::Lock).xsmall().text_color(faint)))
            .child(share)
            .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                if event.click_count() >= 2 {
                    this.go_to(slot, cx);
                } else {
                    this.choose(Some(slot), cx);
                }
            }));
        if let Some(place) = place {
            let editor = cx.entity_id();
            let carried = Carried {
                editor,
                slot,
                name: biome.name.clone().into(),
            };
            line = line
                .on_drag(carried, |carried, _, _, cx| {
                    cx.new(|_| CarriedName(carried.name.clone()))
                })
                .drag_over(move |style, carried: &Carried, _, _| {
                    if carried.editor == editor {
                        style.bg(target)
                    } else {
                        style
                    }
                })
                .on_drop(cx.listener(move |this, carried: &Carried, _, cx| {
                    if carried.editor == editor {
                        this.reorder_biome(carried.slot, place, cx);
                    }
                }));
        }
        let line = self.with_menu(line, slot, place, order.len(), cx);
        v_flex()
            .flex_none()
            .child(line)
            .children(selected.then(|| self.biome_buttons(slot, place, order.len(), cx)))
            .into_any_element()
    }

    /// What can be done with the selected biome, in a line below it.
    fn biome_buttons(
        &self,
        slot: u8,
        place: Option<usize>,
        specials: usize,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let button = |id: &'static str, icon: IconName| {
            let icon = Icon::new(icon);
            Button::new(id).icon(icon).xsmall().ghost()
        };
        let order = place.map(|place| {
            [
                button("planet-biome-up", IconName::ArrowUp)
                    .tooltip(t!("Terrain.Biomes.UpTip").to_string())
                    .disabled(place == 0)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.reorder_biome(slot, place.saturating_sub(1), cx);
                    })),
                button("planet-biome-down", IconName::ArrowDown)
                    .tooltip(t!("Terrain.Biomes.DownTip").to_string())
                    .disabled(place + 1 >= specials)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.reorder_biome(slot, place + 1, cx);
                    })),
            ]
        });
        h_flex()
            .mx_1()
            .px_1()
            .child(
                button("planet-go-there", IconName::MapPin)
                    .tooltip(t!("Terrain.Biomes.GoThere").to_string())
                    .on_click(cx.listener(move |this, _, _, cx| this.go_to(slot, cx))),
            )
            .child(div().flex_1())
            .children(order.into_iter().flatten())
            .children(self.biome_lock("list", slot, cx))
            .child(
                button("planet-biome-copy", IconName::Copy)
                    .tooltip_with_action(
                        t!("Terrain.Biomes.Duplicate").to_string(),
                        &DuplicateBiome,
                        Some(CONTEXT),
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.duplicate_biome(slot, window, cx);
                    })),
            )
            .child(
                button("planet-biome-remove", IconName::Trash)
                    .tooltip_with_action(
                        t!("Terrain.Biomes.Remove").to_string(),
                        &RemoveBiome,
                        Some(CONTEXT),
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.remove_biome(slot, window, cx);
                    })),
            )
    }

    /// The same with the right mouse button.
    fn with_menu(
        &self,
        line: gpui::Stateful<Div>,
        slot: u8,
        place: Option<usize>,
        specials: usize,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<Div> {
        type Does = fn(&mut PlanetEditor, u8, &mut Window, &mut Context<PlanetEditor>);
        let (editor, focus) = (cx.weak_entity(), self.focus_handle(cx));
        line.context_menu(move |menu, _, cx| {
            // The menu is about the biome that is seen to be selected.
            let _ = editor.update(cx, |this, cx| this.choose(Some(slot), cx));
            let item = |label: String, does: Does| {
                let editor = editor.clone();
                PopupMenuItem::new(label).on_click(move |_, window, cx| {
                    // The tab may be closed by now.
                    let _ = editor.update(cx, |this, cx| does(this, slot, window, cx));
                })
            };
            let mut menu = menu.action_context(focus.clone()).item(item(
                t!("Terrain.Biomes.GoThere").to_string(),
                |this, slot, _, cx| this.go_to(slot, cx),
            ));
            if place.is_some_and(|place| place > 0) {
                let up = t!("Terrain.Biomes.Up").to_string();
                menu = menu.item(item(up, |this, slot, _, cx| this.step_biome(slot, -1, cx)));
            }
            if place.is_some_and(|place| place + 1 < specials) {
                let down = t!("Terrain.Biomes.Down").to_string();
                menu = menu.item(item(down, |this, slot, _, cx| this.step_biome(slot, 1, cx)));
            }
            menu.separator()
                .item(item(
                    t!("Terrain.Biomes.Duplicate").to_string(),
                    Self::duplicate_biome,
                ))
                .item(item(
                    t!("Terrain.Biomes.Remove").to_string(),
                    Self::remove_biome,
                ))
        })
    }

    /// Adds a biome in a climate that no other is near, or a special one, and
    /// selects it.
    fn add_biome(&mut self, is_special: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ground) = self.ground().cloned() else {
            return;
        };
        self.finish_typing(cx);
        let name = t!("Terrain.Biomes.NewName").to_string();
        let layer = t!("Terrain.Biomes.NewLayer").to_string();
        let what = t!("Terrain.Biomes.UndoAdd").to_string();
        let added = self.edit(what, cx, |recipe| {
            let climate = edits::free_climate(recipe);
            let biome = chart::new_biome(recipe, &ground, climate, name, layer);
            let slot = edits::add(recipe, &new_id(), biome)?;
            if is_special {
                edits::make_special(recipe, slot);
            }
            Some(slot)
        });
        self.choose_added(added, window, cx);
    }

    pub(crate) fn duplicate_biome(
        &mut self,
        slot: u8,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_preset(cx) {
            return;
        }
        self.finish_typing(cx);
        let what = t!("Terrain.Biomes.UndoDuplicate", name = self.name_of(slot)).to_string();
        let added = self.edit(what, cx, |recipe| edits::duplicate(recipe, slot, &new_id()));
        self.choose_added(added, window, cx);
    }

    /// Selects a biome that was just added, or says that there is no room.
    pub(crate) fn choose_added(
        &mut self,
        added: Option<Option<u8>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match added {
            Some(Some(slot)) => self.choose(Some(slot), cx),
            Some(None) => say(
                t!("Terrain.Biomes.Full", most = SLOTS).to_string(),
                window,
                cx,
            ),
            // The file is not read yet.
            None => {}
        }
    }

    /// Takes a biome out of the planet. Nothing is selected then.
    pub(crate) fn remove_biome(&mut self, slot: u8, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_preset(cx) {
            return;
        }
        // A planet without a biome is one that nobody has begun.
        if self.recipe().is_none_or(|recipe| recipe.biomes.len() <= 1) {
            say(t!("Terrain.Biomes.Last").to_string(), window, cx);
            return;
        }
        let what = t!("Terrain.Biomes.UndoRemove", name = self.name_of(slot)).to_string();
        self.choose(None, cx);
        self.edit(what, cx, |recipe| edits::remove(recipe, slot));
    }

    /// Puts a special biome at a place in their list, 0 being the top.
    fn reorder_biome(&mut self, slot: u8, to: usize, cx: &mut Context<Self>) {
        self.finish_typing(cx);
        let Some(recipe) = self.recipe() else {
            return;
        };
        // Dropped where it was, it stays there.
        if edits::specials(recipe).get(to) == Some(&slot) {
            return;
        }
        let what = t!("Terrain.Biomes.UndoMove", name = self.name_of(slot)).to_string();
        self.edit(what, cx, |recipe| edits::reorder(recipe, slot, to));
    }

    /// Moves a special biome one place up (-1) or down (1).
    fn step_biome(&mut self, slot: u8, by: isize, cx: &mut Context<Self>) {
        let order = self.recipe().map(|recipe| edits::specials(recipe));
        let place = order.and_then(|order| order.iter().position(|other| *other == slot));
        if let Some(to) = place.and_then(|place| place.checked_add_signed(by)) {
            self.reorder_biome(slot, to, cx);
        }
    }

    fn name_of(&self, slot: u8) -> &str {
        let biome = self.recipe().and_then(|recipe| edits::biome(recipe, slot));
        biome.map_or("", |(_, biome)| &biome.name)
    }
}

fn row(id: SharedString, selected: bool, cx: &gpui::App) -> gpui::Stateful<Div> {
    let theme = cx.theme();
    let (active, hover) = (theme.list_active, theme.list_hover);
    let row = h_flex()
        .id(ElementId::Name(id))
        .h(px(26.0))
        .mx_1()
        .px_2()
        .gap_2()
        .rounded_sm()
        .text_sm()
        .cursor_pointer();
    if selected {
        row.bg(active)
    } else {
        row.hover(move |style| style.bg(hover))
    }
}

#[cfg(test)]
mod tests {
    use super::{matches, percent};

    #[test]
    fn a_small_share_is_not_nothing() {
        assert_eq!(percent(0.0), "0%");
        assert_eq!(percent(0.0004), "<1%");
        assert_eq!(percent(0.236), "24%");
    }
    #[test]
    fn a_search_finds_parts_of_names_in_any_order() {
        assert!(matches("Leaf forest", ""));
        assert!(matches("Leaf forest", "FOR"));
        assert!(matches("Leaf forest", "forest leaf"));
        assert!(!matches("Leaf forest", "leaf pine"));
    }
}
