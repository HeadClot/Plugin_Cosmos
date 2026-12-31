//! What other plugins and assistants can ask about planets, and do to them.
//!
//! Each is a tool of the editor with a name. Another plugin looks for it by that
//! name and gets along without it. The system editor, which is in this plugin,
//! calls [`describe`], [`create`] and [`set_climate`] directly, with the same
//! arguments. The names, arguments and answers are a promise: add to them, never
//! change them.
//!
//! A call comes in on a thread of its own, so it may wait for the disk.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use cosmos_planet::{EXTENSION, Ground, Recipe, Sample};
use cosmos_planet_component::library;
use cosmos_planet_design::about::{self, About};
use cosmos_planet_design::starts::{self, Start};
use engine_fs::virtual_fs;
use glam::DVec3;
use gpui::{App, Context, Entity, Global, WeakEntity};
use plugin_editor_api::OpenFile;
use pulsar_mcp::{Annotations, McpToolRegistration, ToolResult};
use rust_i18n::t;
use serde_json::{Map, Value, json};
use ui_common::ui_call;

use crate::disk;
use crate::document::State;
use crate::editing::new_id;
use crate::panel::PlanetEditor;

/// How long a call waits for the thread that draws, and for a file to be read.
const WAIT: Duration = Duration::from_secs(10);
const LOOK: Duration = Duration::from_millis(50);
/// Places in one question.
const MOST_PLACES: usize = 10_000;
/// Files with the same name in one folder.
const MOST_COPIES: u32 = 1000;

/// The tools, for the plugin's root crate to add.
pub fn all(origin: &'static str) -> [McpToolRegistration; 3] {
    [
        McpToolRegistration {
            origin,
            name: "planet_describe",
            title: "Describe a planet file",
            description: "What a .planet file is like, with changes in an open tab that are not saved yet: name, seed, main_color (#rrggbb), sea (share of the planet below the sea, 0 to 1), is_painted, mean_c, equator_c and pole_c (warmth at sea level), air, gravity_m_s2, design_radius_km. With `directions` also heights_m: how high the ground is there above the planet's radius, in metres. Changes nothing.",
            input_schema: r##"{"type":"object","properties":{"path":{"type":"string","description":"The .planet file, absolute or relative to the project."},"radius_km":{"type":"number","description":"The radius it is used at. Leave it out for the one it was made at."},"seed":{"type":"integer","minimum":0,"description":"Another seed than the file's, as a level can give one. Leave it out, or 0, for the file's own."},"directions":{"type":"array","maxItems":10000,"items":{"type":"array","items":{"type":"number"},"minItems":3,"maxItems":3},"description":"Places as directions [x, y, z] from the middle of the planet in its own frame, north along +Y. Any length."}},"required":["path"]}"##,
            annotations: Annotations::READ_ONLY,
            call: |text| answer(describe_file(&Asked::new(text))),
        },
        McpToolRegistration {
            origin,
            name: "planet_create",
            title: "Create a planet file",
            description: "Make a new .planet file from one of the starting planets. Never writes over a file: if there is one of that name, the new one gets a number. Answers with `path`, the full path, and `asset`, the same from the project's folder. Open it with editor_open_file.",
            input_schema: r#"{"type":"object","properties":{"path":{"type":"string","description":"Where, relative to the project, such as assets/planets/Veyra.planet. Folders are made."},"start":{"type":"string","enum":["temperate","desert","ice","ocean","volcanic","barren_moon","surprise","empty"],"description":"The planet to begin from."},"name":{"type":"string","description":"The planet's name. Leave it out for that of the file."},"seed":{"type":"integer","minimum":0,"description":"For other land than the starting planet has."},"radius_km":{"type":"number","description":"The radius it is made for. Mountains too high for it are lowered."}},"required":["path","start"]}"#,
            annotations: Annotations::WRITES,
            call: |text| answer(create_file(&Asked::new(text))),
        },
        McpToolRegistration {
            origin,
            name: "planet_set_climate",
            title: "Set how warm a planet is",
            description: "Give a .planet file another mean warmth at sea level. Equator and poles move by the same amount. Opens the file in the planet editor and changes it there as one step to undo; it is not saved. Answers with mean_c, equator_c and pole_c as they are now, and before_c, the mean before.",
            input_schema: r#"{"type":"object","properties":{"path":{"type":"string","description":"The .planet file, absolute or relative to the project."},"mean_c":{"type":"number","description":"The new mean, in degrees Celsius."}},"required":["path","mean_c"]}"#,
            annotations: Annotations::WRITES_IDEMPOTENT,
            call: |text| answer(change_climate(&Asked::new(text))),
        },
    ]
}

