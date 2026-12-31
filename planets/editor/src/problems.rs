//! What may be a mistake in the planet, each with a way to put it right.
//!
//! The planet is checked in a task after its flat map is there, so not while it
//! is dragged. Until then the list is that of the planet before: it can still be
//! read, but nothing can be fixed from it.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use cosmos_planet::Recipe;
use cosmos_planet_design::checks::{
    self, Finding, Fix, Level, MOST_OVER_ONE_PLACE, Nowhere, Problem, Subject,
};
use cosmos_planet_design::edits;
use cosmos_planet_design::shares::{Share, Shares};
use editor_task_queue::{TaskDescription, TaskDuration};
use engine_fs::{FsEvent, virtual_fs};
use gpui::{
    AnyElement, App, Context, ElementId, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, Task, Window, div,
};
use rust_i18n::t;
use ui::button::Button;
use ui::{ActiveTheme as _, Disableable as _, Icon, IconName, Sizable as _, h_flex, v_flex};
use ui_common::in_task::InTask as _;

use crate::panel::PlanetEditor;
use crate::presets::project;

/// What the checks found.
struct Checked {
    /// The planet it is about.
    recipe: Arc<Recipe>,
    /// The worst first, each with its sentence.
    found: Vec<(Finding, String)>,
}

/// What this panel remembers.
#[derive(Default)]
pub(crate) struct ProblemsState {
    checked: Option<Checked>,
    /// What checks now, and the sign for it to stop.
    checking: Option<(Task<()>, Arc<AtomicBool>)>,
}

/// Whether the project at `root` has a file, by one of the ways a planet can name
/// it. What cannot be found out counts as there. It waits for the disk.
pub(crate) fn exists(root: &Path, file: &str) -> bool {
    let file = file.replace('\\', "/");
    let ways = [root.join(&file), root.join("assets").join(&file)];
    let is_there = |path: &std::path::PathBuf| virtual_fs::exists(path).unwrap_or(true);
    ways.iter().any(is_there)
}

fn metres(value: f64) -> String {
    let places = usize::from(value.abs() < 10.0 && value.fract() != 0.0);
    format!("{value:.places$}")
}

fn kilometres(metres: f64) -> String {
    let value = metres / 1000.0;
    let places = usize::from(value < 10.0);
    format!("{value:.places$}")
}

/// A share as a part of a hundred. A small one never reads as nothing.
fn percent(share: f64) -> String {
    let percent = share * 100.0;
    if percent < 0.01 {
        "<0.01".to_owned()
    } else {
        format!("{percent:.2}")
    }
}

/// What is wrong, as one or two sentences.
pub(crate) fn sentence(finding: &Finding, recipe: &Recipe, shares: &Shares) -> String {
    let called = |slot: u8| {
        let named = edits::biome(recipe, slot);
        named.map(|(id, biome)| {
            let name = biome.name.trim();
            if name.is_empty() { id } else { name }
        })
    };
    let name = finding.biome.and_then(called).unwrap_or_default();
    match &finding.problem {
        Problem::MissingFile { file } => {
            t!("Terrain.Problem.MissingFile", name = name, file = file)
        }
        Problem::BadSlot { id } => {
            let named = recipe.biomes.get(id).map(|biome| biome.name.trim());
            let name = named.filter(|name| !name.is_empty()).unwrap_or(id);
            t!("Terrain.File.BadSlot", name = name)
        }
        Problem::UnknownGround { generator } => {
            t!("Terrain.Problem.UnknownGround", number = generator)
        }
        Problem::Wall { rise_m, degrees } => t!(
            "Terrain.Problem.Wall",
            name = name,
            rise = metres(rise_m.round()),
            degrees = format!("{degrees:.0}")
        ),
        Problem::HighRelief { relief_m, most_m } => t!(
            "Terrain.Problem.HighRelief",
            relief = metres(*relief_m),
            most = metres(*most_m)
        ),
        Problem::ManyStrokes { strokes } => t!(
            "Terrain.Problem.ManyStrokes",
            count = strokes,
            most = MOST_OVER_ONE_PLACE
        ),
        Problem::OtherSize { used_m, designed_m } => t!(
            "Terrain.Problem.OtherSize",
            used = kilometres(*used_m),
            designed = kilometres(*designed_m)
        ),
        Problem::OtherSeed => t!("Terrain.Problem.OtherSeed"),
        Problem::Nowhere(Nowhere::Climate) => t!("Terrain.Problem.NoClimate", name = name),
        Problem::Nowhere(Nowhere::Covered { by }) => {
            let over = called(*by).unwrap_or_default();
            t!("Terrain.Problem.Covered", name = name, over = over)
        }
        Problem::Nowhere(Nowhere::Rules) => t!("Terrain.Problem.NoRules", name = name),
        Problem::Nowhere(Nowhere::NotPainted) => t!("Terrain.Problem.NotPainted", name = name),
        Problem::Little { share } => {
            let part = percent(*share);
            let shown = finding.biome.map(|slot| shares.share(slot));
            if matches!(shown, Some(Share::OfPlanet(_))) {
                t!("Terrain.Problem.LittlePlanet", name = name, share = part)
            } else {
                t!("Terrain.Problem.LittleLand", name = name, share = part)
            }
        }
    }
    .to_string()
}

