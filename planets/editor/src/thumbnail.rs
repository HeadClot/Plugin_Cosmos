//! The picture of a planet or a preset in the content browser.

use std::path::Path;

use cosmos_planet_design::picture;

use crate::disk;

/// How many dots it is wide and high.
const SIZE: usize = 256;

/// Reads the file, so never on the thread that draws.
pub fn of_file(path: &Path) -> Option<image::RgbaImage> {
    let recipe = disk::open(path).ok()?.0.recipe;
    let size = u32::try_from(SIZE).ok()?;
    image::RgbaImage::from_raw(size, size, picture::globe(&recipe, SIZE))
}
