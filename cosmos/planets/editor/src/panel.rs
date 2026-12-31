//! The tab that shows one planet: buttons above, and the panels below.

use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use cosmos_planet::{Ground, Recipe};
use cosmos_planet_design::edits;
use cosmos_planet_design::look::{self, View};
use cosmos_planet_design::map::{self, Map};
use cosmos_planet_design::presets as design_presets;
use cosmos_planet_design::probe::{Probe, probe};
use cosmos_planet_design::shares::Shares;
use cosmos_planet_design::starts;
use editor_task_queue::{TaskDescription, TaskDuration};
use glam::DVec3;
use gpui::{
    AnyElement, App, AppContext as _, Bounds, Context, Entity, EventEmitter, FocusHandle,
    Focusable, InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Render,
    RenderImage, SharedString, Styled as _, Subscription, Task, WeakEntity, Window, div,
};
use plugin_editor_api::UndoService;
use rust_i18n::t;
use ui::dock::{Panel, PanelEvent};
use ui::slider::{SliderEvent, SliderState};
use ui::workspace::Workspace;
use ui::{ActiveTheme as _, IconName, v_flex};
use ui_common::in_task::InTask as _;

use crate::document::{Document, State};
use crate::globe::{Globe, GlobeEvent};
use crate::start::Cards;
use crate::{
    actions, biomes, chart, flat_map, inspector, notices, presets, problems, randomise, tools,
};

/// The time of the day at first: hills have a bright and a dark side.
const MORNING: f32 = 9.5;

/// The planet as this tab worked it out.
struct Land {
    recipe: Arc<Recipe>,
    /// Its tiles name biomes.
    ground: Arc<Ground>,
}

/// The flat map, and what follows from it.
pub(crate) struct Whole {
    /// The planet it is of.
    pub(crate) recipe: Arc<Recipe>,
    pub(crate) map: Map,
    pub(crate) shares: Shares,
}

/// An open `.planet` file, or a `.biome` file on a planet made for it.
pub struct PlanetEditor {
    pub(crate) document: Entity<Document>,
    pub(crate) globe: Entity<Globe>,
    /// The document's revision that is shown.
    revision: Option<u64>,
    land: Option<Land>,
    /// Of the planet before, while the new one is worked out.
    whole: Option<Arc<Whole>>,
    pub(crate) map_picture: Option<Arc<RenderImage>>,
    pub(crate) map_place: Rc<Cell<Bounds<Pixels>>>,
    /// What works on the map now, and the sign for it to stop.
    mapping: Option<(Task<()>, Arc<AtomicBool>)>,
    painting: Option<Task<()>>,
    /// It has to be painted once more after that.
    paint_again: bool,
    pub(crate) view: View,
    /// The selected biome's slot.
    pub(crate) chosen: Option<u8>,
    pub(crate) probe: Option<Probe>,
    /// Whether the sun shines, or light comes from the camera.
    pub(crate) sunlit: bool,
    pub(crate) hour: Entity<SliderState>,
    /// The planet is still being chosen on the start page.
    pub(crate) starting: bool,
    pub(crate) cards: Cards,
    /// Something is held and changes the planet: see [`Self::drag_edit`].
    pub(crate) dragging: bool,
    pub(crate) chart: chart::ChartState,
    pub(crate) inspector: inspector::InspectorState,
    pub(crate) biome_list: biomes::ListState,
    pub(crate) presets: presets::PresetsState,
    pub(crate) problems: problems::ProblemsState,
    pub(crate) randomise: randomise::RandomiseState,
    pub(crate) workspace: Option<Entity<Workspace>>,
    focus: FocusHandle,
    this: WeakEntity<Self>,
    _events: [Subscription; 4],
}