/// What `planet_describe` does.
pub fn describe(wanted: &Value) -> Result<Value, String> {
    describe_file(&Asked::of(wanted))
}

/// What `planet_create` does.
pub fn create(wanted: &Value) -> Result<Value, String> {
    create_file(&Asked::of(wanted))
}

/// What `planet_set_climate` does. Never on the thread that draws: it waits for it.
pub fn set_climate(wanted: &Value) -> Result<Value, String> {
    change_climate(&Asked::of(wanted))
}

fn answer(said: Result<Value, String>) -> ToolResult {
    match said {
        Ok(value) => ToolResult::json(&value),
        Err(why) => ToolResult::error(why),
    }
}

/// What came with a call.
struct Asked(Map<String, Value>);

impl Asked {
    fn new(text: &str) -> Self {
        Self::of(&serde_json::from_str::<Value>(text).unwrap_or_default())
    }

    fn of(value: &Value) -> Self {
        Self(value.as_object().cloned().unwrap_or_default())
    }

    fn text(&self, key: &str) -> Option<&str> {
        let text = self.0.get(key).and_then(Value::as_str).map(str::trim);
        text.filter(|text| !text.is_empty())
    }

    fn path(&self) -> Result<&str, String> {
        let path = self.text("path").ok_or("Say which file with `path`.")?;
        if library::is_planet_file(Path::new(path)) {
            Ok(path)
        } else {
            Err(format!("{path} is not a .{EXTENSION} file."))
        }
    }

    /// `None` when it is left out.
    fn number(&self, key: &str) -> Result<Option<f64>, String> {
        match self.0.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(value) => match value.as_f64().filter(|number| number.is_finite()) {
                Some(number) => Ok(Some(number)),
                None => Err(format!("`{key}` must be a number.")),
            },
        }
    }

    fn radius_m(&self) -> Result<Option<f64>, String> {
        match self.number("radius_km")? {
            Some(km) if km <= 0.0 => Err("`radius_km` must be more than 0.".to_owned()),
            km => Ok(km.map(|km| km * 1000.0)),
        }
    }

    /// `None` for the file's own.
    fn seed(&self) -> Result<Option<u64>, String> {
        match self.0.get("seed") {
            None | Some(Value::Null) => Ok(None),
            Some(value) => {
                let seed = value.as_u64().ok_or("`seed` must be a whole number.")?;
                Ok(Some(seed).filter(|seed| *seed != 0))
            }
        }
    }

    fn directions(&self) -> Result<Option<Vec<DVec3>>, String> {
        let Some(value) = self.0.get("directions").filter(|value| !value.is_null()) else {
            return Ok(None);
        };
        let all = serde_json::from_value::<Vec<[f64; 3]>>(value.clone());
        let all = all.map_err(|error| format!("`directions`: {error}"))?;
        if all.len() > MOST_PLACES {
            return Err(format!("Ask for at most {MOST_PLACES} places at once."));
        }
        let ways = all.into_iter().map(|way| {
            let way = DVec3::from_array(way).try_normalize();
            way.ok_or_else(|| "A direction must not be 0, 0, 0.".to_owned())
        });
        ways.collect::<Result<Vec<_>, _>>().map(Some)
    }
}

fn describe_file(asked: &Asked) -> Result<Value, String> {
    profiling::profile_scope!("Terrain::describe");
    let path = library::path_of(asked.path()?);
    let recipe = match library::unsaved(&path) {
        Some(recipe) => recipe,
        None => disk::open(&path)
            .map_err(|why| format!("{} cannot be read: {why}", path.display()))?
            .0
            .recipe
            .into(),
    };
    let directions = asked.directions()?;
    let radius = asked.radius_m()?.unwrap_or(recipe.design_radius_m);
    let ground = Ground::new(&recipe, radius, asked.seed()?);
    Ok(told(&recipe, &ground, directions.as_deref()))
}

