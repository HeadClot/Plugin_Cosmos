//! The open file: the planet in it, its steps to undo, and whether it is saved.
//!
//! Panels observe the [`Document`]. [`Document::revision`] goes up with every
//! other planet, so that a panel can tell a new planet from another message.
//!
//! One task at a time works on the file. What is asked for meanwhile is done
//! after it, so a save never crosses a read.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use cosmos_planet::{FileNote, Loaded, Recipe};
use cosmos_planet_component::library;
use editor_task_queue::{TaskDescription, TaskDuration};
use gpui::{AnyWindowHandle, App, Context, SharedString, Subscription, Task, Window};
use plugin_editor_api::undo::lock;
use plugin_editor_api::{
    DocumentId, EditsAsset, OpenAssetState, SharedHistory, UndoEntry, UndoService, track_asset,
};
use rust_i18n::t;
use ui::notification::Notification;
use ui::{ContextModal as _, Root};
use ui_common::in_task::InTask as _;

use crate::disk::{self, Look, Print, Saved};

/// Files are often written in a few steps. This long after the first, it is
/// looked at once.
const SETTLE: Duration = Duration::from_millis(150);

/// One step to undo: the planet before it and after it.
pub(crate) struct Step {
    label: SharedString,
    before: Arc<Recipe>,
    after: Arc<Recipe>,
    /// Steps in a row with the same name of a value are one.
    merge: Option<SharedString>,
}

impl UndoEntry for Step {
    fn label(&self) -> String {
        self.label.to_string()
    }

    fn merge(&mut self, next: &Self) -> bool {
        let same = self.merge.is_some() && self.merge == next.merge;
        if same {
            self.after = next.after.clone();
        }
        same
    }

