//! Draws bodies that are too small to see as points, and the look of stars: their
//! surface, corona and flares.
//!
//! The spheres of all bodies stay in the scene as they are, for its depth, its
//! reflections and what stands in front of them. This lays its picture over the lit
//! scene, before fog and the tone map. The numbers are in [`cosmos_system::shine`].

use std::any::Any;
use std::collections::HashMap;
use std::sync::Arc;

use bytemuck::{Pod, Zeroable};
use cosmos_system::color::linear;
use cosmos_system::shine::{self, Lamp, StarLook};
use glam::{DMat3, DQuat, DVec3, Mat4};
use helio_core::graph::ports::{Io, Opt, Port, PortDecl, Ports, Texture, Value};
use helio_core::{
    PassContext, PayloadContract, PortReads, PrepareContext, RenderPass, Result as HelioResult,
};
use helio_feature_api::{Feature, FeatureRegistrar, pass_node};
use helio_frame_api::{FrameNode, Phase, color, gbuffer};
use pulsar_scene_model::hierarchy_transform::world_matrix_of;
use pulsar_scenedb::{Entity, World};

use crate::sync::{self, BodyObject};
use crate::wanted::Worn;
use crate::{StarSystemComponent, library};

const LABEL: Option<&str> = Some("Cosmos Far Bodies");

/// The bodies of a level that can be points, and its stars.
#[derive(Clone, Debug, Default)]
pub struct FarBodies {
    bodies: Vec<FarBody>,
    lamps: Vec<Lamp>,
}

/// A star, planet, moon or rock.
#[derive(Clone, Debug)]
struct FarBody {
    /// Metres from the middle of the world.
    place: DVec3,
    radius_m: f64,
    turn: DQuat,
    /// Linear.
    color: [f32; 3],
    /// How much it shines by itself, if it is not a star.
    night: f32,
    star: Option<FarStar>,
}

#[derive(Clone, Debug)]
struct FarStar {
    look: StarLook,
    /// Tells stars apart.
    seed: u64,
    seconds: f64,
    /// Whether its surface is drawn here. One with a material of the project keeps
    /// that, and only gets the corona.
    has_surface: bool,
}

/// The bodies to draw, as the host publishes them each frame.
pub const FAR_BODIES: PayloadContract<FarBodies> = PayloadContract::new("cosmos.far_bodies");

/// The payload of [`FAR_BODIES`] for `world`.
pub fn publish_far(world: &World) -> Option<Arc<dyn Any + Send + Sync>> {
    let far = far_bodies(world);
    (!far.bodies.is_empty()).then(|| Arc::new(far) as Arc<dyn Any + Send + Sync>)
}

fn far_bodies(world: &World) -> FarBodies {
    let mut far = FarBodies::default();
    // The file and the time of each solar system, looked up once.
    let mut systems = HashMap::new();
    for (object, made) in world.query::<&BodyObject>() {
        let look = &made.body.look;
        let system = systems
            .entry(made.system)
            .or_insert_with(|| known(world, made.system));
        let Some(at) = world_matrix_of(world, object) else {
            continue;
        };
        let (scale, turn, place) = at.to_scale_rotation_translation();
        if !place.is_finite() {
            continue;
        }
        // Also of a star with a level of its own, which has no sphere.
        if let Some(light) = &look.light {
            far.lamps.push(Lamp {
                place,
                color: light.color.map(linear),
                candelas: f64::from(light.candelas),
                reach_m: f64::from(light.reach_m),
            });
        }
        let Some(ball) = &look.ball else {
            continue;
        };
        // Stations and models are no balls: nobody knows how much of them is seen.
        let has_surface = match ball.worn {
            Worn::Plain => true,
            Worn::Material(_) | Worn::Planet { .. } => false,
            Worn::Shape(_) | Worn::Model { .. } => continue,
        };
        let radius_m = f64::from(ball.radius_m) * scale.x.abs();
        if !(radius_m.is_finite() && radius_m > 0.0) {
            continue;
        }
        let star = system.as_ref().and_then(|(system, seconds)| {
            let body = system.body(&made.body.id)?;
            Some(FarStar {
                look: StarLook::of(body.star.as_ref()?, body.radius_km.unwrap_or_default()),
                seed: shine::seed_of(body.id.as_str()),
                seconds: *seconds,
                has_surface,
            })
        });
        // Its file is being read again: its sphere shows meanwhile.
        if ball.glows && star.is_none() {
            continue;
        }
        far.bodies.push(FarBody {
            place,
            radius_m,
            turn: if turn.is_finite() {
                turn
            } else {
                DQuat::IDENTITY
            },
            color: ball.color.map(linear),
            night: ball.night,
            star,
        });
    }
    // Lit by the designer's own lights, of which nothing is known here.
    if far.lamps.is_empty() {
        far.bodies.retain(|body| body.star.is_some());
    }
    far
}

