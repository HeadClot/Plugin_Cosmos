//! The globe: the engine's renderer over the scene of [`crate::scene`], and
//! what the mouse does to it.
//!
//! The renderer is a render runtime that draws while the globe is in sight and
//! something in its scene changed. It is made when the globe is first shown and
//! ends with the tab.

use std::cell::Cell;
use std::f64::consts::PI;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::time::Instant;

use cosmos_planet::{Biome, Ground, Recipe};
use cosmos_planet_component::Planet;
use cosmos_planet_design::camera::{Camera, Flight, Lens};
use cosmos_planet_design::presets::dab_radius;
use editor_task_queue::{TaskDescription, TaskDuration};
use engine_backend::scene::SharedScene;
use engine_backend::services::render_runtimes::{
    self, RuntimeDescription, RuntimeHandle, UpdateMode,
};
use glam::DVec3;
use gpui::{
    AnyElement, App, Bounds, Context, EventEmitter, InteractiveElement as _, IntoElement,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement as _, Pixels, Point,
    Render, ScrollWheelEvent, SharedString, StatefulInteractiveElement as _, Styled as _,
    Subscription, SurfaceColorConversion, Task, WgpuSurfaceHandle, Window, canvas, div, px,
    relative, wgpu_surface, white,
};
use rust_i18n::t;
use ui::{ActiveTheme as _, UiAppearance};
use ui_common::in_task::InTask as _;

use crate::presets::DraggedPreset;
use crate::scene::{self, Built, Shown, Sky, Stage};

/// How far the pointer goes, in pixels, before a click is a drag.
const SLACK: f32 = 4.0;
/// Radians a pixel of a right-drag turns.
const TURN: f64 = 0.005;
/// Pixels of a wheel's step.
const LINE: f32 = 16.0;

/// What happened on the globe.
pub enum GlobeEvent {
    /// Somebody clicked a place. `None` is the sky.
    Picked(Option<DVec3>),
    /// The pointer is over a place and holds nothing, at most once a frame.
    /// `None` is the sky, or outside the globe.
    Pointed(Option<DVec3>),
    /// A preset was dropped on a place. `dab`: only there, painted by a brush of
    /// this radius in metres.
    Dropped {
        preset: Arc<Biome>,
        up: DVec3,
        dab: Option<f64>,
    },
}

/// What the tab wants to see.
#[derive(Clone)]
struct Subject {
    ground: Arc<Ground>,
    /// The planet's own, or the colours of a view.
    recipe: Arc<Recipe>,
    coarse: bool,
}

/// A scene being shown. Dropping it ends its renderer.
struct Live {
    scene: SharedScene,
    stage: Stage,
    runtime: RuntimeHandle,
    presence: Option<Subscription>,
    surface: Option<WgpuSurfaceHandle>,
    frames: Arc<AtomicU64>,
    refresh_millihertz: Arc<AtomicU32>,
    pump: ui_helio_viewport::PublishedFramePump,
}

impl Live {
    fn new(built: Built, name: String) -> Self {
        let description = RuntimeDescription {
            label: t!("Terrain.Globe.Renderer").to_string(),
            origin: "headclot.cosmos",
            scene_label: name,
            priority: 0,
            mode: UpdateMode::WhenVisible,
        };
        Self {
            runtime: render_runtimes::global().create(description, built.engine),
            scene: built.scene,
            stage: built.stage,
            presence: None,
            surface: None,
            frames: Arc::default(),
            refresh_millihertz: Arc::default(),
            pump: ui_helio_viewport::PublishedFramePump::new(),
        }
    }

    fn create_surface(&mut self, window: &mut Window, cx: &App) {
        let surface = window.create_wgpu_surface_with_color_conversion(
            960,
            540,
            wgpu::TextureFormat::Rgba8UnormSrgb,
            SurfaceColorConversion::LinearToSrgb,
        );
        let Some(surface) = surface.filter(|surface| !surface.is_device_lost()) else {
            tracing::warn!("the globe has no surface to draw into");
            return;
        };
        let display = window.display(cx).or_else(|| cx.primary_display());
        let rate = display.and_then(|display| display.refresh_rate_millihertz());
        if let Some(rate) = rate.filter(|rate| *rate > 0) {
            self.refresh_millihertz.store(rate, Ordering::Relaxed);
        }
        self.runtime
            .set_output(Arc::new(ui_helio_viewport::SurfaceTarget::new(
                surface.clone(),
                self.frames.clone(),
                self.refresh_millihertz.clone(),
            )));
        self.surface = Some(surface);
    }

