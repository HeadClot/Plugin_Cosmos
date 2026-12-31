use cosmos_planet::{Biome, Patches, Place, ShapeKind, Special};
use glam::DVec3;

use super::*;
use crate::map;
use crate::starts::Start;

fn temperate() -> Recipe {
    Start::Temperate.recipe(0)
}

fn found_with(
    recipe: &Recipe,
    uses: &[Use],
    exists: &(dyn Fn(&str) -> bool + Sync),
) -> Vec<Finding> {
    let ground = Ground::new(recipe, recipe.design_radius_m, None);
    let map = Map::new(&ground, map::SIZE);
    let subject = Subject {
        recipe,
        ground: &ground,
        map: &map,
        shares: &Shares::of(&map),
        uses,
        exists,
    };
    assert!(check(&subject, &|| false).is_none());
    check(&subject, &|| true).unwrap()
}

fn found(recipe: &Recipe) -> Vec<Finding> {
    found_with(recipe, &[], &|_| true)
}

/// The findings about one biome.
fn about(recipe: &Recipe, id: &str) -> Vec<Finding> {
    let slot = Some(recipe.biomes[id].slot);
    let found = found(recipe).into_iter();
    found.filter(|finding| finding.biome == slot).collect()
}

/// Applies the only fix there is and looks again.
fn fixed(recipe: &Recipe, finding: &Finding) -> Recipe {
    let mut recipe = recipe.clone();
    finding.fix.as_ref().expect("a fix").apply(&mut recipe);
    recipe
}

fn stroke(kind: StrokeKind, biome: &str, up: DVec3, radius_m: f64, soft: f64) -> Stroke {
    Stroke {
        id: "s".to_owned(),
        kind,
        amount: 1.0,
        biome: biome.to_owned(),
        radius_m,
        soft,
        path: vec![Stroke::point(up)],
        hidden: false,
        other: Default::default(),
    }
}

fn dab(biome: &str, radius_m: f64) -> Stroke {
    stroke(StrokeKind::Biome, biome, DVec3::X, radius_m, 0.0)
}

/// A biome like the grass, which nothing puts anywhere yet.
fn new_biome(recipe: &mut Recipe) -> &mut Biome {
    let slot = edits::free_slot(recipe).unwrap();
    let mut new = recipe.biomes["grass"].clone();
    (new.slot, new.name, new.place) = (slot, "New".to_owned(), None);
    recipe.biomes.insert("new".to_owned(), new);
    recipe.biomes.get_mut("new").unwrap()
}

fn dot(temperature_c: f64, moisture: f64) -> Option<Place> {
    Some(Place {
        temperature_c,
        moisture,
        ..Place::default()
    })
}

#[test]
fn the_starting_planets_have_no_problems() {
    let starts = Start::ALL
        .into_iter()
        .filter(|start| *start != Start::Surprise);
    for start in starts {
        assert_eq!(found(&start.recipe(0)), [], "{start:?}");
    }
}

#[test]
fn keys_are_never_shared() {
    let all = [
        Problem::MissingFile {
            file: String::new(),
        },
        Problem::BadSlot { id: String::new() },
        Problem::UnknownGround { generator: 0 },
        Problem::Wall {
            rise_m: 0.0,
            degrees: 0.0,
        },
        Problem::HighRelief {
            relief_m: 0.0,
            most_m: 0.0,
        },
        Problem::ManyStrokes { strokes: 0 },
        Problem::OtherSize {
            used_m: 0.0,
            designed_m: 0.0,
        },
        Problem::OtherSeed,
        Problem::Nowhere(Nowhere::Climate),
        Problem::Little { share: 0.0 },
    ];
    let keys: BTreeSet<_> = all.iter().map(Problem::key).collect();
    assert_eq!(keys.len(), all.len());
}