fn known(world: &World, component: Entity) -> Option<(Arc<cosmos_system::System>, f64)> {
    let chosen = world.get::<StarSystemComponent>(component)?;
    let system = library::peek(&chosen.system_asset.0)?;
    Some((system, sync::seconds(world, component)))
}

/// `Dot` of the shader.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
struct GpuDot {
    place: [f32; 3],
    spread_px: f32,
    light: [f32; 3],
    hides: f32,
    radius_m: f32,
    pad: [f32; 3],
}

/// `Star` of the shader.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
struct GpuStar {
    place: [f32; 3],
    radius_m: f32,
    turn: [f32; 4],
    light: [f32; 3],
    share: f32,
    limb: [f32; 3],
    has_surface: f32,
    corona: [f32; 3],
    reach: f32,
    surface: [f32; 4],
    cells: [f32; 4],
    spots: [f32; 3],
    own: f32,
    flares: [[f32; 4]; shine::MOST_FLARES],
    flare_sizes: [f32; 4],
}

/// The camera, as far as it is needed here.
struct Eye {
    /// Metres from the middle of the world.
    place: DVec3,
    /// Turns the world into what the camera sees.
    view: DMat3,
    /// How many pixels something as long as its distance covers.
    pixels: f64,
    height_px: f64,
}

impl Eye {
    /// `None` for a camera without perspective: far away is as large as near there.
    fn new(view: [f32; 16], proj: [f32; 16], place: DVec3, height_px: u32) -> Option<Self> {
        let height_px = f64::from(height_px);
        (proj[11] < 0.0).then(|| Self {
            place,
            view: DMat3::from_mat4(Mat4::from_cols_array(&view).as_dmat4()),
            pixels: f64::from(proj[5]).abs() * 0.5 * height_px,
            height_px,
        })
    }
}

/// What to draw for `eye`: the points, and the stars from the farthest to the
/// nearest.
fn seen(far: &FarBodies, eye: &Eye) -> (Vec<GpuDot>, Vec<GpuStar>) {
    let mut dots = Vec::new();
    let mut stars = Vec::new();
    let back = DQuat::from_mat3(&eye.view.transpose());
    for body in &far.bodies {
        let away = eye.view * (body.place - eye.place);
        let distance = away.length();
        let pixels = shine::pixels_across(body.radius_m, distance, eye.pixels);
        let point = shine::point(pixels);
        let share = point.map_or(0.0, |point| point.share);
        // What is ahead has a negative z.
        if let Some(point) = point.filter(|_| away.z < 0.0) {
            let light = match &body.star {
                Some(star) => star.look.whole_light(),
                None => {
                    shine::disc_light(body.place, body.color, body.night, &far.lamps, eye.place)
                }
            };
            // Where a star's surface is drawn as well, that hides the sphere.
            let is_hidden = body.star.as_ref().is_some_and(|star| star.has_surface) && share < 1.0;
            dots.push(GpuDot {
                place: away.as_vec3().to_array(),
                spread_px: point.spread_px as f32,
                light: light.map(|part| part * (point.peak * share) as f32),
                hides: if is_hidden { 0.0 } else { share as f32 },
                radius_m: body.radius_m as f32,
                pad: [0.0; 3],
            });
        }
        let Some(star) = body.star.as_ref().filter(|_| share < 1.0) else {
            continue;
        };
        stars.push((
            distance,
            gpu_star(body, star, away, pixels, share, back, eye),
        ));
    }
    stars.sort_by(|(one, _), (other, _)| other.total_cmp(one));
    (dots, stars.into_iter().map(|(_, star)| star).collect())
}