    /// Connects it to the window, the first time it is drawn there.
    fn attach(&mut self, window: &mut Window, cx: &mut Context<Globe>) {
        if self.presence.is_none() {
            let runtime = self.runtime.clone();
            self.presence = Some(ui_helio_viewport::follow_window(runtime, window, cx));
        }
        if self.surface.is_none() {
            self.create_surface(window, cx);
        }
        if self.surface.is_some() {
            self.pump.start(self.frames.clone(), window, cx);
        }
    }
}

#[derive(Default)]
enum Slot {
    #[default]
    Unmade,
    Making {
        _task: Task<()>,
    },
    Shown(Box<Live>),
    Failed(SharedString),
}

/// What a mouse button that is down does.
#[derive(Clone, Copy)]
enum Held {
    /// The left one: a click, until it moves.
    Press(Point<Pixels>),
    /// The ground follows the pointer.
    Ground(Point<Pixels>),
    /// The right one turns the view.
    View(Point<Pixels>),
}

pub struct Globe {
    /// The file's, for the list of renderers.
    name: String,
    subject: Option<Subject>,
    camera: Option<Camera>,
    flight: Option<(Flight, Instant)>,
    /// The hour of the day where the camera is. `None`: light from the camera.
    hour: Option<f64>,
    /// The place the probe is about.
    mark: Option<DVec3>,
    slot: Slot,
    visible: bool,
    /// The scene does not show the newest state yet.
    stale: bool,
    held: Option<Held>,
    /// Where the pointer went since the last frame.
    pointer: Option<Point<Pixels>>,
    bounds: Rc<Cell<Bounds<Pixels>>>,
}

impl EventEmitter<GlobeEvent> for Globe {}

/// The renderer's vertical field of view, radians.
fn fov_y() -> f64 {
    let config = engine_state::settings::global_config();
    let set = config.get(
        engine_state::settings::NS_PROJECT,
        "rendering",
        "camera_fov_y_degrees",
    );
    set.ok()
        .and_then(|value| value.as_float().ok())
        .filter(|degrees| (5.0..170.0).contains(degrees))
        .unwrap_or(45.0)
        .to_radians()
}

/// The way to the sun at `hour` over a place, in the planet's frame. At noon it
/// stands a little to the south, so that hills still have a dark side.
fn sun_at(up: DVec3, hour: f64) -> DVec3 {
    let east = DVec3::Y.cross(up).try_normalize().unwrap_or(DVec3::X);
    let south = east.cross(up);
    let (sin, cos) = ((hour - 6.0) / 12.0 * PI).sin_cos();
    (east * cos + up * sin + south * 0.35).normalize_or(up)
}

impl Globe {
    pub fn new(name: String) -> Self {
        Self {
            name,
            subject: None,
            camera: None,
            flight: None,
            hour: None,
            mark: None,
            slot: Slot::Unmade,
            visible: false,
            stale: false,
            held: None,
            pointer: None,
            bounds: Rc::default(),
        }
    }

    fn lens(&self) -> Lens {
        let size = self.bounds.get().size;
        let [width, height] = [size.width, size.height].map(|side| f64::from(side).max(1.0));
        Lens {
            fov_y: fov_y(),
            aspect: width / height,
        }
    }

    /// A place in the window as a part of the picture.
    fn part(&self, at: Point<Pixels>) -> [f64; 2] {
        let bounds = self.bounds.get();
        let from = at - bounds.origin;
        [
            f64::from(from.x) / f64::from(bounds.size.width).max(1.0),
            f64::from(from.y) / f64::from(bounds.size.height).max(1.0),
        ]
    }