impl PlanetEditor {
    pub fn new(
        path: PathBuf,
        undo: Option<&UndoService>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        // A plugin in a library of its own has a queue of its own, which only it can
        // start. In one program with the editor this does nothing.
        ui_common::ui_call::install(cx);
        actions::bind_keys(cx);
        let document = cx.new(|cx| Document::open(path, undo, window, cx));
        let name = document.read(cx).name();
        let globe = cx.new(|_| Globe::new(name.to_string()));
        let hour = cx.new(|_| {
            SliderState::new()
                .min(0.0)
                .max(24.0)
                .step(0.25)
                .default_value(MORNING)
        });
        let events =
            [
                cx.observe(&document, |this, _, cx| this.follow(cx)),
                cx.subscribe_in(&globe, window, |this, _, event: &GlobeEvent, window, cx| {
                    match event {
                        GlobeEvent::Picked(place) => this.ask(*place, cx),
                        GlobeEvent::Pointed(place) => this.point_at(*place, cx),
                        GlobeEvent::Dropped { preset, up, dab } => {
                            this.drop_preset(preset, *up, *dab, window, cx);
                        }
                    }
                }),
                cx.subscribe(&hour, |this, _, _: &SliderEvent, cx| this.light(cx)),
                // The window keeps a picture until it is told.
                cx.on_release(|this, cx| {
                    let shown = this.cards.take().chain(this.map_picture.take());
                    for picture in shown.chain(this.chart.take()) {
                        cx.drop_image(picture, None);
                    }
                }),
            ];
        let mut this = Self {
            document,
            globe,
            revision: None,
            land: None,
            whole: None,
            map_picture: None,
            map_place: Rc::default(),
            mapping: None,
            painting: None,
            paint_again: false,
            view: View::default(),
            chosen: None,
            probe: None,
            sunlit: true,
            hour,
            starting: false,
            cards: Cards::default(),
            dragging: false,
            chart: Default::default(),
            inspector: Default::default(),
            biome_list: Default::default(),
            presets: Default::default(),
            problems: Default::default(),
            randomise: Default::default(),
            workspace: None,
            focus: cx.focus_handle(),
            this: cx.weak_entity(),
            _events: events,
        };
        this.light(cx);
        this.watch_files(cx);
        tools::remember(cx);
        this
    }

    pub(crate) fn save(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.finish_typing(cx);
        self.document
            .update(cx, |document, cx| document.save(window, cx));
    }

    pub(crate) fn undo(&mut self, cx: &mut Context<Self>) {
        self.document.update(cx, |document, cx| document.undo(cx));
    }

    pub(crate) fn redo(&mut self, cx: &mut Context<Self>) {
        self.document.update(cx, |document, cx| document.redo(cx));
    }

    /// Whether the file is a preset. The tab then shows its one biome, which stays
    /// selected.
    pub(crate) fn is_preset(&self, cx: &App) -> bool {
        self.document.read(cx).is_preset()
    }

    /// The planet as it is shown, once its file is read.
    pub(crate) fn recipe(&self) -> Option<&Arc<Recipe>> {
        self.land.as_ref().map(|land| &land.recipe)
    }

    pub(crate) fn ground(&self) -> Option<&Arc<Ground>> {
        self.land.as_ref().map(|land| &land.ground)
    }

    pub(crate) fn shares(&self) -> Option<&Shares> {
        // Those of a moment ago are better than none, if the biomes are the same.
        let (recipe, whole) = (self.recipe()?, self.whole.as_deref()?);
        let slots = |recipe: &Recipe| -> Vec<(String, u8)> {
            let biomes = recipe.biomes.iter();
            biomes.map(|(id, biome)| (id.clone(), biome.slot)).collect()
        };
        let same = Arc::ptr_eq(recipe, &whole.recipe) || slots(recipe) == slots(&whole.recipe);
        same.then_some(&whole.shares)
    }

    /// The map worked out last, which may still be that of the planet before.
    pub(crate) fn newest_map(&self) -> Option<&Arc<Whole>> {
        self.whole.as_ref()
    }

    /// The map, unless it is still that of the planet before.
    fn whole(&self) -> Option<&Whole> {
        let recipe = self.recipe()?;
        let whole = self.whole.as_deref()?;
        Arc::ptr_eq(recipe, &whole.recipe).then_some(whole)
    }

    /// The document said something: maybe that there is another planet.
    fn follow(&mut self, cx: &mut Context<Self>) {
        cx.notify();
        let document = self.document.read(cx);
        if !document.is_ready() || self.revision == Some(document.revision()) {
            return;
        }
        self.revision = Some(document.revision());
        let (recipe, is_preset) = (document.recipe().clone(), document.is_preset());
        // It is also new again after undoing the choice.
        self.starting |= starts::is_new(&recipe);
        if self.starting {
            self.close_randomise(cx);
            if self.cards.is_empty() {
                self.cards.draw(cx);
            }
        }
        let ground = Arc::new(Ground::new(&recipe, recipe.design_radius_m, None));
        if let Some(before) = self.recipe().cloned() {
            self.leave_stale_typing(&before, &recipe, cx);
            // Another biome may have the slot now, in a file that was changed
            // elsewhere.
            let id =
                |recipe: &Recipe, slot| edits::biome(recipe, slot).map(|(id, _)| id.to_owned());
            self.chosen = self.chosen.filter(|slot| {
                let now = id(&recipe, *slot);
                // One that was just added and selected was not there before.
                now.is_some() && id(&before, *slot).is_none_or(|was| Some(was) == now)
            });
        }
        if is_preset {
            self.chosen = design_presets::on_planet(&recipe).map(|biome| biome.slot);
        }
        self.probe = self
            .probe
            .take()
            .map(|asked| probe(&ground, &recipe, asked.up));
        self.land = Some(Land { recipe, ground });
        self.refresh(cx);
    }

