//! Reading and writing the file. Everything here waits for the disk, so it only
//! runs in tasks.
//!
//! The file of a preset holds one biome. The tab shows it on a planet made for
//! it, and only the biome is written.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;

use cosmos_planet::{Loaded, Recipe};
use cosmos_planet_design::presets;
use engine_fs::virtual_fs;
use rust_i18n::t;

/// Whether the file is a preset and no planet.
pub(crate) fn is_preset(path: &Path) -> bool {
    path.extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case(presets::EXTENSION))
}

/// Tells whether a file is still the one that was read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Print(u64);

impl Print {
    fn of(bytes: &[u8]) -> Self {
        let mut hasher = DefaultHasher::new();
        bytes.hash(&mut hasher);
        Self(hasher.finish())
    }
}

fn bytes(path: &Path) -> Result<Option<Vec<u8>>, String> {
    let there = virtual_fs::exists(path).map_err(|error| error.to_string())?;
    if !there {
        return Ok(None);
    }
    let read = virtual_fs::read_file(path);
    read.map(Some).map_err(|error| error.to_string())
}

/// Reads the text of the file at `path` as what the tab shows.
pub(crate) fn read(path: &Path, bytes: Vec<u8>) -> Result<Loaded, String> {
    let is_preset = is_preset(path);
    if is_preset && bytes.len() as u64 > presets::MOST_BYTES {
        return Err(t!("Terrain.Presets.TooLarge").to_string());
    }
    let text = String::from_utf8(bytes).map_err(|error| error.to_string())?;
    if is_preset {
        let preset = presets::from_text(&text).map_err(|error| error.to_string())?;
        return Ok(Loaded {
            recipe: presets::planet_of(&preset),
            notes: Vec::new(),
        });
    }
    cosmos_planet::from_text(&text).map_err(|error| error.to_string())
}

/// The text of the file for what the tab shows.
pub(crate) fn write(path: &Path, recipe: &Recipe) -> Result<String, String> {
    if !is_preset(path) {
        return cosmos_planet::to_text(recipe).map_err(|error| error.to_string());
    }
    let preset = presets::on_planet(recipe).ok_or("the biome is gone")?;
    let text = presets::to_text(&presets::of(preset)).map_err(|error| error.to_string())?;
    if text.len() as u64 > presets::MOST_BYTES {
        return Err(t!("Terrain.Presets.TooLarge").to_string());
    }
    Ok(text)
}

pub(crate) fn open(path: &Path) -> Result<(Loaded, Print), String> {
    let bytes = bytes(path)?.ok_or("it is not there any more")?;
    let print = Print::of(&bytes);
    Ok((read(path, bytes)?, print))
}

/// What became of a file since it was read.
pub(crate) enum Look {
    Same,
    Gone,
    /// Somebody else wrote it. What they wrote may not be a planet.
    Changed(Print, Result<Box<Loaded>, String>),
}

pub(crate) fn look(path: &Path, base: Option<Print>) -> Result<Look, String> {
    let Some(bytes) = bytes(path)? else {
        return Ok(Look::Gone);
    };
    let print = Print::of(&bytes);
    Ok(if Some(print) == base {
        Look::Same
    } else {
        Look::Changed(print, read(path, bytes).map(Box::new))
    })
}

/// How a save ended.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Saved {
    /// The file now holds the planet.
    Done(Print),
    /// Somebody else changed the file, so nothing was written.
    Changed(Print),
    Failed(String),
}

/// Writes the file whole, unless somebody changed it since `base`. It is left
/// alone when it holds this text already, and when nothing was `edited`: a file
/// written by hand then keeps its own layout.
pub(crate) fn save(path: &Path, recipe: &Recipe, base: Option<Print>, edited: bool) -> Saved {
    let (text, now) = match (write(path, recipe), bytes(path)) {
        (Ok(text), Ok(now)) => (text, now.map(|bytes| Print::of(&bytes))),
        (Err(error), _) | (_, Err(error)) => return Saved::Failed(error),
    };
    let ours = Print::of(text.as_bytes());
    match now {
        Some(now) if now == ours => return Saved::Done(ours),
        Some(now) if Some(now) != base => return Saved::Changed(now),
        Some(now) if !edited => return Saved::Done(now),
        // Unchanged, or gone.
        _ => {}
    }
    match virtual_fs::write_file_atomically(path, text.as_bytes()) {
        Ok(()) => Saved::Done(ours),
        Err(error) => Saved::Failed(error.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(name: &str) -> Recipe {
        Recipe {
            name: name.to_owned(),
            ..Recipe::bare()
        }
    }

    #[test]
    fn a_save_never_replaces_what_someone_else_wrote() {
        let folder = tempfile::tempdir().expect("a folder");
        let path = folder.path().join("a.planet");
        let Saved::Done(base) = save(&path, &named("first"), None, true) else {
            panic!("a new file is written");
        };
        assert!(matches!(look(&path, Some(base)), Ok(Look::Same)));
        virtual_fs::write_file(&path, b"theirs").expect("writes");
        assert!(matches!(
            look(&path, Some(base)),
            Ok(Look::Changed(_, Err(_)))
        ));
        let Saved::Changed(theirs) = save(&path, &named("mine"), Some(base), true) else {
            panic!("it was replaced");
        };
        assert_eq!(virtual_fs::read_file(&path).expect("reads"), b"theirs");
        // Knowing about it, the designer may.
        let done = save(&path, &named("mine"), Some(theirs), true);
        assert!(matches!(done, Saved::Done(_)));
        assert_eq!(open(&path).expect("reads").0.recipe, named("mine"));
        virtual_fs::delete_path(&path).expect("deletes");
        assert!(matches!(look(&path, Some(theirs)), Ok(Look::Gone)));
    }

    #[test]
    fn a_preset_is_saved_as_the_biome_alone() {
        let folder = tempfile::tempdir().expect("a folder");
        let path = folder.path().join("moss.biome");
        let by_hand = br#"{ "name": "Moss", "smell": "wet" }"#;
        virtual_fs::write_file(&path, by_hand).expect("writes");
        let (mut loaded, print) = open(&path).expect("reads");
        let saved = save(&path, &loaded.recipe, Some(print), false);
        assert_eq!(saved, Saved::Done(print));
        assert_eq!(virtual_fs::read_file(&path).expect("reads"), by_hand);

        let shown = loaded.recipe.biomes.get_mut("preset").expect("shown");
        shown.ground.height_m = 7.0;
        let saved = save(&path, &loaded.recipe, Some(print), true);
        assert!(matches!(saved, Saved::Done(_)));
        let text = virtual_fs::read_to_string(&path).expect("reads");
        let preset = presets::from_text(&text).expect("still a preset");
        assert_eq!(
            (preset.name.as_str(), preset.ground.height_m),
            ("Moss", 7.0)
        );
        assert_eq!(preset.other["smell"], "wet");
        assert_eq!(open(&path).expect("reads").0.recipe, loaded.recipe);
    }

    #[test]
    fn saving_without_an_edit_leaves_the_layout_of_the_file() {
        let folder = tempfile::tempdir().expect("a folder");
        let path = folder.path().join("a.planet");
        let by_hand = br#"{ "name": "Veyra" }"#;
        virtual_fs::write_file(&path, by_hand).expect("writes");
        let (loaded, print) = open(&path).expect("reads");
        let saved = save(&path, &loaded.recipe, Some(print), false);
        assert_eq!(saved, Saved::Done(print));
        assert_eq!(virtual_fs::read_file(&path).expect("reads"), by_hand);
    }
}
