//! Where the panels are. They sit in the engine's dock, so the designer can
//! resize them, put them behind each other and close them.

use std::sync::Arc;

use gpui::{
    AnyElement, App, AppContext as _, Axis, Context, Entity, EventEmitter, FocusHandle, Focusable,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, Styled as _, Subscription,
    WeakEntity, Window, div, px,
};
use rust_i18n::t;
use ui::dock::{DockArea, DockChannel, DockItem, Panel, PanelEvent, PanelView};
use ui::workspace::Workspace;

use crate::panel::PlanetEditor;

/// Keeps these panels apart from those of other editors. The others use 0 to 24.
const CHANNEL: DockChannel = DockChannel(25);
const BIOMES_WIDTH: f32 = 230.0;
const BOTTOM_HEIGHT: f32 = 300.0;
const INSPECTOR_WIDTH: f32 = 300.0;

/// The parts of the tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Biomes,
    Presets,
    Globe,
    Chart,
    Map,
    Problems,
    Inspector,
}

/// One panel. The tab does the work: a panel only shows its part of it.
struct PartPanel {
    editor: WeakEntity<PlanetEditor>,
    part: Part,
    focus: FocusHandle,
    _follows: Option<Subscription>,
}

impl EventEmitter<PanelEvent> for PartPanel {}

impl Focusable for PartPanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Panel for PartPanel {
    fn panel_name(&self) -> &'static str {
        match self.part {
            Part::Biomes => "planet-biomes",
            Part::Presets => "planet-presets",
            Part::Globe => "planet-globe",
            Part::Chart => "planet-chart",
            Part::Map => "planet-map",
            Part::Problems => "planet-problems",
            Part::Inspector => "planet-inspector",
        }
    }

    fn title(&self, _: &Window, cx: &App) -> AnyElement {
        let problems = || {
            let editor = self.editor.upgrade();
            editor.map_or(0, |editor| editor.read(cx).problem_count())
        };
        let title = match self.part {
            Part::Biomes => t!("Terrain.Panel.Biomes"),
            Part::Presets => t!("Terrain.Panel.Presets"),
            Part::Globe => t!("Terrain.Panel.Globe"),
            Part::Chart => t!("Terrain.Panel.Chart"),
            Part::Map => t!("Terrain.Panel.Map"),
            // Seen without opening the panel.
            Part::Problems if problems() > 0 => {
                t!("Terrain.Problem.Title", count = problems())
            }
            Part::Problems => t!("Terrain.Panel.Problems"),
            Part::Inspector => t!("Terrain.Panel.Inspector"),
        };
        div().text_sm().child(title.to_string()).into_any_element()
    }

    fn inner_padding(&self, _: &App) -> bool {
        false
    }
}

impl Render for PartPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let part = self.part;
        let shown = self.editor.upgrade().map(|editor| {
            editor.update(cx, |editor, cx| match part {
                Part::Biomes => editor.biomes(window, cx),
                Part::Presets => editor.presets_part(window, cx),
                Part::Globe => editor.globe_part(window, cx),
                Part::Chart => editor.chart_part(window, cx),
                Part::Map => editor.map_part(cx),
                Part::Problems => editor.problems_part(window, cx),
                Part::Inspector => editor.inspector_part(window, cx),
            })
        });
        div().size_full().track_focus(&self.focus).children(shown)
    }
}

/// The biomes above the presets on the left, the globe with the chart and the map
/// below it, and the inspector on the right. The problems are behind the map. A
/// preset is one biome, so it only has the globe and the inspector.
fn arrange(
    editor: &WeakEntity<PlanetEditor>,
    area: &Entity<DockArea>,
    is_preset: bool,
    window: &mut Window,
    cx: &mut App,
) {
    let dock = area.downgrade();
    let tabs = |parts: &[Part], window: &mut Window, cx: &mut App| {
        let panel = |part: &Part| -> Arc<dyn PanelView> {
            Arc::new(cx.new(|cx| {
                PartPanel {
                    editor: editor.clone(),
                    part: *part,
                    focus: cx.focus_handle(),
                    _follows: editor
                        .upgrade()
                        .map(|editor| cx.observe(&editor, |_, _, cx| cx.notify())),
                }
            }))
        };
        let panels = parts.iter().map(panel).collect();
        DockItem::tabs(panels, Some(0), &dock, window, cx)
    };
    let globe = tabs(&[Part::Globe], window, cx);
    let inspector = tabs(&[Part::Inspector], window, cx);
    area.update(cx, |area, cx| {
        area.set_center(globe, window, cx);
        area.set_right_dock(inspector, Some(px(INSPECTOR_WIDTH)), true, window, cx);
    });
    if is_preset {
        return;
    }
    let biomes = tabs(&[Part::Biomes], window, cx);
    let presets = tabs(&[Part::Presets], window, cx);
    let chart = tabs(&[Part::Chart], window, cx);
    let map = tabs(&[Part::Map, Part::Problems], window, cx);
    let left = DockItem::split(Axis::Vertical, vec![biomes, presets], &dock, window, cx);
    let bottom = DockItem::split(Axis::Horizontal, vec![chart, map], &dock, window, cx);
    area.update(cx, |area, cx| {
        area.set_left_dock(left, Some(px(BIOMES_WIDTH)), true, window, cx);
        area.set_bottom_dock(bottom, Some(px(BOTTOM_HEIGHT)), true, window, cx);
    });
}

impl PlanetEditor {
    /// The dock with every panel, built when it is first shown.
    pub fn dock(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<Workspace> {
        if let Some(workspace) = &self.workspace {
            return workspace.clone();
        }
        let workspace =
            cx.new(|cx| Workspace::new_with_channel("planet-workspace", CHANNEL, window, cx));
        let area = workspace.read(cx).dock_area().clone();
        let is_preset = self.is_preset(cx);
        arrange(&cx.entity().downgrade(), &area, is_preset, window, cx);
        self.workspace = Some(workspace.clone());
        workspace
    }

    /// Puts the panels back where they were at first.
    pub fn reset_layout(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(workspace) = &self.workspace {
            let area = workspace.read(cx).dock_area().clone();
            let is_preset = self.is_preset(cx);
            arrange(&cx.entity().downgrade(), &area, is_preset, window, cx);
            // The panel that had the keys is gone.
            window.focus(&self.focus_handle(cx), cx);
        }
    }
}