fn told(recipe: &Recipe, ground: &Ground, directions: Option<&[DVec3]>) -> Value {
    let about = About::of(recipe, ground);
    let [red, green, blue] = about.color.0;
    let mut out = json!({
        "name": recipe.name,
        "seed": recipe.seed,
        "main_color": format!("#{red:02x}{green:02x}{blue:02x}"),
        "sea": about.sea,
        "is_painted": about.is_painted,
        "mean_c": about::mean_c(&recipe.climate),
        "equator_c": recipe.climate.equator_c,
        "pole_c": recipe.climate.pole_c,
        "air": recipe.air,
        "gravity_m_s2": recipe.gravity_m_s2,
        "design_radius_km": recipe.design_radius_m / 1000.0,
    });
    if let Some(directions) = directions {
        let mut samples = vec![Sample::default(); directions.len()];
        ground.samples(directions, &mut samples);
        let heights = samples.iter().map(|sample| sample.height_m);
        out["heights_m"] = heights.collect();
    }
    out
}

fn create_file(asked: &Asked) -> Result<Value, String> {
    let asset = asked.path()?.replace('\\', "/");
    let project = engine_state::get_project_path().ok_or("Open a project first.")?;
    let parts = asset.split('/');
    // Only below the project: a path from elsewhere must not lead out of it.
    if asset.contains(':')
        || parts
            .clone()
            .any(|part| part.is_empty() || part.chars().all(|c| c == '.'))
    {
        return Err("Give a path that starts at the project's folder.".to_owned());
    }
    let start = asked.text("start").unwrap_or_default();
    let start = Start::ALL.into_iter().find(|known| known.id() == start);
    let start = start.ok_or_else(|| {
        let known: Vec<_> = Start::ALL.iter().map(|start| start.id()).collect();
        format!("`start` must be one of: {}.", known.join(", "))
    })?;
    let (radius, seed) = (asked.radius_m()?, asked.seed()?);
    let stem = asset.rsplit('/').next().unwrap_or_default();
    let stem = &stem[..stem.len() - EXTENSION.len() - 1];
    let mut recipe = start.recipe(seed.unwrap_or_default());
    recipe.id = new_id();
    recipe.name = asked.text("name").unwrap_or(stem).to_owned();
    recipe.seed = seed.unwrap_or(recipe.seed);
    if let Some(radius) = radius {
        starts::resize(&mut recipe, radius);
    }
    let text = cosmos_planet::to_text(&recipe).map_err(|error| error.to_string())?;
    let base = &asset[..asset.len() - EXTENSION.len() - 1];
    for copy in 1..=MOST_COPIES {
        let asset = if copy == 1 {
            format!("{base}.{EXTENSION}")
        } else {
            format!("{base} {copy}.{EXTENSION}")
        };
        let path = PathBuf::from(&project).join(&asset);
        if virtual_fs::exists(&path).map_err(|error| error.to_string())? {
            continue;
        }
        virtual_fs::create_file(&path, text.as_bytes()).map_err(|error| error.to_string())?;
        return Ok(json!({ "path": path.to_string_lossy(), "asset": asset }));
    }
    Err(format!("There are too many files called {stem}."))
}

/// The tabs that were opened. Closed ones are let go of when the next one opens.
#[derive(Default)]
struct Tabs(Vec<WeakEntity<PlanetEditor>>);

impl Global for Tabs {}

/// Lets the tools find a new tab.
pub(crate) fn remember(cx: &mut Context<PlanetEditor>) {
    let tab = cx.weak_entity();
    let tabs = &mut cx.default_global::<Tabs>().0;
    tabs.retain(|tab| tab.upgrade().is_some());
    tabs.push(tab);
}

fn tab_of(path: &Path, cx: &App) -> Option<Entity<PlanetEditor>> {
    let tabs = cx.try_global::<Tabs>()?.0.iter().rev();
    let mut open = tabs.filter_map(WeakEntity::upgrade);
    open.find(|tab| library::is_same_file(tab.read(cx).document.read(cx).path(), path))
}

fn change_climate(asked: &Asked) -> Result<Value, String> {
    let path = library::path_of(asked.path()?);
    let mean = asked
        .number("mean_c")?
        .ok_or("Say how warm with `mean_c`.")?;
    show_tab(&path)?;
    let started = Instant::now();
    loop {
        let file = path.clone();
        let done = ui_call::call(WAIT, move |cx| {
            let tab = tab_of(&file, cx)?;
            tab.update(cx, |tab, cx| tab.take_climate(mean, cx))
        })?;
        match done {
            Some(done) => return done,
            // It is still being read.
            None if started.elapsed() < WAIT => std::thread::sleep(LOOK),
            None => return Err(format!("{} did not open.", path.display())),
        }
    }
}

