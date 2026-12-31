//! The bodies of the level's solar systems as a list in the viewport: one click goes
//! there. Above it is the time bar in short, so that time can be stopped without
//! leaving the level.
//!
//! The list is one of the viewport's overlays, so it is in the Overlays menu too.

use super::show::{draw_again, find, system_in};
use crate::{open, planets};
use cosmos_system::BodyId;
use cosmos_system_component::{library, viewing, StarSystemComponent};
use cosmos_system_design::outline;
use gpui::{prelude::*, *};
use pulsar_scene_model::attachments::enabled_components;
use rust_i18n::t;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use ui::button::{Button, ButtonVariants as _};
use ui::{h_flex, v_flex, ActiveTheme as _, IconName, Selectable as _, Sizable as _};
use ui_level_editor::commands::{execute_command, CommandResult, SceneCommand};
use ui_level_editor::extend::viewport::OverlayContext;
use ui_level_editor::extend::SharedState;
use ui_level_editor::LevelEditorState;

/// The overlay's id.
pub const ID: &str = "cosmos.go_to";

/// How far a moon is moved to the right of its planet.
const STEP: f32 = 12.0;

/// Shows the list in the viewport, or takes it away.
pub fn show_or_hide(state: &mut LevelEditorState) -> CommandResult {
    let shown = &mut state.overlays.state.debug_overlays;
    let before = shown.len();
    shown.retain(|shown| *shown != ID);
    if shown.len() == before {
        shown.push(ID);
    }
    CommandResult::noop("Only the view changed; the level stays as it is")
}

/// A solar system of the level.
struct Listed {
    file: PathBuf,
    system: std::sync::Arc<cosmos_system::System>,
}

/// The systems of the level, each file once. `None` while the level is busy.
fn listed(state: &SharedState) -> Option<Vec<Listed>> {
    let scene = state.try_read()?.scene.shared_scene();
    let open = scene.try_read()?;
    let mut all: Vec<Listed> = Vec::new();
    for (_, _, chosen) in enabled_components::<StarSystemComponent>(&open.world) {
        let file = viewing::path_of(&chosen.system_asset);
        let is_there = all
            .iter()
            .any(|one| library::is_same_file(&one.file, &file));
        if chosen.system_asset.is_empty() || is_there {
            continue;
        }
        if let Some(system) = library::peek(&chosen.system_asset) {
            all.push(Listed { file, system });
        }
    }
    Some(all)
}

pub fn panel(context: &OverlayContext, cx: &mut App) -> AnyElement {
    let theme = cx.theme();
    let muted = theme.muted_foreground;
    let card = v_flex()
        .gap_1()
        .p_3()
        .bg(theme.background.opacity(0.85))
        .rounded_lg()
        .border_1()
        .border_color(theme.border.opacity(0.5));
    let note = |key: &str| {
        let text = t!(key).to_string();
        div().text_xs().text_color(muted).child(text)
    };
    let Some(systems) = listed(context.state) else {
        // For one frame at most.
        return card.child(note("Orrery.GoTo.Busy")).into_any_element();
    };
    if systems.is_empty() {
        return card.child(note("Orrery.GoTo.None")).into_any_element();
    }
    let parts = systems.iter().enumerate().map(|(number, listed)| {
        v_flex()
            .gap_1()
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(listed.system.name.clone()),
            )
            .child(time_buttons(number, &listed.file))
            .children(rows(number, listed, context.state))
    });
    card.children(parts).into_any_element()
}

/// The time bar in short: the same clock as that of the map.
fn time_buttons(number: usize, file: &Path) -> impl IntoElement {
    let (way, is_moved) = viewing::clock(file, |clock| (clock.way(), clock.is_in_levels()));
    let label = if way == 0 {
        t!("Orrery.Time.Play")
    } else {
        t!("Orrery.Time.Pause")
    };
    let (play, back) = (file.to_owned(), file.to_owned());
    h_flex()
        .gap_1()
        .child(
            Button::new(("cosmos-go-to-play", number))
                .label(label.to_string())
                .tooltip(t!("Orrery.GoTo.PlayTip").to_string())
                .small()
                .ghost()
                .selected(way != 0)
                .on_click(move |_, _, cx| {
                    viewing::clock(&play, |clock| clock.play(i8::from(way == 0)));
                    cx.refresh_windows();
                }),
        )
        .children(is_moved.then(|| {
            Button::new(("cosmos-go-to-back", number))
                .label(t!("Orrery.Time.Epoch").to_string())
                .tooltip(t!("Orrery.GoTo.BackTip").to_string())
                .small()
                .ghost()
                .on_click(move |_, _, cx| {
                    viewing::clock(&back, |clock| clock.go_back());
                    cx.refresh_windows();
                })
        }))
}

fn rows(number: usize, listed: &Listed, state: &SharedState) -> Vec<AnyElement> {
    let lines = outline::lines(&listed.system, &BTreeSet::new(), "");
    let rows = lines.into_iter().enumerate().filter_map(|(row, line)| {
        let name = listed.system.body(&line.id)?.name.clone();
        let (state, file) = (state.clone(), listed.file.clone());
        let id = SharedString::from(format!("cosmos-go-to-{number}-{row}"));
        let button = Button::new(id)
            .icon(IconName::ArrowRight)
            .label(name)
            .xsmall()
            .ghost()
            .on_click(move |_, _, cx| {
                if !go(&mut state.write(), &file, &line.id) {
                    open::tell(t!("Orrery.Level.NotThere").to_string());
                }
                cx.refresh_windows();
            });
        let row = h_flex().pl(px(STEP * line.depth as f32)).child(button);
        Some(row.into_any_element())
    });
    rows.collect()
}

/// Selects the body and moves the camera to it. While time runs, the camera rides with
/// it from then on. `false` when the level shows no object for it.
fn go(state: &mut LevelEditorState, file: &Path, body: &BodyId) -> bool {
    // The paths are whole already.
    let project = Path::new("");
    let found = find(&state.scene.world(), file, project, Some(body));
    let Some((id, camera)) = found else {
        return false;
    };
    execute_command(state, SceneCommand::SelectObject { id: Some(id) });
    state.build.pending_camera = Some(camera);
    ride(state, file, project, body);
    true
}

/// A camera is on its way to `body`, which waits for it while time runs.
pub(super) fn ride(state: &LevelEditorState, file: &Path, project: &Path, body: &BodyId) {
    let found = system_in(&state.scene.world(), file, project);
    if let Some((component, _)) = found {
        viewing::send_camera(&mut state.scene.world_mut(), component, body);
    }
}
