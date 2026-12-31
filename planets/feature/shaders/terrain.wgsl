//!use helio_prelude
//!use frame_surface
//!use gbuffer_output
//!use frame_motion

// Planet tiles. A vertex is its tile's offset from the tile's centre, turned
// with the planet and moved to where the centre is in the frame, which the
// CPU worked out in 64 bits.

// As `cosmos_planet::Vertex`.
struct Vertex {
    x: f32,
    y: f32,
    z: f32,
    normal: u32,
    // Four biome slots, and how much of each, a byte each.
    slots: u32,
    weights: u32,
}

struct Tile {
    // The tile's centre in the frame, now and last frame.
    centre: vec3<f32>,
    slot: u32,
    turn: vec4<f32>,
    prev_centre: vec3<f32>,
    moving: u32,
    prev_turn: vec4<f32>,
    planet: u32,
    // From the planet's middle to the tile's, in the planet's frame.
    out: vec3<f32>,
}

struct Layer {
    color: vec3<f32>,
    used: u32,
    slope: vec2<f32>,
}

struct Frame {
    screen: vec2<f32>,
    vertices: u32,
}

@group(0) @binding(0) var<storage, read> cameras: array<Camera, 2>;
@group(0) @binding(1) var<uniform> frame: Frame;
@group(0) @binding(2) var<storage, read> vertices: array<Vertex>;
@group(0) @binding(3) var<storage, read> tiles: array<Tile>;
@group(0) @binding(4) var<storage, read> layers: array<Layer>;

// As in `cosmos_planet`: quads along a side, slots of a planet, layers of a
// slot.
const GRID: u32 = 64u;
const SIDE: u32 = GRID + 1u;
const BIOMES: u32 = 32u;
const LAYERS: u32 = 4u;

// Half the width of the edge between two layers, in degrees.
const SOFT: f32 = 4.0;

struct Out {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) prev_clip: vec4<f32>,
    // The place in the tile's grid.
    @location(3) at: vec2<f32>,
    // The cosine of the slope.
    @location(4) level: f32,
    @location(5) @interpolate(flat) tile: u32,
}

fn turned(q: vec4<f32>, v: vec3<f32>) -> vec3<f32> {
    return v + 2.0 * cross(q.xyz, cross(q.xyz, v) + q.w * v);
}

// The other way of `pack` in `cosmos_planet`'s mesh.
fn unfolded(packed: u32) -> vec3<f32> {
    let e = unpack2x16snorm(packed);
    let z = 1.0 - abs(e.x) - abs(e.y);
    let t = max(-z, 0.0);
    return normalize(vec3<f32>(e - select(vec2<f32>(-t), vec2<f32>(t), e >= vec2<f32>(0.0)), z));
}

// Where vertex `index` is in the grid. The skirt walks the tile's edge, as
// `rim` in `cosmos_planet`'s mesh.
fn place(index: u32) -> vec2<u32> {
    if index < SIDE * SIDE {
        return vec2<u32>(index % SIDE, index / SIDE);
    }
    let n = index - SIDE * SIDE;
    let step = n % GRID;
    switch n / GRID {
        case 0u: { return vec2<u32>(step, 0u); }
        case 1u: { return vec2<u32>(GRID, step); }
        case 2u: { return vec2<u32>(GRID - step, GRID); }
        default: { return vec2<u32>(0u, GRID - step); }
    }
}

@vertex
fn terrain_vertex(@builtin(vertex_index) index: u32, @builtin(instance_index) instance: u32) -> Out {
    let tile = tiles[instance];
    let vertex = vertices[tile.slot * frame.vertices + index];
    let offset = vec3<f32>(vertex.x, vertex.y, vertex.z);
    let world = tile.centre + turned(tile.turn, offset);
    let before = tile.prev_centre + turned(tile.prev_turn, offset);
    let own = unfolded(vertex.normal);
    let clip = cameras[0].proj * (cameras[0].view * vec4<f32>(world, 1.0));
    let prev_clip = cameras[0].prev_view_proj * vec4<f32>(before, 1.0);
    let level = dot(own, normalize(tile.out + offset));
    return Out(clip, world, turned(tile.turn, own), prev_clip, vec2<f32>(place(index)), level, instance);
}

// What biome `slot` of a planet looks like where the ground is `slope`
// degrees steep. A later layer covers an earlier one.
fn look(planet: u32, slot: u32, slope: f32) -> vec3<f32> {
    let first = (planet * BIOMES + slot) * LAYERS;
    var color = layers[first].color;
    for (var i = 1u; i < LAYERS; i++) {
        let layer = layers[first + i];
        if layer.used == 0u {
            break;
        }
        let cover = smoothstep(layer.slope.x - SOFT, layer.slope.x + SOFT, slope)
            * (1.0 - smoothstep(layer.slope.y - SOFT, layer.slope.y + SOFT, slope));
        color = mix(color, layer.color, cover);
    }
    return color;
}

// The ground's colour. Slots cannot be mixed between vertices, so the four
// vertices around the place are looked up here and their colours mixed.
fn ground_color(tile: Tile, at: vec2<f32>, slope: f32) -> vec3<f32> {
    let cell = clamp(floor(at), vec2<f32>(0.0), vec2<f32>(f32(GRID - 1u)));
    let part = clamp(at - cell, vec2<f32>(0.0), vec2<f32>(1.0));
    let first = tile.slot * frame.vertices + u32(cell.y) * SIDE + u32(cell.x);
    var color = vec3<f32>(0.0);
    var total = 0.0;
    for (var corner = 0u; corner < 4u; corner++) {
        let side = vec2<u32>(corner & 1u, corner >> 1u);
        let near = mix(1.0 - part, part, vec2<f32>(side));
        let index = first + side.y * SIDE + side.x;
        let slots = vertices[index].slots;
        let weights = unpack4x8unorm(vertices[index].weights) * (near.x * near.y);
        for (var i = 0u; i < 4u; i++) {
            if weights[i] > 0.0 {
                color += look(tile.planet, (slots >> (i * 8u)) & 0xffu, slope) * weights[i];
                total += weights[i];
            }
        }
    }
    // Bare ground, for a planet without biomes.
    return mix(vec3<f32>(0.18, 0.171, 0.153), color / max(total, 1.0e-4), min(total * 1.0e4, 1.0));
}

@fragment
fn terrain_fragment(in: Out) -> GBufferOutput {
    let tile = tiles[in.tile];
    let slope = degrees(acos(clamp(in.level, -1.0, 1.0)));
    let albedo = ground_color(tile, in.at, slope);
    let surface = surface_data(albedo, normalize(in.normal), 0.9, 0.0, vec3<f32>(0.0));
    let motion = gbuffer_motion(cameras[0].proj, cameras[0].view, in.clip.xy, in.clip.z, in.world, in.prev_clip, frame.screen, tile.moving);
    return gbuffer_output(surface, GBUFFER_TAG_PLAIN, motion);
}
