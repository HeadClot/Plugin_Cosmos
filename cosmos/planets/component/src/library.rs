//! The planet files in use, shared by every level that shows one.
//!
//! A file is read once, on a thread of its own, and again after it changed. If
//! the new version cannot be read, the last good one stays. [`ground`] is asked
//! every frame, so it never touches the disk.
//!
//! While a planet is changed in the editor, levels show that unsaved version: see
//! [`show_unsaved`]. It is only in memory; the file stays as it was saved.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use cosmos_planet::{EXTENSION, Ground, Recipe};
use editor_task_queue::{ThreadRole, ThreadSpec, spawn_thread};
use engine_fs::virtual_fs;

/// Grounds kept for one file: one for each radius and seed it is used at.
const GROUNDS: usize = 64;

/// The project that is open, and the file as a component names it.
type Key = (String, String);

/// The radius' bits, and the seed.
type At = (u64, Option<u64>);

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum State {
    /// Never read, or changed since.
    #[default]
    Old,
    Reading,
    /// Changed while it was being read, so what arrives is already old.
    ReadingOld,
    Read,
}

#[derive(Default)]
struct File {
    /// The last version that could be read.
    recipe: Option<Arc<Recipe>>,
    /// Where it is, as [`place`] writes it, once somebody looked.
    place: Option<String>,
    /// The recipe the grounds below were made from.
    grounds_of: Option<Arc<Recipe>>,
    grounds: Vec<(At, Arc<Ground>)>,
    /// Why it could not be read.
    problem: Option<String>,
    state: State,
}

impl File {
    fn ground(&mut self, recipe: &Arc<Recipe>, at: At) -> Arc<Ground> {
        if !is_same(self.grounds_of.as_ref(), Some(recipe)) {
            self.grounds.clear();
            self.grounds_of = Some(recipe.clone());
        }
        if let Some((_, ground)) = self.grounds.iter().find(|(other, _)| *other == at) {
            return ground.clone();
        }
        let ground = Arc::new(Ground::new(recipe, f64::from_bits(at.0), at.1));
        if self.grounds.len() >= GROUNDS {
            self.grounds.remove(0);
        }
        self.grounds.push((at, ground.clone()));
        ground
    }

    fn changed(&mut self) {
        self.state = match self.state {
            State::Reading | State::ReadingOld => State::ReadingOld,
            State::Old | State::Read => State::Old,
        };
    }

    fn arrived(&mut self, read: Result<Recipe, String>) {
        match read {
            // It is read again at once, so an old version is not shown in
            // between, above all not after a newer one was saved.
            Ok(_) if self.state == State::ReadingOld && self.recipe.is_some() => {}
            Ok(recipe) => {
                self.recipe = Some(Arc::new(recipe));
                self.problem = None;
            }
            Err(problem) => self.problem = Some(problem),
        }
        self.state = match self.state {
            State::ReadingOld => State::Old,
            _ => State::Read,
        };
    }
}

#[derive(Default)]
struct Library {
    files: BTreeMap<Key, File>,
    /// The unsaved versions, by the [`place`] of their file.
    unsaved: BTreeMap<String, Arc<Recipe>>,
}

impl Library {
    /// The file under `key`, and what to show of it: the unsaved version, or
    /// else the last one read.
    fn look_up(&mut self, key: Key) -> (&mut File, Option<Arc<Recipe>>) {
        let file = self.files.entry(key).or_default();
        let place = file.place.as_ref();
        let unsaved = place.and_then(|place| self.unsaved.get(place));
        let recipe = unsaved.or(file.recipe.as_ref()).cloned();
        (file, recipe)
    }

    fn was_saved(&mut self, path: &Path) {
        let place = place(path);
        let Some(recipe) = self.unsaved.remove(&place) else {
            return;
        };
        for file in self.files.values_mut() {
            if file.place.as_ref() == Some(&place) {
                file.recipe = Some(recipe.clone());
                file.problem = None;
                // What is being read now may be from before the save.
                file.changed();
            }
        }
    }
}