fn gpu_star(
    body: &FarBody,
    star: &FarStar,
    away: DVec3,
    pixels: f64,
    share: f64,
    back: DQuat,
    eye: &Eye,
) -> GpuStar {
    let look = &star.look;
    let glow = look.glow * look.dimmed(pixels / eye.height_px);
    let flares = shine::flares(star.seed, look.activity, star.seconds);
    let cells = shine::boil(star.seconds, shine::CELLS_LIVE);
    let spots = shine::boil(star.seconds, shine::SPOTS_LIVE);
    GpuStar {
        place: (away / body.radius_m).as_vec3().to_array(),
        radius_m: body.radius_m as f32,
        turn: (body.turn.inverse() * back).as_quat().to_array(),
        light: look.color.map(|part| part * glow),
        share: (1.0 - share) as f32,
        limb: look.limb,
        has_surface: f32::from(u8::from(star.has_surface)),
        corona: look.corona_color.map(|part| part * glow * look.corona),
        reach: look.reach,
        surface: [look.cells, look.contrast, look.spots, look.bands],
        cells: [cells.patterns[0], cells.patterns[1], cells.first, 0.0],
        spots: [spots.patterns[0], spots.patterns[1], spots.first],
        own: (star.seed % 1024) as f32,
        flares: flares.map(|flare| {
            let [x, y, z] = flare.towards;
            [x, y, z, flare.strength]
        }),
        flare_sizes: [flares[0].size, flares[1].size, flares[2].size, 0.0],
    }
}

/// What the pass reads and draws over.
#[derive(Clone, Copy)]
struct FarPorts {
    bodies: Opt<Value<FarBodies>>,
    depth: Port<Texture>,
    color: Port<Texture>,
}

impl Ports for FarPorts {
    fn declare(io: &mut Io) -> Self {
        Self {
            bodies: io.payload(FAR_BODIES),
            depth: io.read("depth", gbuffer::DEPTH),
            color: io.draw("color", color::SCENE_COLOR),
        }
    }
}

/// A buffer with room for some rows. It grows and never shrinks.
struct Rows {
    buffer: wgpu::Buffer,
    row: u64,
    count: u32,
}

impl Rows {
    fn new(device: &wgpu::Device, row: usize) -> Self {
        let row = row as u64;
        Self {
            buffer: Self::made(device, 16 * row),
            row,
            count: 0,
        }
    }

    fn made(device: &wgpu::Device, size: u64) -> wgpu::Buffer {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: LABEL,
            size,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    fn write<T: Pod>(&mut self, ctx: &PrepareContext, rows: &[T]) {
        self.count = rows.len() as u32;
        if rows.is_empty() {
            return;
        }
        let bytes: &[u8] = bytemuck::cast_slice(rows);
        if self.buffer.size() < bytes.len() as u64 {
            let room = rows.len().next_power_of_two() as u64;
            self.buffer = Self::made(ctx.device, room * self.row);
        }
        ctx.write_buffer(&self.buffer, 0, bytes);
    }
}

struct FarPass {
    decls: Vec<PortDecl>,
    io: FarPorts,
    layout: wgpu::BindGroupLayout,
    dot_pipeline: wgpu::RenderPipeline,
    star_pipeline: wgpu::RenderPipeline,
    dots: Rows,
    stars: Rows,
}

impl FarPass {
    fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let shader =
            helio_core::shader::module(device, "Cosmos Far Bodies", include_str!("far.wgsl"));
        let (decls, io) = FarPorts::declared(Vec::new());
        let both = wgpu::ShaderStages::VERTEX_FRAGMENT;
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: both,
            ty,
            count: None,
        };
        let buffer = |ty| wgpu::BindingType::Buffer {
            ty,
            has_dynamic_offset: false,
            min_binding_size: None,
        };
        let rows = wgpu::BufferBindingType::Storage { read_only: true };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: LABEL,
            entries: &[
                entry(0, buffer(wgpu::BufferBindingType::Uniform)),
                entry(1, buffer(rows)),
                entry(2, buffer(rows)),
                entry(
                    3,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: LABEL,
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let blend = |src_factor, dst_factor| wgpu::BlendComponent {
            src_factor,
            dst_factor,
            operation: wgpu::BlendOperation::Add,
        };
        let pipeline = |vertex: &str, fragment: &str| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: LABEL,
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(vertex),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(fragment),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: Some(wgpu::BlendState {
                            color: blend(
                                wgpu::BlendFactor::One,
                                wgpu::BlendFactor::OneMinusSrcAlpha,
                            ),
                            // The frame's own alpha says what is drawn at all: it stays.
                            alpha: blend(wgpu::BlendFactor::Zero, wgpu::BlendFactor::One),
                        }),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        Self {
            decls,
            io,
            dot_pipeline: pipeline("dot_vs", "dot_fs"),
            star_pipeline: pipeline("star_vs", "star_fs"),
            layout,
            dots: Rows::new(device, size_of::<GpuDot>()),
            stars: Rows::new(device, size_of::<GpuStar>()),
        }
    }
}

impl RenderPass for FarPass {
    fn name(&self) -> &'static str {
        "CosmosFarBodies"
    }