    /// Shows a planet, in its own colours or in those of a view.
    /// `coarse` while it is dragged: fewer tiles, which are there sooner.
    pub fn show(
        &mut self,
        ground: Arc<Ground>,
        recipe: Arc<Recipe>,
        coarse: bool,
        cx: &mut Context<Self>,
    ) {
        let lens = self.lens();
        self.camera
            .get_or_insert_with(|| Camera::whole(&ground, lens));
        self.subject = Some(Subject {
            ground,
            recipe,
            coarse,
        });
        self.changed(cx);
    }

    pub fn set_hour(&mut self, hour: Option<f64>, cx: &mut Context<Self>) {
        if self.hour != hour {
            self.hour = hour;
            self.changed(cx);
        }
    }

    pub fn set_mark(&mut self, mark: Option<DVec3>, cx: &mut Context<Self>) {
        self.mark = mark;
        cx.notify();
    }

    /// Whether the tab is in front.
    pub fn set_visible(&mut self, visible: bool, cx: &mut Context<Self>) {
        if self.visible != visible {
            self.visible = visible;
            self.held = None;
            if let Slot::Shown(live) = &self.slot {
                live.runtime.set_visible(visible);
            }
            self.changed(cx);
        }
    }

    fn changed(&mut self, cx: &mut Context<Self>) {
        self.stale = true;
        self.make(cx);
        cx.notify();
    }

    fn fly(&mut self, to: Camera, cx: &mut Context<Self>) {
        let (Some(subject), Some(from)) = (&self.subject, self.camera) else {
            return;
        };
        if UiAppearance::get(cx).reduced_motion {
            self.camera = Some(to);
            self.flight = None;
        } else {
            let flight = Flight::new(&subject.ground, from, to);
            self.flight = Some((flight, Instant::now()));
        }
        self.changed(cx);
    }

    /// Flies until the whole planet is in sight.
    pub fn show_whole(&mut self, cx: &mut Context<Self>) {
        if let Some(subject) = &self.subject {
            let whole = Camera::whole(&subject.ground, self.lens());
            // It keeps the side of the planet that is in sight.
            let to = self.camera.map_or(whole, |camera| {
                Camera::seen_from(camera.above(), whole.height())
            });
            self.fly(to, cx);
        }
    }

    /// Lands at eye height: at `up`, or below the camera.
    pub fn land(&mut self, up: Option<DVec3>, cx: &mut Context<Self>) {
        if let Some(camera) = self.camera {
            self.fly(Camera::landed(up.unwrap_or(camera.above())), cx);
        }
    }

    /// Flies over a place, at a height from which its surroundings are in
    /// sight.
    pub fn go_to(&mut self, up: DVec3, cx: &mut Context<Self>) {
        if let (Some(subject), Some(camera)) = (&self.subject, self.camera) {
            let height = camera.height().min(subject.ground.radius() * 0.6);
            self.fly(Camera::seen_from(up, height), cx);
        }
    }

    fn make(&mut self, cx: &mut Context<Self>) {
        if !self.visible || !matches!(self.slot, Slot::Unmade) {
            return;
        }
        let Some(shown) = self.shown() else {
            return;
        };
        let about = TaskDescription::new(
            t!("Terrain.Task.Globe").to_string(),
            "terrain.editor",
            TaskDuration::Short,
        );
        let task = cx.in_task(
            about,
            move |_| scene::build(shown),
            |this, built, cx| {
                this.slot = match built {
                    Ok(built) => {
                        let live = Live::new(built, this.name.clone());
                        live.runtime.set_visible(this.visible);
                        Slot::Shown(Box::new(live))
                    }
                    Err(why) => {
                        tracing::warn!("the globe could not be made: {why}");
                        Slot::Failed(t!("Terrain.Globe.Failed", why = why).to_string().into())
                    }
                };
                this.changed(cx);
            },
        );
        self.slot = Slot::Making { _task: task };
    }

