//! Opens files in tabs of the editor, for buttons and menus that have no window
//! of their own at hand.
//!
//! The editor goes to the tab that has the file already, or makes one. Asking for it
//! must not be done on the thread that draws, so each request gets a short thread.

use crate::{assistant, planets, StarSystemEditor};
use cosmos_system::BodyId;
use cosmos_system_component::library;
use editor_task_queue::{spawn_thread, ThreadRole, ThreadSpec};
use gpui::{AnyView, App, AppContext as _, Context, Empty, IntoElement, Render, Window};
use std::path::Path;
use std::time::{Duration, Instant};
use ui::notification::Notification;
use ui::{ContextModal as _, Root};
use ui_common::ui_call;

/// How long the thread that draws may take for something small.
const WAIT: Duration = Duration::from_secs(10);
/// How often to look for a tab that is being made.
const LOOK: Duration = Duration::from_millis(50);

/// An item of the status bar with nothing in it. It is made with every window of the
/// editor, and that is what it is for: from then on [`ui_call`] reaches the window,
/// also before the first tab of the plugin is open.
struct Bridge;

impl Render for Bridge {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Empty
    }
}

/// See [`Bridge`].
pub fn bridge(cx: &mut App) -> AnyView {
    ui_call::install(cx);
    cx.new(|_| Bridge).into()
}

/// Shows a solar system on its map, with `body` picked. `file` is a full path or
/// one that starts at the project's folder.
pub(crate) fn open_map(file: String, body: Option<BodyId>) {
    on_a_thread(move || {
        show_tab(Path::new(&file))?;
        body.map_or(Ok(()), |body| {
            in_tab(file, move |tab, cx| tab.pick_when_open(body.clone(), cx))
        })
    });
}

/// Shows the map of a system with the card that chooses where `body` leads.
pub(crate) fn pick_again(file: String, body: BodyId) {
    on_a_thread(move || {
        show_tab(Path::new(&file))?;
        in_tab(file, move |tab, cx| tab.pick_again(body.clone(), cx))
    });
}

/// Does `work` in the tab of `file`, once that is there.
fn in_tab(
    file: String,
    work: impl Fn(&mut StarSystemEditor, &mut Context<StarSystemEditor>) + Clone + Send + 'static,
) -> Result<(), String> {
    let path = library::path_of(&file);
    let started = Instant::now();
    loop {
        let (path, work) = (path.clone(), work.clone());
        let done = ui_call::call(WAIT, move |cx| {
            let tab = assistant::tab_of(&path, cx)?;
            tab.update(cx, |tab, cx| work(tab, cx));
            Some(())
        })?;
        if done.is_some() {
            return Ok(());
        }
        if started.elapsed() > WAIT {
            return Err(format!("{file} did not open."));
        }
        std::thread::sleep(LOOK);
    }
}

/// Does `work` beside the thread that draws. Says why when it fails.
pub(crate) fn on_a_thread(work: impl FnOnce() -> Result<(), String> + Send + 'static) {
    let spec = ThreadSpec::new("orrery-open", ThreadRole::Io).owner("orrery");
    let started = spawn_thread(spec, move || {
        if let Err(why) = work() {
            tell_now(why);
        }
    });
    if let Err(error) = started {
        tracing::warn!("orrery could not start a thread: {error}");
    }
}

/// Goes to the tab of `file`, or opens one. Not for the thread that draws.
pub(crate) fn show_tab(file: &Path) -> Result<(), String> {
    planets::show_tab(&library::path_of(&file.to_string_lossy()))
}

/// Shows a message in a corner of the editor, from any thread.
pub(crate) fn tell(message: String) {
    on_a_thread(move || {
        tell_now(message);
        Ok(())
    });
}

fn tell_now(message: String) {
    tracing::info!("orrery: {message}");
    let _ = ui_call::call(WAIT, move |cx: &mut App| {
        // The window in use, or else the main one. Small windows of other kinds
        // cannot show messages.
        let windows = cx.active_window().into_iter().chain(cx.windows());
        let window = windows
            .filter_map(|window| window.downcast::<Root>())
            .next();
        if let Some(window) = window {
            let _ = window.update(cx, |_, window, cx| {
                // Later: the window is being changed right now.
                window.defer(cx, |window, cx| {
                    window.push_notification(Notification::info(message), cx);
                });
            });
        }
    });
}
