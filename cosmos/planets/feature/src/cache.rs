//! Which tiles are on the GPU, and which are being built.

use std::collections::HashMap;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

use cosmos_planet::{Ground, TileId, TileMesh, VERTICES, Vertex};
use glam::DVec3;

/// Tiles on the GPU at most, about 107 KB each.
pub(crate) const SLOTS: usize = 1024;
/// Tiles being built at once.
const BUILDING: usize = 64;
/// Tiles uploaded in a frame at most.
const UPLOADS: usize = 48;

pub(crate) const SLOT_BYTES: u64 = VERTICES as u64 * size_of::<Vertex>() as u64;

/// A tile of one ground.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct Key {
    /// [`Ground::fingerprint`]: planets with the same ground share tiles.
    pub ground: u64,
    pub tile: TileId,
}

/// A tile to build.
pub(crate) struct Wanted {
    pub ground: Arc<Ground>,
    pub tile: TileId,
    /// More is sooner.
    pub need: f64,
}

#[derive(Clone, Copy)]
pub(crate) struct Held {
    pub slot: u32,
    pub centre: DVec3,
    /// See [`TileMesh::range`].
    pub range: [f64; 2],
    used: u64,
}

pub(crate) struct Cache {
    held: HashMap<Key, Held>,
    free: Vec<u32>,
    building: std::collections::HashSet<Key>,
    send: Sender<(Key, TileMesh)>,
    /// Locked only because a pass is `Sync`: the frame alone takes from it.
    built: Mutex<Receiver<(Key, TileMesh)>>,
    /// Tiles built since the pass was made.
    pub builds: u64,
    /// Whether a built tile found no room this frame.
    pub full: bool,
    pub frame: u64,
}

impl Cache {
    pub fn new() -> Self {
        let (send, built) = channel();
        Self {
            held: HashMap::new(),
            free: (0..SLOTS as u32).rev().collect(),
            building: Default::default(),
            send,
            built: Mutex::new(built),
            builds: 0,
            full: false,
            frame: 0,
        }
    }

    /// The tile, if it is up; it is kept for this frame.
    pub fn get(&mut self, key: Key) -> Option<Held> {
        let held = self.held.get_mut(&key)?;
        held.used = self.frame;
        Some(*held)
    }

    pub fn held(&self) -> usize {
        self.held.len()
    }

    pub fn building(&self) -> usize {
        self.building.len()
    }

    /// Starts building what is wanted, the most needed first.
    pub fn request(&mut self, mut wanted: Vec<Wanted>) {
        wanted.sort_by(|a, b| b.need.total_cmp(&a.need));
        for Wanted { ground, tile, .. } in wanted {
            if self.building.len() >= BUILDING {
                break;
            }
            let key = Key {
                ground: ground.fingerprint(),
                tile,
            };
            if self.held.contains_key(&key) || !self.building.insert(key) {
                continue;
            }
            let send = self.send.clone();
            helio_tasks::compute(move || {
                let mesh = TileMesh::build(&ground, tile);
                // Gone with the pass that asked.
                let _ = send.send((key, mesh));
            });
        }
    }

    /// Writes what was built into `vertices`, over the tiles unused longest.
    pub fn upload(&mut self, queue: &wgpu::Queue, vertices: &wgpu::Buffer) {
        self.full = false;
        for _ in 0..UPLOADS {
            let built = self.built.get_mut().ok().and_then(|b| b.try_recv().ok());
            let Some((key, mesh)) = built else {
                return;
            };
            self.building.remove(&key);
            self.builds += 1;
            let slot = match self.free.pop() {
                Some(slot) => slot,
                None => {
                    // Never one the last frame drew.
                    let last = self.frame.saturating_sub(1);
                    let oldest = self
                        .held
                        .iter()
                        .filter(|(_, h)| h.used < last)
                        .min_by_key(|(_, h)| h.used)
                        .map(|(k, _)| *k);
                    match oldest.and_then(|k| self.held.remove(&k)) {
                        Some(held) => held.slot,
                        // All in use: the parent stays.
                        None => {
                            self.full = true;
                            continue;
                        }
                    }
                }
            };
            queue.write_buffer(
                vertices,
                u64::from(slot) * SLOT_BYTES,
                bytemuck::cast_slice(&mesh.vertices),
            );
            self.held.insert(
                key,
                Held {
                    slot,
                    centre: mesh.centre,
                    range: mesh.range,
                    used: self.frame,
                },
            );
        }
    }
}