    /// The planet, its sky and the sun as the camera sees them now.
    fn shown(&self) -> Option<Shown> {
        let (subject, camera) = (self.subject.as_ref()?, self.camera?);
        let pose = camera.pose(&subject.ground);
        let planet = Planet {
            id: 0,
            centre: pose.centre,
            rotation: pose.rotation,
            ground: subject.ground.clone(),
            recipe: subject.recipe.clone(),
            coarse: subject.coarse,
        };
        let sun = match self.hour {
            Some(hour) => pose.rotation * sun_at(camera.above(), hour),
            // Over the shoulder.
            None => DVec3::new(-0.3, 0.5, 1.0).normalize(),
        };
        Some(Shown {
            // The colours of a view have no air, which would tint them.
            sky: Sky::of(&planet),
            planet,
            sun,
        })
    }

    /// Moves a flight on, and hands the scene what changed.
    fn hand_over(&mut self, window: &mut Window) {
        if let Some((flight, since)) = &self.flight {
            let (camera, is_there) = flight.at(since.elapsed().as_secs_f64());
            self.camera = Some(camera);
            self.stale = true;
            if is_there {
                self.flight = None;
            } else {
                window.request_animation_frame();
            }
        }
        if !self.stale {
            return;
        }
        let shown = self.shown();
        let (Slot::Shown(live), Some(shown)) = (&mut self.slot, shown) else {
            return;
        };
        if let Some(mut scene) = live.scene.try_write() {
            live.stage.show(&mut scene.world, shown);
            self.stale = false;
        } else {
            // The renderer is reading it: with the next frame.
            window.request_animation_frame();
        }
    }

    fn pick(&self, at: Point<Pixels>) -> Option<DVec3> {
        let (subject, camera) = (self.subject.as_ref()?, self.camera?);
        camera.pick(&subject.ground, self.part(at), self.lens())
    }

    /// A preset was dropped where the pointer is. With Alt it is a dab, whose size
    /// goes with the height it is seen from.
    fn dropped(&self, preset: &DraggedPreset, window: &Window, cx: &mut Context<Self>) {
        let place = self.pick(window.mouse_position());
        let (Some(up), Some(subject), Some(camera)) = (place, &self.subject, self.camera) else {
            return;
        };
        let radius = dab_radius(camera.height(), subject.ground.radius());
        cx.emit(GlobeEvent::Dropped {
            preset: preset.0.clone(),
            up,
            dab: window.modifiers().alt.then_some(radius),
        });
    }

    /// Changes the camera by hand, which ends a flight.
    fn steer(&mut self, cx: &mut Context<Self>, with: impl FnOnce(&mut Camera, &Ground, Lens)) {
        let lens = self.lens();
        if let (Some(subject), Some(camera)) = (&self.subject, &mut self.camera) {
            with(camera, &subject.ground, lens);
            self.flight = None;
            self.changed(cx);
        }
    }

    fn moved(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let Some(held) = self.held else {
            return;
        };
        let to = event.position;
        match (held, event.pressed_button) {
            (Held::Press(from), Some(MouseButton::Left)) => {
                let by = to - from;
                if f32::from(by.x).hypot(f32::from(by.y)) > SLACK {
                    self.drag(from, to, cx);
                }
            }
            (Held::Ground(from), Some(MouseButton::Left)) => self.drag(from, to, cx),
            (Held::View(from), Some(MouseButton::Right)) => {
                self.held = Some(Held::View(to));
                let by = [to.x - from.x, to.y - from.y].map(|by| f64::from(by) * TURN);
                self.steer(cx, |camera, ground, _| camera.turn(ground, by));
            }
            // The button came up outside.
            _ => self.held = None,
        }
    }

    /// Tells which place is under the pointer, with the next frame.
    fn point(&mut self, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        if self.held.is_none() && self.pointer.replace(at).is_none() {
            cx.on_next_frame(window, |this, _, cx| {
                if let Some(at) = this.pointer.take() {
                    cx.emit(GlobeEvent::Pointed(this.pick(at)));
                }
            });
        }
    }

    fn drag(&mut self, from: Point<Pixels>, to: Point<Pixels>, cx: &mut Context<Self>) {
        self.held = Some(Held::Ground(to));
        let [from, to] = [from, to].map(|at| self.part(at));
        self.steer(cx, |camera, ground, lens| {
            camera.drag(ground, from, to, lens);
        });
    }

