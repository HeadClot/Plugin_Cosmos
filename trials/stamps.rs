/// A planet as Cosmos makes them: hills, a pad for a town and a road out of it.
#[test]
fn trial_a_pad_and_a_road_on_a_planet_with_hills() {
    for r in [2_000.0, 50_000.0, 6_371_000.0] {
        let ground = |stamps| PlanetRecipe {
            radius_m: r,
            voxel_size_m: 0.5,
            stamps: Stamps::new(stamps),
            ..PlanetRecipe::default()
        };
        let mut town = stamp(
            Outline::Circle {
                radius: centimetres(150.0),
            },
            r,
        );
        town.keep_off = true;
        let mut road = stamp(
            Outline::Path {
                points: vec![
                    [0, 0],
                    [centimetres(500.0), 0],
                    [centimetres(900.0), centimetres(300.0)],
                ],
                width: centimetres(8.0),
            },
            r,
        );
        road.border = centimetres(6.0);
        let natural = Planet::new(ground(Vec::new())).unwrap();
        let with = Planet::new(ground(vec![town, road])).unwrap();
        let spread = |planet: &Planet, places: &[(f64, f64)]| {
            let all = places.iter().map(|(e, s)| height_at(planet, *e, *s));
            let (low, high) = all.fold((f64::MAX, f64::MIN), |(l, h), it| (l.min(it), h.max(it)));
            (low, high)
        };
        let pad: Vec<_> = (0..400)
            .map(|n| {
                let (far, way) = (148.0 * (f64::from(n) / 400.0).sqrt(), f64::from(n) * 2.4);
                (far * way.cos(), far * way.sin())
            })
            .collect();
        // Along the road and to both sides of it.
        let lane: Vec<_> = (160..500)
            .flat_map(|e| [-3.0, 0.0, 3.0].map(|s| (f64::from(e), s)))
            .collect();
        println!(
            "TRIAL radius {r} m: pad {:?} was {:?}; road {:?} was {:?}",
            spread(&with, &pad),
            spread(&natural, &pad),
            spread(&with, &lane),
            spread(&natural, &lane)
        );
        for places in [&pad, &lane] {
            let (low, high) = spread(&with, places);
            assert!(
                (low - 30.0).abs() < 0.1 && (high - 30.0).abs() < 0.1,
                "{low} {high}"
            );
        }
        for east in [-400.0, 1_500.0] {
            assert_eq!(height_at(&with, east, 0.0), height_at(&natural, east, 0.0));
        }
    }
}
