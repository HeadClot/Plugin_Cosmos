//! Biomes to add to the planet: the built-in presets, and those of the project,
//! which are files that everybody who works on it has.
//!
//! A click adds one with its own climate. One that is dropped on the planet
//! grows wherever it is like there, or only there while Alt is held.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use cosmos_planet::{Biome, Place};
use cosmos_planet_design::edits;
use cosmos_planet_design::presets::{self, Refused, Where};
use cosmos_planet_design::probe::probe;
use editor_task_queue::{TaskDescription, TaskDuration};
use engine_fs::{FsEvent, virtual_fs};
use glam::DVec3;
use gpui::{
    AnyElement, App, AppContext as _, Context, ElementId, Entity, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, SharedString, StatefulInteractiveElement as _,
    Styled as _, Subscription, Task, Window, div, px,
};
use rust_i18n::t;
use ui::button::Button;
use ui::input::{Escape, InputEvent, InputState, TextInput};
use ui::notification::Notification;
use ui::tooltip::Tooltip;
use ui::{
    ActiveTheme as _, ContextModal as _, Disableable as _, Icon, IconName, Root, Sizable as _,
    h_flex, v_flex,
};
use ui_common::in_task::InTask as _;

use crate::biomes::color;
use crate::editing::new_id;
use crate::panel::PlanetEditor;

/// Files often change in a few steps. This long after the first they are read
/// once.
const SETTLE: Duration = Duration::from_millis(150);

/// A preset that is dragged from the list. What takes it hands it on to
/// [`PlanetEditor::add_preset`] or [`PlanetEditor::drop_preset`].
pub(crate) struct DraggedPreset(pub(crate) Arc<Biome>);

/// The presets of the project, as they were read last.
#[derive(Default)]
struct Own {
    /// By name, each with the name of its file.
    presets: Vec<(String, Arc<Biome>)>,
    /// Files that could not be read, and why.
    broken: Vec<(String, String)>,
}

/// What this panel remembers.
#[derive(Default)]
pub(crate) struct PresetsState {
    search: Option<(Entity<InputState>, Subscription)>,
    own: Own,
    reading: Option<Task<()>>,
    saving: Option<Task<()>>,
    watching: Option<Task<()>>,
}

fn folder(project: &Path) -> PathBuf {
    let [assets, presets] = presets::FOLDER;
    project.join(assets).join(presets)
}

/// Where the open project is.
pub(crate) fn project() -> Option<PathBuf> {
    engine_state::get_project_path().map(PathBuf::from)
}

/// Reads the project's presets. It waits for the disk, so it only runs in tasks.
fn read(project: &Path) -> Own {
    let mut own = Own::default();
    let folder = folder(project);
    // Without the folder there are none.
    let Ok(entries) = virtual_fs::list_dir(&folder) else {
        return own;
    };
    for entry in entries {
        let path = folder.join(&entry.name);
        let is_preset = path
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case(presets::EXTENSION));
        if entry.is_dir || !is_preset {
            continue;
        }
        let read = if entry.size > presets::MOST_BYTES {
            Err(t!("Terrain.Presets.TooLarge").to_string())
        } else {
            virtual_fs::read_to_string(&path)
                .map_err(|error| error.to_string())
                .and_then(|text| presets::from_text(&text).map_err(|error| error.to_string()))
        };
        match read {
            Ok(mut preset) => {
                if preset.name.trim().is_empty() {
                    preset.name = path
                        .file_stem()
                        .map(|name| name.to_string_lossy().into_owned())
                        .unwrap_or_default();
                }
                own.presets.push((entry.name, Arc::new(preset)));
            }
            Err(why) => own.broken.push((entry.name, why)),
        }
    }
    own.presets
        .sort_by_cached_key(|(file, preset)| (preset.name.to_lowercase(), file.clone()));
    own.broken.sort();
    own
}

/// Writes a new preset and says what it is called. Where another one has the
/// name already, it gets a number after it: no file is ever written over. It
/// waits for the disk, so it only runs in tasks.
fn save(project: &Path, mut preset: Biome) -> Result<String, String> {
    let folder = folder(project);
    virtual_fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
    let name = preset.name.trim().to_owned();
    let file = presets::file_name(&name);
    let mut path = folder.join(&file);
    let mut number = 1;
    while virtual_fs::exists(&path).map_err(|error| error.to_string())? {
        number += 1;
        let stem = file
            .trim_end_matches(presets::EXTENSION)
            .trim_end_matches('.');
        path = folder.join(format!("{stem}_{number}.{}", presets::EXTENSION));
        preset.name = format!("{name} {number}").trim().to_owned();
    }
    let text = presets::to_text(&preset).map_err(|error| error.to_string())?;
    if text.len() as u64 > presets::MOST_BYTES {
        return Err(t!("Terrain.Presets.TooLarge").to_string());
    }
    // It fails if somebody else was quicker.
    virtual_fs::create_file(&path, text.as_bytes()).map_err(|error| error.to_string())?;
    Ok(preset.name)
}

