//! The climate chart: each biome is a dot, and moving it moves the biome.
//!
//! Below the dots lie two pictures, both worked out in tasks: what grows in each
//! climate, drawn again when a dot, a colour or the blend changes, and the haze
//! of climates this planet has, when the flat map finds others. What follows the
//! pointer is a view of its own, so moving the pointer draws nothing else again.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use cosmos_planet::Recipe;
use cosmos_planet_design::chart::{self, Cells, Climate, Dot, Grab, Scale};
use cosmos_planet_design::edits;
use cosmos_planet_design::probe::probe;
use editor_task_queue::{TaskDescription, TaskDuration};
use glam::DVec3;
use gpui::{
    AnyElement, App, AppContext as _, Bounds, Context, Div, Entity, ImageSource,
    InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, ObjectFit, ParentElement as _, Pixels, Point, Render, RenderImage, SharedString,
    StatefulInteractiveElement as _, Styled as _, StyledImage as _, Task, Window, black, canvas,
    div, img, px, relative, white,
};
use rust_i18n::t;
use ui::ActiveTheme as _;
use ui_common::in_task::InTask as _;

use crate::biomes::color;
use crate::editing;
use crate::flat_map::image;
use crate::panel::PlanetEditor;
use crate::presets::DraggedPreset;

/// How far the pointer goes, in pixels, before a click is a drag.
const SLACK: f64 = 4.0;
/// Room for the numbers at the sides, in pixels.
const LEFT: f32 = 44.0;
const RIGHT: f32 = 18.0;
const TOP: f32 = 24.0;
const BOTTOM: f32 = 22.0;
/// The name of the axis below its numbers, where the panel is high enough.
const TITLE: f32 = 16.0;
const HIGH_ENOUGH: f32 = 190.0;
/// Narrower than this only the selected biome has its name, and there are fewer
/// numbers.
const WIDE_ENOUGH: f32 = 260.0;

type Place = Rc<Cell<Bounds<Pixels>>>;

/// A picture and the task that works out the next one.
#[derive(Default)]
struct Picture {
    shown: Option<Arc<RenderImage>>,
    making: Option<Task<()>>,
}

/// The pointer holds a dot or a ring.
struct Held {
    grab: Grab,
    /// The dot as it was when it was taken.
    start: Dot,
    /// The chart does not change below the hand.
    scale: Scale,
    from: Point<Pixels>,
    to: Point<Pixels>,
    /// It is a drag, and no longer just a click.
    moved: bool,
    /// The planet follows with the next frame.
    waiting: bool,
}

/// What this panel remembers.
#[derive(Default)]
pub(crate) struct ChartState {
    /// Where the panel was drawn last.
    place: Place,
    held: Option<Held>,
    pointed: Option<Entity<Pointed>>,
    biomes: Picture,
    /// What the newest picture of the biomes was made from.
    cells: Option<Cells>,
    haze: Picture,
    /// The planet the newest haze is of, how fine its map was, and the chart's
    /// scale.
    haze_of: Option<(Arc<Recipe>, [usize; 2], Scale)>,
}

impl ChartState {
    /// Its pictures, which the window has to be told to forget.
    pub(crate) fn take(&mut self) -> impl Iterator<Item = Arc<RenderImage>> + use<> {
        let pictures = [self.biomes.shown.take(), self.haze.shown.take()];
        pictures.into_iter().flatten()
    }
}

/// Where the chart itself is in its panel, without the numbers round it.
fn plot(panel: Bounds<Pixels>) -> Bounds<Pixels> {
    let below = if panel.size.height >= px(HIGH_ENOUGH) {
        BOTTOM + TITLE
    } else {
        BOTTOM
    };
    let room = |side: Pixels, taken: f32| (side - px(taken)).max(px(1.0));
    Bounds {
        origin: panel.origin + gpui::point(px(LEFT), px(TOP)),
        size: gpui::size(
            room(panel.size.width, LEFT + RIGHT),
            room(panel.size.height, TOP + below),
        ),
    }
}

/// An empty element that lies exactly over the chart.
fn over_plot(panel: Bounds<Pixels>) -> Div {
    let plot = plot(panel);
    div()
        .absolute()
        .left(px(LEFT))
        .top(px(TOP))
        .w(plot.size.width)
        .h(plot.size.height)
}