/// What a component's planet is made of.
pub enum Answer {
    Ready(Arc<Recipe>, Arc<Ground>),
    /// Its file could not be read, so it is a bare ball.
    Failed(Arc<Recipe>, Arc<Ground>, String),
    /// Its file is being read.
    Waiting,
}

fn library() -> MutexGuard<'static, Library> {
    static LIBRARY: OnceLock<Mutex<Library>> = OnceLock::new();
    LIBRARY
        .get_or_init(Mutex::default)
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn bare() -> Arc<Recipe> {
    static BARE: OnceLock<Arc<Recipe>> = OnceLock::new();
    BARE.get_or_init(|| Arc::new(Recipe::bare())).clone()
}

/// Whether two versions are the same one. Every version read or shown is a
/// recipe of its own.
pub(crate) fn is_same(one: Option<&Arc<Recipe>>, other: Option<&Arc<Recipe>>) -> bool {
    one.map(Arc::as_ptr) == other.map(Arc::as_ptr)
}

/// One way to write a full path, however it came: a level names a file from
/// the project's folder, and an editor tab has its full path.
fn place(path: &Path) -> String {
    let text = virtual_fs::normalize_path(path);
    let text = text.strip_prefix("//?/").unwrap_or(&text);
    if cfg!(windows) {
        text.to_lowercase()
    } else {
        text.to_owned()
    }
}

/// Shows `recipe` in every level that uses the file at the full `path`,
/// instead of what is in the file.
pub fn show_unsaved(path: &Path, recipe: Arc<Recipe>) {
    library().unsaved.insert(place(path), recipe);
}

/// Shows what is in the file again: the unsaved version was given up.
pub fn drop_unsaved(path: &Path) {
    library().unsaved.remove(&place(path));
}

/// The unsaved version of the file at the full `path`, while there is one.
pub fn unsaved(path: &Path) -> Option<Arc<Recipe>> {
    library().unsaved.get(&place(path)).cloned()
}

/// Whether two full paths are the same file.
pub fn is_same_file(one: &Path, other: &Path) -> bool {
    place(one) == place(other)
}

/// Where the planet file is that a level or a person names. Looks on the disk.
pub fn path_of(asset: &str) -> PathBuf {
    let project = engine_state::get_project_path().unwrap_or_default();
    helio_component::subsystems::resolve_asset_path(Path::new(&project), asset)
}

/// The unsaved version is in the file now. It stays on show until the file has
/// been read, so that the old one is not seen in between.
pub fn unsaved_was_saved(path: &Path) {
    library().was_saved(path);
}

fn key(asset: &str) -> Key {
    // A planet without a file is the same in every project.
    let project = if asset.is_empty() {
        String::new()
    } else {
        engine_state::get_project_path().unwrap_or_default()
    };
    (project, asset.to_owned())
}

/// The planet in `asset` at a radius, with another seed than the file's if one
/// is given. Without an asset it is a smooth ball. Starts reading the file if
/// it has to be, and never waits for it.
pub fn ground(asset: &str, radius: f64, seed: Option<u64>) -> Answer {
    let at = (radius.to_bits(), seed);
    let key = key(asset);
    let mut library = library();
    let (file, recipe) = library.look_up(key.clone());
    if asset.is_empty() {
        let recipe = bare();
        let ground = file.ground(&recipe, at);
        return Answer::Ready(recipe, ground);
    }
    let start = file.state == State::Old;
    if start {
        file.state = State::Reading;
    }
    let answer = match (recipe, file.problem.clone()) {
        (Some(recipe), _) => {
            let ground = file.ground(&recipe, at);
            Answer::Ready(recipe, ground)
        }
        (None, Some(problem)) => {
            let recipe = bare();
            let ground = file.ground(&recipe, at);
            Answer::Failed(recipe, ground, problem)
        }
        (None, None) => Answer::Waiting,
    };
    drop(library);
    if start {
        start_reading(key);
    }
    answer
}