    /// Draws the planet again, on the globe and on the map.
    pub(crate) fn refresh(&mut self, cx: &mut Context<Self>) {
        self.show_globe(cx);
        self.work_out(cx);
    }

    /// Gives the globe the planet in the colours of the view.
    fn show_globe(&self, cx: &mut Context<Self>) {
        let Some(land) = &self.land else {
            return;
        };
        let recipe = &land.recipe;
        let shows = self.view.shows();
        let ground = if shows == land.ground.shows() {
            land.ground.clone()
        } else {
            Arc::new(Ground::new(recipe, recipe.design_radius_m, None).showing(shows))
        };
        let colors = look::display(recipe, self.view, self.chosen);
        self.globe.update(cx, |globe, cx| {
            globe.show(ground, colors, self.dragging, cx)
        });
    }

    /// Works out the flat map and the shares. The newest planet wins.
    fn work_out(&mut self, cx: &mut Context<Self>) {
        self.stop_checking();
        // While the planet is dragged it changes sooner than a map is there, so
        // each is finished, and then the newest is begun.
        if self.dragging && self.mapping.is_some() {
            return;
        }
        let Some(land) = &self.land else {
            return;
        };
        if let Some((_, stop)) = self.mapping.take() {
            stop.store(true, Ordering::Relaxed);
        }
        let stop = Arc::new(AtomicBool::new(false));
        let (recipe, ground) = (land.recipe.clone(), land.ground.clone());
        let stopped = stop.clone();
        // While the planet is dragged a rough map soon is better than a sharp one
        // too late.
        let size = if self.dragging {
            map::SIZE.map(|cells| cells / 2)
        } else {
            map::SIZE
        };
        let about = TaskDescription::new(
            t!("Terrain.Task.Map").to_string(),
            "terrain.editor",
            TaskDuration::Short,
        );
        let task = cx.in_task(
            about,
            move |_| {
                let map = Map::new_while(&ground, size, &|| !stopped.load(Ordering::Relaxed))?;
                let shares = Shares::of(&map);
                Some(Arc::new(Whole {
                    recipe,
                    map,
                    shares,
                }))
            },
            |this, whole, cx| {
                if whole.is_some() {
                    this.whole = whole;
                    this.mapping = None;
                    this.paint_map(cx);
                    if this.whole().is_none() {
                        this.work_out(cx);
                    } else {
                        this.check_planet(cx);
                    }
                    cx.notify();
                }
            },
        );
        self.mapping = Some((task, stop));
    }

    /// Paints the flat map in the colours of the view. Nothing is worked out
    /// again for it.
    fn paint_map(&mut self, cx: &mut Context<Self>) {
        // Maps can follow each other sooner than one is painted. Each picture is
        // finished, or none would ever show.
        if self.painting.is_some() {
            self.paint_again = true;
            return;
        }
        let Some(whole) = self.whole.clone() else {
            return;
        };
        let colors = look::colors(&whole.recipe, self.view, self.chosen);
        let view = self.view;
        let about = TaskDescription::new(
            t!("Terrain.Task.Map").to_string(),
            "terrain.editor",
            TaskDuration::Short,
        );
        self.painting = Some(cx.in_task(
            about,
            move |_| flat_map::image(whole.map.pixels(&colors, view), whole.map.size()),
            |this, picture, cx| {
                // Nothing else uses the old one, so its memory is given back.
                if let Some(old) = std::mem::replace(&mut this.map_picture, picture) {
                    cx.drop_image(old, None);
                }
                this.painting = None;
                if std::mem::take(&mut this.paint_again) {
                    this.paint_map(cx);
                }
                cx.notify();
            },
        ));
    }

    pub(crate) fn set_view(&mut self, view: View, cx: &mut Context<Self>) {
        if self.view != view {
            self.view = view;
            self.light(cx);
            self.recolor(cx);
        }
    }

    /// Selects a biome, by its slot, in every panel.
    pub(crate) fn choose(&mut self, slot: Option<u8>, cx: &mut Context<Self>) {
        if self.chosen != slot && !self.is_preset(cx) {
            // What is typed belongs to what was selected.
            self.finish_typing(cx);
            self.chosen = slot;
            if self.view == View::Biomes {
                self.recolor(cx);
            }
            cx.notify();
        }
    }

