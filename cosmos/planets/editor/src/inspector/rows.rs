//! How the inspector is drawn.

use cosmos_planet::{Biome, LAYERS, Recipe};
use cosmos_planet_design::fields::{self, Control, Field, Group, Row, Value, Whose};
use cosmos_planet_design::shares::Share;
use cosmos_planet_design::{edits, locks};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, Context, Corner, CursorStyle, Div, ElementId, FontWeight,
    InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent, ParentElement as _, Pixels,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div, px,
};
use rust_i18n::t;
use ui::button::{Button, ButtonVariants as _};
use ui::color_picker::ColorPicker;
use ui::input::{Escape, TextInput};
use ui::menu::PopupMenuItem;
use ui::switch::Switch;
use ui::tooltip::Tooltip;
use ui::{
    ActiveTheme as _, Disableable as _, Icon, IconName, Sizable as _, StyledExt as _, h_flex,
    v_flex,
};

use super::{choice_name, field_name, field_tip, inside, layer_name, spot};
use crate::biomes::percent;
use crate::panel::PlanetEditor;
use crate::randomise::lock_button;

const LABEL: Pixels = px(112.0);

fn id(name: &str, field: &Field, whose: Whose) -> ElementId {
    let (key, layer) = spot(field, whose);
    ElementId::Name(format!("planet-{name}-{key}-{layer}").into())
}

fn faint(text: String, cx: &App) -> Div {
    let color = cx.theme().muted_foreground;
    div().text_color(color).child(text)
}

fn heading(text: String, cx: &App) -> Div {
    div()
        .mt_1()
        .pt_2()
        .border_t_1()
        .border_color(cx.theme().border)
        .font_weight(FontWeight::SEMIBOLD)
        .child(text)
}

fn group_name(group: Group) -> Option<String> {
    let text = match group {
        Group::Name | Group::Layer => return None,
        Group::Land => t!("Terrain.Inspector.Land"),
        Group::Climate => t!("Terrain.Inspector.Climate"),
        Group::Air => t!("Terrain.Inspector.Air"),
        Group::Origin => t!("Terrain.Inspector.Origin"),
        Group::Rules => t!("Terrain.Inspector.Rules"),
        Group::Shape => t!("Terrain.Inspector.Shape"),
    };
    Some(text.to_string())
}

/// Whether a lock on the whole biome holds its values.
fn is_whole(recipe: &Recipe, whose: Whose) -> bool {
    whose.slot().is_some() && locks::is_locked(recipe, whose, locks::BIOME)
}

/// What is worth knowing about a group, below its values.
fn note(group: Group, whose: Whose, recipe: &Recipe) -> Option<String> {
    match (group, whose) {
        (Group::Climate, Whose::Planet) => {
            let hidden = fields::hidden_points(&recipe.climate.moisture);
            let text = || t!("Terrain.Inspector.HiddenPoints", count = hidden).to_string();
            (hidden > 0).then(text)
        }
        (Group::Rules, Whose::Biome(slot)) => {
            let special = edits::biome(recipe, slot)?.1.special.as_ref()?;
            let is_free = special.altitude_m.is_none()
                && special.latitude_deg.is_none()
                && special.patches.is_none();
            is_free.then(|| t!("Terrain.Inspector.NoRules").to_string())
        }
        _ => None,
    }
}

impl PlanetEditor {
    pub(crate) fn inspector_part(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(recipe) = self.recipe().cloned() else {
            return div().into_any_element();
        };
        // A place among other biomes only means something on a planet of theirs.
        let is_preset = self.is_preset(cx);
        let is_shown = |row: &Row| !(is_preset && row.field.key == "position");
        let parts: Vec<(Whose, Vec<Row>)> = self
            .inspected()
            .into_iter()
            .map(|whose| {
                let rows = fields::rows(&recipe, whose).filter(is_shown);
                (whose, rows.collect())
            })
            .collect();
        for (whose, rows) in &parts {
            for row in rows {
                self.fresh(row, *whose, window, cx);
            }
        }
        let mut list = v_flex()
            .id("planet-inspector")
            .size_full()
            .overflow_y_scroll()
            .p_2()
            .gap_1()
            .text_xs()
            .on_action(cx.listener(|this, _: &Escape, window, cx| {
                this.leave_typing(cx);
                window.focus(&gpui::Focusable::focus_handle(this, cx), cx);
            }))
            .child(self.hear_pointer(cx).absolute().size_0())
            .child(self.head(cx));
        for (whose, rows) in &parts {
            list = match *whose {
                Whose::Layer(slot, layer) => {
                    list.child(self.layer(&recipe, slot, usize::from(layer), rows, cx))
                }
                whose => list.children(self.groups(&recipe, whose, rows, cx)),
            };
        }
        if let Some((_, biome)) = self.chosen_biome() {
            list = list.child(self.add_layer_button(biome, cx));
        }
        list.into_any_element()
    }

