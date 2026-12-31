//! The `.planet` and `.biome` file types and the editor that opens them.

use std::path::PathBuf;
use std::sync::Arc;

use cosmos_planet::{EXTENSION, Recipe};
use cosmos_planet_design::{presets, starts};
use gpui::{App, AppContext as _, Window};
use plugin_editor_api::*;
use plugin_manager::{BuiltinEditorProvider, EditorContext};
use rust_i18n::t;
use ui::IconName;
use ui::dock::PanelView;

use crate::PlanetEditor;

/// The provider's id (the registration's).
pub const PROVIDER_ID: &str = "com.pulsar.planet-editor";
/// The files it opens.
pub const EXTENSIONS: [&str; 2] = [EXTENSION, presets::EXTENSION];
const EDITOR_ID: &str = "planet-editor";
pub(crate) const ICON: IconName = IconName::PlanetSat;

/// Opens `.planet` and `.biome` files.
pub struct PlanetEditorProvider;

impl PlanetEditorProvider {
    /// The registration's factory.
    pub fn create() -> Arc<dyn BuiltinEditorProvider> {
        Arc::new(Self)
    }
}

/// Packs a planet as it is, and says which materials it needs, so that a packaged
/// game has them too.
fn cook(context: &CookContext<'_>) -> Result<CookOutput, String> {
    let copy = file_types::copy_file_for_cook(context)?;
    let text = copy.files.first().map(|file| file.bytes.as_slice());
    let text = std::str::from_utf8(text.unwrap_or_default()).map_err(|error| error.to_string())?;
    let needed = match cosmos_planet::from_text(text) {
        Ok(loaded) => materials(&loaded.recipe),
        Err(error) => {
            // The game says the same, and shows a bare ball for it.
            tracing::warn!("a planet is packed that cannot be read: {error}");
            Vec::new()
        }
    };
    Ok(CookOutput::new(copy.files, needed))
}

/// The files of the materials a planet's ground is made of, each once.
fn materials(recipe: &Recipe) -> Vec<String> {
    let layers = recipe.biomes.values().flat_map(|biome| &biome.layers);
    let mut files: Vec<_> = layers
        .map(|layer| layer.material_asset.clone())
        .filter(|file| !file.is_empty())
        .collect();
    files.sort();
    files.dedup();
    files
}

impl BuiltinEditorProvider for PlanetEditorProvider {
    fn provider_id(&self) -> &str {
        PROVIDER_ID
    }

    fn file_types(&self) -> Vec<FileTypeDefinition> {
        let planet = FileTypeDefinition {
            id: FileTypeId::new(EXTENSION),
            extension: EXTENSION.to_owned(),
            display_name: t!("Terrain.Tab.Name").to_string(),
            icon: ICON,
            color: gpui::rgb(0x6F_B0_7F).into(),
            structure: FileStructure::Standalone,
            default_content: serde_json::to_value(starts::new_file()).unwrap_or_default(),
            creation_directory: None,
            cook,
            categories: vec!["World".to_owned()],
        };
        let [assets, folder] = presets::FOLDER;
        let preset = FileTypeDefinition {
            id: FileTypeId::new(presets::EXTENSION),
            extension: presets::EXTENSION.to_owned(),
            display_name: t!("Terrain.Tab.Preset").to_string(),
            icon: IconName::Leaf,
            color: gpui::rgb(0x8F_B8_5A).into(),
            structure: FileStructure::Standalone,
            default_content: serde_json::to_value(presets::new_file()).unwrap_or_default(),
            // Where every planet finds it.
            creation_directory: Some(format!("{assets}/{folder}")),
            cook: file_types::copy_file_for_cook,
            categories: vec!["World".to_owned()],
        };
        vec![planet, preset]
    }

    fn editors(&self) -> Vec<EditorMetadata> {
        vec![EditorMetadata {
            id: EditorId::new(EDITOR_ID),
            display_name: t!("Terrain.Tab.Editor").to_string(),
            supported_file_types: EXTENSIONS.map(FileTypeId::new).into(),
        }]
    }

    fn can_handle(&self, editor_id: &EditorId) -> bool {
        editor_id.as_str() == EDITOR_ID
    }

    fn create_editor(
        &self,
        file_path: PathBuf,
        editor_context: &EditorContext,
        window: &mut Window,
        cx: &mut App,
    ) -> Result<Arc<dyn PanelView>, PluginError> {
        let undo = &editor_context.services.undo;
        let panel = cx.new(|cx| PlanetEditor::new(file_path, Some(undo), window, cx));
        Ok(Arc::new(panel))
    }
}

#[cfg(test)]
mod tests {
    use cosmos_planet::{Biome, Layer};

    use super::*;

    #[test]
    fn a_new_file_reads_back() {
        let types = PlanetEditorProvider.file_types();
        assert!(types[0].is_creatable());
        let text = types[0].default_content.to_string();
        let loaded = cosmos_planet::from_text(&text).expect("the new file reads back");
        assert_eq!(loaded.recipe, starts::new_file());
        assert_eq!(loaded.notes, []);
        assert!(types[1].is_creatable());
        let text = types[1].default_content.to_string();
        assert_eq!(presets::from_text(&text).ok(), Some(presets::new_file()));
    }

    #[test]
    fn a_packed_planet_brings_each_of_its_materials_once() {
        let layer = |file: &str| Layer {
            material_asset: file.to_owned(),
            ..Layer::default()
        };
        let biome = |files: [&str; 2]| Biome {
            layers: files.map(layer).into(),
            ..Biome::default()
        };
        let mut recipe = Recipe::default();
        recipe
            .biomes
            .insert("a".to_owned(), biome(["b.mat", "a.mat"]));
        recipe.biomes.insert("b".to_owned(), biome(["", "a.mat"]));
        assert_eq!(materials(&recipe), ["a.mat", "b.mat"]);
    }
}
