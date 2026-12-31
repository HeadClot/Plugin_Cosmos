//! Opens files in tabs of the editor, from anywhere.
//!
//! The editor's own tool for this, `editor_open_file`, cannot be used: a plugin that
//! is a library of its own finds only the tools of plugins. The window opens a file
//! when [`OpenFile`] comes up from something in it, and [`Bridge`] is that something.

use std::path::Path;
use std::time::Duration;

use engine_fs::virtual_fs;
use gpui::{
    AnyView, AnyWindowHandle, App, AppContext as _, Context, FocusHandle, Global,
    InteractiveElement as _, IntoElement, Render, WeakEntity, Window, div,
};
use plugin_editor_api::OpenFile;
use ui_common::ui_call;

/// How long a call waits for the thread that draws.
const WAIT: Duration = Duration::from_secs(10);

/// An item of the status bar with nothing in it. It is made with every window of the
/// editor, so [`ui_call`] reaches the window before the first tab of the plugin is
/// open, and files can be opened whatever has the focus.
struct Bridge {
    place: FocusHandle,
    window: Option<AnyWindowHandle>,
}

impl Render for Bridge {
    fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.window = Some(window.window_handle());
        div().track_focus(&self.place)
    }
}

#[derive(Default)]
struct Bridges(Vec<WeakEntity<Bridge>>);

impl Global for Bridges {}

/// See [`Bridge`].
pub fn bridge(cx: &mut App) -> AnyView {
    ui_call::install(cx);
    let bridge = cx.new(|cx| Bridge {
        place: cx.focus_handle(),
        window: None,
    });
    let all = &mut cx.default_global::<Bridges>().0;
    all.retain(|bridge| bridge.upgrade().is_some());
    all.push(bridge.downgrade());
    bridge.into()
}

/// Goes to the tab of a file of any kind, or opens one, which is there a moment
/// later. Not for the thread that draws.
pub fn show_tab(path: &Path) -> Result<(), String> {
    if !virtual_fs::exists(path).unwrap_or(false) {
        return Err(format!("{} does not exist", path.display()));
    }
    let open = OpenFile {
        path: path.to_path_buf(),
    };
    let sent = ui_call::call(WAIT, move |cx| {
        let bridges = cx.try_global::<Bridges>().into_iter();
        let bridges = bridges.flat_map(|all| all.0.iter().filter_map(WeakEntity::upgrade));
        let mut places = bridges.filter_map(|bridge| {
            let bridge = bridge.read(cx);
            Some((bridge.window?, bridge.place.clone()))
        });
        let Some((window, place)) = places.next() else {
            return false;
        };
        let sent = window.update(cx, |_, window, cx| place.dispatch_action(&open, window, cx));
        sent.is_ok()
    })?;
    if sent {
        Ok(())
    } else {
        Err("This editor has no window to open a tab in.".to_owned())
    }
}