/// Goes to the tab of a file of any kind, or opens one, which is there a moment
/// later. Not for the thread that draws.
///
/// The editor's own tool for this, `editor_open_file`, cannot be used: a plugin that
/// is a library of its own finds only the tools of plugins.
pub fn show_tab(path: &Path) -> Result<(), String> {
    if !virtual_fs::exists(path).unwrap_or(false) {
        return Err(format!("{} does not exist", path.display()));
    }
    let path = path.to_path_buf();
    ui_call::call(WAIT, move |cx| {
        // Only the window with the tabs knows what to do with it.
        for window in cx.windows() {
            let open = OpenFile { path: path.clone() };
            let _ = window.update(cx, |_, window, cx| {
                window.dispatch_action(Box::new(open), cx);
            });
        }
    })
}

impl PlanetEditor {
    /// `None` while the file is still being read.
    fn take_climate(&mut self, mean: f64, cx: &mut Context<Self>) -> Option<Result<Value, String>> {
        let (state, recipe) = {
            let document = self.document.read(cx);
            (document.state().clone(), document.recipe().clone())
        };
        match state {
            State::Reading => return None,
            State::Failed(why) => return Some(Err(format!("The planet cannot be read: {why}"))),
            State::Ready if starts::is_new(&recipe) => {
                let why = "This planet is still empty. Choose one to start from first.";
                return Some(Err(why.to_owned()));
            }
            State::Ready => {}
        }
        self.finish_typing(cx);
        let before = about::mean_c(&recipe.climate);
        let what = t!("Terrain.Undo.Climate").to_string();
        let now = self.edit(what, cx, |recipe| {
            about::set_mean_c(recipe, mean);
            recipe.climate.clone()
        })?;
        Some(Ok(json!({
            "before_c": before,
            "mean_c": about::mean_c(&now),
            "equator_c": now.equator_c,
            "pole_c": now.pole_c,
        })))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asked(value: Value) -> Asked {
        Asked::new(&value.to_string())
    }

    #[test]
    fn the_tools_have_schemas_and_names_of_their_own() {
        for tool in all("test") {
            assert!(tool.name.starts_with("planet_"));
            let schema: Value = serde_json::from_str(tool.input_schema).expect(tool.name);
            for key in schema["required"].as_array().expect("a list") {
                assert!(schema["properties"][key.as_str().expect("a key")].is_object());
            }
        }
        let [_, create, _] = all("test");
        let schema: Value = serde_json::from_str(create.input_schema).expect("reads");
        let known: Vec<_> = Start::ALL.iter().map(|start| json!(start.id())).collect();
        assert_eq!(schema["properties"]["start"]["enum"], json!(known));
    }

    #[test]
    fn a_planet_is_described_with_the_ground_at_places() {
        let recipe = Start::Temperate.recipe(0);
        let ground = Ground::new(&recipe, 500_000.0, None);
        let ways = asked(json!({ "directions": [[0, 5, 0], [1, 0, 0]] }));
        let ways = ways.directions().expect("reads").expect("two");
        let told = told(&recipe, &ground, Some(&ways));
        let mut samples = [Sample::default(), Sample::default()];
        ground.samples(&[DVec3::Y, DVec3::X], &mut samples);
        assert_eq!(told["heights_m"], json!(samples.map(|it| it.height_m)));
        assert_eq!(told["main_color"].as_str().map(str::len), Some(7));
        assert!(
            told["sea"]
                .as_f64()
                .is_some_and(|sea| (0.2..0.9).contains(&sea))
        );
    }

    #[test]
    fn mistakes_in_a_call_are_said() {
        assert!(asked(json!({})).path().is_err());
        assert!(asked(json!({ "path": "a.level" })).path().is_err());
        assert!(asked(json!({ "radius_km": 0 })).radius_m().is_err());
        assert!(asked(json!({ "seed": -1 })).seed().is_err());
        assert_eq!(asked(json!({ "seed": 0 })).seed(), Ok(None));
        assert!(
            asked(json!({ "directions": [[0, 0, 0]] }))
                .directions()
                .is_err()
        );
        assert!(
            asked(json!({ "directions": [[0, 1]] }))
                .directions()
                .is_err()
        );
        assert_eq!(asked(json!({})).directions(), Ok(None));
    }
}
