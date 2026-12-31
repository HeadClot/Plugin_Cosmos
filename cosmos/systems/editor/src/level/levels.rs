//! The levels that are open in the editor.
//!
//! The editor has a list of its own (`ai_sessions::open_editors`), but a plugin that
//! is a library sees an empty copy of it. What reaches every plugin is an
//! `Interaction`: the editor asks it about each open level many times a second, and
//! hands it the level when it has something to do. [`has_work`] and [`do_work`] are
//! that interaction. It never becomes a step to undo by itself.

use engine_backend::scene::SharedScene;
use rust_i18n::t;
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::Duration;
use ui_level_editor::LevelEditorState;

/// How long work waits for its level. A closed level never takes it.
const WAIT: Duration = Duration::from_secs(10);

type Work = Box<dyn FnOnce(&mut LevelEditorState) + Send>;

struct Open {
    scene: Weak<<SharedScene as std::ops::Deref>::Target>,
    work: Vec<Work>,
}

static OPEN: Mutex<Vec<Open>> = Mutex::new(Vec::new());

fn open_now() -> MutexGuard<'static, Vec<Open>> {
    OPEN.lock().unwrap_or_else(PoisonError::into_inner)
}

/// An open level.
#[derive(Clone)]
pub(super) struct Level(SharedScene);

impl Level {
    /// The level that `state` has open.
    pub(super) fn of(state: &LevelEditorState) -> Self {
        let level = Self(state.scene.shared_scene());
        level.entry(&mut open_now());
        level
    }

    /// What is in it. Its lock may be held for long, so never wait for it while drawing.
    pub(super) fn scene(&self) -> &SharedScene {
        &self.0
    }

    /// Does `work` in the level and waits for the result. Not for the thread that draws,
    /// which is the one that does it.
    pub(super) fn with<T: Send + 'static>(
        &self,
        work: impl FnOnce(&mut LevelEditorState) -> T + Send + 'static,
    ) -> Result<T, String> {
        let (done, result) = channel();
        let work: Work = Box::new(move |state| {
            // Nobody waits any more after `WAIT`.
            let _ = done.send(work(state));
        });
        self.entry(&mut open_now()).work.push(work);
        let result = result.recv_timeout(WAIT);
        result.map_err(|_| t!("Orrery.Level.Closed").to_string())
    }

    fn entry<'a>(&self, open: &'a mut Vec<Open>) -> &'a mut Open {
        let place = open.iter().position(|open| is_it(open, &self.0));
        let place = place.unwrap_or_else(|| {
            open.retain(|open| open.scene.strong_count() > 0);
            open.push(Open {
                scene: Arc::downgrade(&self.0),
                work: Vec::new(),
            });
            open.len() - 1
        });
        &mut open[place]
    }
}

fn is_it(open: &Open, scene: &SharedScene) -> bool {
    std::ptr::eq(open.scene.as_ptr(), Arc::as_ptr(scene))
}

/// Every open level, oldest first.
pub(super) fn levels() -> Vec<Level> {
    let open = open_now();
    let scenes = open.iter().filter_map(|open| open.scene.upgrade());
    scenes.map(Level).collect()
}

/// Whether something waits for the level in `state`. The editor asks all the time,
/// which is how a level gets on the list.
pub fn has_work(state: &LevelEditorState) -> bool {
    let level = Level(state.scene.shared_scene());
    let waits = !level.entry(&mut open_now()).work.is_empty();
    waits
}

/// Does what waits for the level in `state`. `before_undo`: the editor is about to undo
/// a step, which must not be one that comes only now.
pub fn do_work(state: &mut LevelEditorState, before_undo: bool) {
    if before_undo {
        return;
    }
    let level = Level(state.scene.shared_scene());
    let work = std::mem::take(&mut level.entry(&mut open_now()).work);
    for work in work {
        work(state);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_level_is_on_the_list_once_and_until_it_closes() {
        let scene: SharedScene = Arc::new(engine_backend::scene::new_scene().into());
        let level = Level(Arc::clone(&scene));
        let here = |level: &Level| {
            let same = |other: &&Level| Arc::ptr_eq(&other.0, &level.0);
            levels().iter().filter(same).count()
        };
        assert_eq!(here(&level), 0);
        level.entry(&mut open_now());
        level.entry(&mut open_now()).work.push(Box::new(|_| ()));
        assert_eq!(here(&level), 1);
        assert_eq!(level.entry(&mut open_now()).work.len(), 1);

        let gone = Arc::as_ptr(&scene);
        drop((level, scene));
        assert!(levels().iter().all(|other| Arc::as_ptr(&other.0) != gone));
    }
}