#[test]
fn a_missing_material_is_named_once_and_its_color_used() {
    let mut recipe = temperate();
    let grass = recipe.biomes.get_mut("grass").unwrap();
    for layer in &mut grass.layers {
        layer.material_asset = "gone.mat".to_owned();
    }
    recipe.biomes.get_mut("pine").unwrap().layers[0].material_asset = "there.mat".to_owned();
    let look = |recipe: &Recipe| found_with(recipe, &[], &|file| file == "there.mat");
    let [finding] = &look(&recipe)[..] else {
        panic!("one finding");
    };
    assert_eq!(finding.problem.level(), Level::Error);
    assert_eq!(finding.biome, Some(recipe.biomes["grass"].slot));
    let file = "gone.mat".to_owned();
    assert_eq!(finding.problem, Problem::MissingFile { file });
    let fixed = fixed(&recipe, finding);
    assert_eq!(look(&fixed), []);
    assert_eq!(fixed.biomes["pine"], recipe.biomes["pine"]);
}

/// Two people who each add a biome give them the same slot, and git keeps both.
#[test]
fn a_biome_with_a_taken_slot_gets_one_of_its_own() {
    let mut recipe = temperate();
    let twin = recipe.biomes["grass"].clone();
    recipe.biomes.insert("zz".to_owned(), twin);
    let all = found(&recipe);
    let about: Vec<_> = all
        .iter()
        .filter(|finding| matches!(&finding.problem, Problem::BadSlot { id } if id == "zz"))
        .collect();
    assert_eq!(about.len(), 1, "{all:?}");
    let fixed = fixed(&recipe, about[0]);
    assert_eq!(fixed.biomes["grass"], recipe.biomes["grass"]);
    assert_ne!(fixed.biomes["zz"].slot, fixed.biomes["grass"].slot);
    let is_bad = |finding: &Finding| matches!(finding.problem, Problem::BadSlot { .. });
    assert!(!found(&fixed).iter().any(is_bad));
}

/// The search for the border of a biome ends, however large the planet is.
#[test]
fn a_planet_as_large_as_a_galaxy_is_checked() {
    let mut recipe = temperate();
    recipe.design_radius_m = 1.0e18;
    recipe
        .biomes
        .get_mut("grass")
        .expect("grass")
        .ground
        .height_m = 500.0;
    found(&recipe);
}

#[test]
fn ground_of_another_version_is_an_error() {
    for generator in [0, GENERATOR + 1] {
        let recipe = Recipe {
            generator,
            ..temperate()
        };
        let [finding] = &found(&recipe)[..] else {
            panic!("one finding");
        };
        assert_eq!(finding.problem, Problem::UnknownGround { generator });
        assert_eq!(
            (finding.problem.level(), &finding.fix),
            (Level::Error, &None)
        );
    }
}

#[test]
fn ground_that_ends_in_a_wall_is_lowered() {
    for (id, shape, height_m) in [
        ("beach", ShapeKind::Mesas, 900.0),
        ("floor", ShapeKind::Rolling, 2000.0),
        ("grass", ShapeKind::Mesas, 4000.0),
    ] {
        let mut recipe = temperate();
        let ground = &mut recipe.biomes.get_mut(id).unwrap().ground;
        (ground.shape, ground.height_m) = (shape, height_m);
        let [finding] = &about(&recipe, id)[..] else {
            panic!("one finding about {id}");
        };
        let Problem::Wall { rise_m, degrees } = finding.problem else {
            panic!("{id}: {finding:?}");
        };
        assert!(rise_m > 15.0 && (45.0..90.0).contains(&degrees), "{id}");
        let fixed = fixed(&recipe, finding);
        let lower = fixed.biomes[id].ground.height_m;
        assert!(lower > height_m * 0.05 && lower < height_m, "{id}: {lower}");
        assert_eq!(about(&fixed, id), []);
    }
}

#[test]
fn hills_that_fit_their_biome_are_no_wall() {
    let mut recipe = temperate();
    recipe.biomes.get_mut("grass").unwrap().ground.height_m = 400.0;
    assert_eq!(found(&recipe), []);
}