    fn ports(&self) -> &[PortDecl] {
        &self.decls
    }

    fn prepare(&mut self, ctx: &PrepareContext) -> HelioResult<()> {
        let camera = ctx.camera_data;
        let [x, y, z, _] = camera.position_near;
        // Frames are measured from their own origin, near the camera.
        let place = ctx.world_origin + glam::Vec3::new(x, y, z).as_dvec3();
        let eye = Eye::new(camera.view, camera.proj, place, ctx.height);
        let (dots, stars) = match (ctx.try_value(self.io.bodies), eye) {
            (Some(far), Some(eye)) => seen(&far, &eye),
            _ => Default::default(),
        };
        self.dots.write(ctx, &dots);
        self.stars.write(ctx, &stars);
        Ok(())
    }

    fn execute(&mut self, ctx: &mut PassContext) -> HelioResult<()> {
        if self.dots.count + self.stars.count == 0 {
            return Ok(());
        }
        let depth = ctx.view(self.io.depth);
        let color = ctx.view(self.io.color);
        // Made each frame: the depth is another view after a resize.
        let group = ctx.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: LABEL,
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: ctx.camera.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: self.dots.buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: self.stars.buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&depth),
                },
            ],
        });
        let attachments = [Some(wgpu::RenderPassColorAttachment {
            view: &color,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Load,
                store: wgpu::StoreOp::Store,
            },
        })];
        let descriptor = wgpu::RenderPassDescriptor {
            label: LABEL,
            color_attachments: &attachments,
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        };
        let mut pass = ctx.begin_render_pass(&descriptor);
        pass.set_bind_group(0, &group, &[]);
        for (pipeline, rows) in [
            (&self.star_pipeline, &self.stars),
            (&self.dot_pipeline, &self.dots),
        ] {
            if rows.count > 0 {
                pass.set_pipeline(pipeline);
                pass.draw(0..6, 0..rows.count);
            }
        }
        Ok(())
    }
}

pub(super) struct FarFeature;

impl Feature for FarFeature {
    fn id(&self) -> &'static str {
        "cosmos.far_bodies"
    }

    fn register(&self, registrar: &mut FeatureRegistrar<'_>) {
        registrar.node(
            pass_node(
                "cosmos_far_bodies",
                "Cosmos: Stars and Far Bodies",
                "Passes: Overlays",
                "The surface, corona and flares of stars, and bodies too small to see as points.",
                |build| {
                    let format = build.env.scene_format();
                    let pass = FarPass::new(build.env.device, format);
                    build.graph.add_pass(Box::new(pass));
                    Ok(())
                },
            )
            .with_ports::<FarPorts>()
            // Before the editor's grid and icons, which stay on top.
            .drawer(Phase::Overlay, 10),
        );
    }
}

#[cfg(test)]
mod tests {
    use cosmos_system::{Body, BodyId, Kind, Orbit, System};
    use pulsar_scene_model::world_ext::{SceneWorldExt, SpawnObject};

    use super::*;
    use crate::wanted::{Choices, bodies};

    const HEIGHT: u32 = 1000;

    /// A camera that looks along -z and sees 90 degrees up and down.
    fn eye(place: DVec3) -> Eye {
        let mut proj = [0.0; 16];
        (proj[0], proj[5], proj[11], proj[14]) = (1.0, 1.0, -1.0, 0.05);
        Eye::new(Mat4::IDENTITY.to_cols_array(), proj, place, HEIGHT).expect("a perspective")
    }