/// Shows a message in the window that is in front.
fn say(message: Notification, cx: &mut App) {
    let window = cx.active_window();
    let Some(window) = window.filter(|window| window.downcast::<Root>().is_some()) else {
        return;
    };
    // Later: the window is in the middle of what led to this.
    cx.defer(move |cx| {
        // It may be closed by then.
        let _ = window.update(cx, |_, window, cx| window.push_notification(message, cx));
    });
}

fn short(name: String) -> TaskDescription {
    TaskDescription::new(name, "terrain.editor", TaskDuration::Short)
}

impl PlanetEditor {
    /// Reads the project's presets, now and whenever one of their files changes.
    pub(crate) fn watch_files(&mut self, cx: &mut Context<Self>) {
        self.read_presets(cx);
        let mut events = engine_fs::subscribe();
        self.presets.watching = Some(cx.spawn(async move |this, cx| {
            loop {
                // An error means that too many came at once, so one was missed.
                let mut changed = vec![events.recv().await.ok()];
                cx.background_executor().timer(SETTLE).await;
                while let Ok(event) = events.try_recv() {
                    changed.push(Some(event));
                }
                let told = this.update(cx, |this, cx| {
                    let is_preset = |event: &Option<FsEvent>| {
                        event.as_ref().is_none_or(|event| {
                            let path = &event.path;
                            path.extension().is_some_and(|it| it == presets::EXTENSION)
                                || path.file_name().is_some_and(|it| it == presets::FOLDER[1])
                        })
                    };
                    if changed.iter().any(is_preset) {
                        this.read_presets(cx);
                    }
                    this.files_changed(&changed, cx);
                });
                if told.is_err() {
                    break; // The tab was closed.
                }
            }
        }));
    }

    fn read_presets(&mut self, cx: &mut Context<Self>) {
        let Some(project) = project() else {
            return;
        };
        self.presets.reading = Some(cx.in_task(
            short(t!("Terrain.Presets.TaskRead").to_string()),
            move |_| read(&project),
            |this, own, cx| {
                this.presets.own = own;
                cx.notify();
            },
        ));
    }

    /// Keeps the selected biome as a preset of the project.
    fn save_preset(&mut self, cx: &mut Context<Self>) {
        self.finish_typing(cx);
        let Some(project) = project() else {
            say(
                Notification::warning(t!("Terrain.Presets.NoProject").to_string()),
                cx,
            );
            return;
        };
        // What was just typed is in the document before it is shown.
        let recipe = self.document.read(cx).recipe().clone();
        let chosen = self.chosen.and_then(|slot| edits::biome(&recipe, slot));
        let Some((_, biome)) = chosen else {
            return;
        };
        let preset = presets::of(biome);
        self.presets.saving = Some(cx.in_task(
            short(t!("Terrain.Presets.TaskSave").to_string()),
            move |_| save(&project, preset),
            |this, saved, cx| {
                this.presets.saving = None;
                let message = match saved {
                    Ok(name) => {
                        Notification::success(t!("Terrain.Presets.Saved", name = name).to_string())
                    }
                    Err(why) => Notification::error(
                        t!("Terrain.Presets.SaveProblem", why = why).to_string(),
                    )
                    .autohide(false),
                };
                say(message, cx);
                this.read_presets(cx);
            },
        ));
        cx.notify();
    }

    /// Adds a copy of a preset and selects it. With a `place` on the climate
    /// chart it grows there, else where its own climate or rules put it.
    pub(crate) fn add_preset(
        &mut self,
        preset: &Biome,
        place: Option<Place>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let place = place.map_or(Where::AsItIs, Where::Climate);
        self.put_preset(preset, place, window, cx);
    }

    /// Adds a copy of a preset that was dropped on the planet at `up`. It grows
    /// wherever it is like there. With `dab`, the radius of a brush in metres, it
    /// is painted there and grows nowhere else.
    pub(crate) fn drop_preset(
        &mut self,
        preset: &Biome,
        up: DVec3,
        dab: Option<f64>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (Some(ground), Some(recipe)) = (self.ground(), self.recipe()) else {
            return;
        };
        let here = probe(ground, recipe, up);
        let place = match dab {
            Some(radius_m) => Where::Dab {
                up,
                radius_m,
                stroke: new_id(),
            },
            None => Where::Like(&here),
        };
        if let Some(slot) = self.put_preset(preset, place, window, cx) {
            let recipe = self.document.read(cx).recipe().clone();
            let over = presets::biome_at(&recipe, up).filter(|over| *over != slot);
            let over = over.and_then(|over| edits::biome(&recipe, over));
            if let (Some((_, over)), Some((_, new))) = (over, edits::biome(&recipe, slot)) {
                let (name, over) = (&new.name, &over.name);
                let text = t!("Terrain.Presets.Covered", name = name, over = over).to_string();
                window.push_notification(Notification::info(text), cx);
            }
            // The card on the globe then says why it grows there.
            self.ask(Some(up), cx);
            self.choose(Some(slot), cx);
        }
    }