    /// Only strokes take room worth counting.
    fn bytes(&self) -> usize {
        let points = self.after.strokes.iter().map(|stroke| stroke.path.len());
        points.sum::<usize>() * size_of::<[i32; 3]>()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum State {
    Reading,
    /// Why the file could not be read. It is never written over.
    Failed(String),
    Ready,
}

/// Somebody else changed the file while there were unsaved changes.
#[derive(Clone, Copy)]
struct Outside {
    print: Print,
    /// It was found while saving, so keeping this version saves at once.
    saving: bool,
}

pub(crate) struct Document {
    path: PathBuf,
    state: State,
    recipe: Arc<Recipe>,
    revision: u64,
    notes: Vec<FileNote>,
    /// The editor's Edit menu sees it too.
    history: SharedHistory<Step>,
    /// The file as it was when it was last read or written.
    base: Option<Print>,
    /// The planet is not in the file, whatever the history says.
    unwritten: bool,
    /// There is no file any more.
    gone: bool,
    /// Why the last save failed.
    save_problem: Option<String>,
    outside: Option<Outside>,
    /// What works on the file now.
    job: Option<Task<()>>,
    saving: bool,
    save_again: bool,
    look_again: bool,
    /// Where messages are shown.
    window: Option<AnyWindowHandle>,
    _watching: Task<()>,
    _events: [Subscription; 2],
}

fn short(name: String) -> TaskDescription {
    TaskDescription::new(name, "terrain", TaskDuration::Short)
}

/// The window, if it is of the kind that can show messages.
fn for_messages(window: &Window) -> Option<AnyWindowHandle> {
    let window = window.window_handle();
    window.downcast::<Root>().map(|_| window)
}

impl Document {
    /// Starts reading the file. For [`gpui::AppContext::new`].
    pub fn open(
        path: PathBuf,
        undo: Option<&UndoService>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let history = SharedHistory::<Step>::default();
        if let Some(undo) = undo {
            undo.adopt(&DocumentId::for_path(&path), &history);
        }
        let events = [
            // Not every change is reported, such as one outside the project.
            cx.observe_window_activation(window, |this, window, cx| {
                if window.is_window_active() {
                    this.look(cx);
                }
            }),
            cx.on_release(|this, _| library::drop_unsaved(&this.path)),
        ];
        let mut this = Self {
            path,
            state: State::Reading,
            recipe: Arc::default(),
            revision: 0,
            notes: Vec::new(),
            history,
            base: None,
            unwritten: false,
            gone: false,
            save_problem: None,
            outside: None,
            job: None,
            saving: false,
            save_again: false,
            look_again: false,
            window: for_messages(window),
            _watching: Self::watch(cx),
            _events: events,
        };
        this.read(cx);
        track_asset(cx);
        this
    }

    pub fn state(&self) -> &State {
        &self.state
    }

    pub fn is_ready(&self) -> bool {
        self.state == State::Ready
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Whether the file is a preset, shown on a planet made for it.
    pub fn is_preset(&self) -> bool {
        disk::is_preset(&self.path)
    }

    /// The name of the file.
    pub fn name(&self) -> SharedString {
        let name = self.path.file_name().unwrap_or_default();
        name.to_string_lossy().into_owned().into()
    }

    /// The planet as it is now. Before the file is read, an empty one.
    pub fn recipe(&self) -> &Arc<Recipe> {
        &self.recipe
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// What was unusual about the file when it was read.
    pub fn notes(&self) -> &[FileNote] {
        &self.notes
    }

    /// Whether closing the tab now would lose something.
    pub fn is_unsaved(&self) -> bool {
        self.is_ready()
            && (self.unwritten || self.gone || self.saving || lock(&self.history).is_dirty())
    }

    /// Whether somebody else's version waits for [`Self::keep_mine`] or
    /// [`Self::load_theirs`].
    pub fn is_outside(&self) -> bool {
        self.outside.is_some()
    }

    /// Makes `recipe` the planet, as one step to undo that is called `what`.
    ///
    /// With `merge`, the name of the value that changes, it joins the step before
    /// it if that has the same name: a value that is dragged is one step. Call
    /// [`Self::end_merge`] when the drag ends.
    pub fn change(
        &mut self,
        what: impl Into<SharedString>,
        recipe: Recipe,
        merge: Option<SharedString>,
        cx: &mut Context<Self>,
    ) {
        if !self.is_ready() || recipe == *self.recipe {
            return;
        }
        let after = Arc::new(recipe);
        let merges = merge.is_some();
        let mut history = lock(&self.history);
        history.push(Step {
            label: what.into(),
            before: self.recipe.clone(),
            after: after.clone(),
            merge,
        });
        if !merges {
            history.seal();
        }
        drop(history);
        self.show(after, cx);
    }

    /// The next change is a step of its own.
    pub fn end_merge(&mut self) {
        lock(&self.history).seal();
    }

    pub fn can_undo(&self) -> bool {
        lock(&self.history).can_undo()
    }

    pub fn can_redo(&self) -> bool {
        lock(&self.history).can_redo()
    }

    pub fn undo(&mut self, cx: &mut Context<Self>) {
        let mut recipe = None;
        lock(&self.history).undo(|step| {
            recipe = Some(step.before.clone());
            true
        });
        if let Some(recipe) = recipe {
            self.show(recipe, cx);
        }
    }

    pub fn redo(&mut self, cx: &mut Context<Self>) {
        let mut recipe = None;
        lock(&self.history).redo(|step| {
            recipe = Some(step.after.clone());
            true
        });
        if let Some(recipe) = recipe {
            self.show(recipe, cx);
        }
    }

    fn show(&mut self, recipe: Arc<Recipe>, cx: &mut Context<Self>) {
        self.recipe = recipe;
        self.revision += 1;
        self.share();
        cx.notify();
    }

    /// Lets levels show the planet as it is here, for as long as the file does
    /// not hold it.
    fn share(&self) {
        if self.is_preset() {
            return; // No level shows it.
        }
        if self.is_unsaved() {
            library::show_unsaved(&self.path, self.recipe.clone());
        } else {
            library::drop_unsaved(&self.path);
        }
    }

    /// Reads the file, at first and after that failed.
    pub fn read(&mut self, cx: &mut Context<Self>) {
        if self.job.is_some() || self.is_ready() {
            return;
        }
        self.state = State::Reading;
        cx.notify();
        let path = self.path.clone();
        self.job = Some(cx.in_task(
            short(t!("Terrain.Task.Read", name = self.name()).to_string()),
            move |_| disk::open(&path),
            |this, opened, cx| {
                match opened {
                    Ok((loaded, print)) => {
                        this.state = State::Ready;
                        this.base = Some(print);
                        this.notes = loaded.notes;
                        this.show(Arc::new(loaded.recipe), cx);
                    }
                    Err(why) => this.state = State::Failed(why),
                }
                this.job_done(cx);
            },
        ));
    }

    /// Writes the planet to the file.
    pub fn save(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.window = for_messages(window).or(self.window);
        self.start_saving(cx);
    }

    fn start_saving(&mut self, cx: &mut Context<Self>) {
        if !self.is_ready() {
            return;
        }
        // What went wrong before says nothing about this save, also while it waits.
        self.save_problem = None;
        if self.job.is_some() {
            self.save_again = true;
            return;
        }
        let edited = self.is_unsaved();
        // What is changed from now on is not in the file.
        lock(&self.history).mark_saved();
        self.saving = true;
        let (path, recipe, base) = (self.path.clone(), self.recipe.clone(), self.base);
        self.job = Some(cx.in_task(
            short(t!("Terrain.Task.Save", name = self.name()).to_string()),
            move |_| disk::save(&path, &recipe, base, edited),
            |this, saved, cx| {
                this.saving = false;
                this.saved(saved, cx);
                this.job_done(cx);
            },
        ));
        cx.notify();
    }

    fn saved(&mut self, saved: Saved, cx: &mut Context<Self>) {
        match saved {
            Saved::Done(print) => {
                self.in_file(print);
                if !self.is_unsaved() && !self.is_preset() {
                    library::unsaved_was_saved(&self.path);
                }
            }
            Saved::Changed(print) => {
                self.unwritten = true;
                self.outside = Some(Outside {
                    print,
                    saving: true,
                });
            }
            Saved::Failed(why) => {
                self.unwritten = true;
                let why = t!("Terrain.File.SaveProblem", why = why).to_string();
                self.save_problem = Some(why.clone());
                self.tell(why, cx);
            }
        }
    }

    /// The file with this print holds the planet as the history last marked it.
    fn in_file(&mut self, print: Print) {
        self.base = Some(print);
        self.unwritten = false;
        self.gone = false;
        self.outside = None;
    }

    /// Does what was asked for while the last job ran.
    fn job_done(&mut self, cx: &mut Context<Self>) {
        self.job = None;
        let save = std::mem::take(&mut self.save_again);
        let look = std::mem::take(&mut self.look_again);
        // With two versions, the designer has to choose first.
        if save && self.outside.is_none() {
            // It looks for itself.
            self.start_saving(cx);
        } else if look {
            self.look(cx);
        }
        cx.notify();
    }

    /// Follows what the engine says about files.
    fn watch(cx: &mut Context<Self>) -> Task<()> {
        let mut events = engine_fs::subscribe();
        cx.spawn(async move |this, cx| {
            loop {
                // An error means that too many came at once, so one was missed.
                let mut changed = vec![events.recv().await.ok()];
                cx.background_executor().timer(SETTLE).await;
                while let Ok(event) = events.try_recv() {
                    changed.push(Some(event));
                }
                let looked = this.update(cx, |this, cx| {
                    // By name alone: a look too many costs less than knowing every
                    // way to write the path.
                    let name = this.path.file_name();
                    let ours = |event: &Option<engine_fs::FsEvent>| {
                        event
                            .as_ref()
                            .is_none_or(|event| event.path.file_name() == name)
                    };
                    if changed.iter().any(ours) {
                        this.look(cx);
                    }
                });
                if looked.is_err() {
                    break; // The tab was closed.
                }
            }
        })
    }

    /// Looks whether somebody else changed the file. Without unsaved changes their
    /// version is taken over, else the designer is asked.
    pub fn look(&mut self, cx: &mut Context<Self>) {
        if self.job.is_some() {
            self.look_again = true;
            return;
        }
        match self.state {
            State::Reading => return,
            // It may have been repaired.
            State::Failed(_) => return self.read(cx),
            State::Ready => {}
        }
        if self.outside.is_some() {
            return;
        }
        let (path, base) = (self.path.clone(), self.base);
        self.job = Some(cx.in_task(
            short(t!("Terrain.Task.Look", name = self.name()).to_string()),
            move |_| disk::look(&path, base),
            |this, look, cx| {
                this.looked(look, cx);
                this.job_done(cx);
            },
        ));
    }

    fn looked(&mut self, look: Result<Look, String>, cx: &mut Context<Self>) {
        match look {
            Ok(Look::Same) => self.gone = false,
            Ok(Look::Gone) => self.gone = true,
            Ok(Look::Changed(print, theirs)) => {
                self.gone = false;
                match theirs {
                    Ok(loaded) if !self.is_unsaved() => self.take_over(*loaded, print, cx),
                    // A version that cannot be read is no reason to lose this one.
                    _ => {
                        self.outside = Some(Outside {
                            print,
                            saving: false,
                        });
                    }
                }
            }
            // Out of reach at the moment: saving will tell.
            Err(_) => {}
        }
        self.share();
    }

    /// Keeps the version of this tab. The next save replaces the other one.
    pub fn keep_mine(&mut self, cx: &mut Context<Self>) {
        let Some(outside) = self.outside.take() else {
            return;
        };
        self.base = Some(outside.print);
        self.unwritten = true;
        if outside.saving {
            self.start_saving(cx);
        }
        self.share();
        cx.notify();
    }

    /// Takes over the file as it is on the disk. It is one step to undo, which
    /// brings back what was here.
    pub fn load_theirs(&mut self, cx: &mut Context<Self>) {
        if self.outside.is_none() || self.job.is_some() {
            return;
        }
        let path = self.path.clone();
        self.job = Some(cx.in_task(
            short(t!("Terrain.Task.Read", name = self.name()).to_string()),
            move |_| disk::open(&path),
            |this, opened, cx| {
                match opened {
                    Ok((loaded, print)) => this.take_over(loaded, print, cx),
                    Err(why) => {
                        this.tell(t!("Terrain.File.LoadProblem", why = why).to_string(), cx);
                    }
                }
                this.job_done(cx);
            },
        ));
    }

    fn take_over(&mut self, loaded: Loaded, print: Print, cx: &mut Context<Self>) {
        self.end_merge();
        self.change(t!("Terrain.Undo.Load").to_string(), loaded.recipe, None, cx);
        lock(&self.history).mark_saved();
        self.notes = loaded.notes;
        self.in_file(print);
        self.share();
    }

    /// Shows what went wrong, until it is clicked away.
    fn tell(&self, text: String, cx: &mut Context<Self>) {
        tracing::warn!("{}: {text}", self.path.display());
        let Some(window) = self.window else {
            return;
        };
        // Later: the window may be in the middle of something.
        cx.defer(move |cx| {
            // It may be closed by then.
            let _ = window.update(cx, |_, window, cx| {
                window.push_notification(Notification::error(text).autohide(false), cx);
            });
        });
    }
}

/// For the tools of an assistant.
impl EditsAsset for Document {
    fn asset_path(&self) -> Option<&Path> {
        Some(&self.path)
    }

    fn asset_state(&self, _: &App) -> OpenAssetState {
        match &self.state {
            State::Reading => return OpenAssetState::Reading,
            State::Failed(why) => return OpenAssetState::Unreadable(why.clone()),
            State::Ready => {}
        }
        match disk::write(&self.path, &self.recipe) {
            Ok(text) => OpenAssetState::Ready {
                text,
                saved: !self.is_unsaved() && !self.is_outside(),
                save_failed: if self.is_outside() {
                    Some(t!("Terrain.File.Outside").to_string())
                } else {
                    self.save_problem.clone()
                },
            },
            Err(why) => OpenAssetState::Unreadable(why),
        }
    }

    fn replace_asset(&mut self, text: &str, cx: &mut Context<Self>) -> Result<(), String> {
        if !self.is_ready() || self.is_outside() {
            return Err("its tab cannot save it now".to_owned());
        }
        let loaded = disk::read(&self.path, text.as_bytes().to_vec())?;
        self.end_merge();
        let what = t!("Terrain.Undo.Assist").to_string();
        self.change(what, loaded.recipe, None, cx);
        self.notes = loaded.notes;
        self.start_saving(cx);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;
    use std::time::Instant;

    use engine_fs::virtual_fs;
    use gpui::{AppContext as _, Empty, Entity, TestAppContext, VisualTestContext};
    use tempfile::TempDir;

    use super::*;

    struct Open {
        folder: Rc<TempDir>,
        document: Entity<Document>,
    }

    impl Open {
        /// A file written by hand, open in a window.
        fn new(cx: &mut TestAppContext) -> (Self, &mut VisualTestContext) {
            cx.executor().allow_parking();
            cx.update(|cx| {
                ui::init(cx);
                ui::themes::init(cx);
            });
            let folder = Rc::new(tempfile::tempdir().expect("a folder"));
            let path = folder.path().join("veyra.planet");
            virtual_fs::write_file(&path, BY_HAND).expect("writes");
            let mut document = None;
            let (_, cx) = cx.add_window_view(|window, cx| {
                document = Some(cx.new(|cx| Document::open(path, None, window, cx)));
                Root::new(cx.new(|_| Empty).into(), window, cx)
            });
            let document = document.expect("made with the window");
            let open = Self { folder, document };
            open.until("read", cx, Document::is_ready);
            (open, cx)
        }

        /// Waits for `done`: tasks run on threads of their own.
        fn until(&self, what: &str, cx: &mut VisualTestContext, done: impl Fn(&Document) -> bool) {
            let started = Instant::now();
            loop {
                cx.run_until_parked();
                if self
                    .document
                    .read_with(cx, |it, _| it.job.is_none() && done(it))
                {
                    return;
                }
                let waited = started.elapsed();
                assert!(waited < Duration::from_secs(30), "never happened: {what}");
                std::thread::sleep(Duration::from_millis(5));
            }
        }

        fn update(
            &self,
            cx: &mut VisualTestContext,
            does: impl FnOnce(&mut Document, &mut Context<Document>),
        ) {
            self.document.update(cx, does);
        }

        fn name_planet(&self, name: &str, cx: &mut VisualTestContext) {
            self.update(cx, |it, cx| it.change("Name", named(it, name), None, cx));
        }

        fn save(&self, cx: &mut VisualTestContext) {
            cx.update(|window, cx| self.document.update(cx, |it, cx| it.save(window, cx)));
        }

        /// The name of the planet, and whether it is unsaved.
        fn now(&self, cx: &mut VisualTestContext) -> (String, bool) {
            self.document
                .read_with(cx, |it, _| (it.recipe.name.clone(), it.is_unsaved()))
        }

        fn file(&self) -> Vec<u8> {
            virtual_fs::read_file(&self.folder.path().join("veyra.planet")).expect("reads")
        }

        fn write(&self, text: &[u8]) {
            virtual_fs::write_file(&self.folder.path().join("veyra.planet"), text).expect("writes");
        }
    }

    const BY_HAND: &[u8] = br#"{ "name": "Veyra", "weather": {"storms": 3} }"#;

    fn named(document: &Document, name: &str) -> Recipe {
        Recipe {
            name: name.to_owned(),
            ..Recipe::clone(&document.recipe)
        }
    }

    fn state(name: &str, unsaved: bool) -> (String, bool) {
        (name.to_owned(), unsaved)
    }

    #[gpui::test]
    fn a_planet_is_changed_undone_saved_and_read_back(cx: &mut TestAppContext) {
        let (open, cx) = Open::new(cx);
        open.save(cx);
        open.until("saved", cx, |it| !it.is_unsaved());
        assert_eq!(open.file(), BY_HAND, "only opened and saved");

        open.name_planet("Orun", cx);
        assert_eq!(open.now(cx), state("Orun", true));
        open.update(cx, Document::undo);
        assert_eq!(open.now(cx), state("Veyra", false));
        open.update(cx, Document::redo);

        // What is changed while it is saved is not in the file yet.
        open.save(cx);
        open.name_planet("Sel", cx);
        open.until("saved", cx, |it| !it.saving);
        assert_eq!(open.now(cx), state("Sel", true));
        let on_disk = disk::open(&open.folder.path().join("veyra.planet")).expect("reads");
        assert_eq!(on_disk.0.recipe.name, "Orun");
        let text: serde_json::Value = serde_json::from_slice(&open.file()).expect("reads");
        assert_eq!(text["weather"]["storms"], 3, "what it does not know stays");

        // Asked for twice, the second save has the last change.
        open.save(cx);
        open.name_planet("Tarn", cx);
        open.save(cx);
        open.until("saved", cx, |it| !it.is_unsaved());
        let on_disk = disk::open(&open.folder.path().join("veyra.planet")).expect("reads");
        let shown = open.document.read_with(cx, |it, _| it.recipe.clone());
        assert_eq!(on_disk.0.recipe, *shown);
        assert_eq!(shown.name, "Tarn");
    }

    #[gpui::test]
    fn a_dragged_value_is_one_step(cx: &mut TestAppContext) {
        let (open, cx) = Open::new(cx);
        let drag = |name: &str, cx: &mut VisualTestContext| {
            open.update(cx, |it, cx| {
                it.change("Name", named(it, name), Some("name".into()), cx);
            });
        };
        drag("a", cx);
        drag("b", cx);
        open.update(cx, |it, _| it.end_merge());
        drag("c", cx);
        open.update(cx, Document::undo);
        assert_eq!(open.now(cx), state("b", true));
        open.update(cx, Document::undo);
        assert_eq!(open.now(cx), state("Veyra", false));
    }

    #[gpui::test]
    fn a_change_from_elsewhere_is_taken_or_asked_about(cx: &mut TestAppContext) {
        let (open, cx) = Open::new(cx);
        open.write(br#"{ "name": "Theirs" }"#);
        open.update(cx, Document::look);
        open.until("taken", cx, |it| it.recipe.name == "Theirs");
        assert!(!open.now(cx).1);
        open.update(cx, Document::undo);
        assert_eq!(open.now(cx), state("Veyra", true));

        open.write(br#"{ "name": "Second" }"#);
        open.save(cx);
        open.until("asked", cx, Document::is_outside);
        assert_eq!(open.now(cx), state("Veyra", true));
        open.update(cx, Document::load_theirs);
        open.until("loaded", cx, |it| !it.is_outside());
        assert_eq!(open.now(cx), state("Second", false));

        open.name_planet("Mine", cx);
        open.write(b"broken");
        open.save(cx);
        open.until("asked", cx, Document::is_outside);
        open.update(cx, Document::load_theirs);
        open.until("refused", cx, Document::is_outside);
        assert_eq!(open.now(cx), state("Mine", true));
        open.update(cx, Document::keep_mine);
        open.until("saved", cx, |it| !it.is_unsaved());
        let on_disk = disk::open(&open.folder.path().join("veyra.planet")).expect("reads");
        assert_eq!(on_disk.0.recipe.name, "Mine");
    }

    #[gpui::test]
    fn a_file_that_cannot_be_read_is_never_written(cx: &mut TestAppContext) {
        let (open, cx) = Open::new(cx);
        open.write(b"broken");
        let path = open.folder.path().join("veyra.planet");
        let broken = cx.update(|window, cx| cx.new(|cx| Document::open(path, None, window, cx)));
        let second = Open {
            folder: open.folder.clone(),
            document: broken,
        };
        second.until("refused", cx, |it| matches!(it.state, State::Failed(_)));
        second.name_planet("x", cx);
        second.save(cx);
        assert_eq!(open.file(), b"broken");
        open.write(BY_HAND);
        second.update(cx, Document::read);
        second.until("read", cx, Document::is_ready);
        assert_eq!(second.now(cx), state("Veyra", false));
    }

    #[gpui::test]
    fn an_assistant_replaces_the_planet_as_one_step_and_it_is_saved(cx: &mut TestAppContext) {
        let (open, cx) = Open::new(cx);
        let state = |cx: &mut VisualTestContext| {
            open.document
                .read_with(cx, |it, cx| match it.asset_state(cx) {
                    OpenAssetState::Ready { text, saved, .. } => (text, saved),
                    other => panic!("{other:?}"),
                })
        };
        let (text, saved) = state(cx);
        assert!(saved && text.contains("storms"), "{text}");
        let text = text.replace("Veyra", "Orun");
        open.update(cx, |it, cx| it.replace_asset(&text, cx).expect("replaces"));
        assert!(!state(cx).1, "it is still being written");
        open.until("saved", cx, |it| !it.is_unsaved());
        assert_eq!(state(cx), (text.clone(), true));
        assert_eq!(open.file(), text.as_bytes());
        open.update(cx, |it, cx| it.undo(cx));
        assert_eq!(open.now(cx), ("Veyra".to_owned(), true));
    }

    #[gpui::test]
    fn an_old_failure_is_not_told_of_a_save_that_waits(cx: &mut TestAppContext) {
        let (open, cx) = Open::new(cx);
        open.update(cx, |it, cx| {
            it.save_problem = Some("locked".to_owned());
            it.look(cx);
            assert!(it.job.is_some(), "the save has to wait");
            let OpenAssetState::Ready { text, .. } = it.asset_state(cx) else {
                panic!("it is open");
            };
            it.replace_asset(&text.replace("Veyra", "Orun"), cx)
                .expect("replaces");
            let OpenAssetState::Ready {
                saved, save_failed, ..
            } = it.asset_state(cx)
            else {
                panic!("it is open");
            };
            assert_eq!((saved, save_failed), (false, None));
        });
        open.until("saved", cx, |it| !it.is_unsaved());
        assert!(String::from_utf8_lossy(&open.file()).contains("Orun"));
    }
}
