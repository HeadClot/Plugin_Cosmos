//! What is unusual about the open file, and what to do about it.

use cosmos_planet::{FileNote, Recipe};
use cosmos_planet_design::edits;
use gpui::{
    AnyElement, App, ClickEvent, Context, Entity, IntoElement, ParentElement as _, Styled as _,
    Window, div,
};
use rust_i18n::t;
use ui::button::Button;
use ui::{ActiveTheme as _, Icon, IconName, Sizable as _, h_flex, v_flex};

use crate::document::Document;

type Does = fn(&mut Document, &mut Context<Document>);

/// The bars to show above the planet. Without any they take no room.
pub(crate) fn bars(document: &Entity<Document>, cx: &App) -> impl IntoElement + use<> {
    let shown = document.read(cx);
    let outside = shown.is_outside().then(|| {
        let answers = [
            answer(
                document,
                "planet-keep-mine",
                t!("Terrain.File.KeepMine").to_string(),
                Document::keep_mine,
            )
            .tooltip(t!("Terrain.File.KeepMineTip").to_string()),
            answer(
                document,
                "planet-load-theirs",
                t!("Terrain.File.LoadTheirs").to_string(),
                Document::load_theirs,
            )
            .tooltip(t!("Terrain.File.LoadTheirsTip").to_string()),
        ];
        bar(t!("Terrain.File.Outside").to_string(), cx).children(answers)
    });
    let notes = lines(shown.notes(), shown.recipe())
        .into_iter()
        .map(|line| bar(line, cx));
    v_flex().flex_none().children(outside).children(notes)
}

/// The whole tab, for a file that could not be read.
pub(crate) fn failed(document: &Entity<Document>, why: &str, cx: &App) -> AnyElement {
    let again = answer(
        document,
        "planet-read-again",
        t!("Terrain.File.Again").to_string(),
        Document::read,
    );
    v_flex()
        .p_4()
        .gap_2()
        .items_start()
        .child(div().text_lg().child(t!("Terrain.File.Broken").to_string()))
        .child(
            div()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(why.to_owned()),
        )
        .child(again)
        .into_any_element()
}

fn answer(document: &Entity<Document>, id: &'static str, label: String, does: Does) -> Button {
    let document = document.clone();
    Button::new(id).label(label).small().outline().on_click(
        move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
            document.update(cx, |document, cx| does(document, cx));
        },
    )
}

/// Only the sign has a colour: text in the warning colour is hard to read on a
/// dark theme.
fn bar(text: String, cx: &App) -> gpui::Div {
    let sign = Icon::new(IconName::TriangleAlert).xsmall();
    h_flex()
        .px_3()
        .py_1()
        .gap_2()
        .border_b_1()
        .border_color(cx.theme().border)
        .text_xs()
        .text_color(cx.theme().foreground)
        .child(sign.flex_none().text_color(cx.theme().warning))
        .child(div().flex_1().min_w_0().child(text))
}

/// What the notes about a file say. Strokes have no names, so they are counted.
fn lines(notes: &[FileNote], recipe: &Recipe) -> Vec<String> {
    let mut strokes = 0;
    let mut lines = Vec::new();
    for note in notes {
        lines.push(match note {
            FileNote::NewerFormat(_) => t!("Terrain.File.Newer").to_string(),
            FileNote::UnknownGenerator(_) => t!("Terrain.File.Generator").to_string(),
            // Unless that was put right since.
            FileNote::BadSlot { biome } if edits::known(recipe).any(|(id, _)| id == biome) => {
                continue;
            }
            FileNote::BadSlot { biome } => {
                let named = recipe.biomes.get(biome).map(|biome| biome.name.as_str());
                let name = named.filter(|name| !name.is_empty()).unwrap_or(biome);
                t!("Terrain.File.BadSlot", name = name).to_string()
            }
            FileNote::MissingBiome { .. } => {
                strokes += 1;
                continue;
            }
        });
    }
    if strokes > 0 {
        lines.push(t!("Terrain.File.MissingBiome", count = strokes).to_string());
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_name_the_biome_and_count_the_strokes() {
        let missing = |stroke: &str| FileNote::MissingBiome {
            stroke: stroke.to_owned(),
        };
        let bad = FileNote::BadSlot {
            biome: "bare".to_owned(),
        };
        let mut recipe = Recipe::bare();
        let notes = [missing("a"), bad, missing("b")];
        assert_eq!(lines(&notes, &recipe).len(), 1, "it has a slot by now");
        recipe.biomes.get_mut("bare").expect("bare").slot = 99;
        let lines = lines(&notes, &recipe);
        assert_eq!(lines.len(), 2);
        assert!(lines[0].contains("Bare ground"), "{}", lines[0]);
        assert!(lines[1].contains('2'), "{}", lines[1]);
    }
}