    fn put_preset(
        &mut self,
        preset: &Biome,
        place: Where<'_>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<u8> {
        // One can be dragged here from another tab.
        if self.is_preset(cx) {
            return None;
        }
        self.finish_typing(cx);
        let what = t!("Terrain.Presets.Undo", name = preset.name).to_string();
        let added = self.edit(what, cx, |recipe| {
            presets::add(recipe, &new_id(), preset, place)
        });
        if added == Some(Err(Refused::TooManyStrokes)) {
            let most = presets::MOST_STROKES;
            let text = t!("Terrain.Presets.TooManyStrokes", most = most).to_string();
            window.push_notification(Notification::warning(text), cx);
            return None;
        }
        let added = added.map(Result::ok);
        self.choose_added(added, window, cx);
        added.flatten()
    }

    pub(crate) fn presets_part(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let search = self.preset_search(window, cx);
        let words = search.read(cx).value();
        let faint = cx.theme().muted_foreground;
        let line = |text: String| {
            let line = div().px_2().pt_2().pb_1().text_xs().text_color(faint);
            line.child(text)
        };
        let fits = |preset: &&Arc<Biome>| presets::matches(preset, &words);
        let built_in = |is_special: bool| {
            let all = presets::built_in().iter().filter(fits);
            all.filter(move |preset| presets::is_special(preset) == is_special)
        };
        let own = &self.presets.own;
        let sections = [
            (
                t!("Terrain.Presets.Climate"),
                built_in(false)
                    .map(|preset| row(preset, None, cx))
                    .collect(),
            ),
            (
                t!("Terrain.Presets.Special"),
                built_in(true).map(|preset| row(preset, None, cx)).collect(),
            ),
            (
                t!("Terrain.Presets.Own"),
                own.presets
                    .iter()
                    .filter(|(_, preset)| fits(&preset))
                    .map(|(file, preset)| row(preset, Some(file), cx))
                    .collect::<Vec<_>>(),
            ),
        ];
        let mut list = v_flex()
            .id("planet-presets")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .pb_1();
        if sections.iter().all(|(_, rows)| rows.is_empty()) {
            list = list.child(line(t!("Terrain.Presets.NotFound").to_string()));
        }
        for (title, rows) in sections {
            if !rows.is_empty() {
                list = list.child(line(title.to_string())).children(rows);
            }
        }
        let sign = cx.theme().warning;
        let broken = own.broken.iter().map(|(file, why)| {
            let text = t!("Terrain.Presets.Broken", file = file, why = why).to_string();
            h_flex()
                .items_start()
                .gap_1()
                .px_2()
                .pt_1()
                .text_xs()
                .child(
                    Icon::new(IconName::TriangleAlert)
                        .xsmall()
                        .flex_none()
                        .text_color(sign),
                )
                .child(div().flex_1().min_w_0().child(text))
        });
        let list = list.children(broken);
        let search = div()
            .flex_none()
            .p_1()
            .on_action(cx.listener(|this, _: &Escape, window, cx| {
                if let Some((field, _)) = &this.presets.search {
                    field.update(cx, |field, cx| field.set_value("", window, cx));
                }
                window.focus(&gpui::Focusable::focus_handle(this, cx), cx);
                cx.notify();
            }))
            .child(TextInput::new(&search).small().cleanable());
        v_flex()
            .size_full()
            .child(search)
            .child(list)
            .child(self.save_preset_button(cx))
            .into_any_element()
    }

    fn preset_search(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<InputState> {
        let (field, _) = self.presets.search.get_or_insert_with(|| {
            let hint = t!("Terrain.Presets.Search").to_string();
            let field = cx.new(|cx| InputState::new(window, cx).placeholder(hint));
            let events = cx.subscribe(&field, |_, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            });
            (field, events)
        });
        field.clone()
    }