/// Whether `asset` still has to be read, or read again.
pub fn is_waiting(asset: &str) -> bool {
    !asset.is_empty()
        && library()
            .files
            .get(&key(asset))
            .is_none_or(|file| file.state != State::Read)
}

/// The version of `asset` that levels show now, saved or not. `None` without
/// an asset, and before there is one that could be read.
pub(crate) fn recipe(asset: &str) -> Option<Arc<Recipe>> {
    if asset.is_empty() {
        return None;
    }
    library().look_up(key(asset)).1
}

/// Whether `path` is a planet file.
pub fn is_planet_file(path: &Path) -> bool {
    path.extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case(EXTENSION))
}

/// The file at `path` was saved. Returns how many files in use that may be.
pub fn changed(path: &Path) -> usize {
    let name = |path: &Path| {
        path.file_name()
            .map(|name| name.to_string_lossy().to_lowercase())
    };
    let saved = name(path);
    let mut used = 0;
    // By name alone: a file read once too often costs less than knowing every
    // way to write its path.
    for ((_, asset), file) in &mut library().files {
        if !asset.is_empty() && name(Path::new(asset)) == saved {
            file.changed();
            used += 1;
        }
    }
    used
}

fn start_reading(key: Key) {
    let spec = ThreadSpec::new("terrain-read", ThreadRole::Io).owner("terrain");
    let for_thread = key.clone();
    let started = spawn_thread(spec, move || {
        let read = read(&for_thread);
        if let Err(problem) = &read {
            tracing::warn!("{problem}");
        }
        let mut library = library();
        library.look_up(for_thread).0.arrived(read);
    });
    if let Err(error) = started {
        let problem = format!("no thread to read the planet '{}': {error}", key.1);
        library().look_up(key).0.arrived(Err(problem));
    }
}