    fn released(&mut self, event: &MouseUpEvent, cx: &mut Context<Self>) {
        if let Some(Held::Press(at)) = self.held.take() {
            let place = self.pick(at);
            if event.click_count >= 2 && place.is_some() {
                self.land(place, cx);
            } else {
                cx.emit(GlobeEvent::Picked(place));
            }
        }
    }

    fn wheel(&mut self, event: &ScrollWheelEvent, cx: &mut Context<Self>) {
        let steps = f64::from(event.delta.pixel_delta(px(LINE)).y / px(LINE));
        let at = self.part(event.position);
        self.steer(cx, |camera, ground, lens| {
            camera.zoom(ground, steps.clamp(-10.0, 10.0), at, lens);
        });
    }

    /// A ring round the place the probe is about.
    fn ring(&self) -> Option<AnyElement> {
        const SIZE: f32 = 14.0;
        let (subject, camera) = (self.subject.as_ref()?, self.camera?);
        let [x, y] = camera.project(&subject.ground, self.mark?, self.lens())?;
        let ring = div()
            .absolute()
            .left(relative(x as f32))
            .top(relative(y as f32))
            .ml(px(-SIZE / 2.0))
            .mt(px(-SIZE / 2.0))
            .size(px(SIZE))
            .rounded_full()
            .border_2()
            .border_color(white())
            .shadow_md();
        Some(ring.into_any_element())
    }

    fn picture(&self, cx: &App) -> AnyElement {
        let words = match &self.slot {
            Slot::Shown(live) => {
                let surface = live.surface.clone();
                return div()
                    .size_full()
                    .children(surface.map(|surface| wgpu_surface(surface).size_full()))
                    .into_any_element();
            }
            Slot::Failed(why) => why.clone(),
            Slot::Unmade | Slot::Making { .. } => t!("Terrain.Globe.Opening").to_string().into(),
        };
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .p_4()
            .text_sm()
            .text_color(cx.theme().muted_foreground)
            .child(words)
            .into_any_element()
    }
}

impl Render for Globe {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Slot::Shown(live) = &mut self.slot {
            live.attach(window, cx);
        }
        self.hand_over(window);
        let (cell, id) = (self.bounds.clone(), cx.entity_id());
        div()
            .id("terrain-globe")
            .relative()
            .size_full()
            .overflow_hidden()
            .cursor_grab()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, _, _| {
                    this.held = Some(Held::Press(event.position));
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, event: &MouseDownEvent, _, _| {
                    this.held = Some(Held::View(event.position));
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, event, _, cx| this.released(event, cx)),
            )
            .on_mouse_up(
                MouseButton::Right,
                cx.listener(|this, _, _, _| this.held = None),
            )
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, window, cx| {
                this.moved(event, cx);
                this.point(event.position, window, cx);
            }))
            .on_hover(cx.listener(|this, inside: &bool, _, cx| {
                if !inside {
                    this.pointer = None;
                    cx.emit(GlobeEvent::Pointed(None));
                }
            }))
            .on_drop(cx.listener(|this, preset: &DraggedPreset, window, cx| {
                this.dropped(preset, window, cx);
            }))
            .on_scroll_wheel(cx.listener(|this, event, _, cx| {
                this.wheel(event, cx);
                cx.stop_propagation();
            }))
            .child(self.picture(cx))
            .children(self.ring())
            .child(
                canvas(
                    move |bounds, window, _| {
                        // What is in sight depends on the shape of the picture.
                        if cell.replace(bounds) != bounds {
                            window.on_next_frame(move |_, cx| cx.notify(id));
                        }
                    },
                    |_, (), _, _| {},
                )
                .absolute()
                .inset_0(),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sun_rises_in_the_east_and_is_high_at_noon() {
        // At the equator, where longitude 0 is.
        let up = DVec3::NEG_Z;
        let east = DVec3::Y.cross(up);
        let [morning, noon, evening] = [6.0, 12.0, 18.0].map(|hour| sun_at(up, hour));
        assert!(morning.dot(east) > 0.9 && evening.dot(east) < -0.9);
        assert!(noon.dot(up) > 0.9 && noon.y < 0.0);
        assert!(sun_at(DVec3::Y, 12.0).is_finite());
    }
}