/// A place in the window in pixels from the chart's top left, and its size.
fn within(plot: Bounds<Pixels>, at: Point<Pixels>) -> ([f64; 2], [f64; 2]) {
    let from = at - plot.origin;
    (
        [from.x, from.y].map(f64::from),
        [plot.size.width, plot.size.height].map(f64::from),
    )
}

/// A number without digits that say nothing.
fn number(value: f64) -> String {
    let text = format!("{value:.2}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    // Zero has no sign.
    if text == "-0" { "0" } else { text }.to_owned()
}

fn climate_words(climate: Climate) -> String {
    let climate = climate.rounded();
    t!(
        "Terrain.Chart.Climate",
        temperature = number(climate.temperature_c),
        moisture = number(climate.moisture)
    )
    .to_string()
}

fn name_of(recipe: &Recipe, slot: u8) -> String {
    edits::biome(recipe, slot)
        .map(|(_, biome)| biome.name.clone())
        .unwrap_or_default()
}

/// The line above the chart, and the cross for the climate under the pointer on
/// the globe or the flat map.
struct Pointed {
    place: Place,
    scale: Scale,
    cross: Option<Climate>,
    words: Option<SharedString>,
    /// What it says while there is nothing to tell.
    hint: SharedString,
}

impl Pointed {
    fn set(&mut self, cross: Option<Climate>, words: Option<String>, cx: &mut Context<Self>) {
        let words = words.map(SharedString::from);
        if self.cross != cross || self.words != words {
            (self.cross, self.words) = (cross, words);
            cx.notify();
        }
    }
}

impl Render for Pointed {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (words, ink) = match &self.words {
            Some(words) => (words.clone(), theme.foreground),
            None => (self.hint.clone(), theme.muted_foreground),
        };
        let line = div()
            .absolute()
            .top(px(4.0))
            .left(px(LEFT + 56.0))
            .right(px(RIGHT))
            .text_right()
            .truncate()
            .text_color(ink)
            .child(words);
        let cross = self.cross.map(|climate| {
            let [x, y] = climate.part(self.scale).map(|part| relative(part as f32));
            // Its dark edge shows it on light colours.
            let bar = |width: f32, height: f32| {
                div()
                    .absolute()
                    .left(x)
                    .top(y)
                    .ml(px(-width / 2.0))
                    .mt(px(-height / 2.0))
                    .w(px(width))
                    .h(px(height))
            };
            over_plot(self.place.get())
                .child(bar(17.0, 5.0).bg(black()))
                .child(bar(5.0, 17.0).bg(black()))
                .child(bar(15.0, 3.0).bg(white()))
                .child(bar(3.0, 15.0).bg(white()))
        });
        div()
            .absolute()
            .inset_0()
            .text_xs()
            .child(line)
            .children(cross)
    }
}