/// What a fix does.
fn told(fix: &Fix) -> String {
    match fix {
        Fix::UseColor { .. } => t!("Terrain.Problem.FixMaterial"),
        Fix::GiveSlot { .. } => t!("Terrain.Problem.FixSlot"),
        Fix::LowerGround { height_m, .. } => {
            t!("Terrain.Problem.FixWall", height = metres(*height_m))
        }
        Fix::LowerRelief { relief_m } => {
            t!("Terrain.Problem.FixRelief", relief = metres(*relief_m))
        }
        Fix::RemoveStrokes(covered) => {
            t!("Terrain.Problem.FixStrokes", count = covered.len())
        }
        Fix::MoveDot {
            temperature_c,
            moisture,
            ..
        } => t!(
            "Terrain.Problem.FixDot",
            // Zero has no sign.
            temperature = temperature_c + 0.0,
            moisture = moisture
        ),
    }
    .to_string()
}

fn sign(level: Level, cx: &App) -> Icon {
    let theme = cx.theme();
    let (icon, color) = match level {
        Level::Error => (IconName::CircleX, theme.danger),
        Level::Warning => (IconName::TriangleAlert, theme.warning),
        Level::Info => (IconName::Info, theme.muted_foreground),
    };
    Icon::new(icon).xsmall().flex_none().text_color(color)
}

impl PlanetEditor {
    /// How many problems the list has.
    pub(crate) fn problem_count(&self) -> usize {
        let checked = self.problems.checked.as_ref();
        checked.map_or(0, |checked| checked.found.len())
    }

    /// There is a newer planet, so what is found about this one is not wanted.
    pub(crate) fn stop_checking(&mut self) {
        if let Some((_, stop)) = self.problems.checking.take() {
            stop.store(true, Ordering::Relaxed);
        }
    }

    /// Looks for problems, once the flat map of the planet is there. A drag that
    /// ends has the map worked out again, which leads here.
    pub(crate) fn check_planet(&mut self, cx: &mut Context<Self>) {
        self.stop_checking();
        let (Some(recipe), Some(ground)) = (self.recipe(), self.ground()) else {
            return;
        };
        let whole = self.newest_map();
        let whole = whole.filter(|whole| Arc::ptr_eq(&whole.recipe, recipe));
        let (Some(whole), false) = (whole.cloned(), self.dragging) else {
            return;
        };
        let (ground, project) = (ground.clone(), project());
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        let about = TaskDescription::new(
            t!("Terrain.Problem.Task").to_string(),
            "terrain.editor",
            TaskDuration::Short,
        );
        let task = cx.in_task(
            about,
            move |_| {
                let recipe = whole.recipe.clone();
                let subject = Subject {
                    recipe: &recipe,
                    ground: &ground,
                    map: &whole.map,
                    shares: &whole.shares,
                    uses: &[],
                    // Without a project nobody knows where the files are.
                    exists: &|file| project.as_ref().is_none_or(|root| exists(root, file)),
                };
                let found = checks::check(&subject, &|| !stopped.load(Ordering::Relaxed))?;
                let found = found.into_iter().map(|finding| {
                    let words = sentence(&finding, &recipe, &whole.shares);
                    (finding, words)
                });
                let found = found.collect();
                Some(Checked { recipe, found })
            },
            |this, checked, cx| {
                if checked.is_some() {
                    this.problems.checked = checked;
                    this.problems.checking = None;
                    cx.notify();
                }
            },
        );
        self.problems.checking = Some((task, stop));
    }