    fn recolor(&mut self, cx: &mut Context<Self>) {
        self.show_globe(cx);
        self.paint_map(cx);
        cx.notify();
    }

    /// Asks why a place is what it is, and selects its biome. `None` stops
    /// asking.
    pub(crate) fn ask(&mut self, place: Option<DVec3>, cx: &mut Context<Self>) {
        let Some(land) = &self.land else {
            return;
        };
        self.probe = place.map(|up| probe(&land.ground, &land.recipe, up));
        let slot = self.probe.as_ref().and_then(|probe| probe.biome);
        self.globe.update(cx, |globe, cx| globe.set_mark(place, cx));
        self.choose(slot, cx);
        cx.notify();
    }

    /// Flies to a good example of a biome, and asks about it.
    pub(crate) fn go_to(&mut self, slot: u8, cx: &mut Context<Self>) {
        let example = self.whole().and_then(|whole| whole.map.example(slot));
        if let Some(up) = example {
            self.ask(Some(up), cx);
            // The place may be on the border of a tiny one.
            self.choose(Some(slot), cx);
            self.globe.update(cx, |globe, cx| globe.go_to(up, cx));
        }
    }

    /// Lands at the place the probe is about, or below the camera.
    pub(crate) fn land(&mut self, cx: &mut Context<Self>) {
        let place = self.probe.as_ref().map(|probe| probe.up);
        self.globe.update(cx, |globe, cx| globe.land(place, cx));
    }

    pub(crate) fn toggle_sun(&mut self, cx: &mut Context<Self>) {
        self.sunlit = !self.sunlit;
        self.light(cx);
    }

    /// The colours of a view are read off, so no side of the planet is dark
    /// then.
    fn light(&mut self, cx: &mut Context<Self>) {
        let is_sunny = self.sunlit && self.view == View::Natural;
        let hour = is_sunny.then(|| f64::from(self.hour.read(cx).value().end()));
        self.globe.update(cx, |globe, cx| globe.set_hour(hour, cx));
        cx.notify();
    }

    /// Goes on from the start page to the whole tab.
    pub(crate) fn keep_start(&mut self, cx: &mut Context<Self>) {
        self.starting = false;
        cx.notify();
    }
}

impl EventEmitter<PanelEvent> for PlanetEditor {}

impl Focusable for PlanetEditor {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Panel for PlanetEditor {
    fn panel_name(&self) -> &'static str {
        "planet_editor"
    }

    fn tab_name(&self, cx: &App) -> Option<SharedString> {
        Some(self.document.read(cx).name())
    }

    fn tab_icon(&self, _cx: &App) -> Option<IconName> {
        Some(crate::provider::ICON)
    }

    fn panel_file_path(&self, cx: &App) -> Option<PathBuf> {
        Some(self.document.read(cx).path().to_path_buf())
    }

    fn tab_unsaved(&self, cx: &App) -> bool {
        self.document.read(cx).is_unsaved()
    }

    fn set_active(&mut self, active: bool, _window: &mut Window, cx: &mut App) {
        let this = self.this.clone();
        cx.defer(move |cx| {
            // The tab may be closed by then.
            let _ = this.update(cx, |this, cx| {
                this.globe
                    .update(cx, |globe, cx| globe.set_visible(active, cx));
                if active {
                    this.document.update(cx, |document, cx| document.look(cx));
                }
            });
        });
    }

    fn title(&self, _window: &Window, cx: &App) -> AnyElement {
        self.document.read(cx).name().into_any_element()
    }
}

impl Render for PlanetEditor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tab = v_flex()
            .size_full()
            .track_focus(&self.focus)
            .bg(cx.theme().background);
        let tab = Self::with_actions(tab, cx);
        let bars = match self.document.read(cx).state() {
            State::Reading => {
                let words = t!("Terrain.Tab.Loading").to_string();
                return tab.child(div().p_4().child(words));
            }
            State::Failed(why) => return tab.child(notices::failed(&self.document, why, cx)),
            State::Ready => notices::bars(&self.document, cx),
        };
        if self.starting {
            return tab.child(bars).child(self.start_page(cx));
        }
        let dock = self.dock(window, cx);
        // The dock gets a place of a known size: measured by its contents, a side
        // with a single panel can be left without any height.
        let place = div().absolute().inset_0().child(dock);
        tab.child(self.toolbar(cx))
            .child(bars)
            .child(div().relative().flex_1().min_h_0().child(place))
    }
}
