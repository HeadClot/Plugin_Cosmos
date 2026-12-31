#[cfg(test)]
mod season_trial {
    use std::time::{Duration, Instant};

    use pulsar_component_lifecycle::SessionKind;

    use super::*;
    use crate::clouds;

    /// Two skies with the same weather. In one the sun goes north and the planet
    /// gets warmer, in the other the sun goes south.
    #[test]
    fn a_season_comes_while_the_weather_runs() {
        let make = || {
            let mut world = World::default();
            let (owner, sky, climate) = (world.spawn(), world.spawn(), world.spawn());
            world.insert(sky, attachments::ComponentOwner::new(owner, true));
            let atmosphere = AtmosphereComponent {
                clouds_enabled: true,
                weather_speed: 1000.0,
                ..AtmosphereComponent::default()
            };
            world.insert(sky, atmosphere);
            let mut custom = ClimateComponent::default();
            custom.kind = crate::ClimateKind::Custom;
            custom.sun_latitude_deg = 0.0;
            world.insert(climate, attachments::ComponentOwner::new(owner, true));
            world.insert(climate, custom);
            world.insert(owner, attachments::ComponentAttachments(vec![sky, climate]));
            let mut scope = SessionScope::new(SessionKind::Headless);
            // The first weather is made on a thread of its own.
            let since = Instant::now();
            while world.get::<WeatherInPlay>(sky).is_none_or(|it| it.waits) {
                assert!(
                    since.elapsed() < Duration::from_secs(60),
                    "no weather comes"
                );
                go_on(&mut world, &mut scope, 0.0);
                std::thread::sleep(Duration::from_millis(1));
            }
            (world, scope, sky, climate)
        };
        let now = |world: &World, sky| world.get::<WeatherInPlay>(sky).map_or(-1.0, |it| it.now);
        let radius = f64::from(AtmosphereComponent::default().planet_radius_km) * 1000.0;
        let places: Vec<DVec3> = (0..300)
            .map(|i| {
                let (y, a) = ((f64::from(i) + 0.5) / 150.0 - 1.0, f64::from(i) * 2.399_963);
                let across = (1.0 - y * y).sqrt();
                DVec3::new(across * a.cos(), y - 1.0, across * a.sin()) * radius
            })
            .collect();
        // Warmth at every place, and its mean in the north and in the south.
        let warmth = |world: &World| -> Vec<f32> {
            let mut near = Vec::new();
            clouds::weather_at(world, &places, &mut near);
            near.into_iter()
                .map(|it| it.expect("weather").warmth)
                .collect()
        };
        let halves = |all: &[f32]| {
            let mean = |part: &[f32]| part.iter().sum::<f32>() / part.len() as f32;
            (mean(&all[150..]), mean(&all[..150]))
        };
        let mut both = [make(), make()];
        let began = Instant::now();
        for hour in 0..72 {
            let mut largest = [0.0_f32; 2];
            for (which, (world, scope, sky, climate)) in both.iter_mut().enumerate() {
                if (6..30).contains(&hour) {
                    // A little every hour, as Cosmos would.
                    let way = if which == 0 { 1.0 } else { -1.0 };
                    let mut climate = world.get_mut::<ClimateComponent>(*climate).unwrap();
                    climate.sun_latitude_deg += way;
                    if which == 0 {
                        climate.warmest_c += 0.5;
                    }
                }
                let (start, asked) = (now(world, *sky), f64::from(hour + 1) * 3600.0);
                let mut last = start;
                let mut was = Some(warmth(world));
                let since = Instant::now();
                while now(world, *sky) < asked {
                    assert!(since.elapsed() < Duration::from_secs(60), "it stands still");
                    go_on(world, scope, 0.05);
                    let is = now(world, *sky);
                    assert!(is >= last, "it began anew: {last} {is}");
                    if is > last {
                        let after = warmth(world);
                        if let Some(was) = &was {
                            let most = after.iter().zip(was).map(|(a, b)| (a - b).abs());
                            largest[which] = largest[which].max(most.fold(0.0, f32::max));
                        }
                        was = Some(after);
                    }
                    last = is;
                    std::thread::sleep(Duration::from_millis(1));
                }
            }
            if hour % 6 == 5 {
                let [a, b] = [0, 1].map(|i| halves(&warmth(&both[i].0)));
                println!(
                    "TRIAL hour {}: sun north (N {:.2}, S {:.2}), sun south (N {:.2}, S {:.2}) K; largest change in a step {largest:?} K; {:.0} s",
                    hour + 1,
                    a.0,
                    a.1,
                    b.0,
                    b.1,
                    began.elapsed().as_secs_f64()
                );
            }
        }
        let [a, b] = [0, 1].map(|i| halves(&warmth(&both[i].0)));
        assert!(
            a.0 > b.0 + 0.2,
            "the north is not warmer with the sun over it"
        );
        assert!(a.0 - a.1 > b.0 - b.1 + 0.2, "the sun makes no difference");
    }
}
