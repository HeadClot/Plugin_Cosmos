//! Planet and biome files for an assistant ([`AssetFormat`]): how each is laid out,
//! what is wrong with a text, and the tab that has it open.
//!
//! What a file looks like and what stops a write is in
//! `cosmos_planet_design::layout`. The sentences are those of the Problems panel.

use cosmos_planet::{EXTENSION, FileNote};
use cosmos_planet_design::checks::{Finding, Level};
use cosmos_planet_design::layout::{self, Checked, Odd};
use cosmos_planet_design::presets;
use engine_fs::virtual_fs;
use plugin_editor_api::{
    AssetEditor, AssetFile, AssetFormat, AssetProblem, CheckedAsset, ProblemLevel,
};
use rust_i18n::t;

use crate::document::Document;
use crate::problems::{exists, sentence};

/// The file types, for the registration.
pub fn all(origin: &'static str) -> [AssetFormat; 2] {
    let editor = Some(AssetEditor::of::<Document>());
    [
        AssetFormat {
            origin,
            extension: EXTENSION,
            title: "Planet",
            summary: "A planet to walk on: its size, land, sea, climate, air, weather and the biomes that cover it.",
            describe: || layout::describe_planet().to_string(),
            check: check_planet,
            editor,
        },
        AssetFormat {
            origin,
            extension: presets::EXTENSION,
            title: "Biome",
            summary: "A biome that every planet of the project can take over: where it grows, the shape of its ground and its materials.",
            describe: || layout::describe_biome().to_string(),
            check: check_biome,
            editor,
        },
    ]
}

fn problem(level: ProblemLevel, at: impl Into<String>, message: String) -> AssetProblem {
    AssetProblem {
        level,
        at: at.into(),
        message,
    }
}

fn odd(odd: Vec<Odd>) -> impl Iterator<Item = AssetProblem> {
    odd.into_iter()
        .map(|odd| problem(ProblemLevel::Warning, odd.at, odd.message))
}

fn check_planet(at: &AssetFile, text: &str) -> Result<CheckedAsset, String> {
    let exists = |file: &str| exists(&at.project, file);
    let look = |text: &str| layout::check_planet(text, &exists, &|| true);
    let now = look(text)?;
    let mut stops = layout::stops(None, &now);
    if !stops.is_empty() {
        // What is wrong in the file already stops nothing.
        let before = virtual_fs::read_to_string(&at.path).ok();
        let before = before.and_then(|before| look(&before).ok());
        stops = layout::stops(before.as_ref(), &now);
    }
    Ok(told(now, &stops))
}

fn told(checked: Checked, stops: &[Finding]) -> CheckedAsset {
    let found = checked.found.iter().map(|finding| {
        let level = if stops.iter().any(|stop| stop.problem == finding.problem) {
            ProblemLevel::Error
        } else if finding.problem.level() == Level::Info {
            ProblemLevel::Note
        } else {
            ProblemLevel::Warning
        };
        let words = sentence(finding, &checked.recipe, &checked.shares);
        problem(level, layout::place(&checked.recipe, finding), words)
    });
    let mut problems: Vec<_> = found.collect();
    problems.extend(odd(checked.odd));
    // The other notes are among what was found.
    let mut strokes = 0;
    for note in &checked.notes {
        match note {
            FileNote::NewerFormat(_) => {
                let words = t!("Terrain.File.Newer").to_string();
                problems.push(problem(ProblemLevel::Note, "", words));
            }
            FileNote::MissingBiome { .. } => strokes += 1,
            FileNote::UnknownGenerator(_) | FileNote::BadSlot { .. } => {}
        }
    }
    if strokes > 0 {
        let words = t!("Terrain.File.MissingBiome", count = strokes).to_string();
        problems.push(problem(ProblemLevel::Warning, "/strokes", words));
    }
    problems.sort_by_key(|problem| problem.level);
    CheckedAsset {
        text: checked.text,
        problems,
    }
}

fn check_biome(at: &AssetFile, text: &str) -> Result<CheckedAsset, String> {
    let checked = layout::check_biome(text, &|file| exists(&at.project, file))?;
    if checked.text.len() as u64 > presets::MOST_BYTES {
        return Err(t!("Terrain.Presets.TooLarge").to_string());
    }
    let missing = checked.missing.iter().map(|file| {
        let words = t!(
            "Terrain.Problem.MissingFile",
            name = at.relative,
            file = file
        );
        problem(ProblemLevel::Warning, "/layers", words.to_string())
    });
    let mut problems: Vec<_> = missing.collect();
    problems.extend(odd(checked.odd));
    Ok(CheckedAsset {
        text: checked.text,
        problems,
    })
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    #[test]
    fn each_type_describes_itself_and_its_example_works() {
        let folder = tempfile::tempdir().expect("a folder");
        for format in all("here") {
            let file = AssetFile {
                project: folder.path().to_owned(),
                path: folder.path().join(format!("a.{}", format.extension)),
                relative: format!("a.{}", format.extension),
            };
            let told: Value = serde_json::from_str(&(format.describe)()).expect("JSON");
            assert!(told["file"].is_object());
            let checked = (format.check)(&file, &told["example"].to_string()).expect("reads");
            assert!(checked.works(), "{:?}", checked.problems);
        }
    }

    #[test]
    fn only_a_slot_that_is_newly_taken_stops_the_write() {
        let folder = tempfile::tempdir().expect("a folder");
        let file = AssetFile {
            project: folder.path().to_owned(),
            path: folder.path().join("a.planet"),
            relative: "a.planet".to_owned(),
        };
        let mut planet = layout::describe_planet()["example"].clone();
        planet["biomes"]["dunes"]["slot"] = planet["biomes"]["meadow"]["slot"].clone();
        planet["volcanoes"] = json!(40);
        let text = planet.to_string();
        let checked = check_planet(&file, &text).expect("reads");
        let first = &checked.problems[0];
        assert_eq!(first.level, ProblemLevel::Error, "{:?}", checked.problems);
        assert!(first.at.starts_with("/biomes/"), "{}", first.at);
        assert!(!first.message.contains("Terrain."), "{}", first.message);
        let mut rest = checked.problems.iter().skip(1);
        assert!(rest.any(|it| it.message.contains("volcanoes")));

        virtual_fs::write_file(&file.path, text.as_bytes()).expect("writes");
        assert!(check_planet(&file, &text).expect("reads").works());
    }
}
