//! Reading and writing the `.settlement` file. Text in, text out: the caller owns
//! the disk.

use std::collections::BTreeSet;

use crate::model::{FORMAT, Id, Settlement, district_of};

/// The extension of a settlement's file.
pub const EXTENSION: &str = "settlement";

/// Why a file could not be read or written.
#[derive(Debug, thiserror::Error)]
pub enum FileError {
    #[error("this is not a settlement file: {0}")]
    Unreadable(#[source] serde_json::Error),
    /// Text cannot hold "infinity" or "not a number". Writing it anyway would
    /// make a file that no longer opens.
    #[error("{0} has a value that is not a number")]
    NotANumber(String),
    #[error("the settlement could not be written: {0}")]
    Unwritable(#[source] serde_json::Error),
}

/// Something the designer should know about a file that did open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileNote {
    /// Made by a newer version. What this one does not know is kept.
    NewerFormat(u32),
    /// Two things have one number, so an edit could mean either.
    SameId(Id),
    /// A kept or deleted building belongs to a district that is not there.
    LostPlot(String),
}

/// A file that was read.
#[derive(Clone, Debug)]
pub struct Loaded {
    pub settlement: Settlement,
    pub notes: Vec<FileNote>,
}

pub fn from_text(text: &str) -> Result<Loaded, FileError> {
    // When the format goes up, older files are brought forward here, one step
    // at a time, before they are read.
    let settlement: Settlement = serde_json::from_str(text).map_err(FileError::Unreadable)?;
    let notes = notes_on(&settlement);
    Ok(Loaded { settlement, notes })
}

fn notes_on(plan: &Settlement) -> Vec<FileNote> {
    let mut notes = Vec::new();
    if plan.format > FORMAT {
        notes.push(FileNote::NewerFormat(plan.format));
    }
    let (mut seen, mut twice) = (BTreeSet::new(), BTreeSet::new());
    for id in plan.ids() {
        if !seen.insert(id) && twice.insert(id) {
            notes.push(FileNote::SameId(id));
        }
    }
    let there = |plot: &str| {
        let id = district_of(plot);
        id.is_some_and(|id| plan.districts.iter().any(|district| district.id == id))
    };
    let plots = plan.kept.iter().map(|kept| &kept.from).chain(&plan.gone);
    let lost = plots.filter(|plot| !there(plot));
    notes.extend(lost.cloned().map(FileNote::LostPlot));
    notes
}

/// The text of the file that holds `plan`. The same settlement always gives the
/// same text.
pub fn to_text(plan: &Settlement) -> Result<String, FileError> {
    if let Some(place) = first_bad_number(plan) {
        return Err(FileError::NotANumber(place));
    }
    let mut text = serde_json::to_string_pretty(plan).map_err(FileError::Unwritable)?;
    text.push('\n');
    Ok(text)
}

/// Where the first number is that text cannot hold.
fn first_bad_number(plan: &Settlement) -> Option<String> {
    let bad = |numbers: &[f64]| numbers.iter().any(|number| !number.is_finite());
    let road = plan
        .roads
        .iter()
        .find(|it| bad(&[it.width]) || bad(it.points.as_flattened()))
        .map(|it| format!("the road {}", it.id));
    let district = || {
        let mut all = plan.districts.iter();
        all.find(|it| bad(&[it.density]) || bad(&it.grid) || bad(it.outline.as_flattened()))
            .map(|it| format!("the district {}", it.id))
    };
    let thing = || {
        let mut all = plan.things.iter();
        all.find(|it| bad(&it.at) || bad(&[it.turn]) || it.size.is_some_and(|size| bad(&size)))
            .map(|it| format!("\"{}\" {}", it.preset, it.id))
    };
    let kept = || {
        let mut all = plan.kept.iter();
        all.find(|it| bad(&it.at) || bad(&[it.turn]) || bad(&it.size))
            .map(|it| format!("the building {}", it.from))
    };
    road.or_else(district).or_else(thing).or_else(kept)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Road, Thing, Use};

    /// The one in the spec.
    const PORT_VEYRA: &str = include_str!("../samples/port_veyra.settlement");

    #[test]
    fn the_sample_reads_clean_and_writes_the_same_text() {
        let loaded = from_text(PORT_VEYRA).unwrap();
        assert_eq!(loaded.notes, []);
        assert_eq!(loaded.settlement.districts[0].used_for, Use::Homes);
        let text = to_text(&loaded.settlement).unwrap();
        assert_eq!(text, PORT_VEYRA.replace("\r\n", "\n"));
    }

    #[test]
    fn what_a_newer_version_wrote_is_kept() {
        let text = r#"{"format": 4, "mayor": "Ada",
            "roads": [{"id": 1, "lamps": true}],
            "districts": [{"id": 2, "use": "casinos", "tax": 3}],
            "things": [{"id": 3, "paint": "red"}],
            "kept": [{"from": "2:1:1", "roof": "flat"}]}"#;
        let loaded = from_text(text).unwrap();
        assert_eq!(loaded.notes, [FileNote::NewerFormat(4)]);
        let again = to_text(&loaded.settlement).unwrap();
        let again: serde_json::Value = serde_json::from_str(&again).unwrap();
        assert_eq!(again["mayor"], "Ada");
        assert_eq!(again["roads"][0]["lamps"], true);
        assert_eq!(again["districts"][0]["use"], "casinos");
        assert_eq!(again["districts"][0]["tax"], 3);
        assert_eq!(again["things"][0]["paint"], "red");
        assert_eq!(again["kept"][0]["roof"], "flat");
    }

    #[test]
    fn numbers_that_are_there_twice_and_lost_plots_are_told_once() {
        let text = r#"{"roads": [{"id": 1}], "districts": [{"id": 1}], "things": [{"id": 1}],
            "kept": [{"from": "1:0:0"}, {"from": "9:0:0"}], "gone": ["house"]}"#;
        assert_eq!(
            from_text(text).unwrap().notes,
            [
                FileNote::SameId(1),
                FileNote::LostPlot("9:0:0".into()),
                FileNote::LostPlot("house".into()),
            ]
        );
    }

    #[test]
    fn a_number_that_text_cannot_hold_is_named() {
        let mut plan = Settlement::default();
        plan.things.push(Thing {
            id: 5,
            preset: "dome".into(),
            size: Some([1.0, f64::NAN, 1.0]),
            ..Thing::default()
        });
        let why = to_text(&plan).unwrap_err().to_string();
        assert!(why.contains("\"dome\" 5"), "{why}");
        plan.roads.push(Road {
            id: 6,
            points: vec![[0.0, f64::INFINITY]],
            ..Road::default()
        });
        let why = to_text(&plan).unwrap_err().to_string();
        assert!(why.contains("the road 6"), "{why}");
    }

    #[test]
    fn other_text_is_refused() {
        assert!(matches!(from_text("[]x"), Err(FileError::Unreadable(_))));
        assert!(from_text(r#"{"roads": "none"}"#).is_err());
    }
}
