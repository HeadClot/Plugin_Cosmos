//! The clocks of the solar systems, from the server to its players.
//!
//! The engine gives players the server's game time. What time it is in a system
//! follows from that and from a few numbers, which change only when a speed does. So
//! only these are sent: once to whoever joins, and again when they change.

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

use cosmos_system::clock::LevelClock;
use pulsar_class::replication::has_authority;
use pulsar_scene_model::attachments;
use pulsar_scene_model::frames::frame_time;
use pulsar_scenedb::{Entity, World};

use crate::{StarSystemComponent, sync};

/// The name of this among what servers tell.
pub const STATE: &str = "cosmos.clocks";

/// What the players of this server were told.
#[derive(Default)]
struct Told(Mutex<HashMap<u64, String>>);

/// What is new since the last call, for `ReplicatedStateRegistration`.
pub fn news(world: &World, anew: bool, say: &mut dyn FnMut(u64, Vec<u8>)) {
    let told = world.extension::<Told>();
    let mut told = told.0.lock().unwrap_or_else(PoisonError::into_inner);
    if anew {
        told.clear();
    }
    let mut gone = std::mem::take(&mut *told);
    for (component, chosen) in world.query::<&StarSystemComponent>() {
        if chosen.clock.is_empty() {
            continue;
        }
        let Some(key) = attachments::shared_key(world, component) else {
            continue;
        };
        if gone.remove(&key).as_ref() != Some(&chosen.clock) {
            say(key, chosen.clock.clone().into_bytes());
        }
        told.insert(key, chosen.clock.clone());
    }
    for key in gone.into_keys() {
        say(key, Vec::new());
    }
}

/// Takes in what the server said, on a player's machine.
pub fn hear(world: &mut World, key: u64, piece: &[u8]) -> Result<bool, String> {
    if has_authority(world) {
        return Err("only players are told".into());
    }
    let is_it = |component: &Entity| attachments::shared_key(world, *component) == Some(key);
    let component = { world.query::<&StarSystemComponent>() }
        .map(|(component, _)| component)
        .find(is_it);
    let Some(component) = component else {
        return Ok(piece.is_empty());
    };
    if piece.is_empty() {
        return Ok(true);
    }
    let numbers = std::str::from_utf8(piece).unwrap_or_default();
    let clock = LevelClock::from_numbers(numbers, frame_time(world).0);
    let clock = clock.ok_or("this is no clock")?;
    world.insert(component, clock);
    sync::keep(world, component, numbers.to_owned());
    Ok(true)
}
