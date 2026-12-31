//! The page a new file opens on: pictures of the planets to begin from.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use cosmos_planet_design::picture;
use cosmos_planet_design::starts::{self, Start};
use editor_task_queue::{TaskDescription, TaskDuration};
use gpui::{
    AnyElement, Context, ElementId, ImageSource, InteractiveElement as _, IntoElement,
    ParentElement as _, RenderImage, SharedString, StatefulInteractiveElement as _, Styled as _,
    Task, div, img, px,
};
use rust_i18n::t;
use ui::button::{Button, ButtonVariants as _};
use ui::{ActiveTheme as _, Disableable as _, h_flex, v_flex};
use ui_common::in_task::InTask as _;

use crate::flat_map::image;
use crate::panel::PlanetEditor;

/// Dots across a picture. It is shown at half that, for sharp screens.
const FINE: usize = 184;

/// The pictures on the cards.
#[derive(Default)]
pub struct Cards {
    pictures: BTreeMap<&'static str, Arc<RenderImage>>,
    drawing: Option<Task<()>>,
}

impl Cards {
    /// Whether nobody asked for them yet.
    pub fn is_empty(&self) -> bool {
        self.pictures.is_empty() && self.drawing.is_none()
    }

    /// Takes the pictures out.
    pub fn take(&mut self) -> impl Iterator<Item = Arc<RenderImage>> + use<> {
        std::mem::take(&mut self.pictures).into_values()
    }

    /// Draws them, for a tab that shows them.
    pub fn draw(&mut self, cx: &mut Context<PlanetEditor>) {
        let about = TaskDescription::new(
            t!("Terrain.Task.Starts").to_string(),
            "terrain.editor",
            TaskDuration::Short,
        );
        self.drawing = Some(cx.in_task(
            about,
            |_| {
                let real = Start::ALL.into_iter().filter(|s| *s != Start::Surprise);
                let draw = |start: Start| {
                    let rgba = picture::globe(&start.recipe(0), FINE);
                    Some((start.id(), image(rgba, [FINE; 2])?))
                };
                real.filter_map(draw).collect()
            },
            |this, pictures, cx| {
                this.cards.pictures = pictures;
                this.cards.drawing = None;
                cx.notify();
            },
        ));
    }
}

pub fn name(start: Start) -> SharedString {
    let name = match start {
        Start::Temperate => t!("Terrain.Start.Temperate"),
        Start::Desert => t!("Terrain.Start.Desert"),
        Start::Ice => t!("Terrain.Start.Ice"),
        Start::Ocean => t!("Terrain.Start.Ocean"),
        Start::Volcanic => t!("Terrain.Start.Volcanic"),
        Start::BarrenMoon => t!("Terrain.Start.BarrenMoon"),
        Start::Surprise => t!("Terrain.Start.Surprise"),
        Start::Empty => t!("Terrain.Start.Empty"),
    };
    name.to_string().into()
}

/// Another surprise with each click.
pub(crate) fn surprise() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    // Short enough to read out. A clock before 1970 is a surprise too.
    since.map_or(1, |since| since.as_millis() as u64 % 1_000_000)
}

impl PlanetEditor {
    pub fn start_page(&self, cx: &mut Context<Self>) -> AnyElement {
        let is_new = self.recipe().is_none_or(|recipe| starts::is_new(recipe));
        let globe = if is_new {
            v_flex()
                .size_full()
                .items_center()
                .justify_center()
                .gap_2()
                .child(div().text_xl().child(t!("Terrain.Start.Title").to_string()))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(t!("Terrain.Start.Hint").to_string()),
                )
                .into_any_element()
        } else {
            self.globe.clone().into_any_element()
        };
        let cards = Start::ALL.map(|start| self.card(start, cx));
        v_flex()
            .size_full()
            .child(div().flex_1().min_h_0().child(globe))
            .child(
                h_flex()
                    .flex_none()
                    .flex_wrap()
                    .justify_center()
                    .gap_2()
                    .p_3()
                    .border_t_1()
                    .border_color(cx.theme().border)
                    .children(cards),
            )
            .child(
                h_flex()
                    .flex_none()
                    .justify_center()
                    .gap_2()
                    .pb_3()
                    .children(self.undo_buttons(cx))
                    .child(
                        Button::new("planet-keep")
                            .primary()
                            .label(t!("Terrain.Start.Keep").to_string())
                            .tooltip(t!("Terrain.Start.KeepTip").to_string())
                            .disabled(is_new)
                            .on_click(cx.listener(|this, _, _, cx| this.keep_start(cx))),
                    ),
            )
            .into_any_element()
    }

    fn card(&self, start: Start, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let picture = self.cards.pictures.get(start.id()).cloned();
        let theme = cx.theme();
        let (hover, faint) = (theme.list_hover, theme.muted_foreground);
        let ball = div()
            .size(px(FINE as f32 / 2.0))
            .flex()
            .items_center()
            .justify_center()
            .children(picture.map(|picture| img(ImageSource::Render(picture)).size_full()))
            .children((start == Start::Surprise).then(|| {
                let mark = div().text_size(px(44.0)).text_color(faint);
                mark.child("?")
            }));
        v_flex()
            .id(ElementId::Name(
                format!("planet-start-{}", start.id()).into(),
            ))
            .items_center()
            .gap_1()
            .p_2()
            .rounded_md()
            .cursor_pointer()
            .hover(move |style| style.bg(hover))
            .child(ball)
            .child(div().text_sm().child(name(start)))
            .on_click(cx.listener(move |this, _, _, cx| this.begin(start, cx)))
    }

    /// Makes the planet one of the starting ones: one step to undo.
    fn begin(&mut self, start: Start, cx: &mut Context<Self>) {
        self.document.update(cx, |document, cx| {
            let mut recipe = starts::begin(document.recipe(), start, surprise());
            if document.recipe().id.is_empty() {
                recipe.id = uuid::Uuid::new_v4().simple().to_string();
            }
            let what = t!("Terrain.Undo.Start", name = name(start)).to_string();
            document.change(what, recipe, None, cx);
        });
    }
}