#[test]
fn a_relief_too_high_for_the_planet_is_lowered() {
    let mut recipe = temperate();
    recipe.land.relief_m = 80_000.0;
    let all = found(&recipe);
    let finding = all.iter().find(|finding| finding.biome.is_none()).unwrap();
    let (relief_m, most_m) = (80_000.0, 60_000.0);
    assert_eq!(finding.problem, Problem::HighRelief { relief_m, most_m });
    assert_eq!(finding.problem.level(), Level::Warning);
    let fixed = fixed(&recipe, finding);
    assert!(found(&fixed).iter().all(|finding| finding.biome.is_some()));
    recipe.design_radius_m = 1000.7;
    let tiny = whole(&recipe);
    assert!(whole(&self::fixed(&recipe, &tiny[0])).is_empty());
}

/// Only what is found about the planet as a whole.
fn whole(recipe: &Recipe) -> Vec<Finding> {
    let found = found(recipe).into_iter();
    found.filter(|finding| finding.biome.is_none()).collect()
}

#[test]
fn covered_strokes_can_be_removed() {
    let mut recipe = temperate();
    recipe.strokes = vec![dab("desert", 40_000.0); 64];
    assert_eq!(whole(&recipe), []);
    // One that lies beside them, one that shows from under the last, and one
    // that is hidden and so counts for nothing.
    let beside = stroke(StrokeKind::Biome, "ice", DVec3::Y, 40_000.0, 0.0);
    recipe.strokes.insert(0, beside.clone());
    recipe.strokes.insert(1, dab("ice", 90_000.0));
    let mut hidden = dab("ice", 40_000.0);
    hidden.hidden = true;
    recipe.strokes.push(hidden.clone());
    let [finding] = &whole(&recipe)[..] else {
        panic!("one finding");
    };
    assert_eq!(finding.problem, Problem::ManyStrokes { strokes: 65 });
    let fixed = fixed(&recipe, finding);
    let left = [
        beside,
        dab("ice", 90_000.0),
        dab("desert", 40_000.0),
        hidden,
    ];
    assert_eq!(fixed.strokes, left);
    assert_eq!(whole(&fixed), []);
    // Nothing looks other than before.
    let picture = |recipe: &Recipe| {
        let ground = Ground::new(recipe, recipe.design_radius_m, None);
        let colors = crate::look::colors(recipe, crate::look::View::Biomes, None);
        Map::new(&ground, [128, 64]).pixels(&colors, crate::look::View::Biomes)
    };
    assert!(picture(&fixed) == picture(&recipe));
}

#[test]
fn strokes_that_all_show_have_no_fix() {
    let mut recipe = temperate();
    // Changes of the climate add up, so each of them counts.
    let warmer = stroke(StrokeKind::Temperature, "", DVec3::X, 40_000.0, 0.5);
    recipe.strokes = vec![warmer; 70];
    let [finding] = &whole(&recipe)[..] else {
        panic!("one finding");
    };
    assert_eq!(finding.problem, Problem::ManyStrokes { strokes: 70 });
    assert_eq!(finding.fix, None);
    // Many strokes side by side are fine.
    recipe.strokes = (0..200)
        .map(|i| {
            let up = map::at([f64::from(i) / 200.0, 0.5]);
            stroke(StrokeKind::Biome, "ice", up, 10_000.0, 0.5)
        })
        .collect();
    assert_eq!(whole(&recipe), []);
}

