//! The file of a level that is built on the ground of a body.
//!
//! It is split into regions from the start. What the level hangs on, its place on
//! the planet, is an edit of the system (`cosmos_system_design::edits::site`).

use engine_fs::virtual_fs;
use level_files::{Heads, SplitLevel};
use rust_i18n::t;
use serde_json::json;
use std::collections::HashSet;
use std::path::Path;
use std::sync::{Mutex, PoisonError};

/// Where new levels go, from the project's folder.
const FOLDER: &str = "scene/places";

/// Writes an empty level under the first free name that begins with `about`, which
/// can be the name of a file. Gives its path from the project's folder. Not for the
/// thread that draws.
pub(crate) fn new_level(project: &Path, about: &str) -> Result<String, String> {
    /// Two quick clicks must not find the same free name.
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);

    let folder = project.join(FOLDER);
    virtual_fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
    let name = |number: u32| format!("{about} {number}");
    let is_free = |number: &u32| {
        let file = folder.join(format!("{}.level", name(*number)));
        // Objects of a level that is gone would come back in the new one.
        let taken = [level_files::objects_folder(&file), file].map(|it| virtual_fs::exists(&it));
        // When it cannot be told, better not to write there.
        taken.iter().all(|taken| matches!(taken, Ok(false)))
    };
    let free = (1..10_000).find(is_free);
    let free = free.ok_or_else(|| t!("Orrery.Site.NoName").to_string())?;
    let asset = format!("{FOLDER}/{}.level", name(free));

    let mut level = json!({ "version": "2.0", "objects": [], "world_settings": {} });
    level_files::make_new_split(&mut level).map_err(|error| format!("{error:#}"))?;
    let heads = Heads::default();
    SplitLevel::default()
        .save(&project.join(&asset), &level, &HashSet::new(), &heads)
        .map_err(|error| format!("{error:#}"))?;
    Ok(asset)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_level_is_split_and_never_takes_the_name_of_another() {
        let project = std::env::temp_dir().join(format!("cosmos_sites_{}", std::process::id()));
        let first = new_level(&project, "Port Veyra").unwrap();
        assert_eq!(first, "scene/places/Port Veyra 1.level");
        assert_eq!(
            new_level(&project, "Port Veyra").unwrap(),
            "scene/places/Port Veyra 2.level"
        );
        let read = level_files::read(&project.join(&first)).unwrap();
        assert!(read.split.is_some() && read.problems.is_empty());
        assert_eq!(read.level["objects"].as_array().map(Vec::len), Some(0));
        // Only the objects of a deleted level are left.
        let objects = level_files::objects_folder(&project.join("scene/places/Mine 1.level"));
        virtual_fs::create_dir_all(&objects).unwrap();
        assert_eq!(
            new_level(&project, "Mine").unwrap(),
            "scene/places/Mine 2.level"
        );
        virtual_fs::delete_path(&project).unwrap();
    }
}
