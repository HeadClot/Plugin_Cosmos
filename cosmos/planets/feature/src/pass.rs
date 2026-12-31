//! The G-buffer drawer.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use bytemuck::{Pod, Zeroable};
use cosmos_planet::{
    COARSE_SPLIT, Globe, Ground, LAYERS, Recipe, SLOTS as BIOMES, SPLIT, Selection, TileId, Tiles,
    VERTICES, View, indices, select,
};
use cosmos_planet_api::{PLANETS, Planet};
use glam::{DQuat, DVec3, DVec4};
use helio_core::graph::ports::{Contract, Io, Opt, Port, PortDecl, Ports, Texture, Value};
use helio_core::{
    PassContext, PassIo, PortReads, PrepareContext, RenderPass, Result as HelioResult,
};
use helio_feature_api::{Feature, FeatureRegistrar, pass_node};
use helio_frame_api::gbuffer::{self, GBufferTargets};
use helio_frame_api::{FrameNode, Phase};

use crate::cache::{Cache, Key, SLOT_BYTES, SLOTS, Wanted};

/// A drawn tile as the GPU reads it.
#[derive(Clone, Copy, Pod, Zeroable)]
#[repr(C)]
struct GpuTile {
    centre: [f32; 3],
    slot: u32,
    turn: [f32; 4],
    prev_centre: [f32; 3],
    moving: u32,
    prev_turn: [f32; 4],
    /// Which of the frame's planets it is part of.
    planet: u32,
    pad: [u32; 3],
    /// The way out at its middle, times its distance from the planet's.
    out: [f32; 3],
    pad_out: u32,
}

/// A layer of a biome's ground as the GPU reads it.
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
#[repr(C)]
struct GpuLayer {
    color: [f32; 3],
    /// 0 for a layer that is not there.
    used: u32,
    /// Degrees from flat it lies between.
    slope: [f32; 2],
    pad: [f32; 2],
}

/// The layers of one planet: [`LAYERS`] for each slot.
const PLANET_LAYERS: usize = BIOMES * LAYERS;

fn layers(recipe: &Recipe) -> [GpuLayer; PLANET_LAYERS] {
    let mut out = [GpuLayer::zeroed(); PLANET_LAYERS];
    for biome in recipe.biomes.values() {
        let slot = usize::from(biome.slot);
        if slot >= BIOMES {
            continue;
        }
        let place = &mut out[slot * LAYERS..][..LAYERS];
        // Without layers it looks as it does on the map.
        place[0] = GpuLayer {
            color: biome.map_color.linear(),
            used: 1,
            slope: [-90.0, 180.0],
            pad: [0.0; 2],
        };
        for (to, layer) in place.iter_mut().zip(&biome.layers) {
            // What starts at flat ground, or ends at a wall, has no edge there.
            let slope = layer.slope_deg.map_or([-90.0, 180.0], |[from, to]| {
                [
                    if from <= 0.0 { -90.0 } else { from as f32 },
                    if to >= 90.0 { 180.0 } else { to as f32 },
                ]
            });
            *to = GpuLayer {
                color: layer.color.linear(),
                used: 1,
                slope,
                pad: [0.0; 2],
            };
        }
    }
    out
}

#[derive(Clone, Copy, Pod, Zeroable)]
#[repr(C)]
struct GpuFrame {
    screen: [f32; 2],
    vertices: u32,
    pad: u32,
}

/// What the pass did last frame.
#[derive(Clone, Copy, Debug, Default)]
pub struct TerrainStats {
    /// Tiles drawn.
    pub drawn: u32,
    /// Tiles on the GPU.
    pub held: u32,
    /// Tiles being built.
    pub building: u32,
    /// Tiles built since the pass was made.
    pub builds: u64,
}

/// The handle to the pass's stats.
pub type SharedStats = Arc<Mutex<TerrainStats>>;

/// The pass's stats, for a host or a test (`Renderer::offered`).
pub const TERRAIN_STATS: Contract<Value<SharedStats>> =
    Contract::<Value<SharedStats>>::value("terrain_stats", "headclot.cosmos.stats");