    fn body(star: bool) -> FarBody {
        let star = star.then(|| {
            let star = serde_json::from_str(r#"{"temperature_k": 5772, "brightness_suns": 1}"#);
            FarStar {
                look: StarLook::of(&star.expect("a star"), 695_700.0),
                seed: 1,
                seconds: 0.0,
                has_surface: true,
            }
        });
        FarBody {
            place: DVec3::ZERO,
            radius_m: 1.0e6,
            turn: DQuat::IDENTITY,
            color: [0.5; 3],
            night: 0.05,
            star,
        }
    }

    /// What is drawn of the body, when it is `pixels` wide.
    fn drawn(body: FarBody, pixels: f64) -> (Vec<GpuDot>, Vec<GpuStar>) {
        let distance = 2.0 * body.radius_m * 500.0 / pixels;
        let far = FarBodies {
            bodies: vec![body],
            lamps: Vec::new(),
        };
        seen(&far, &eye(DVec3::Z * distance))
    }

    #[test]
    fn a_planet_is_a_point_and_then_only_its_sphere() {
        let (dots, stars) = drawn(body(false), 1.0);
        assert!(dots.len() == 1 && stars.is_empty());
        assert_eq!(dots[0].hides, 1.0);
        assert!(dots[0].place[2] < 0.0);
        let (dots, _) = drawn(body(false), 3.0);
        assert!((dots[0].hides - 0.5).abs() < 0.01);
        assert!(drawn(body(false), 4.1).0.is_empty());
        // Behind the camera.
        let far = FarBodies {
            bodies: vec![body(false)],
            lamps: Vec::new(),
        };
        assert!(seen(&far, &eye(DVec3::Z * -1.0e10)).0.is_empty());
    }

    #[test]
    fn a_star_is_a_point_then_both_and_then_a_star() {
        let count = |pixels: f64| {
            let (dots, stars) = drawn(body(true), pixels);
            (dots.len(), stars.len())
        };
        assert_eq!(
            [count(1.0), count(3.0), count(5.0)],
            [(1, 0), (1, 1), (0, 1)]
        );
        // Its surface hides its sphere already.
        let (dots, stars) = drawn(body(true), 3.0);
        assert_eq!(dots[0].hides, 0.0);
        assert!((stars[0].share - 0.5).abs() < 0.01);
        assert_eq!(drawn(body(true), 1.0).0[0].hides, 1.0);
        // Under a material of the project the sphere fades with the point.
        let mut worn = body(true);
        worn.star.as_mut().expect("a star").has_surface = false;
        assert!((drawn(worn, 3.0).0[0].hides - 0.5).abs() < 0.01);
    }

    #[test]
    fn a_camera_without_perspective_draws_no_points() {
        let mut proj = [0.0; 16];
        (proj[0], proj[5], proj[15]) = (1.0, 1.0, 1.0);
        let view = Mat4::IDENTITY.to_cols_array();
        assert!(Eye::new(view, proj, DVec3::ZERO, HEIGHT).is_none());
    }

    #[test]
    fn a_level_tells_of_its_planets_and_lights() {
        let mut system = System::with_one_star("System", BodyId::new("sun"));
        let mut add = |name: &str, kind| {
            let mut body = Body::new(BodyId::new(name), name, kind);
            body.parent = Some(BodyId::new("sun"));
            body.radius_km = Some(1000.0);
            body.orbit = Some(Orbit::circle(1.0e8, 0.0));
            system.insert(body);
        };
        add("home", Kind::Planet);
        add("station", Kind::Structure);
        let mut choices = Choices {
            star_light: true,
            light_strength: 6.0,
            ..Choices::default()
        };
        let told = |choices: &Choices| {
            let mut world = World::new();
            for body in bodies(&system, choices, &|_| None) {
                let mut spawn = SpawnObject::new(body.name.clone());
                spawn.transform.position = body.place;
                let object = world.spawn_object(spawn).expect("an object");
                // Not a real solar system, so nothing is known of its file.
                let system = object;
                world.insert(object, BodyObject { system, body });
            }
            far_bodies(&world)
        };
        let far = told(&choices);
        // No station, and no star without its file.
        assert_eq!((far.bodies.len(), far.lamps.len()), (1, 1));
        let home = &far.bodies[0];
        assert!((home.radius_m - 1.0e6).abs() < 1.0);
        assert!((home.place.distance(far.lamps[0].place) / 1.0e11 - 1.0).abs() < 1.0e-6);
        // A level that the designer lights shows the spheres as they are.
        choices.star_light = false;
        assert!(told(&choices).bodies.is_empty());
    }

    /// The rows are written as they lie in memory.
    #[test]
    fn rows_are_as_large_as_the_shader_reads_them() {
        assert_eq!(size_of::<GpuDot>(), 3 * 16);
        assert_eq!(size_of::<GpuStar>(), 12 * 16);
    }

    #[test]
    fn the_shader_is_valid() {
        let source = include_str!("far.wgsl");
        let module = naga::front::wgsl::parse_str(source)
            .unwrap_or_else(|error| panic!("{}", error.emit_to_string(source)));
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::empty(),
        )
        .validate(&module)
        .expect("the shader is valid");
    }
}