    /// Whose values these are.
    fn head(&self, cx: &mut Context<Self>) -> Div {
        let Some((_, biome)) = self.chosen_biome() else {
            return faint(t!("Terrain.Inspector.Planet").to_string(), cx);
        };
        // The planet of a preset says nothing about how much there will be of it.
        let shares = self.shares().filter(|_| !self.is_preset(cx));
        let share = shares.map(|shares| shares.share(biome.slot));
        let text = match share {
            Some(Share::OfLand(share)) => {
                t!("Terrain.Inspector.OfLand", share = percent(share)).to_string()
            }
            Some(Share::OfPlanet(share)) => {
                t!("Terrain.Inspector.OfPlanet", share = percent(share)).to_string()
            }
            // Until the new map is there.
            None => t!("Terrain.Inspector.Biome").to_string(),
        };
        let lock = self.biome_lock("head", biome.slot, cx);
        faint(text, cx).h_flex().justify_between().children(lock)
    }

    /// The values of the planet or of a biome under the headings of their groups,
    /// and those that are seldom needed at the end.
    fn groups(
        &self,
        recipe: &Recipe,
        whose: Whose,
        rows: &[Row],
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let mut out = Vec::new();
        let (advanced, usual): (Vec<&Row>, Vec<&Row>) =
            rows.iter().partition(|row| row.field.advanced);
        for part in usual.chunk_by(|a, b| a.field.group == b.field.group) {
            let group = part[0].field.group;
            if let Some(name) = group_name(group) {
                let keys = locks::section(recipe, whose, group);
                let all = locks::all_of(whose, group);
                let lock = self.section_lock(recipe, whose, &name, [keys, all], cx);
                let line = heading(name, cx).h_flex().justify_between().children(lock);
                out.push(line.into_any_element());
            }
            out.extend(part.iter().map(|row| self.row(recipe, row, whose, cx)));
            let note = note(group, whose, recipe).map(|note| faint(note, cx));
            out.extend(note.map(IntoElement::into_any_element));
        }
        if !advanced.is_empty() {
            out.push(self.advanced_line(cx));
            if self.inspector.advanced {
                out.extend(advanced.iter().map(|row| self.row(recipe, row, whose, cx)));
            }
        }
        if matches!(whose, Whose::Biome(_)) {
            let name = t!("Terrain.Inspector.Layers").to_string();
            let keys = [vec![locks::LAYERS], vec![locks::LAYERS]];
            let lock = self.section_lock(recipe, whose, &name, keys, cx);
            let line = heading(name, cx).h_flex().justify_between().children(lock);
            out.push(line.into_any_element());
        }
        out
    }

    /// A click shows or hides the values below it.
    fn advanced_line(&self, cx: &mut Context<Self>) -> AnyElement {
        let icon = if self.inspector.advanced {
            IconName::ChevronDown
        } else {
            IconName::ChevronRight
        };
        heading(String::new(), cx)
            .id("planet-advanced")
            .h_flex()
            .gap_1()
            .cursor_pointer()
            .child(Icon::new(icon).xsmall())
            .child(t!("Terrain.Inspector.Advanced").to_string())
            .on_click(cx.listener(|this, _, _, cx| {
                this.inspector.advanced = !this.inspector.advanced;
                cx.notify();
            }))
            .into_any_element()
    }