impl PlanetEditor {
    pub(crate) fn chart_part(&mut self, _: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(recipe) = self.recipe().cloned() else {
            return div().into_any_element();
        };
        let scale = self.chart_scale(&recipe);
        self.draw_chart(&recipe, scale, cx);
        let dots = chart::dots(&recipe);
        let chosen = self.chosen_dot(&dots);
        let hint = chosen
            .map(|dot| t!("Terrain.Chart.RingHint", name = name_of(&recipe, dot.slot)))
            .unwrap_or_else(|| t!("Terrain.Chart.Hint"));
        let hint = SharedString::from(hint.to_string());
        let place = self.chart.place.clone();
        let pointed = self.chart.pointed.get_or_insert_with(|| {
            let place = place.clone();
            cx.new(|_| Pointed {
                place,
                scale,
                cross: None,
                words: None,
                hint: hint.clone(),
            })
        });
        let pointed = pointed.clone();
        // It is drawn after this, so it need not be told.
        pointed.update(cx, |pointed, _| {
            (pointed.hint, pointed.scale) = (hint, scale)
        });

        let panel = place.get();
        let picture = |shown: &Option<Arc<RenderImage>>| {
            shown.clone().map(|picture| {
                img(ImageSource::Render(picture))
                    .absolute()
                    .inset_0()
                    .size_full()
                    .object_fit(ObjectFit::Fill)
            })
        };
        let ring = chosen.map(|dot| {
            let [x, y] = dot.climate.part(scale).map(|part| relative(part as f32));
            let radius = chart::ring(dot.reach) as f32;
            div()
                .absolute()
                .left(x)
                .top(y)
                .ml(px(-radius))
                .mt(px(-radius))
                .size(px(radius * 2.0))
                .rounded_full()
                .border_2()
                .border_dashed()
                .border_color(white())
        });
        let empty = dots.is_empty().then(|| {
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .p_3()
                .text_center()
                .text_color(white())
                .child(t!("Terrain.Chart.Empty").to_string())
        });
        let pictures = div()
            .absolute()
            .inset_0()
            .overflow_hidden()
            .bg(cx.theme().muted)
            .children(picture(&self.chart.biomes.shown))
            .children(picture(&self.chart.haze.shown))
            .children(ring)
            .children(empty);
        // The selected one lies on top.
        let is_chosen = |dot: &&Dot| Some(dot.slot) == self.chosen;
        let others = dots.iter().filter(|dot| !is_chosen(dot));
        let with_names = plot(panel).size.width >= px(WIDE_ENOUGH);
        let marks: Vec<_> = others
            .chain(chosen.iter())
            .filter_map(|dot| {
                let (_, biome) = edits::biome(&recipe, dot.slot)?;
                let selected = self.chosen == Some(dot.slot);
                let name = (with_names || selected).then(|| name_tag(dot, scale, &biome.name));
                let mark = dot_mark(dot, scale, selected).bg(color(biome.map_color));
                // Their places are parts of the whole chart.
                Some(div().absolute().inset_0().children(name).child(mark))
            })
            .collect();
        div()
            .id("planet-climate-chart")
            .relative()
            .size_full()
            .overflow_hidden()
            .text_xs()
            .on_mouse_down(MouseButton::Left, cx.listener(Self::chart_pressed))
            .on_drop(cx.listener(Self::chart_dropped))
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                this.chart_pointed(event.position, cx);
            }))
            .on_hover(cx.listener(|this, inside: &bool, _, cx| {
                if !inside {
                    this.point_at(None, cx);
                }
            }))
            .child(axes(panel, scale, cx).child(pictures).children(marks))
            .child(pointed)
            .child(self.chart_follower(cx))
            .into_any_element()
    }

    /// The temperatures at the sides of the chart now.
    fn chart_scale(&self, recipe: &Recipe) -> Scale {
        let held = self.chart.held.as_ref();
        held.map_or_else(|| Scale::of(recipe), |held| held.scale)
    }

    fn chosen_dot(&self, dots: &[Dot]) -> Option<Dot> {
        dots.iter()
            .find(|dot| Some(dot.slot) == self.chosen)
            .copied()
    }

    /// Notes where the panel is, and follows the pointer through the whole window
    /// while it holds something.
    fn chart_follower(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let place = self.chart.place.clone();
        let (tab, editor) = (cx.entity_id(), cx.entity().downgrade());
        let note = move |bounds, window: &mut Window, _: &mut App| {
            if place.replace(bounds) != bounds {
                window.on_next_frame(move |_, cx| cx.notify(tab));
            }
        };
        let follow = move |_, (), window: &mut Window, _: &mut App| {
            let moved = editor.clone();
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                if phase.capture() {
                    // The tab may be closed by then.
                    let _ = moved.update(cx, |this, cx| this.chart_moved(event, window, cx));
                }
            });
            let released = editor.clone();
            window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                if phase.capture() && event.button == MouseButton::Left {
                    let _ = released.update(cx, |this, cx| this.chart_released(cx));
                }
            });
        };
        canvas(note, follow).absolute().inset_0()
    }

    /// Starts the tasks for the pictures that no longer show this planet. One is
    /// finished before the next is begun, so that there are new ones all through
    /// a long drag.
    fn draw_chart(&mut self, recipe: &Arc<Recipe>, scale: Scale, cx: &mut Context<Self>) {
        let about = || {
            TaskDescription::new(
                t!("Terrain.Chart.Task").to_string(),
                "terrain.editor",
                TaskDuration::Short,
            )
        };
        if self.chart.biomes.making.is_none()
            && let Some(ground) = self.ground().cloned()
        {
            let cells = Cells::of(recipe, scale);
            if self.chart.cells.as_ref() != Some(&cells) {
                self.chart.cells = Some(cells.clone());
                self.chart.biomes.making = Some(cx.in_task(
                    about(),
                    move |_| image(cells.picture(&ground, chart::SIZE), chart::SIZE),
                    |this, picture, cx| {
                        this.chart.biomes.making = None;
                        replace(&mut this.chart.biomes, picture, cx);
                    },
                ));
            }
        }
        if self.chart.haze.making.is_none()
            && let Some(whole) = self.newest_map().cloned()
        {
            let size = whole.map.size();
            if let Some((of, had, was)) = &mut self.chart.haze_of
                && size <= *had
                && scale == *was
                && (Arc::ptr_eq(of, &whole.recipe) || chart::same_climates(of, &whole.recipe))
            {
                // Next time one look is enough.
                *of = whole.recipe.clone();
                return;
            }
            self.chart.haze_of = Some((whole.recipe.clone(), size, scale));
            self.chart.haze.making = Some(cx.in_task(
                about(),
                move |_| image(chart::haze(&whole.map, scale), chart::HAZE_SIZE),
                |this, picture, cx| {
                    this.chart.haze.making = None;
                    replace(&mut this.chart.haze, picture, cx);
                },
            ));
        }
    }

    /// Adds a preset with its dot where it was dropped.
    fn chart_dropped(
        &mut self,
        preset: &DraggedPreset,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(recipe) = self.recipe() else {
            return;
        };
        let scale = self.chart_scale(recipe);
        let plot = plot(self.chart.place.get());
        let pointer = window.mouse_position();
        if plot.contains(&pointer) {
            let (at, size) = within(plot, pointer);
            let climate = Climate::at([at[0] / size[0], at[1] / size[1]], scale).rounded();
            let place = cosmos_planet::Place {
                temperature_c: climate.temperature_c,
                moisture: climate.moisture,
                ..Default::default()
            };
            self.add_preset(&preset.0, Some(place), window, cx);
        }
    }

    fn chart_pressed(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // The button may have come up where nobody was told.
        self.chart_released(cx);
        self.finish_typing(cx);
        if self.recipe().is_none() {
            return;
        }
        // What was typed is in the document before the panels hear of it.
        let recipe = self.document.read(cx).recipe().clone();
        let plot = plot(self.chart.place.get());
        let (at, size) = within(plot, event.position);
        let dots = chart::dots(&recipe);
        let scale = self.chart_scale(&recipe);
        let Some(grab) = chart::grab(&dots, self.chosen, scale, size, at) else {
            if event.click_count == 2 && plot.contains(&event.position) {
                let place = Climate::at([at[0] / size[0], at[1] / size[1]], scale);
                self.add_at_climate(place.rounded(), window, cx);
            }
            return;
        };
        let (Grab::Dot(slot) | Grab::Ring(slot)) = grab;
        if let Some(start) = dots.into_iter().find(|dot| dot.slot == slot) {
            self.chart.held = Some(Held {
                grab,
                start,
                scale,
                from: event.position,
                to: event.position,
                moved: false,
                waiting: false,
            });
            self.choose(Some(slot), cx);
        }
    }

    /// Adds a biome that grows in this climate, and selects it.
    fn add_at_climate(&mut self, place: Climate, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(recipe), Some(ground)) = (self.recipe(), self.ground()) else {
            return;
        };
        let name = t!("Terrain.Chart.NewBiome").to_string();
        let layer = t!("Terrain.Chart.NewLayer").to_string();
        let new = chart::new_biome(recipe, ground, place, name, layer);
        let id = editing::new_id();
        let added = self.edit(t!("Terrain.Chart.UndoAdd").to_string(), cx, |recipe| {
            edits::add(recipe, &id, new)
        });
        self.choose_added(added, window, cx);
    }

    fn chart_moved(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(held) = &mut self.chart.held else {
            return;
        };
        if event.pressed_button != Some(MouseButton::Left) {
            // The button came up outside.
            self.chart_released(cx);
            return;
        }
        held.to = event.position;
        let [from, to] = [held.from, held.to].map(|at| [at.x, at.y].map(f64::from));
        held.moved |= chart::apart(from, to) > SLACK;
        // The pointer can move many times in a frame, and each new planet costs
        // work.
        if held.moved && !held.waiting {
            held.waiting = true;
            cx.on_next_frame(window, |this, _, cx| {
                // It may have been let go, and something else taken, by then.
                let held = this.chart.held.as_mut();
                if held.is_some_and(|held| std::mem::take(&mut held.waiting)) {
                    this.chart_drag(cx);
                }
            });
        }
    }

    /// Lets go of what the pointer holds, where it is now. A click changes
    /// nothing, so it is no step to undo.
    fn chart_released(&mut self, cx: &mut Context<Self>) {
        if self.chart.held.as_ref().is_some_and(|held| held.moved) {
            self.chart_drag(cx);
            self.end_drag(cx);
        }
        if self.chart.held.take().is_some() {
            self.point_at(None, cx);
        }
    }

    /// Changes the planet to what the drag has come to.
    fn chart_drag(&mut self, cx: &mut Context<Self>) {
        let (Some(held), Some(recipe)) = (&self.chart.held, self.recipe()) else {
            return;
        };
        let (Grab::Dot(slot) | Grab::Ring(slot)) = held.grab;
        // Undo may have taken it away.
        let Some((id, biome)) = edits::biome(recipe, slot) else {
            return;
        };
        let Some(now) = &biome.place else {
            return;
        };
        let plot = plot(self.chart.place.get());
        let (from, size) = within(plot, held.from);
        let (to, _) = within(plot, held.to);
        let middle = chart::pixel(held.start.climate, held.scale, size);
        let name = biome.name.clone();
        match held.grab {
            Grab::Dot(_) => {
                // The dot stays where the hand took it, a little beside its middle.
                let part = |axis: usize| (middle[axis] + to[axis] - from[axis]) / size[axis];
                let climate = Climate::at([part(0), part(1)], held.scale).rounded();
                let is_there =
                    now.temperature_c == climate.temperature_c && now.moisture == climate.moisture;
                let value = format!("climate of {id}");
                self.tell_drag(format!("{name}: {}", climate_words(climate)), cx);
                if !is_there {
                    let what = t!("Terrain.Chart.UndoMove", name = name).to_string();
                    self.drag_edit(what, value, cx, |recipe| {
                        let biome = edits::biome_mut(recipe, slot);
                        if let Some(place) = biome.and_then(|biome| biome.place.as_mut()) {
                            place.temperature_c = climate.temperature_c;
                            place.moisture = climate.moisture;
                        }
                    });
                }
            }
            Grab::Ring(_) => {
                let by = chart::apart(middle, to) - chart::apart(middle, from);
                let reach = chart::reach_after(held.start.reach, by);
                let is_there = now.reach == reach;
                let value = format!("reach of {id}");
                let words = t!("Terrain.Chart.Reach", name = &name, reach = number(reach));
                self.tell_drag(words.to_string(), cx);
                if !is_there {
                    let what = t!("Terrain.Chart.UndoReach", name = name).to_string();
                    self.drag_edit(what, value, cx, |recipe| {
                        let biome = edits::biome_mut(recipe, slot);
                        if let Some(place) = biome.and_then(|biome| biome.place.as_mut()) {
                            place.reach = reach;
                        }
                    });
                }
            }
        }
    }

    fn tell_drag(&self, words: String, cx: &mut Context<Self>) {
        if let Some(pointed) = &self.chart.pointed {
            pointed.update(cx, |pointed, cx| pointed.set(None, Some(words), cx));
        }
    }

    /// Says what grows in the climate under the pointer on the chart.
    fn chart_pointed(&self, at: Point<Pixels>, cx: &mut Context<Self>) {
        let (None, Some(pointed)) = (&self.chart.held, &self.chart.pointed) else {
            return;
        };
        let plot = plot(self.chart.place.get());
        let words = plot.contains(&at).then(|| {
            let (at, size) = within(plot, at);
            let (recipe, ground) = (self.recipe()?, self.ground()?);
            let scale = self.chart_scale(recipe);
            let climate = Climate::at([at[0] / size[0], at[1] / size[1]], scale);
            let best = ground.by_climate(climate.temperature_c, climate.moisture);
            let name = name_of(recipe, *best.first()?);
            Some(format!("{name}: {}", climate_words(climate)))
        });
        pointed.update(cx, |pointed, cx| pointed.set(None, words.flatten(), cx));
    }

    /// Shows the climate of a place that the pointer is at, on the globe or the
    /// flat map, as a cross on the chart. `None` takes the cross away. It asks the
    /// ground about this one place and draws nothing but the cross.
    pub(crate) fn point_at(&self, place: Option<DVec3>, cx: &mut Context<Self>) {
        let (None, Some(pointed)) = (&self.chart.held, &self.chart.pointed) else {
            return;
        };
        let climate = place.and_then(|up| {
            let here = probe(self.ground()?, self.recipe()?, up);
            Some(Climate {
                temperature_c: here.temperature_c,
                moisture: here.moisture,
            })
        });
        let words = climate.map(climate_words);
        pointed.update(cx, |pointed, cx| pointed.set(climate, words, cx));
    }
}

