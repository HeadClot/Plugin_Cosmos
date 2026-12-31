//! The inspector: the values of the selected biome, or of the planet when none
//! is selected. What there is to show comes from the table in
//! `cosmos_planet_design::fields`.
//!
//! - `rows`: how it is drawn.
//! - `held`: changing a number by its label, and picking a colour.
//!
//! A text field is only brought up to date while it is not typed in. What was
//! typed is written with Enter, or when something else is clicked, to whatever
//! was selected when the typing began.

mod held;
mod rows;

use std::collections::HashMap;

use cosmos_planet::{Color, Recipe};
use cosmos_planet_design::edits;
use cosmos_planet_design::fields::{self, Control, Field, Problem, Row, Value, Whose, Wrote};
use gpui::{AppContext as _, Context, Entity, Hsla, Rgba, Subscription, Window};
use rust_i18n::t;
use ui::color_picker::{ColorPickerEvent, ColorPickerState};
use ui::input::{InputEvent, InputState};

use crate::biomes::color;
use crate::panel::PlanetEditor;

/// Where a field is drawn: its key, and which ground layer it is of. Another
/// biome is shown in the same place.
type Spot = (&'static str, u8);

fn spot(field: &Field, whose: Whose) -> Spot {
    let layer = match whose {
        Whose::Layer(_, layer) => layer,
        Whose::Planet | Whose::Biome(_) => 0,
    };
    (field.key, layer)
}

struct TextBox {
    state: Entity<InputState>,
    /// What was last put in it. `None` when something else may be there by now.
    shown: Option<String>,
    _events: Subscription,
}

struct ColorBox {
    state: Entity<ColorPickerState>,
    shown: Option<Color>,
    _events: Subscription,
}

/// Text that is not written yet.
struct Typing {
    field: &'static Field,
    whose: Whose,
}

/// What there is to say about the last value that was typed.
struct Said {
    field: &'static str,
    whose: Whose,
    text: String,
}

/// What this panel remembers.
#[derive(Default)]
pub(crate) struct InspectorState {
    texts: HashMap<Spot, TextBox>,
    colors: HashMap<Spot, ColorBox>,
    typing: Option<Typing>,
    said: Option<Said>,
    advanced: bool,
    pointer: held::Pointer,
}

impl PlanetEditor {
    /// What the inspector shows now: the planet, or a biome and its layers.
    fn inspected(&self) -> Vec<Whose> {
        let Some((_, biome)) = self.chosen_biome() else {
            return vec![Whose::Planet];
        };
        let layers = 0..biome.layers.len().min(cosmos_planet::LAYERS) as u8;
        let layers = layers.map(|layer| Whose::Layer(biome.slot, layer));
        [Whose::Biome(biome.slot)]
            .into_iter()
            .chain(layers)
            .collect()
    }

    /// What a field at this place is of now.
    fn whose(&self, field: &Field, layer: u8) -> Whose {
        match (field.of, self.chosen) {
            (fields::Of::Biome, Some(slot)) => Whose::Biome(slot),
            (fields::Of::Layer, Some(slot)) => Whose::Layer(slot, layer),
            _ => Whose::Planet,
        }
    }

    /// Writes what is being typed. A value that makes no sense is given up, and
    /// the field says why.
    pub(crate) fn finish_typing(&mut self, cx: &mut Context<Self>) {
        let Some(Typing { field, whose }) = self.inspector.typing.take() else {
            return;
        };
        let Some(input) = self.inspector.texts.get_mut(&spot(field, whose)) else {
            return;
        };
        input.shown = None;
        let text = input.state.read(cx).value();
        match fields::read_text(field, &text) {
            Ok(value) => self.set_value(field, whose, &value, cx),
            Err(why) => self.say_about(field, whose, problem(why)),
        }
        cx.notify();
    }

    /// Forgets what is being typed. The field shows the old value again.
    fn leave_typing(&mut self, cx: &mut Context<Self>) {
        if let Some(Typing { field, whose }) = self.inspector.typing.take()
            && let Some(input) = self.inspector.texts.get_mut(&spot(field, whose))
        {
            input.shown = None;
        }
        self.inspector.said = None;
        cx.notify();
    }

    /// Gives up what is being typed if its value has changed meanwhile, or is
    /// another biome's: the file was changed elsewhere, or a step undone.
    pub(crate) fn leave_stale_typing(
        &mut self,
        before: &Recipe,
        now: &Recipe,
        cx: &mut Context<Self>,
    ) {
        let Some(Typing { field, whose }) = &self.inspector.typing else {
            return;
        };
        let about = |recipe: &Recipe| {
            let biome = whose.slot().and_then(|slot| edits::biome(recipe, slot));
            (
                biome.map(|(id, _)| id.to_owned()),
                field.read(recipe, *whose),
            )
        };
        if about(before) != about(now) {
            self.leave_typing(cx);
        }
    }

    /// Changes a value, as one step to undo.
    fn set_value(
        &mut self,
        field: &'static Field,
        whose: Whose,
        value: &Value,
        cx: &mut Context<Self>,
    ) {
        let what = self.name_change(field, whose);
        let wrote = self.edit(what, cx, |recipe| {
            fields::write(recipe, field, whose, value)
        });
        let text = match wrote {
            Some(Ok(Wrote::Stopped([least, most]))) => {
                let [least, most] =
                    [least, most].map(|value| with_unit(field, &Value::Number(value)));
                Some(t!("Terrain.Inspector.Stopped", least = least, most = most).to_string())
            }
            Some(Ok(_)) | None => None,
            Some(Err(why)) => problem(why),
        };
        self.say_about(field, whose, text);
        cx.notify();
    }

    fn say_about(&mut self, field: &Field, whose: Whose, text: Option<String>) {
        self.inspector.said = text.map(|text| Said {
            field: field.key,
            whose,
            text,
        });
    }

    /// What the step to undo is called: "Change temperature of Grassland".
    fn name_change(&self, field: &Field, whose: Whose) -> String {
        let value = inside(&field_name(field.key));
        let biome = whose
            .slot()
            .and_then(|slot| Some(edits::biome(self.recipe()?, slot)?.1));
        let Some(biome) = biome else {
            return t!("Terrain.Inspector.ChangePlanet", field = value).to_string();
        };
        let name = match whose {
            Whose::Layer(_, layer) => {
                let layer = layer_name(biome, usize::from(layer));
                t!(
                    "Terrain.Inspector.LayerOf",
                    layer = layer,
                    name = biome.name
                )
                .to_string()
            }
            Whose::Planet | Whose::Biome(_) => biome.name.clone(),
        };
        t!("Terrain.Inspector.Change", field = value, name = name).to_string()
    }

    /// Chose from a list, or turned a switch.
    fn choose_value(
        &mut self,
        field: &'static Field,
        whose: Whose,
        value: &Value,
        cx: &mut Context<Self>,
    ) {
        self.finish_typing(cx);
        self.set_value(field, whose, value, cx);
    }

    /// Brings a field up to date with the planet. Its widget is made the first
    /// time it is shown.
    fn fresh(&mut self, row: &Row, whose: Whose, window: &mut Window, cx: &mut Context<Self>) {
        match (row.field.control, &row.value) {
            (Control::Number(_) | Control::Whole | Control::Text(_) | Control::Asset, value) => {
                self.fresh_text(row.field, whose, row.field.text(value), window, cx);
            }
            (_, Value::Color(value)) => self.fresh_color(row.field, whose, *value, window, cx),
            _ => {}
        }
    }

    fn fresh_text(
        &mut self,
        field: &'static Field,
        whose: Whose,
        text: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let place = spot(field, whose);
        let input = self.inspector.texts.entry(place).or_insert_with(|| {
            let state = cx.new(|cx| InputState::new(window, cx));
            let events = cx.subscribe(&state, move |this, _, event: &InputEvent, cx| {
                this.text_event(field, place.1, event, cx);
            });
            TextBox {
                state,
                shown: None,
                _events: events,
            }
        });
        let typing = self.inspector.typing.as_ref();
        let is_typed_in = typing.is_some_and(|typing| spot(typing.field, typing.whose) == place);
        if is_typed_in || input.shown.as_ref() == Some(&text) {
            return;
        }
        input.state.update(cx, |state, cx| {
            state.set_value_silent(text.clone(), window, cx);
        });
        input.shown = Some(text);
    }

    fn text_event(
        &mut self,
        field: &'static Field,
        layer: u8,
        event: &InputEvent,
        cx: &mut Context<Self>,
    ) {
        let typing = self.inspector.typing.as_ref();
        let is_here =
            typing.is_some_and(|typing| spot(typing.field, typing.whose) == (field.key, layer));
        match event {
            InputEvent::Change if !is_here => {
                self.finish_typing(cx);
                let whose = self.whose(field, layer);
                self.inspector.typing = Some(Typing { field, whose });
                self.inspector.said = None;
                cx.notify();
            }
            InputEvent::PressEnter { .. } | InputEvent::Blur if is_here => self.finish_typing(cx),
            _ => {}
        }
    }

    fn fresh_color(
        &mut self,
        field: &'static Field,
        whose: Whose,
        value: Color,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let place = spot(field, whose);
        let picker = self.inspector.colors.entry(place).or_insert_with(|| {
            let state = cx.new(|cx| ColorPickerState::new(window, cx));
            let events = cx.subscribe(&state, move |this, _, event: &ColorPickerEvent, cx| {
                if let ColorPickerEvent::Change(Some(picked)) = event {
                    this.pick_color(field, place.1, from_picker(*picked), cx);
                }
            });
            ColorBox {
                state,
                shown: None,
                _events: events,
            }
        });
        // The picker keeps more digits than a file, so a colour that came from it
        // is not given back.
        if picker.shown != Some(value) {
            picker.shown = Some(value);
            picker
                .state
                .update(cx, |state, cx| state.set_value(color(value), window, cx));
        }
    }
}

fn from_picker(picked: Hsla) -> Color {
    let Rgba { r, g, b, .. } = Rgba::from(picked);
    Color([r, g, b].map(|part| (part.clamp(0.0, 1.0) * 255.0).round() as u8))
}

fn field_name(key: &str) -> String {
    let key = format!("Terrain.Field.{key}");
    t!(&key).to_string()
}

/// What a field does.
fn field_tip(key: &str) -> String {
    let key = format!("Terrain.Field.{key}_tip");
    t!(&key).to_string()
}

/// One of the choices of a field. A file may have one that this version does not
/// know: that is shown as it is.
fn choice_name(field: &Field, choice: &str) -> String {
    let is_known = match field.control {
        Control::Choice(choices) => choices.contains(&choice),
        _ => false,
    };
    // Two that can be there but not be chosen.
    if is_known || matches!(choice, "painted" | "Custom") {
        let key = format!("Terrain.Inspector.Choice.{choice}");
        t!(&key).to_string()
    } else {
        choice.to_owned()
    }
}

/// A layer without a name is known by its number.
fn layer_name(biome: &cosmos_planet::Biome, layer: usize) -> String {
    let named = biome.layers.get(layer).map(|layer| layer.name.as_str());
    match named {
        Some(name) if !name.is_empty() => name.to_owned(),
        _ => t!("Terrain.Inspector.Layer", number = layer + 1).to_string(),
    }
}

fn with_unit(field: &Field, value: &Value) -> String {
    let text = field.text(value);
    match field.control {
        Control::Number(number) if !number.unit.is_empty() => format!("{text} {}", number.unit),
        _ => text,
    }
}

/// `None` when there is nothing left that it could be said about.
fn problem(why: Problem) -> Option<String> {
    let text = match why {
        Problem::NotANumber => t!("Terrain.Inspector.NotANumber"),
        Problem::NotWhole => t!("Terrain.Inspector.NotWhole"),
        Problem::Empty => t!("Terrain.Inspector.Empty"),
        Problem::NoChoice => t!("Terrain.Inspector.NoChoice"),
        Problem::Gone => return None,
    };
    Some(text.to_string())
}

/// A label inside a sentence. German writes its nouns with a capital there too.
fn inside(text: &str) -> String {
    if ui_common::locale().starts_with("de") {
        return text.to_owned();
    }
    lower_first(text)
}

fn lower_first(text: &str) -> String {
    let mut rest = text.chars();
    let first = rest.next().into_iter().flat_map(char::to_lowercase);
    first.chain(rest).collect()
}

#[cfg(test)]
mod tests {
    use cosmos_planet_design::fields::FIELDS;

    use super::*;

    #[test]
    fn every_field_and_every_choice_has_its_texts() {
        let is_there = |text: String| assert!(!text.starts_with("Terrain."), "{text}");
        for field in FIELDS {
            is_there(field_name(field.key));
            is_there(field_tip(field.key));
            if let Control::Choice(choices) = field.control {
                for choice in choices {
                    is_there(choice_name(field, choice));
                }
            }
        }
    }

    #[test]
    fn a_picked_colour_is_the_one_that_was_shown() {
        for value in [[0x7f, 0x9c, 0x4a], [0, 0, 0], [255, 1, 254]].map(Color) {
            assert_eq!(from_picker(color(value)), value);
        }
    }

    #[test]
    fn undo_names_read_like_a_sentence() {
        assert_eq!(lower_first("Temperature"), "temperature");
        assert_eq!(lower_first(""), "");
    }
}