    /// The lock of all values under a heading. It opens `all`, also those that are
    /// not there now.
    fn section_lock(
        &self,
        recipe: &Recipe,
        whose: Whose,
        name: &str,
        [keys, all]: [Vec<&'static str>; 2],
        cx: &mut Context<Self>,
    ) -> Option<Button> {
        if self.is_preset(cx) {
            return None;
        }
        let first = *keys.first()?;
        let on = keys.iter().all(|key| locks::is_locked(recipe, whose, key));
        let by_biome = is_whole(recipe, whose);
        let what = match whose.slot().and_then(|slot| edits::biome(recipe, slot)) {
            Some((_, biome)) => {
                t!("Terrain.Lock.Of", field = inside(name), name = biome.name).to_string()
            }
            None => inside(name),
        };
        let tip = match (by_biome, on) {
            (true, _) => t!("Terrain.Lock.ByBiome"),
            (_, true) => t!("Terrain.Lock.SectionOff"),
            (_, false) => t!("Terrain.Lock.SectionOn"),
        };
        Some(
            lock_button(format!("planet-lock-section-{first}").into(), on, cx)
                .tooltip(tip.to_string())
                .disabled(by_biome)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.set_lock(whose, if on { &all } else { &keys }, !on, &what, cx);
                })),
        )
    }

    /// The lock of one value, or the place of one.
    fn value_lock(
        &self,
        recipe: &Recipe,
        field: &'static Field,
        whose: Whose,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        // The layers of a biome have one lock together.
        if matches!(whose, Whose::Layer(..)) || self.is_preset(cx) {
            return None;
        }
        if !locks::can_lock(field) {
            return Some(div().flex_none().size_5().into_any_element());
        }
        let on = locks::is_locked(recipe, whose, field.key);
        let by_biome = is_whole(recipe, whose);
        let name = inside(&field_name(field.key));
        let what = match whose.slot().and_then(|slot| edits::biome(recipe, slot)) {
            Some((_, biome)) => t!("Terrain.Lock.Of", field = name, name = biome.name).to_string(),
            None => name,
        };
        let tip = match (by_biome, on) {
            (true, _) => t!("Terrain.Lock.ByBiome"),
            (_, true) => t!("Terrain.Lock.ValueOff"),
            (_, false) => t!("Terrain.Lock.ValueOn"),
        };
        let button = lock_button(format!("planet-lock-{}", field.key).into(), on, cx)
            .tooltip(tip.to_string())
            .disabled(by_biome)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.set_lock(whose, &[field.key], !on, &what, cx);
            }));
        Some(div().flex_none().child(button).into_any_element())
    }

    fn row(&self, recipe: &Recipe, row: &Row, whose: Whose, cx: &mut Context<Self>) -> AnyElement {
        let said = self.inspector.said.as_ref();
        let said = said.filter(|said| (said.field, said.whose) == (row.field.key, whose));
        let said = said.map(|said| {
            let sign = Icon::new(IconName::TriangleAlert).xsmall();
            h_flex()
                .py_1()
                .gap_1()
                .child(sign.flex_none().text_color(cx.theme().warning))
                .child(div().flex_1().min_w_0().child(said.text.clone()))
        });
        let control = div().flex_1().min_w_0().child(self.control(row, whose, cx));
        v_flex()
            .child(
                h_flex()
                    .gap_1()
                    .child(self.label(row, whose, cx))
                    .child(control)
                    .children(self.value_lock(recipe, row.field, whose, cx)),
            )
            .children(said)
            .into_any_element()
    }

    /// The name of a field. Numbers change when it is dragged.
    fn label(&self, row: &Row, whose: Whose, cx: &mut Context<Self>) -> impl IntoElement {
        let field = row.field;
        let is_number = matches!(
            (field.control, &row.value),
            (Control::Number(_), Value::Number(_))
        );
        let label = div()
            .id(id("label", field, whose))
            .flex_none()
            .w(LABEL)
            .truncate()
            .text_color(cx.theme().muted_foreground)
            .child(field_name(field.key))
            // It would cover the values while they are dragged.
            .when(!self.inspector.pointer.holds_label(), |label| {
                label.tooltip(move |window, cx| {
                    let mut tip = field_tip(field.key);
                    if is_number {
                        tip = format!("{tip} {}", t!("Terrain.Inspector.DragTip"));
                    }
                    Tooltip::new(tip).build(window, cx)
                })
            });
        if !is_number {
            return label;
        }
        label.cursor(CursorStyle::ResizeLeftRight).on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                this.take_label(field, whose, event.position.x, cx);
            }),
        )
    }

    fn control(&self, row: &Row, whose: Whose, cx: &mut Context<Self>) -> AnyElement {
        let field = row.field;
        match (field.control, &row.value) {
            (Control::Choice(choices), Value::Text(chosen)) => {
                choice(field, whose, choices, chosen, cx).into_any_element()
            }
            (Control::Flag, value) => Switch::new(id("switch", field, whose))
                .checked(*value == Value::Flag(true))
                .small()
                .on_click(cx.listener(move |this, on: &bool, _, cx| {
                    this.choose_value(field, whose, &Value::Flag(*on), cx);
                }))
                .into_any_element(),
            (Control::Color, _) => {
                let picker = self.inspector.colors.get(&spot(field, whose));
                let picker = picker.map(|picker| ColorPicker::new(&picker.state).small());
                div().children(picker).into_any_element()
            }
            (control, _) => {
                let unit = match control {
                    Control::Number(number) => number.unit,
                    _ => "",
                };
                let input = self.inspector.texts.get(&spot(field, whose)).map(|input| {
                    let input = TextInput::new(&input.state).small();
                    if unit.is_empty() {
                        input
                    } else {
                        input.suffix(faint(unit.to_owned(), cx))
                    }
                });
                div().children(input).into_any_element()
            }
        }
    }

    /// One ground layer, with buttons for its place among the others.
    fn layer(
        &self,
        recipe: &Recipe,
        slot: u8,
        layer: usize,
        rows: &[Row],
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some((_, biome)) = self.chosen_biome() else {
            return div().into_any_element();
        };
        let count = biome.layers.len();
        let title = layer_name(biome, layer);
        let button = |name: &str, icon: IconName, tip: String| {
            let id = ElementId::Name(format!("planet-layer-{name}-{layer}").into());
            Button::new(id).icon(icon).tooltip(tip).xsmall().ghost()
        };
        let up = button(
            "up",
            IconName::ArrowUp,
            t!("Terrain.Inspector.LayerUp").to_string(),
        )
        .disabled(layer == 0)
        .on_click(cx.listener(move |this, _, _, cx| {
            this.move_layer(slot, layer, layer.saturating_sub(1), cx);
        }));
        let down = button(
            "down",
            IconName::ArrowDown,
            t!("Terrain.Inspector.LayerDown").to_string(),
        )
        .disabled(layer + 1 >= count)
        .on_click(cx.listener(move |this, _, _, cx| {
            this.move_layer(slot, layer, layer + 1, cx);
        }));
        // Without a layer there would be nothing to see.
        let remove = button(
            "remove",
            IconName::Trash,
            t!("Terrain.Inspector.LayerRemove").to_string(),
        )
        .disabled(count <= 1)
        .on_click(cx.listener(move |this, _, _, cx| this.remove_layer(slot, layer, cx)));
        let line = h_flex()
            .child(div().flex_1().min_w_0().truncate().child(title))
            .child(up)
            .child(down)
            .child(remove);
        let whose = Whose::Layer(slot, layer as u8);
        v_flex()
            .p_1()
            .gap_1()
            .rounded_sm()
            .border_1()
            .border_color(cx.theme().border)
            .child(line)
            .children(rows.iter().map(|row| self.row(recipe, row, whose, cx)))
            .into_any_element()
    }

    fn add_layer_button(&self, biome: &Biome, cx: &mut Context<Self>) -> impl IntoElement {
        let slot = biome.slot;
        let is_full = biome.layers.len() >= LAYERS;
        let tip = if is_full {
            t!("Terrain.Inspector.LayersFull", most = LAYERS)
        } else {
            t!("Terrain.Inspector.LayerAddTip")
        };
        let add = Button::new("planet-layer-add")
            .icon(IconName::Plus)
            .label(t!("Terrain.Inspector.LayerAdd").to_string())
            .tooltip(tip.to_string())
            .xsmall()
            .outline()
            .disabled(is_full)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.finish_typing(cx);
                let what = this.name_layer_step(slot, "Terrain.Inspector.UndoLayerAdd");
                let name = t!("Terrain.Inspector.NewLayer").to_string();
                this.edit(what, cx, |recipe| edits::add_layer(recipe, slot, name));
            }));
        h_flex().child(add)
    }

    fn move_layer(&mut self, slot: u8, from: usize, to: usize, cx: &mut Context<Self>) {
        self.finish_typing(cx);
        self.inspector.said = None;
        let what = self.name_layer_step(slot, "Terrain.Inspector.UndoLayerMove");
        self.edit(what, cx, |recipe| {
            edits::move_layer(recipe, slot, from, to);
        });
    }

    fn remove_layer(&mut self, slot: u8, layer: usize, cx: &mut Context<Self>) {
        self.finish_typing(cx);
        self.inspector.said = None;
        let what = self.name_layer_step(slot, "Terrain.Inspector.UndoLayerRemove");
        self.edit(what, cx, |recipe| edits::remove_layer(recipe, slot, layer));
    }

    /// What a step to undo is called that changes the layers of a biome.
    fn name_layer_step(&self, slot: u8, key: &str) -> SharedString {
        let biome = self.recipe().and_then(|recipe| edits::biome(recipe, slot));
        let name = biome.map_or("", |(_, biome)| &biome.name);
        t!(key, name = name).to_string().into()
    }
}

fn choice(
    field: &'static Field,
    whose: Whose,
    choices: &'static [&'static str],
    chosen: &str,
    cx: &mut Context<PlanetEditor>,
) -> impl IntoElement {
    let editor = cx.weak_entity();
    let now = chosen.to_owned();
    Button::new(id("choice", field, whose))
        .label(choice_name(field, chosen))
        .small()
        .dropdown_caret(true)
        .dropdown_menu_with_anchor(Corner::TopLeft, move |menu, _, _| {
            choices.iter().fold(menu, |menu, choice| {
                let editor = editor.clone();
                let item = PopupMenuItem::new(choice_name(field, choice)).checked(*choice == now);
                menu.item(item.on_click(move |_, _, cx| {
                    let value = Value::Text((*choice).to_owned());
                    // The tab may be closed by now.
                    let _ = editor.update(cx, |this, cx| {
                        this.choose_value(field, whose, &value, cx);
                    });
                }))
            })
        })
}