/// Shows a new picture. Nothing else uses the old one, so its memory is given
/// back.
fn replace(picture: &mut Picture, new: Option<Arc<RenderImage>>, cx: &mut Context<PlanetEditor>) {
    if let Some(old) = std::mem::replace(&mut picture.shown, new) {
        cx.drop_image(old, None);
    }
    cx.notify();
}

/// The chart's frame with the numbers and names of both axes round it.
fn axes(panel: Bounds<Pixels>, scale: Scale, cx: &App) -> Div {
    const LABEL: f32 = 56.0;
    let (wide, high) = (
        plot(panel).size.width >= px(WIDE_ENOUGH),
        panel.size.height >= px(HIGH_ENOUGH),
    );
    let part = |temperature_c: f64, moisture: f64| {
        let climate = Climate {
            temperature_c,
            moisture,
        };
        climate.part(scale).map(|part| relative(part as f32))
    };
    let warmth = scale.marks(if wide { 7 } else { 3 });
    let below = warmth.into_iter().map(|value| {
        div()
            .absolute()
            .top(relative(1.0))
            .mt(px(3.0))
            .left(part(value, 0.0)[0])
            .ml(px(-LABEL / 2.0))
            .w(px(LABEL))
            .text_center()
            .child(t!("Terrain.Chart.Degrees", value = number(value)).to_string())
    });
    let beside = [0.0, 50.0, 100.0].into_iter().map(|value| {
        div()
            .absolute()
            .top(part(0.0, value)[1])
            .mt(px(-8.0))
            .left(px(-LEFT))
            .w(px(LEFT - 6.0))
            .text_right()
            .child(t!("Terrain.Chart.Percent", value = number(value)).to_string())
    });
    let title = high.then(|| {
        div()
            .absolute()
            .top(relative(1.0))
            .mt(px(3.0 + TITLE))
            .left_0()
            .right_0()
            .text_center()
            .child(t!("Terrain.Chart.Temperature").to_string())
    });
    let moisture = div()
        .absolute()
        .top(px(4.0 - TOP))
        .left(px(8.0 - LEFT))
        .child(t!("Terrain.Chart.Moisture").to_string());
    over_plot(panel)
        .text_color(cx.theme().muted_foreground)
        .children(below)
        .children(beside)
        .children(title)
        .child(moisture)
}