#[test]
fn a_long_stroke_covers_what_lies_along_it() {
    let recipe = temperate();
    let ways = [0.0, 0.02, 0.04].map(|z| DVec3::new(1.0, 0.0, z).normalize());
    let long = Stroke {
        path: ways.map(Stroke::point).into(),
        ..dab("desert", 40_000.0)
    };
    let covers = |radius_m: f64, up: DVec3, soft: f64| {
        // Their own soft edges show from under each other.
        let mut strokes = vec![stroke(StrokeKind::Biome, "ice", up, radius_m, 0.5); 70];
        strokes.push(Stroke {
            soft,
            ..long.clone()
        });
        let recipe = Recipe {
            strokes,
            ..recipe.clone()
        };
        whole(&recipe)[0].fix.is_some()
    };
    let between = DVec3::new(1.0, 0.0, 0.03).normalize();
    assert!(covers(30_000.0, between, 0.0));
    assert!(!covers(30_000.0, between, 0.5), "its soft edge");
    assert!(!covers(41_000.0, between, 0.0), "wider");
    let off = DVec3::new(1.0, 0.02, 0.03).normalize();
    assert!(!covers(30_000.0, off, 0.0), "beside it");
}

#[test]
fn a_planet_used_otherwise_than_it_was_made_for_says_so() {
    let mut recipe = temperate();
    let look = |recipe: &Recipe, uses: &[(f64, Option<u64>)]| {
        let uses: Vec<_> = uses
            .iter()
            .map(|(radius_m, seed)| Use {
                radius_m: *radius_m,
                seed: *seed,
            })
            .collect();
        let found = found_with(recipe, &uses, &|_| true).into_iter();
        found.map(|finding| finding.problem).collect::<Vec<_>>()
    };
    let radius = recipe.design_radius_m;
    let fine = [
        (radius * 0.5, None),
        (radius * 2.0, Some(3)),
        (radius, Some(recipe.seed)),
    ];
    assert_eq!(look(&recipe, &fine), []);
    let small = Problem::OtherSize {
        used_m: radius / 5.0,
        designed_m: radius,
    };
    let uses = [(radius * 3.0, None), (radius / 5.0, None)];
    assert_eq!(look(&recipe, &uses), [small]);
    recipe.strokes = vec![stroke(
        StrokeKind::Biome,
        "desert",
        DVec3::X,
        200_000.0,
        0.5,
    )];
    assert_eq!(look(&recipe, &fine), [Problem::OtherSeed]);
    assert_eq!(look(&recipe, &[(radius, Some(recipe.seed))]), []);
}

#[test]
fn a_dot_without_its_climate_moves_to_the_nearest_there_is() {
    for start in [Start::Temperate, Start::Ice, Start::Volcanic, Start::Ocean] {
        for place in [dot(-49.0, 100.0), dot(49.0, 0.0), dot(-10.0, 100.0)] {
            let mut recipe = start.recipe(0);
            let mut new = temperate().biomes["grass"].clone();
            new.slot = edits::free_slot(&recipe).unwrap();
            new.place = place;
            recipe.biomes.insert("new".to_owned(), new);
            // Some corners do have a climate on some planets.
            for finding in about(&recipe, "new") {
                assert_eq!(finding.problem.level(), Level::Info);
                let fixed = fixed(&recipe, &finding);
                assert_ne!(fixed, recipe);
                assert_eq!(about(&fixed, "new"), [], "{start:?}");
                assert_eq!(found(&fixed), [], "{start:?}");
            }
        }
    }
    let mut recipe = temperate();
    new_biome(&mut recipe).place = dot(-49.0, 100.0);
    let nowhere = Problem::Nowhere(Nowhere::Climate);
    assert_eq!(about(&recipe, "new")[0].problem, nowhere);
}

#[test]
fn a_biome_in_the_shadow_of_another_one_has_no_climate_of_its_own() {
    let mut recipe = temperate();
    let desert = recipe.biomes["desert"].place.clone().unwrap();
    // The same dot, with less reach.
    new_biome(&mut recipe).place = Some(Place {
        reach: 0.0,
        ..desert
    });
    let [finding] = &about(&recipe, "new")[..] else {
        panic!("one finding");
    };
    assert_eq!(finding.problem, Problem::Nowhere(Nowhere::Climate));
    assert_eq!(found(&fixed(&recipe, finding)), []);
}

