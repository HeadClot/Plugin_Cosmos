//! The whole planet on one flat picture. It is worked out by the CPU from the
//! same ground as the globe, so it is there while the globe is still starting.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use glam::DVec3;
use gpui::{
    AnyElement, App, Bounds, Context, ImageSource, InteractiveElement as _, IntoElement,
    MouseButton, MouseDownEvent, MouseMoveEvent, ObjectFit, ParentElement as _, Pixels, Point,
    RenderImage, StatefulInteractiveElement as _, Styled as _, StyledImage as _, Window, canvas,
    div, img, px, relative, white,
};
use rust_i18n::t;
use ui::ActiveTheme as _;

use crate::panel::PlanetEditor;
use crate::presets::DraggedPreset;

/// How far a dab made on the map reaches, as a part of the planet's radius. The
/// map always shows all of it.
const DAB: f64 = 0.05;

/// A picture for the window, from red, green, blue and alpha.
pub fn image(rgba: Vec<u8>, [width, height]: [usize; 2]) -> Option<Arc<RenderImage>> {
    let pixels = image::RgbaImage::from_raw(width as u32, height as u32, rgba)?;
    Some(Arc::new(RenderImage::new([image::Frame::new(pixels)])))
}

/// Where the map's 2:1 picture is in a place of another shape.
fn fitted(place: Bounds<Pixels>) -> Bounds<Pixels> {
    let width = place.size.width.min(place.size.height * 2.0);
    let size = gpui::size(width, width / 2.0);
    let left = (place.size - size).map(|room| room / 2.0);
    Bounds {
        origin: place.origin + gpui::point(left.width, left.height),
        size,
    }
}

impl PlanetEditor {
    pub fn map_part(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(picture) = self.map_picture.clone() else {
            return div()
                .p_3()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(t!("Terrain.Map.Opening").to_string())
                .into_any_element();
        };
        let place = self.map_place.clone();
        let tab = cx.entity_id();
        // The ring is put where the map was drawn last.
        let follow = move |bounds, window: &mut Window, _: &mut App| {
            if place.replace(bounds) != bounds {
                window.on_next_frame(move |_, cx| cx.notify(tab));
            }
        };
        div()
            .id("planet-flat-map")
            .on_drop(cx.listener(|this, preset: &DraggedPreset, window, cx| {
                let radius = this.ground().map(|ground| ground.radius() * DAB);
                let dab = radius.filter(|_| window.modifiers().alt);
                if let Some(up) = this.map_at(window.mouse_position()) {
                    this.drop_preset(&preset.0, up, dab, window, cx);
                }
            }))
            .relative()
            .size_full()
            .overflow_hidden()
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                this.point_at(this.map_at(event.position), cx);
            }))
            .on_hover(cx.listener(|this, inside: &bool, _, cx| {
                if !inside {
                    this.point_at(None, cx);
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, _, cx| {
                    let Some(up) = this.map_at(event.position) else {
                        return;
                    };
                    if event.click_count >= 2 {
                        this.globe.update(cx, |globe, cx| globe.go_to(up, cx));
                    } else {
                        this.ask(Some(up), cx);
                    }
                }),
            )
            .child(
                // Out of the layout, where a picture asks for its own shape.
                img(ImageSource::Render(picture))
                    .absolute()
                    .inset_0()
                    .size_full()
                    .object_fit(ObjectFit::Contain),
            )
            .child(self.map_ring())
            .child(canvas(follow, |_, (), _, _| {}).absolute().inset_0())
            .into_any_element()
    }

    /// The place on the planet that the flat map shows at a place in the window.
    pub(crate) fn map_at(&self, at: Point<Pixels>) -> Option<DVec3> {
        let map = fitted(self.map_place.get());
        if !map.contains(&at) {
            return None;
        }
        let from = at - map.origin;
        let at = [from.x / map.size.width, from.y / map.size.height];
        Some(cosmos_planet_design::map::at(at.map(f64::from)))
    }

    /// A ring round the place the probe is about.
    fn map_ring(&self) -> impl IntoElement {
        const SIZE: f32 = 12.0;
        let place: Rc<Cell<Bounds<Pixels>>> = self.map_place.clone();
        let whole = place.get();
        let map = fitted(whole);
        let ring = self.probe.as_ref().map(|probe| {
            let [x, y] = cosmos_planet_design::map::place(probe.up);
            div()
                .absolute()
                .left(relative(x as f32))
                .top(relative(y as f32))
                .ml(px(-SIZE / 2.0))
                .mt(px(-SIZE / 2.0))
                .size(px(SIZE))
                .rounded_full()
                .border_2()
                .border_color(white())
        });
        div()
            .absolute()
            .left(map.origin.x - whole.origin.x)
            .top(map.origin.y - whole.origin.y)
            .w(map.size.width)
            .h(map.size.height)
            .children(ring)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_map_is_in_the_middle_of_its_place() {
        let place = |width: f32, height: f32| Bounds {
            origin: gpui::point(px(10.0), px(20.0)),
            size: gpui::size(px(width), px(height)),
        };
        let wide = fitted(place(500.0, 200.0));
        assert_eq!(wide.origin, gpui::point(px(60.0), px(20.0)));
        assert_eq!(wide.size, gpui::size(px(400.0), px(200.0)));
        let high = fitted(place(200.0, 200.0));
        assert_eq!(high.origin, gpui::point(px(10.0), px(70.0)));
    }

    #[test]
    fn a_picture_needs_all_its_pixels() {
        assert!(image(vec![0; 32], [4, 2]).is_some());
        assert!(image(vec![0; 31], [4, 2]).is_none());
    }
}