/// The ports of [`TerrainPass`].
#[derive(Clone, Copy)]
pub struct TerrainPorts {
    targets: GBufferTargets,
    depth: Port<Texture>,
    planets: Opt<Value<Vec<Planet>>>,
    stats: Port<Value<SharedStats>>,
}

impl Ports for TerrainPorts {
    fn declare(io: &mut Io) -> Self {
        Self {
            targets: GBufferTargets::declare(io),
            depth: io.draw("depth", gbuffer::DEPTH),
            planets: io.payload(PLANETS),
            stats: io.offer("stats", TERRAIN_STATS),
        }
    }
}

struct Buffers {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    tiles: wgpu::Buffer,
    frame: wgpu::Buffer,
    layers: wgpu::Buffer,
    index_count: u32,
}

/// A planet as it was last drawn.
struct Shown {
    centre: DVec3,
    turn: DQuat,
    look: Look,
    /// The look that is being built, while `look` stays.
    next: Option<Look>,
}

/// A ground with the recipe that colours it. The two only make sense together:
/// a tile's vertices name biomes by their place in the recipe.
#[derive(Clone)]
struct Look {
    ground: Arc<Ground>,
    recipe: Arc<Recipe>,
    /// It changes all the time, so it is drawn with fewer tiles.
    coarse: bool,
}

impl Look {
    fn is_same_ground(&self, other: &Self) -> bool {
        self.ground.fingerprint() == other.ground.fingerprint()
    }

    /// What to build now, when this is the newest look and `next` was being built.
    /// What was begun is finished first: a planet that is dragged changes sooner
    /// than its tiles are there, and would else stay as it was until it is let go.
    /// Then nobody waits for what it was on the way.
    fn or_begun(self, next: Option<Self>) -> Self {
        let is_late = |next: &Self| next.coarse && !self.coarse;
        next.filter(|next| !next.is_same_ground(&self) && !is_late(next))
            .unwrap_or(self)
    }

    /// The look before this one, if that is the one to draw. It stays until
    /// every tile in view of a new ground is there; new colours of the same
    /// ground show at once.
    fn held<'a>(&self, was: Option<&'a Self>, waiting: bool) -> Option<&'a Self> {
        was.filter(|was| waiting && !was.is_same_ground(self))
    }
}

/// Draws the planets the scene publishes ([`PLANETS`]).
pub struct TerrainPass {
    decls: Vec<PortDecl>,
    io: TerrainPorts,
    pipeline: wgpu::RenderPipeline,
    /// Made when there is first a planet.
    buffers: Option<Buffers>,
    group: Option<(wgpu::Buffer, wgpu::BindGroup)>,
    /// Whose layers are on the GPU, in order.
    looks: Vec<Arc<Recipe>>,
    cache: Cache,
    /// Each planet, last frame.
    before: HashMap<u64, Shown>,
    /// Whether a planet was drawn that is not the newest.
    behind: bool,
    selection: Selection,
    drawn: u32,
    stats: SharedStats,
}

/// The tiles of one planet in the cache.
struct PlanetTiles<'a> {
    cache: &'a mut Cache,
    ground: u64,
}

impl Tiles for PlanetTiles<'_> {
    fn ready(&mut self, tile: TileId) -> Option<[f64; 2]> {
        let ground = self.ground;
        self.cache.get(Key { ground, tile }).map(|held| held.range)
    }
}

/// Finds the tiles of `ground` for `view`, and says which are missing.
fn select_tiles(cache: &mut Cache, ground: &Ground, view: &View, out: &mut Selection) {
    let globe = Globe {
        radius: ground.radius(),
        range: ground.range(),
    };
    let ground = ground.fingerprint();
    select(&globe, view, &mut PlanetTiles { cache, ground }, out);
}