#[test]
fn a_biome_under_special_ones_is_said_to_be_covered() {
    let mut recipe = temperate();
    // Everything above the sea is peaks, and all below is the sea floor.
    let peaks = recipe.biomes.get_mut("peaks").unwrap();
    peaks.special.as_mut().unwrap().altitude_m = Some([-99_999.0, 99_999.0]);
    let by = peaks.slot;
    let nowhere = Problem::Nowhere(Nowhere::Covered { by });
    for id in ["grass", "desert", "beach", "floor"] {
        let found = about(&recipe, id);
        assert_eq!(found.len(), 1, "{id}");
        assert_eq!(found[0].problem, nowhere, "{id}");
        // No other climate helps where all of them are covered.
        assert_eq!(found[0].fix, None, "{id}");
    }
}

#[test]
fn a_special_biome_whose_rules_never_hold_says_so() {
    let mut recipe = temperate();
    let special = Special {
        altitude_m: Some([40_000.0, 50_000.0]),
        patches: Some(Patches {
            size_m: 50_000.0,
            amount: 0.5,
        }),
        ..Special::default()
    };
    new_biome(&mut recipe).special = Some(special);
    let [finding] = &about(&recipe, "new")[..] else {
        panic!("one finding");
    };
    assert_eq!(finding.problem, Problem::Nowhere(Nowhere::Rules));
    assert_eq!(finding.fix, None);
}

#[test]
fn a_biome_only_for_painting_is_fine_once_it_is_painted() {
    for special in [None, Some(Special::default())] {
        let mut recipe = temperate();
        new_biome(&mut recipe).special = special;
        let nowhere = Problem::Nowhere(Nowhere::NotPainted);
        assert_eq!(about(&recipe, "new")[0].problem, nowhere);
        // Far smaller than a cell of the map.
        recipe.strokes = vec![dab("new", 50.0)];
        assert_eq!(found(&recipe), []);
        recipe.strokes[0].hidden = true;
        assert_eq!(about(&recipe, "new")[0].problem, nowhere);
    }
}

#[test]
fn a_biome_that_hardly_grows_gets_more_room() {
    let mut recipe = temperate();
    // Squeezed between its neighbours until little is left.
    let mut little = None;
    for step in 0..60 {
        new_biome(&mut recipe).place = dot(-30.0 + f64::from(step), 78.0);
        let found = about(&recipe, "new");
        recipe.biomes.remove("new").map(drop).unwrap();
        if let Some(Finding {
            problem: Problem::Little { share },
            ..
        }) = found.first()
        {
            assert!((0.0..LITTLE).contains(share));
            little = Some((step, found[0].clone()));
            break;
        }
    }
    let (step, finding) = little.expect("one of them hardly grows");
    new_biome(&mut recipe).place = dot(-30.0 + f64::from(step), 78.0);
    assert_eq!(found(&fixed(&recipe, &finding)), []);
}

#[test]
fn the_worst_comes_first() {
    let mut recipe = temperate();
    recipe.generator = 9;
    recipe.land.relief_m = 70_000.0;
    new_biome(&mut recipe);
    let levels: Vec<_> = found(&recipe).iter().map(|f| f.problem.level()).collect();
    assert!(levels.is_sorted());
    assert_eq!(levels.first(), Some(&Level::Error));
    assert_eq!(levels.last(), Some(&Level::Info));
}

#[test]
fn a_fix_for_a_biome_that_is_gone_does_nothing() {
    let recipe = temperate();
    for fix in [
        Fix::UseColor {
            slot: 30,
            file: String::new(),
        },
        Fix::LowerGround {
            slot: 30,
            height_m: 1.0,
        },
        Fix::MoveDot {
            slot: 30,
            temperature_c: 1.0,
            moisture: 1.0,
        },
    ] {
        let mut changed = recipe.clone();
        fix.apply(&mut changed);
        assert_eq!(changed, recipe);
    }
}