    /// Checks again when a file the planet needs came or went. `None` is a change
    /// that was missed.
    pub(crate) fn files_changed(&mut self, changed: &[Option<FsEvent>], cx: &mut Context<Self>) {
        let Some(recipe) = self.recipe() else {
            return;
        };
        let layers = recipe.biomes.values().flat_map(|biome| &biome.layers);
        let mut needed = layers.filter_map(|layer| Path::new(&layer.material_asset).file_name());
        // By name alone: a check too many costs less than knowing every way to
        // write the path.
        let is_needed = needed.any(|needed| {
            let mut changed = changed.iter();
            changed.any(|event| {
                event
                    .as_ref()
                    .is_none_or(|event| event.path.file_name() == Some(needed))
            })
        });
        if is_needed {
            self.check_planet(cx);
        }
    }

    /// Whether the list is about the planet as it is now.
    fn is_checked(&self, cx: &App) -> bool {
        let now = self.document.read(cx).recipe();
        let checked = self.problems.checked.as_ref();
        checked.is_some_and(|checked| Arc::ptr_eq(&checked.recipe, now))
    }

    fn fix(&mut self, finding: &Finding, cx: &mut Context<Self>) {
        self.finish_typing(cx);
        // What was typed may have made another planet.
        if let Some(fix) = finding.fix.as_ref().filter(|_| self.is_checked(cx)) {
            let what = t!("Terrain.Problem.Undo").to_string();
            self.edit(what, cx, |recipe| fix.apply(recipe));
            if finding.biome.is_some() {
                self.choose(finding.biome, cx);
            }
        }
    }

    /// Selects the biome a problem is about, and flies there if it is somewhere.
    fn show_problem(&mut self, slot: u8, cx: &mut Context<Self>) {
        let is_there = self
            .recipe()
            .is_some_and(|recipe| edits::biome(recipe, slot).is_some());
        if is_there {
            self.go_to(slot, cx);
            self.choose(Some(slot), cx);
        }
    }

    pub(crate) fn problems_part(&mut self, _: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let is_now = self.is_checked(cx);
        let faint = cx.theme().muted_foreground;
        let line = |text: String| div().px_3().py_2().text_color(faint).child(text);
        let found = self.problems.checked.as_ref();
        let found = found.map_or(&[][..], |checked| &checked.found);
        let head = if !is_now {
            Some(line(t!("Terrain.Problem.Checking").to_string()))
        } else if found.is_empty() {
            Some(line(t!("Terrain.Problem.None").to_string()))
        } else {
            None
        };
        let rows = found
            .iter()
            .enumerate()
            .map(|(at, (finding, words))| problem(at, finding, words, is_now, cx));
        v_flex()
            .id("planet-problems")
            .size_full()
            .overflow_y_scroll()
            .text_sm()
            .children(head)
            .children(rows)
            .into_any_element()
    }
}

