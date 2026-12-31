//! What is written on top of the globe: how to use it, what the colours of the
//! view mean, and why a place is what it is.

use cosmos_planet::{Paint, Recipe};
use cosmos_planet_design::look::{self, Legend, View, paint_color};
use cosmos_planet_design::probe::{Probe, Reason};
use gpui::{
    AnyElement, App, Context, Div, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, Styled as _, Window, div, px,
};
use rust_i18n::t;
use ui::{ActiveTheme as _, h_flex, v_flex};

use crate::biomes::color;
use crate::panel::PlanetEditor;
use crate::toolbar::view_name;

pub(crate) fn card(cx: &App) -> Div {
    let theme = cx.theme();
    v_flex()
        .absolute()
        // The mouse on it does nothing to the globe.
        .occlude()
        .p_2()
        .gap_1()
        .rounded_md()
        .border_1()
        .border_color(theme.border)
        .bg(theme.popover.opacity(0.92))
        .text_color(theme.popover_foreground)
        .text_xs()
}

fn biome_name(recipe: &Recipe, slot: u8) -> String {
    let mut biomes = recipe.biomes.values();
    biomes
        .find(|biome| biome.slot == slot)
        .map(|biome| biome.name.clone())
        .unwrap_or_default()
}

/// What the probe found, as the name of the biome and sentences.
fn told(probe: &Probe, recipe: &Recipe) -> (String, Vec<String>) {
    let name = probe.biome.map_or_else(
        || t!("Terrain.Probe.Nothing").to_string(),
        |slot| biome_name(recipe, slot),
    );
    let reason = match (probe.biome, probe.reason) {
        (None, _) => t!("Terrain.Probe.NoBiome"),
        (_, Reason::Climate) => t!("Terrain.Probe.Climate"),
        (_, Reason::Special) => t!("Terrain.Probe.Special"),
        (_, Reason::Painted) => t!("Terrain.Probe.Painted"),
    };
    let height = metres(probe.altitude_m);
    let height = if probe.altitude_m < 0.0 {
        t!("Terrain.Probe.Below", height = height)
    } else {
        t!("Terrain.Probe.Above", height = height)
    };
    let degrees = format!("{:.0}", probe.latitude_deg.abs());
    let latitude = if degrees == "0" {
        t!("Terrain.Probe.Equator")
    } else if probe.latitude_deg > 0.0 {
        t!("Terrain.Probe.North", degrees = degrees)
    } else {
        t!("Terrain.Probe.South", degrees = degrees)
    };
    let mut lines = vec![
        reason.to_string(),
        t!(
            "Terrain.Probe.Place",
            // Zero has no sign.
            temperature = format!("{:.0}", probe.temperature_c.round() + 0.0),
            moisture = format!("{:.0}", probe.moisture),
            height = height,
            latitude = latitude
        )
        .to_string(),
    ];
    // The biome's own hills and the finer ground come on top of the height that
    // its rules go by.
    if (probe.ground_m - probe.altitude_m).abs() > 50.0 {
        lines.push(t!("Terrain.Probe.Ground", height = metres(probe.ground_m)).to_string());
    }
    if let Some(next) = probe.next {
        lines.push(t!("Terrain.Probe.Next", name = biome_name(recipe, next)).to_string());
    }
    (name, lines)
}

fn metres(height: f64) -> String {
    format!("{:.0}", height.abs())
}

impl PlanetEditor {
    /// The globe with what is written on top of it.
    pub fn globe_part(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let randomise = self.randomise_card(window, cx);
        let hint = div()
            .absolute()
            .top_2()
            .left_3()
            .text_xs()
            .text_color(cx.theme().muted_foreground)
            .child(t!("Terrain.Globe.Hint").to_string());
        div()
            .relative()
            .size_full()
            .child(self.globe.clone())
            .child(hint)
            .children(self.probe_card(cx))
            .children(self.legend(cx))
            .children(randomise)
            .into_any_element()
    }