impl TerrainPass {
    pub fn new(device: &wgpu::Device) -> Self {
        let (decls, io) = TerrainPorts::declared(Vec::new());
        let shader = helio_core::shader::module_with(
            device,
            "terrain",
            helio_core::include_wgsl!("../shaders/terrain.wgsl"),
            &[
                gbuffer::SURFACE_SNIPPET,
                gbuffer::OUTPUT_SNIPPET,
                gbuffer::MOTION_SNIPPET,
            ],
        );
        let targets = gbuffer::TARGET_FORMATS.map(|format| Some(format.into()));
        let pipeline = helio_core::shader::create_render_pipeline(
            device,
            wgpu::RenderPipelineDescriptor {
                label: Some("terrain"),
                layout: None,
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("terrain_vertex"),
                    buffers: &[],
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("terrain_fragment"),
                    targets: &targets,
                    compilation_options: Default::default(),
                }),
                primitive: wgpu::PrimitiveState {
                    cull_mode: Some(wgpu::Face::Back),
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: wgpu::TextureFormat::Depth32Float,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(helio_core::depth::NEARER),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            },
        );
        Self {
            decls,
            io,
            pipeline,
            buffers: None,
            group: None,
            looks: Vec::new(),
            cache: Cache::new(),
            before: HashMap::new(),
            behind: false,
            selection: Selection::default(),
            drawn: 0,
            stats: Arc::default(),
        }
    }

    fn make_buffers(device: &wgpu::Device, queue: &wgpu::Queue) -> Buffers {
        let buffer = |label, size, usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size,
                usage: usage | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let list = indices();
        let indices = buffer(
            "terrain indices",
            size_of_val(list.as_slice()) as u64,
            wgpu::BufferUsages::INDEX,
        );
        queue.write_buffer(&indices, 0, bytemuck::cast_slice(&list));
        Buffers {
            vertices: buffer(
                "terrain vertices",
                SLOTS as u64 * SLOT_BYTES,
                wgpu::BufferUsages::STORAGE,
            ),
            indices,
            tiles: buffer(
                "terrain tiles",
                (SLOTS * size_of::<GpuTile>()) as u64,
                wgpu::BufferUsages::STORAGE,
            ),
            frame: buffer(
                "terrain frame",
                size_of::<GpuFrame>() as u64,
                wgpu::BufferUsages::UNIFORM,
            ),
            layers: Self::layer_buffer(device, 1),
            index_count: list.len() as u32,
        }
    }

    fn layer_buffer(device: &wgpu::Device, planets: usize) -> wgpu::Buffer {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("terrain layers"),
            size: (planets * PLANET_LAYERS * size_of::<GpuLayer>()) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    /// Writes the planets' layers when they are not the ones that are there.
    fn upload_layers(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        looks: Vec<Arc<Recipe>>,
    ) {
        let same = self.looks.len() == looks.len()
            && std::iter::zip(&self.looks, &looks).all(|(a, b)| Arc::ptr_eq(a, b));
        let Some(buffers) = self.buffers.as_mut().filter(|_| !same) else {
            return;
        };
        let all: Vec<GpuLayer> = looks.iter().flat_map(|look| layers(look)).collect();
        let bytes: &[u8] = bytemuck::cast_slice(&all);
        if buffers.layers.size() < bytes.len() as u64 {
            buffers.layers = Self::layer_buffer(device, looks.len().next_power_of_two());
            self.group = None;
        }
        queue.write_buffer(&buffers.layers, 0, bytes);
        self.looks = looks;
    }
}

