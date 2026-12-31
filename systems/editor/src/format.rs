//! Star system files for an assistant ([`AssetFormat`]): how one is laid out, what
//! is wrong with a text, and the tab that has it open.
//!
//! What a file looks like and what stops a write is in
//! `cosmos_system_design::layout`. The sentences are those of the Problems panel.

use crate::panel::Content;
use crate::problems::{links, text};
use crate::StarSystemEditor;
use cosmos_system::EXTENSION;
use cosmos_system_design::checks::{Finding, Level};
use cosmos_system_design::edits::What;
use cosmos_system_design::layout::{self, Checked};
use engine_fs::virtual_fs;
use gpui::*;
use plugin_editor_api::{
    AssetEditor, AssetFile, AssetFormat, AssetProblem, CheckedAsset, EditsAsset, OpenAssetState,
    ProblemLevel,
};
use rust_i18n::t;
use std::path::Path;

/// The file type, for the registration.
pub fn star_system(origin: &'static str) -> AssetFormat {
    AssetFormat {
        origin,
        extension: EXTENSION,
        title: "Solar system",
        summary: "Suns, planets, moons, belts, stations and jump points: how large they are, how they move and which level or class each one leads to.",
        describe: || layout::describe().to_string(),
        check,
        editor: Some(AssetEditor::of::<StarSystemEditor>()),
    }
}

fn check(at: &AssetFile, text: &str) -> Result<CheckedAsset, String> {
    let exists = links::in_project(&at.project);
    let now = layout::check(text, &exists)?;
    let mut stops = layout::stops(None, &now);
    if !stops.is_empty() {
        // What is wrong in the file already stops nothing.
        let before = virtual_fs::read_to_string(&at.path).ok();
        let before = before.and_then(|before| layout::check(&before, &exists).ok());
        stops = layout::stops(before.as_ref(), &now);
    }
    Ok(told(now, &stops))
}

fn told(checked: Checked, stops: &[Finding]) -> CheckedAsset {
    let problem = |level, at: &str, message| AssetProblem {
        level,
        at: at.to_owned(),
        message,
    };
    let found = checked.found.iter().map(|finding| {
        let is_same = |stop: &Finding| (stop.check, &stop.body) == (finding.check, &finding.body);
        let level = if stops.iter().any(is_same) {
            ProblemLevel::Error
        } else if finding.intended.is_some() || finding.level() == Level::Info {
            ProblemLevel::Note
        } else {
            ProblemLevel::Warning
        };
        let words = text::text(&checked.system, finding);
        problem(level, finding.body.as_str(), words)
    });
    let mut problems: Vec<_> = found.collect();
    let odd = checked.odd.into_iter();
    problems.extend(odd.map(|odd| problem(ProblemLevel::Warning, &odd.at, odd.message)));
    if checked.newer.is_some() {
        let words = t!("Orrery.File.Newer").to_string();
        problems.push(problem(ProblemLevel::Note, "", words));
    }
    problems.sort_by_key(|problem| problem.level);
    CheckedAsset {
        text: checked.text,
        problems,
    }
}

impl EditsAsset for StarSystemEditor {
    fn asset_path(&self) -> Option<&Path> {
        Some(self.path())
    }

    fn asset_state(&self, _: &App) -> OpenAssetState {
        let map = match &self.content {
            Content::Opening => return OpenAssetState::Reading,
            Content::Broken(why) => return OpenAssetState::Unreadable(why.clone()),
            Content::Open { map, .. } => map.borrow(),
        };
        // What is dragged is not decided yet.
        let is_saved = !self.is_unsaved() && !self.is_outside() && self.held.is_none();
        let text = if self.file.made_up_id && !self.is_unsaved() {
            let mut system = map.system().clone();
            system.id.clear();
            cosmos_system::to_text(&system)
        } else {
            cosmos_system::to_text(map.system())
        };
        match text {
            Ok(text) => OpenAssetState::Ready {
                text,
                saved: is_saved,
                save_failed: (!is_saved).then(|| self.save_result()?.err()).flatten(),
            },
            Err(error) => OpenAssetState::Unreadable(error.to_string()),
        }
    }

    fn replace_asset(&mut self, text: &str, cx: &mut Context<Self>) -> Result<(), String> {
        let map = self.map().cloned();
        let is_free = self.held.is_none() && !self.is_outside();
        let map = map
            .filter(|_| is_free)
            .ok_or("its tab cannot save it now")?;
        let mut system = cosmos_system::from_text(text)
            .map_err(|error| error.to_string())?
            .system;
        // What is still being typed is a step of its own before this one.
        self.finish_typing(cx);
        // One id before and after, so that undoing does not change it.
        if system.id.is_empty() {
            system.id.clone_from(&map.borrow().system().id);
        } else if self.file.made_up_id {
            map.borrow_mut().set_id(&system.id);
            self.file.unwritten = true;
        }
        self.take_over(What::Assist, system, cx);
        self.save(cx);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    // By name: `gpui::*` would bring its own `test`.
    use super::{check, layout, star_system};
    use engine_fs::virtual_fs;
    use plugin_editor_api::{AssetFile, CheckedAsset, ProblemLevel};
    use serde_json::{json, Value};

    fn example() -> Value {
        layout::describe()["example"].clone()
    }

    fn level_at(checked: &CheckedAsset, at: &str) -> Option<ProblemLevel> {
        let mut problems = checked.problems.iter();
        problems.find(|it| it.at == at).map(|it| it.level)
    }

    #[test]
    fn only_a_mistake_that_is_new_stops_the_write() {
        let folder = std::env::temp_dir().join(format!("cosmos_format_{}", std::process::id()));
        virtual_fs::create_dir_all(&folder).unwrap();
        let file = AssetFile {
            project: folder.clone(),
            path: folder.join("a.starsystem"),
            relative: "a.starsystem".to_owned(),
        };
        let good = check(&file, &example().to_string()).unwrap();
        assert!(good.works() && good.problems.is_empty(), "{good:?}");

        let mut broken = example();
        broken["bodies"][1]["parent"] = json!("nobody");
        broken["bodies"][1]["kind"] = json!("plannet");
        let text = broken.to_string();
        let checked = check(&file, &text).unwrap();
        assert!(!checked.works());
        let lost = &checked.problems[0];
        assert_eq!((lost.level, lost.at.as_str()), (ProblemLevel::Error, "nim"));
        assert!(!lost.message.contains("Orrery."), "{}", lost.message);
        let odd = checked
            .problems
            .iter()
            .find(|it| it.message.contains("plannet"));
        assert_eq!(odd.unwrap().level, ProblemLevel::Warning);

        // It is in the file already.
        virtual_fs::write_file(&file.path, text.as_bytes()).unwrap();
        let checked = check(&file, &text).unwrap();
        assert!(checked.works(), "{:?}", checked.problems);
        assert_eq!(level_at(&checked, "nim"), Some(ProblemLevel::Warning));
        virtual_fs::delete_path(&folder).unwrap();
    }

    #[test]
    fn the_type_describes_itself() {
        let format = star_system("here");
        assert_eq!(format.extension, "starsystem");
        let told: Value = serde_json::from_str(&(format.describe)()).unwrap();
        assert!(told["example"].is_object() && told["file"].is_object());
    }
}