    fn probe_card(&self, cx: &App) -> Option<Div> {
        let (name, lines) = told(self.probe.as_ref()?, self.recipe()?);
        let name = div()
            .text_sm()
            .font_weight(FontWeight::SEMIBOLD)
            .child(name);
        Some(
            card(cx)
                .left_3()
                .bottom_3()
                .max_w(px(330.0))
                .child(name)
                .children(lines.into_iter().map(|line| div().child(line))),
        )
    }

    fn legend(&self, cx: &App) -> Option<Div> {
        let (recipe, ground) = (self.recipe()?, self.ground()?);
        let title = div().child(view_name(self.view));
        let card = card(cx).right_3().bottom_3().child(title);
        match look::legend(recipe, self.view, ground) {
            Legend::Biomes => None,
            Legend::Scale { colors, ends, zero } => {
                const WIDTH: f32 = 224.0;
                let end = |value: f64| match self.view {
                    View::Temperature => {
                        t!("Terrain.Legend.Degrees", value = format!("{value:.0}"))
                    }
                    View::Moisture => t!("Terrain.Legend.Percent", value = format!("{value:.0}")),
                    _ => t!("Terrain.Legend.Metres", value = format!("{value:.0}")),
                };
                let steps = colors.map(|step| div().flex_1().h_full().bg(color(step)));
                let bar = h_flex().w(px(WIDTH)).h(px(12.0)).children(steps);
                let mut numbers = h_flex()
                    .relative()
                    .w(px(WIDTH))
                    .justify_between()
                    .child(end(ends[0]).to_string())
                    .child(end(ends[1]).to_string());
                if zero > 0.0 {
                    let middle = match self.view {
                        View::Height => t!("Terrain.Legend.Sea").to_string(),
                        _ => end(0.0).to_string(),
                    };
                    let left = px(WIDTH * zero as f32 - 24.0);
                    let middle = div().absolute().left(left).w(px(48.0)).child(middle);
                    numbers = numbers.child(middle.text_center());
                }
                Some(card.child(bar).child(numbers))
            }
            Legend::Paint => {
                let line = |paint: Paint| {
                    let name = match paint {
                        Paint::Nothing => t!("Terrain.Legend.NotPainted"),
                        Paint::Warmer => t!("Terrain.Legend.Warmer"),
                        Paint::Colder => t!("Terrain.Legend.Colder"),
                        Paint::Wetter => t!("Terrain.Legend.Wetter"),
                        Paint::Drier => t!("Terrain.Legend.Drier"),
                        Paint::Biome => t!("Terrain.Legend.Biome"),
                    };
                    h_flex()
                        .gap_2()
                        .child(div().size_3().rounded_sm().bg(color(paint_color(paint))))
                        .child(name.to_string())
                };
                Some(card.children(Paint::ALL.map(line)))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use glam::DVec3;

    use super::*;

    #[test]
    fn the_probe_speaks_in_sentences() {
        let recipe = cosmos_planet_design::starts::Start::Temperate.recipe(0);
        let probe = Probe {
            up: DVec3::X,
            biome: Some(1),
            reason: Reason::Climate,
            temperature_c: 5.2,
            moisture: 24.0,
            altitude_m: 2990.0,
            ground_m: 3000.0,
            latitude_deg: 20.0,
            next: Some(5),
        };
        let (name, lines) = told(&probe, &recipe);
        assert_eq!(name, "Tundra");
        assert_eq!(
            lines,
            [
                "It grows here because of the climate.",
                "5 °C, moisture 24%, 2990 m above the sea, 20° north.",
                "Next nearest: Savanna.",
            ]
        );
        let sea = Probe {
            altitude_m: -120.0,
            latitude_deg: -0.2,
            next: None,
            ground_m: -300.0,
            ..probe
        };
        let (_, lines) = told(&sea, &recipe);
        assert!(lines[1].contains("120 m below the sea, on the equator"));
        assert_eq!(lines.len(), 3);
    }
}