/// A line of the list. `is_now`: it is about the planet as it is now.
fn problem(
    at: usize,
    finding: &Finding,
    words: &str,
    is_now: bool,
    cx: &Context<PlanetEditor>,
) -> AnyElement {
    let id = |part: &str| ElementId::Name(format!("planet-{part}-{at}").into());
    let theme = cx.theme();
    let (hover, faint) = (theme.list_hover, theme.muted_foreground);
    let fix = finding.fix.as_ref().map(|fix| {
        let finding = finding.clone();
        Button::new(id("fix"))
            .label(t!("Terrain.Problem.Fix").to_string())
            .tooltip(told(fix))
            .xsmall()
            .outline()
            .disabled(!is_now)
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.fix(&finding, cx);
            }))
    });
    let level = finding.problem.level();
    let words = div().flex_1().min_w_0().child(words.to_owned());
    let line = h_flex()
        .id(id("problem"))
        .items_start()
        .px_3()
        .py_1()
        .gap_2()
        .child(div().flex_none().pt_0p5().child(sign(level, cx)))
        .child(if is_now {
            words
        } else {
            words.text_color(faint)
        })
        .children(fix);
    match finding.biome {
        Some(slot) => line
            .cursor_pointer()
            .hover(move |style| style.bg(hover))
            .on_click(cx.listener(move |this, _, _, cx| this.show_problem(slot, cx)))
            .into_any_element(),
        None => line.into_any_element(),
    }
}

#[cfg(test)]
mod tests {
    use cosmos_planet::Ground;
    use cosmos_planet_design::map::Map;
    use cosmos_planet_design::starts::Start;

    use super::*;

    /// Every sentence is there and says which biome it is about.
    #[test]
    fn problems_are_told_in_words() {
        let recipe = Start::Temperate.recipe(0);
        let ground = Ground::new(&recipe, recipe.design_radius_m, None);
        let shares = Shares::of(&Map::new(&ground, [32, 16]));
        let grass = recipe.biomes["grass"].slot;
        let by = recipe.biomes["peaks"].slot;
        let about = |problem| {
            let finding = Finding {
                problem,
                biome: Some(grass),
                fix: None,
            };
            sentence(&finding, &recipe, &shares)
        };
        let file = "moss.mat".to_owned();
        for (problem, words) in [
            (Problem::MissingFile { file }, "moss.mat"),
            (
                Problem::Wall {
                    rise_m: 119.6,
                    degrees: 71.2,
                },
                "120 m high and 71°",
            ),
            (Problem::Nowhere(Nowhere::Climate), "nowhere"),
            (Problem::Nowhere(Nowhere::Covered { by }), "High peaks"),
            (Problem::Nowhere(Nowhere::Rules), "rules"),
            (Problem::Nowhere(Nowhere::NotPainted), "not painted"),
            (Problem::Little { share: 0.0031 }, "0.31% of the land"),
        ] {
            let told = about(problem);
            assert!(told.contains("Grassland") && told.contains(words), "{told}");
        }
        for problem in [
            Problem::UnknownGround { generator: 7 },
            Problem::HighRelief {
                relief_m: 9000.0,
                most_m: 7000.0,
            },
            Problem::ManyStrokes { strokes: 7 },
            Problem::OtherSize {
                used_m: 700_000.0,
                designed_m: 9.0e6,
            },
        ] {
            let told = about(problem);
            assert!(told.contains('7') && !told.contains("%{"), "{told}");
        }
        let id = "grass".to_owned();
        assert!(about(Problem::BadSlot { id }).contains("Grassland"));
        assert!(!about(Problem::OtherSeed).contains("Terrain."));
    }

    #[test]
    fn small_numbers_never_read_as_nothing() {
        assert_eq!(percent(0.000_01), "<0.01");
        assert_eq!(percent(0.0042), "0.42");
        assert_eq!(metres(6.3), "6.3");
        assert_eq!(metres(712.0), "712");
        assert_eq!(kilometres(1_200_000.0), "1200");
        assert_eq!(kilometres(900.0), "0.9");
    }

    #[test]
    fn a_file_is_found_with_and_without_the_assets_folder() {
        let root = tempfile::tempdir().expect("a folder");
        let folder = root.path().join("assets/materials");
        virtual_fs::create_dir_all(&folder).expect("makes");
        virtual_fs::write_file(&folder.join("moss.mat"), b"{}").expect("writes");
        for (file, is_there) in [
            ("assets/materials/moss.mat", true),
            ("materials\\moss.mat", true),
            ("materials/gone.mat", false),
        ] {
            assert_eq!(exists(root.path(), file), is_there, "{file}");
        }
    }
}