impl RenderPass for TerrainPass {
    fn name(&self) -> &'static str {
        "Terrain"
    }

    fn ports(&self) -> &[PortDecl] {
        &self.decls
    }

    fn offer(&self, ports: &mut PassIo<'_>) {
        ports.publish(self.io.stats, self.stats.clone());
    }

    fn settling_frames(&self) -> u32 {
        // Tiles arrive over the frames after what needs them is first seen.
        32
    }

    fn needs_frame(&self) -> bool {
        // Without room for them, tiles would be built for ever.
        self.behind || (self.cache.building() > 0 && !self.cache.full)
    }

    fn prepare(&mut self, ctx: &PrepareContext) -> HelioResult<()> {
        self.drawn = 0;
        let planets = ctx.try_value(self.io.planets).filter(|p| !p.is_empty());
        let Some(planets) = planets else {
            // Nothing to draw: the buffers go with the last planet.
            (self.buffers, self.group) = (None, None);
            self.cache = Cache::new();
            self.before.clear();
            self.behind = false;
            self.looks.clear();
            return Ok(());
        };
        let buffers = self
            .buffers
            .get_or_insert_with(|| Self::make_buffers(ctx.device, ctx.queue));
        self.cache.frame += 1;
        self.cache.upload(ctx.queue, &buffers.vertices);

        let camera = ctx.camera_data;
        let [x, y, z, _] = camera.position_near;
        let origin = ctx.world_origin;
        let eye = origin + glam::Vec3::new(x, y, z).as_dvec3();
        // In the frame, that is, from the origin.
        let frustum = helio_core::depth::frustum_planes(camera.view_proj)
            .map(|plane| DVec4::from(glam::Vec4::from(plane)));

        let mut tiles: Vec<GpuTile> = Vec::new();
        let mut wanted: Vec<Wanted> = Vec::new();
        let mut before = HashMap::with_capacity(planets.len());
        let mut looks = Vec::with_capacity(planets.len());
        self.behind = false;
        for (index, planet) in planets.iter().enumerate() {
            let turn = planet.rotation;
            let back = turn.inverse();
            let place = planet.centre - origin;
            let view = View {
                eye: back * (eye - planet.centre),
                frustum: frustum.map(|plane| {
                    let normal = plane.truncate();
                    let length = normal.length();
                    if length <= f64::EPSILON {
                        return DVec4::ZERO;
                    }
                    ((back * normal) / length).extend((plane.w + normal.dot(place)) / length)
                }),
                split: if planet.coarse { COARSE_SPLIT } else { SPLIT },
            };
            let mut was = self.before.remove(&planet.id);
            let newest = Look {
                ground: planet.ground.clone(),
                recipe: planet.recipe.clone(),
                coarse: planet.coarse,
            };
            // Unless the newest is the one that is shown: a change was undone.
            let begun = was.as_mut().and_then(|was| {
                let begun = was.next.take();
                begun.filter(|_| !was.look.is_same_ground(&newest))
            });
            let mut look = newest.clone().or_begun(begun);
            select_tiles(&mut self.cache, &look.ground, &view, &mut self.selection);
            wanted.extend(self.selection.wanted.iter().map(|&(tile, need)| Wanted {
                ground: look.ground.clone(),
                tile,
                need,
            }));
            // A changed planet keeps its old ground until all of the new one
            // that is in view is there, and then changes in one frame. Without
            // room for both, it changes at once.
            let mut next = None;
            let waiting = !self.selection.wanted.is_empty() && !self.cache.full;
            if let Some(was) = look.held(was.as_ref().map(|was| &was.look), waiting) {
                select_tiles(&mut self.cache, &was.ground, &view, &mut self.selection);
                next = Some(std::mem::replace(&mut look, was.clone()));
            }
            self.behind |= !look.is_same_ground(&newest);
            looks.push(look.recipe.clone());
            let ground = look.ground.fingerprint();
            let (was_centre, was_turn) = was
                .as_ref()
                .map_or((planet.centre, turn), |was| (was.centre, was.turn));
            let moving = u32::from(was_centre != planet.centre || was_turn != turn);
            before.insert(
                planet.id,
                Shown {
                    centre: planet.centre,
                    turn,
                    look,
                    next,
                },
            );
            for &tile in &self.selection.draw {
                if tiles.len() == SLOTS {
                    break;
                }
                let Some(held) = self.cache.get(Key { ground, tile }) else {
                    continue;
                };
                tiles.push(GpuTile {
                    centre: (turn * held.centre + place).as_vec3().to_array(),
                    slot: held.slot,
                    turn: turn.as_quat().to_array(),
                    prev_centre: (was_turn * held.centre + (was_centre - origin))
                        .as_vec3()
                        .to_array(),
                    moving,
                    prev_turn: was_turn.as_quat().to_array(),
                    planet: index as u32,
                    pad: [0; 3],
                    out: held.centre.as_vec3().to_array(),
                    pad_out: 0,
                });
            }
        }
        self.before = before;
        self.cache.request(wanted);
        self.upload_layers(ctx.device, ctx.queue, looks);
        let Some(buffers) = &self.buffers else {
            return Ok(());
        };
        self.drawn = tiles.len() as u32;
        if !tiles.is_empty() {
            ctx.queue
                .write_buffer(&buffers.tiles, 0, bytemuck::cast_slice(&tiles));
        }
        ctx.queue.write_buffer(
            &buffers.frame,
            0,
            bytemuck::bytes_of(&GpuFrame {
                screen: [ctx.width as f32, ctx.height as f32],
                vertices: VERTICES,
                pad: 0,
            }),
        );
        if self.group.as_ref().is_none_or(|(c, _)| c != ctx.camera) {
            let entries = [
                ctx.camera,
                &buffers.frame,
                &buffers.vertices,
                &buffers.tiles,
                &buffers.layers,
            ];
            let entries: [wgpu::BindGroupEntry<'_>; 5] =
                std::array::from_fn(|i| wgpu::BindGroupEntry {
                    binding: i as u32,
                    resource: entries[i].as_entire_binding(),
                });
            let group = ctx.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("terrain"),
                layout: &self.pipeline.get_bind_group_layout(0),
                entries: &entries,
            });
            self.group = Some((ctx.camera.clone(), group));
        }
        if let Ok(mut stats) = self.stats.lock() {
            *stats = TerrainStats {
                drawn: self.drawn,
                held: self.cache.held() as u32,
                building: self.cache.building() as u32,
                builds: self.cache.builds,
            };
        }
        Ok(())
    }

    fn execute(&mut self, ctx: &mut PassContext) -> HelioResult<()> {
        let (Some(buffers), Some((_, group))) = (&self.buffers, &self.group) else {
            return Ok(());
        };
        if self.drawn == 0 {
            return Ok(());
        }
        let views = self.io.targets.ports().map(|port| ctx.view(port));
        let store = wgpu::StoreOp::Store;
        let load = wgpu::LoadOp::Load;
        let attachments = views.each_ref().map(|view| {
            Some(wgpu::RenderPassColorAttachment {
                view,
                resolve_target: None,
                depth_slice: None,
                ops: wgpu::Operations { load, store },
            })
        });
        let depth = ctx.view(self.io.depth);
        let mut cmds = ctx.graphics_cmds();
        let mut pass = cmds.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("terrain"),
            color_attachments: &attachments,
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &depth,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, group, &[]);
        pass.set_index_buffer(buffers.indices.slice(..), wgpu::IndexFormat::Uint32);
        pass.draw_indexed(0..buffers.index_count, 0, 0..self.drawn);
        Ok(())
    }
}

