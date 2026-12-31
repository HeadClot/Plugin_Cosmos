//! The row of buttons above the panels.

use cosmos_planet_design::look::View;
use gpui::{
    Action, App, Context, Corner, Div, IntoElement, ParentElement as _, SharedString, Styled as _,
    div, px,
};
use plugin_editor_api::{Redo, Undo};
use rust_i18n::t;
use ui::button::{Button, ButtonVariants as _};
use ui::menu::PopupMenuItem;
use ui::slider::Slider;
use ui::{ActiveTheme as _, Disableable as _, IconName, Selectable as _, Sizable as _, h_flex};

use crate::actions::{
    CONTEXT, Land, NextView, Randomise, ResetLayout, Save, ToggleSun, WholePlanet,
};
use crate::panel::PlanetEditor;

/// A button that does what a command does, with its keys in the tooltip.
fn button(id: &'static str, tip: String, action: &dyn Action) -> Button {
    let button = Button::new(id).small().ghost();
    button.tooltip_with_action(tip, action, Some(CONTEXT))
}

fn gap(cx: &App) -> Div {
    div().w_px().h_4().mx_1().bg(cx.theme().border)
}

pub fn view_name(view: View) -> SharedString {
    let name = match view {
        View::Natural => t!("Terrain.View.Natural"),
        View::Biomes => t!("Terrain.View.Biomes"),
        View::Temperature => t!("Terrain.View.Temperature"),
        View::Moisture => t!("Terrain.View.Moisture"),
        View::Height => t!("Terrain.View.Height"),
        View::Painted => t!("Terrain.View.Painted"),
    };
    name.to_string().into()
}

impl PlanetEditor {
    pub fn toolbar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        h_flex()
            .flex_none()
            .px_2()
            .py_1()
            .gap_1()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(self.save_button(cx))
            .child(gap(cx))
            .children(self.undo_buttons(cx))
            .child(gap(cx))
            .child(
                button(
                    "planet-whole",
                    t!("Terrain.Tool.WholeTip").to_string(),
                    &WholePlanet,
                )
                .icon(IconName::Globe)
                .label(t!("Terrain.Tool.Whole").to_string())
                .on_click(cx.listener(|this, _, _, cx| {
                    this.globe.update(cx, |globe, cx| globe.show_whole(cx));
                })),
            )
            .child(
                button("planet-land", t!("Terrain.Tool.LandTip").to_string(), &Land)
                    .label(t!("Terrain.Tool.Land").to_string())
                    .on_click(cx.listener(|this, _, _, cx| this.land(cx))),
            )
            .child(gap(cx))
            .child(self.view_menu(cx))
            .child(gap(cx))
            .child(self.sun(cx))
            .child(div().flex_1())
            .child(
                button(
                    "planet-layout",
                    t!("Terrain.Tool.LayoutTip").to_string(),
                    &ResetLayout,
                )
                .label(t!("Terrain.Tool.Layout").to_string())
                .on_click(cx.listener(|this, _, window, cx| this.reset_layout(window, cx))),
            )
            .children((!self.is_preset(cx)).then(|| self.randomise_button(cx)))
    }

    fn randomise_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        h_flex().gap_1().child(gap(cx)).child(
            button(
                "planet-randomise",
                t!("Terrain.Tool.RandomiseTip").to_string(),
                &Randomise,
            )
            .icon(IconName::DiceFive)
            .label(t!("Terrain.Tool.Randomise").to_string())
            .selected(self.randomise_is_open())
            .on_click(cx.listener(|this, _, _, cx| this.toggle_randomise(cx))),
        )
    }

    /// Stands out while there is something to save.
    pub fn save_button(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let save = button("planet-save", t!("Terrain.Tool.SaveTip").to_string(), &Save)
            .icon(IconName::FloppyDisk)
            .label(t!("Terrain.Tool.Save").to_string())
            .on_click(cx.listener(|this, _, window, cx| this.save(window, cx)));
        if self.document.read(cx).is_unsaved() {
            save.primary()
        } else {
            save
        }
    }

    pub fn undo_buttons(&self, cx: &mut Context<Self>) -> [Button; 2] {
        let document = self.document.read(cx);
        let (undo, redo) = (document.can_undo(), document.can_redo());
        [
            button("planet-undo", t!("Terrain.Tool.Undo").to_string(), &Undo)
                .icon(IconName::Undo)
                .disabled(!undo)
                .on_click(cx.listener(|this, _, _, cx| this.undo(cx))),
            button("planet-redo", t!("Terrain.Tool.Redo").to_string(), &Redo)
                .icon(IconName::Redo)
                .disabled(!redo)
                .on_click(cx.listener(|this, _, _, cx| this.redo(cx))),
        ]
    }

    fn view_menu(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let (now, editor) = (self.view, cx.weak_entity());
        let label = t!("Terrain.Tool.View", view = view_name(now)).to_string();
        button(
            "planet-view",
            t!("Terrain.Tool.ViewTip").to_string(),
            &NextView,
        )
        .label(label)
        .dropdown_caret(true)
        .dropdown_menu_with_anchor(Corner::TopLeft, move |menu, _, _| {
            View::ALL.into_iter().fold(menu, |menu, view| {
                let editor = editor.clone();
                let item = PopupMenuItem::new(view_name(view)).checked(view == now);
                menu.item(item.on_click(move |_, _, cx| {
                    // The tab may be closed by now.
                    let _ = editor.update(cx, |this, cx| this.set_view(view, cx));
                }))
            })
        })
    }

    /// The sun: on or off, and the time of the day.
    fn sun(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let hour = self.hour.read(cx).value().end();
        let minutes = (hour * 60.0).round() as u32 % (24 * 60);
        let time = format!("{:02}:{:02}", minutes / 60, minutes % 60);
        h_flex()
            .gap_2()
            .child(
                button(
                    "planet-sun",
                    t!("Terrain.Tool.SunTip").to_string(),
                    &ToggleSun,
                )
                .icon(IconName::Sun)
                .label(t!("Terrain.Tool.Sun").to_string())
                .selected(self.sunlit)
                .on_click(cx.listener(|this, _, _, cx| this.toggle_sun(cx))),
            )
            .child(
                div().w(px(110.0)).child(
                    Slider::new(&self.hour)
                        .horizontal()
                        .disabled(!self.sunlit || self.view != View::Natural),
                ),
            )
            .child(
                div()
                    .w(px(36.0))
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(time),
            )
    }
}