fn read(key: &Key) -> Result<Recipe, String> {
    profiling::profile_scope!("Terrain::read");
    let (project, asset) = key;
    let path = helio_component::subsystems::resolve_asset_path(Path::new(project), asset);
    // Said before reading, so that a level waiting for the file already shows
    // an unsaved version of it.
    library().look_up(key.clone()).0.place = Some(place(&path));
    let text = virtual_fs::read_to_string(&path).map_err(|error| error.to_string());
    let loaded =
        text.and_then(|text| cosmos_planet::from_text(&text).map_err(|error| error.to_string()));
    let loaded =
        loaded.map_err(|error| format!("the planet '{asset}' could not be read: {error}"))?;
    for note in &loaded.notes {
        tracing::warn!("the planet '{asset}': {note:?}");
    }
    Ok(loaded.recipe)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RADIUS: f64 = 5000.0;

    #[test]
    fn a_planet_without_a_file_is_a_smooth_ball() {
        let Answer::Ready(_, ground) = ground("", RADIUS, None) else {
            panic!("a bare planet needs no reading");
        };
        assert_eq!((ground.radius(), ground.range()), (RADIUS, [0.0; 2]));
        assert!(!is_waiting(""));
    }

    #[test]
    fn the_same_use_of_a_file_shares_its_ground() {
        let mut file = File::default();
        let recipe = Arc::new(Recipe::bare());
        let at = (RADIUS.to_bits(), None);
        let first = file.ground(&recipe, at);
        assert!(Arc::ptr_eq(&first, &file.ground(&recipe, at)));
        assert!(!Arc::ptr_eq(&first, &file.ground(&recipe, (at.0, Some(4)))));
        for seed in 0..200 {
            file.ground(&recipe, (at.0, Some(seed)));
        }
        assert_eq!(file.grounds.len(), GROUNDS);
    }

    #[test]
    fn another_version_of_a_file_has_grounds_of_its_own() {
        let mut file = File::default();
        let at = (RADIUS.to_bits(), None);
        let saved = Arc::new(Recipe::bare());
        let first = file.ground(&saved, at);
        let mut changed = Recipe::bare();
        changed.seed += 1;
        let second = file.ground(&Arc::new(changed), at);
        assert_ne!(first.fingerprint(), second.fingerprint());
        assert_eq!(
            file.ground(&saved, at).fingerprint(),
            first.fingerprint(),
            "the unsaved version was given up"
        );
    }

    /// A library in which a level has read the file at `path`.
    fn with_file(path: &Path, saved: &Arc<Recipe>) -> (Library, Key) {
        let key = (String::from("C:/project"), String::from("a.planet"));
        let file = File {
            recipe: Some(saved.clone()),
            place: Some(place(path)),
            state: State::Read,
            ..File::default()
        };
        let library = Library {
            files: BTreeMap::from([(key.clone(), file)]),
            ..Library::default()
        };
        (library, key)
    }

    #[test]
    fn a_level_shows_the_unsaved_version_until_it_is_given_up() {
        let path = Path::new("C:/project/assets/a.planet");
        let (saved, changed) = (Arc::new(Recipe::bare()), Arc::new(Recipe::bare()));
        let (mut library, key) = with_file(path, &saved);
        library.unsaved.insert(place(path), changed.clone());
        assert!(is_same(
            library.look_up(key.clone()).1.as_ref(),
            Some(&changed)
        ));
        library.unsaved.remove(&place(path));
        assert!(is_same(library.look_up(key).1.as_ref(), Some(&saved)));
    }

    #[test]
    fn an_unsaved_version_shows_even_if_the_file_cannot_be_read() {
        let path = Path::new("C:/project/assets/a.planet");
        let changed = Arc::new(Recipe::bare());
        let (mut library, key) = with_file(path, &changed);
        let file = library.look_up(key.clone()).0;
        file.recipe = None;
        file.problem = Some("broken".into());
        library.unsaved.insert(place(path), changed.clone());
        assert!(is_same(library.look_up(key).1.as_ref(), Some(&changed)));
    }

    #[test]
    fn a_saved_version_stays_on_show_while_the_file_is_read_again() {
        let path = Path::new("C:/project/assets/a.planet");
        let (old, saved) = (Arc::new(Recipe::bare()), Arc::new(Recipe::bare()));
        let (mut library, key) = with_file(path, &old);
        // It is being read, from before the save.
        library.look_up(key.clone()).0.state = State::Reading;
        library.unsaved.insert(place(path), saved.clone());
        library.was_saved(path);
        assert!(library.unsaved.is_empty());
        library.look_up(key.clone()).0.arrived(Ok(Recipe::bare()));
        let (file, shown) = library.look_up(key);
        assert!(is_same(shown.as_ref(), Some(&saved)));
        assert!(file.state == State::Old, "it has to be read once more");
        file.state = State::Reading;
        file.arrived(Ok(Recipe::bare()));
        assert!(!is_same(file.recipe.as_ref(), Some(&saved)));
    }

    #[test]
    fn a_place_is_the_same_however_the_path_is_written() {
        let one = place(Path::new("//?/C:/Project/assets/a.planet"));
        assert_eq!(one, place(Path::new("C:/Project/assets/a.planet")));
        assert_ne!(one, place(Path::new("C:/Project/assets/b.planet")));
        if cfg!(windows) {
            assert_eq!(one, place(Path::new(r"c:\project\assets\A.planet")));
        }
    }

    #[test]
    fn a_version_that_cannot_be_read_leaves_the_last_good_one() {
        let mut file = File::default();
        file.arrived(Ok(Recipe::bare()));
        file.changed();
        assert!(file.state == State::Old);
        file.state = State::Reading;
        file.changed();
        file.arrived(Err("broken".into()));
        // Changed again while it was read: it has to be read once more.
        assert!(file.state == State::Old && file.recipe.is_some());
    }

    #[test]
    fn a_planet_file_is_known_by_its_extension() {
        assert!(is_planet_file(Path::new("assets/planets/Veyra.PLANET")));
        assert!(!is_planet_file(Path::new("assets/planets/veyra.json")));
    }
}