fn dot_mark(dot: &Dot, scale: Scale, selected: bool) -> Div {
    let size = if selected { 16.0 } else { 13.0 };
    let [x, y] = dot.climate.part(scale).map(|part| relative(part as f32));
    div()
        .absolute()
        .left(x)
        .top(y)
        .ml(px(-size / 2.0))
        .mt(px(-size / 2.0))
        .size(px(size))
        .rounded_full()
        .border_2()
        .border_color(if selected { white() } else { black() })
        .shadow_md()
        .cursor_grab()
}

/// The name of a biome beside its dot, on the side that has the room. It lies on
/// a picture, so its colours are the same in every theme.
fn name_tag(dot: &Dot, scale: Scale, name: &str) -> Div {
    const BESIDE: f32 = 11.0;
    let [x, y] = dot.climate.part(scale).map(|part| part as f32);
    let tag = div()
        .absolute()
        .top(relative(y))
        .mt(px(-9.0))
        .max_w(relative(0.36))
        .px_1()
        .rounded_sm()
        .truncate()
        .bg(black().opacity(0.55))
        .text_color(white())
        .child(name.to_owned());
    if x > 0.6 {
        tag.right(relative(1.0 - x)).mr(px(BESIDE))
    } else {
        tag.left(relative(x)).ml(px(BESIDE))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_chart_leaves_room_for_its_numbers() {
        let panel = |width: f32, height: f32| Bounds {
            origin: gpui::point(px(10.0), px(20.0)),
            size: gpui::size(px(width), px(height)),
        };
        let place = plot(panel(500.0, 250.0));
        assert_eq!(place.origin, gpui::point(px(54.0), px(44.0)));
        assert_eq!(place.size, gpui::size(px(438.0), px(188.0)));
        assert_eq!(plot(panel(500.0, 120.0)).size.height, px(74.0));
        // Before it is drawn, and when it is squeezed to nothing.
        assert_eq!(plot(panel(0.0, 0.0)).size, gpui::size(px(1.0), px(1.0)));
    }

    #[test]
    fn numbers_have_no_needless_digits() {
        for (value, text) in [(14.5, "14.5"), (-0.0, "0"), (100.0, "100"), (0.35, "0.35")] {
            assert_eq!(number(value), text);
        }
    }
}