/// Planet terrain in the G-buffer.
pub struct TerrainFeature;

impl Feature for TerrainFeature {
    fn id(&self) -> &'static str {
        "headclot.cosmos"
    }

    fn register(&self, registrar: &mut FeatureRegistrar<'_>) {
        registrar.node(
            pass_node(
                "terrain_gbuffer",
                "Geometry: Terrain",
                "Passes: Geometry",
                "Draws the planets' ground into the G-buffer.",
                |build| {
                    build
                        .graph
                        .add_pass(Box::new(TerrainPass::new(build.env.device)));
                    Ok(())
                },
            )
            .with_ports::<TerrainPorts>()
            .drawer(Phase::GBuffer, 35)
            .main_only(),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_biome_has_its_layers_or_its_map_colour() {
        let text = include_str!("../../world/starts/temperate.planet");
        let mut recipe = cosmos_planet::from_text(text).expect("reads").recipe;
        recipe
            .biomes
            .get_mut("beach")
            .expect("beach")
            .layers
            .clear();
        let all = layers(&recipe);
        let of = |id: &str| &all[usize::from(recipe.biomes[id].slot) * LAYERS..][..LAYERS];
        let used = |id| of(id).iter().filter(|layer| layer.used == 1).count();
        assert_eq!((used("grass"), used("beach")), (2, 1));
        assert_eq!(of("grass")[1].slope, [32.0, 180.0]);
        assert_eq!(
            of("beach")[0].color,
            recipe.biomes["beach"].map_color.linear()
        );
        assert!(all[11 * LAYERS..].iter().all(|layer| layer.used == 0));
    }

    /// New ground with the old colours, or the other way round, would show a
    /// planet that never was.
    #[test]
    fn ground_and_colours_change_together() {
        let text = include_str!("../../world/starts/temperate.planet");
        let recipe = cosmos_planet::from_text(text).expect("reads").recipe;
        let look = |recipe: &Recipe| Look {
            ground: Arc::new(Ground::new(recipe, recipe.design_radius_m, None)),
            recipe: Arc::new(recipe.clone()),
            coarse: false,
        };
        let was = look(&recipe);
        let mut recoloured = recipe.clone();
        recoloured
            .biomes
            .get_mut("beach")
            .expect("beach")
            .layers
            .clear();
        let mut other = recipe.clone();
        other.seed += 1;
        let (recoloured, other) = (look(&recoloured), look(&other));
        let held = |new: &Look, waiting| {
            new.held(Some(&was), waiting)
                .map(|held| Arc::ptr_eq(&held.recipe, &was.recipe))
        };
        assert_eq!(held(&other, true), Some(true), "its tiles are not there");
        assert_eq!(held(&other, false), None, "its tiles are there");
        assert_eq!(held(&recoloured, true), None, "the ground is the same");
        assert!(other.held(None, true).is_none(), "nothing was drawn before");
        // While `other` is being built, a newer one waits for it. Its own colours
        // may change meanwhile.
        let built = |newest: &Look| newest.clone().or_begun(Some(other.clone()));
        assert!(built(&was).is_same_ground(&other));
        let repainted = Look {
            recipe: was.recipe.clone(),
            ..other.clone()
        };
        assert!(Arc::ptr_eq(&built(&repainted).recipe, &was.recipe));
        assert!(was.clone().or_begun(None).is_same_ground(&was));
        // One from the middle of a drag is given up when the drag ends.
        let dragged = Look {
            coarse: true,
            ..other.clone()
        };
        let build = |newest: Look| newest.or_begun(Some(dragged.clone()));
        assert!(build(was.clone()).is_same_ground(&was));
        let on = Look {
            coarse: true,
            ..was.clone()
        };
        assert!(build(on).is_same_ground(&other));
    }

    /// The rows are written as they lie in memory.
    #[test]
    fn rows_are_as_large_as_the_shader_reads_them() {
        assert_eq!(size_of::<GpuTile>(), 96);
        assert_eq!(size_of::<GpuLayer>(), 32);
        assert_eq!(size_of::<cosmos_planet::Vertex>(), 24);
        assert!(
            SLOTS as u64 * SLOT_BYTES <= 128 << 20,
            "past the least a device binds"
        );
    }

    #[test]
    fn the_shader_as_the_gpu_gets_it_is_valid() {
        let source = helio_core::shader::resolve_with(
            include_str!("../shaders/terrain.wgsl"),
            &[
                gbuffer::SURFACE_SNIPPET,
                gbuffer::OUTPUT_SNIPPET,
                gbuffer::MOTION_SNIPPET,
            ],
        );
        let module = naga::front::wgsl::parse_str(&source)
            .unwrap_or_else(|e| panic!("{}", e.emit_to_string(&source)));
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::all(),
        )
        .validate(&module)
        .unwrap_or_else(|e| panic!("{e:?}"));
    }
}