    fn save_preset_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let chosen = self.chosen_biome().map(|(_, biome)| &biome.name);
        let tip = match chosen {
            Some(name) => t!("Terrain.Presets.SaveTip", name = name),
            None => t!("Terrain.Presets.SaveNone"),
        };
        let button = Button::new("planet-save-preset")
            .label(t!("Terrain.Presets.Save").to_string())
            .tooltip(tip.to_string())
            .small()
            .w_full()
            // One at a time, so that a second click makes no second file.
            .disabled(chosen.is_none() || self.presets.saving.is_some())
            .on_click(cx.listener(|this, _, _, cx| this.save_preset(cx)));
        div()
            .flex_none()
            .p_1()
            .border_t_1()
            .border_color(cx.theme().border)
            .child(button)
    }
}

fn dot(preset: &Biome) -> impl IntoElement + use<> {
    div()
        .flex_none()
        .size_3()
        .rounded_full()
        .bg(color(preset.map_color))
}

/// A line of the list. One of the project's has a `file`, and says itself of
/// which kind it is.
fn row(preset: &Arc<Biome>, file: Option<&String>, cx: &Context<PlanetEditor>) -> AnyElement {
    let theme = cx.theme();
    let (hover, faint) = (theme.list_hover, theme.muted_foreground);
    let kind = file.map(|_| {
        let kind = if presets::is_special(preset) {
            t!("Terrain.Presets.IsSpecial")
        } else {
            t!("Terrain.Presets.IsClimate")
        };
        let kind = kind.to_string();
        div().flex_none().text_xs().text_color(faint).child(kind)
    });
    // No built-in name is the name of a file.
    let id = format!("planet-preset-{}", file.unwrap_or(&preset.name));
    let taken = preset.clone();
    h_flex()
        .id(ElementId::Name(id.into()))
        .h(px(24.0))
        .mx_1()
        .px_2()
        .gap_2()
        .rounded_sm()
        .text_sm()
        .cursor_grab()
        .hover(move |style| style.bg(hover))
        .tooltip(|window, cx| Tooltip::new(t!("Terrain.Presets.Tip").to_string()).build(window, cx))
        .child(dot(preset))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .child(preset.name.clone()),
        )
        .children(kind)
        .on_drag(DraggedPreset(preset.clone()), |dragged, _, _, cx| {
            let preset = dragged.0.clone();
            cx.new(|_| Ghost(preset))
        })
        .on_click(cx.listener(move |this, _, window, cx| {
            this.add_preset(&taken, None, window, cx);
        }))
        .into_any_element()
}

/// What follows the pointer while a preset is dragged.
struct Ghost(Arc<Biome>);

impl Render for Ghost {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let name: SharedString = self.0.name.clone().into();
        h_flex()
            .px_2()
            .py_1()
            .gap_2()
            .rounded_md()
            .border_1()
            .border_color(theme.border)
            .bg(theme.popover.opacity(0.92))
            .text_color(theme.popover_foreground)
            .text_sm()
            .child(dot(&self.0))
            .child(name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_saved_preset_never_replaces_another_one() {
        let project = tempfile::tempdir().expect("a folder");
        let project = project.path();
        assert!(read(project).presets.is_empty());
        let mut mine = presets::of(&presets::built_in()[0]);
        mine.name = "Alm".to_owned();
        assert_eq!(save(project, mine.clone()), Ok("Alm".to_owned()));
        let first = mine.clone();
        mine.ground.height_m = 7.0;
        assert_eq!(save(project, mine.clone()), Ok("Alm 2".to_owned()));
        // Only its capitals differ, which is the same file on some computers.
        mine.name = "ALM".to_owned();
        assert_eq!(save(project, mine), Ok("ALM 3".to_owned()));
        let own = read(project);
        let names: Vec<_> = own.presets.iter().map(|(_, it)| it.name.as_str()).collect();
        assert_eq!(names, ["Alm", "Alm 2", "ALM 3"]);
        assert_eq!(*own.presets[0].1, first);
        assert!(own.broken.is_empty());
    }

    #[test]
    fn files_that_are_no_presets_are_named_or_passed_over() {
        let project = tempfile::tempdir().expect("a folder");
        let folder = folder(project.path());
        virtual_fs::create_dir_all(&folder).expect("makes");
        let write = |name: &str, bytes: &[u8]| {
            virtual_fs::write_file(&folder.join(name), bytes).expect("writes");
        };
        write("bad.biome", b"{");
        write("huge.biome", &vec![b' '; presets::MOST_BYTES as usize + 1]);
        write("notes.txt", b"{");
        write("moss.biome", br##"{"map_color": "#335533"}"##);
        let own = read(project.path());
        let broken: Vec<_> = own.broken.iter().map(|(file, _)| file.as_str()).collect();
        assert_eq!(broken, ["bad.biome", "huge.biome"]);
        assert_eq!(own.presets.len(), 1);
        assert_eq!(own.presets[0].1.name, "moss");
    }
}
