// Bodies that are too small to see, as points, and the look of stars. Both are laid
// over the lit scene. The numbers come from systems/core/src/shine.rs.
//
// Places are seen from the camera: x right, y up, and what is ahead has a negative z.
// Those of a star are in its own radii.

struct Camera {
    view: mat4x4<f32>,
    proj: mat4x4<f32>,
}

struct Dot {
    // w: the standard deviation of the dot, in pixels.
    place: vec4<f32>,
    // w: how much of the body's own sphere it hides.
    light: vec4<f32>,
    // x: the body's radius, in metres.
    size: vec4<f32>,
}

struct Star {
    // The middle, in radii. w: the radius in metres.
    place: vec4<f32>,
    // Turns what the camera sees into the star's own axes.
    turn: vec4<f32>,
    // w: how much of the star is drawn here. The rest is its point.
    light: vec4<f32>,
    // How much darker the edge is. w: 1 to draw the surface, 0 for the corona alone.
    limb: vec4<f32>,
    // w: where the corona ends.
    corona: vec4<f32>,
    // Cells on a radius, their contrast, spots, bands.
    surface: vec4<f32>,
    // Two patterns of cells and how much of the first shows.
    cells: vec4<f32>,
    // The same for the spots. w: tells stars apart.
    patches: vec4<f32>,
    // Which way each flare is. w: how bright it is.
    flares: array<vec4<f32>, 3>,
    // How large each flare is.
    flare_sizes: vec4<f32>,
}

@group(0) @binding(0) var<uniform> camera: Camera;
@group(0) @binding(1) var<storage, read> dots: array<Dot>;
@group(0) @binding(2) var<storage, read> stars: array<Star>;
@group(0) @binding(3) var scene_depth: texture_depth_2d;

// Farther than anything.
const NOTHING: f32 = 1e30;

fn screen_size() -> vec2<f32> {
    return vec2<f32>(textureDimensions(scene_depth));
}

fn corner_of(index: u32) -> vec2<f32> {
    // Two triangles.
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, -1.0), vec2<f32>(1.0, 1.0),
        vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, 1.0), vec2<f32>(-1.0, 1.0),
    );
    return corners[index];
}

// How far ahead the scene is at this pixel, in metres.
fn scene_ahead(at: vec2<f32>) -> f32 {
    let depth = textureLoad(scene_depth, vec2<i32>(at), 0);
    if depth <= 0.0 {
        return NOTHING;
    }
    // The far plane is endless, so this is exact where a full inverse is not.
    return camera.proj[3][2] / (depth + camera.proj[2][2]);
}

// --- Points -----------------------------------------------------------------

struct DotOut {
    @builtin(position) position: vec4<f32>,
    // The middle, in pixels.
    @location(0) @interpolate(flat) middle: vec2<f32>,
    @location(1) @interpolate(flat) index: u32,
}

// How far the dot reaches, in standard deviations.
const DOT_ENDS: f32 = 3.5;

@vertex
fn dot_vs(@builtin(vertex_index) vertex: u32, @builtin(instance_index) index: u32) -> DotOut {
    let one = dots[index];
    var out: DotOut;
    out.index = index;
    if one.place.z >= 0.0 {
        // Behind the camera.
        out.position = vec4<f32>(0.0, 0.0, 0.0, 1.0);
        return out;
    }
    let clip = camera.proj * vec4<f32>(one.place.xyz, 1.0);
    let ndc = clip.xy / clip.w;
    let screen = screen_size();
    let half_px = one.place.w * DOT_ENDS + 1.0;
    out.position = vec4<f32>(ndc + corner_of(vertex) * half_px * 2.0 / screen, 0.5, 1.0);
    out.middle = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5) * screen;
    return out;
}

@fragment
fn dot_fs(in: DotOut) -> @location(0) vec4<f32> {
    let one = dots[in.index];
    let away = distance(in.position.xy, in.middle) / one.place.w;
    let ahead = -one.place.z;
    let scene = scene_ahead(in.position.xy);
    // The body's own sphere, however few pixels of it are there. Distances this far
    // are only as exact as their first six digits.
    let slack = max(1.5 * one.size.x, ahead * 0.00001);
    if scene < ahead - slack {
        discard;
    }
    let own = scene <= ahead + slack;
    let shape = exp(-0.5 * away * away) * (1.0 - smoothstep(DOT_ENDS - 1.0, DOT_ENDS, away));
    return vec4<f32>(one.light.rgb * shape, select(0.0, one.light.w, own));
}

// --- Noise ------------------------------------------------------------------

fn mixed(cell: vec3<i32>, seed: u32) -> f32 {
    let c = bitcast<vec3<u32>>(cell);
    var h = c.x * 1597334677u ^ c.y * 3812015801u ^ c.z * 2798796415u ^ seed * 747796405u;
    h = (h ^ (h >> 16u)) * 2654435769u;
    h = (h ^ (h >> 15u)) * 2246822519u;
    h = h ^ (h >> 16u);
    return f32(h >> 8u) / 16777215.0;
}

// From -1 to 1.
fn noise(at: vec3<f32>, seed: u32) -> f32 {
    let low = floor(at);
    let i = vec3<i32>(low);
    var f = at - low;
    f = f * f * (3.0 - 2.0 * f);
    let near = mix(
        mix(mixed(i, seed), mixed(i + vec3<i32>(1, 0, 0), seed), f.x),
        mix(mixed(i + vec3<i32>(0, 1, 0), seed), mixed(i + vec3<i32>(1, 1, 0), seed), f.x), f.y);
    let far = mix(
        mix(mixed(i + vec3<i32>(0, 0, 1), seed), mixed(i + vec3<i32>(1, 0, 1), seed), f.x),
        mix(mixed(i + vec3<i32>(0, 1, 1), seed), mixed(i + vec3<i32>(1, 1, 1), seed), f.x), f.y);
    return mix(near, far, f.z) * 2.0 - 1.0;
}

fn rough(at: vec3<f32>, seed: u32) -> f32 {
    return noise(at, seed) * 0.6 + noise(at * 2.1 + 5.3, seed) * 0.3 + noise(at * 4.3 + 1.7, seed) * 0.15;
}

// Two patterns, of which one comes as the other goes.
fn changing(at: vec3<f32>, patterns: vec3<f32>, own: f32) -> f32 {
    let seeds = vec2<u32>(patterns.xy) + u32(own) * 256u;
    return mix(rough(at, seeds.y + 1024u), rough(at, seeds.x), patterns.z);
}

fn turned(q: vec4<f32>, v: vec3<f32>) -> vec3<f32> {
    let t = 2.0 * cross(q.xyz, v);
    return v + q.w * t + cross(q.xyz, t);
}

// --- Stars ------------------------------------------------------------------

struct StarOut {
    @builtin(position) position: vec4<f32>,
    @location(0) @interpolate(flat) index: u32,
}

// How far out a flare can reach.
const FLARES_END: f32 = 1.6;

@vertex
fn star_vs(@builtin(vertex_index) vertex: u32, @builtin(instance_index) index: u32) -> StarOut {
    let star = stars[index];
    let corner = corner_of(vertex);
    let outer = max(star.corona.w, FLARES_END);
    let away = length(star.place.xyz);
    var out: StarOut;
    out.index = index;
    if away <= outer * 1.05 {
        // The camera is in the corona, which is then everywhere.
        out.position = vec4<f32>(corner, 0.5, 1.0);
        return out;
    }
    let ahead = star.place.xyz / away;
    var side = cross(ahead, vec3<f32>(0.0, 1.0, 0.0));
    if dot(side, side) < 0.01 {
        side = cross(ahead, vec3<f32>(1.0, 0.0, 0.0));
    }
    side = normalize(side);
    let up = cross(side, ahead);
    // Where the cone round the corona meets the plane through the star's middle.
    let half_width = away * outer / sqrt(away * away - outer * outer);
    let at = star.place.xyz + (side * corner.x + up * corner.y) * half_width;
    let clip = camera.proj * vec4<f32>(at, 1.0);
    // Nothing is cut off for being near or far: the scene's depth is looked up.
    out.position = vec4<f32>(clip.xy, clip.w * 0.5, clip.w);
    return out;
}

// The colour of the surface where it faces `n`, in the star's own axes. `mu` is 1 in
// the middle of the disc and 0 at its edge, `pixel` the size of one, in radii.
fn surface_light(star: Star, n: vec3<f32>, mu: f32, pixel: f32) -> vec3<f32> {
    // Divided by its mean, so that the whole disc is as bright as it should be.
    let edge = (1.0 - star.limb.rgb * (1.0 - mu)) / (1.0 - star.limb.rgb / 3.0);
    let cells = star.surface.x;
    // Cells smaller than a pixel would only shimmer.
    let seen = 1.0 - smoothstep(0.25, 1.0, pixel * cells / max(mu, 0.15));
    let bands = vec3<f32>(1.0 - 0.6 * star.surface.w, 1.0 + 1.5 * star.surface.w, 1.0 - 0.6 * star.surface.w);
    var bright = 1.0;
    if seen > 0.0 {
        bright += star.surface.y * seen * changing(n * bands * cells, star.cells.xyz, star.patches.w);
    }
    if star.surface.z > 0.0 {
        // Spots keep away from the poles.
        let there = changing(n * 3.5, star.patches.xyz, star.patches.w + 3.0) - 0.6 * n.y * n.y;
        let level = 0.55 - 0.4 * star.surface.z;
        let shade = smoothstep(level, level + 0.12, there);
        bright *= 1.0 - 0.75 * shade * (1.0 - smoothstep(0.1, 0.4, pixel * 3.5));
    }
    return star.light.rgb * edge * bright;
}

// The loops of gas over the surface, along the eye's ray in the star's own axes.
// `until` is how far along the ray they can be seen.
fn flare_light(star: Star, ray: vec3<f32>, middle: vec3<f32>, until: f32, pixel: f32) -> f32 {
    var sum = 0.0;
    for (var i = 0; i < 3; i++) {
        let strength = star.flares[i].w;
        if strength <= 0.0 {
            continue;
        }
        let out_there = star.flares[i].xyz;
        let size = star.flare_sizes[i];
        let along = normalize(cross(out_there, vec3<f32>(0.31, 0.9, 0.3)));
        let high = (0.08 + 0.3 * size) * (0.4 + 0.6 * strength);
        let wide = 0.05 + 0.12 * size;
        // Never thinner than a pixel, and then so much dimmer.
        let thick = max(0.014 + 0.012 * size, pixel);
        let dimmer = (0.014 + 0.012 * size) / thick;
        for (var k = 0; k <= 10; k++) {
            let turn = 3.14159265 * f32(k) / 10.0;
            let at = middle + out_there * (1.0 + high * sin(turn)) + along * wide * cos(turn);
            let far = dot(at, ray);
            let beside = at - ray * far;
            let near = dot(beside, beside) / (thick * thick);
            if near < 16.0 && far > 0.0 {
                sum += exp(-0.5 * near) * strength * dimmer * (1.0 - smoothstep(until - 0.02, until + 0.02, far));
            }
        }
    }
    return sum;
}

@fragment
fn star_fs(in: StarOut) -> @location(0) vec4<f32> {
    let star = stars[in.index];
    let screen = screen_size();
    let ndc = vec2<f32>(in.position.x / screen.x * 2.0 - 1.0, 1.0 - in.position.y / screen.y * 2.0);
    let flat_ray = vec3<f32>(
        (ndc.x + camera.proj[2][0]) / camera.proj[0][0],
        (ndc.y + camera.proj[2][1]) / camera.proj[1][1],
        -1.0,
    );
    let long = length(flat_ray);
    let ray = flat_ray / long;
    let middle = star.place.xyz;
    let away = length(middle);
    let pixel = away * 2.0 / (abs(camera.proj[1][1]) * screen.y);

    // The point of the ray that is nearest to the star's middle.
    let nearest = dot(ray, middle);
    if nearest <= 0.0 && away > 1.0 {
        discard;
    }
    let beside = ray * nearest - middle;
    let rho = length(beside);
    let half_chord = sqrt(max(1.0 - rho * rho, 0.0));
    let hit = max(nearest - half_chord, 0.0);

    // Where the scene is, along the ray, and whether that is the star's own sphere.
    let scene = min(scene_ahead(in.position.xy) * long / star.place.w, NOTHING);
    let own = scene < NOTHING * 0.5 && abs(scene - nearest) < half_chord + 0.05 + away * 0.0001;
    let front = own || scene >= hit;

    let covered = select(clamp((1.0 - rho) / pixel + 0.5, 0.0, 1.0), 1.0, away <= 1.0);
    let share = star.light.w;
    var light = vec3<f32>(0.0);
    var hidden = 0.0;
    let back = turned(star.turn, ray);
    if star.limb.w > 0.5 && front {
        // The sphere of the scene is a little smaller, and must not show at the edge.
        hidden = select(covered * share, 1.0, own);
        let facing = normalize(ray * hit - middle);
        let mu = clamp(dot(facing, -ray), 0.0, 1.0);
        let n = turned(star.turn, facing);
        light += surface_light(star, n, mu, pixel) * covered;
        // Hot ground under a flare.
        for (var i = 0; i < 3; i++) {
            let near = 1.0 - dot(n, star.flares[i].xyz);
            light += star.light.rgb * star.flares[i].w * exp(-near / 0.004) * 0.6 * covered;
        }
    }

    // The corona is a haze: what stands in it hides what is behind.
    let clear = select(smoothstep(nearest - 1.0, nearest, scene), 1.0, own);
    let reach = star.corona.w;
    if rho < reach && covered < 1.0 {
        let part = clamp((rho - 1.0) / (reach - 1.0), 0.0, 1.0);
        let falls = pow(1.0 - part, 6.0);
        let direction = turned(star.turn, beside / max(rho, 0.0001));
        // Streamers, that begin at the edge of the disc. They even out.
        let streams = 1.0 + 1.4 * smoothstep(0.0, 0.2, part) * changing(direction * 3.0, star.patches.xyz, star.patches.w + 7.0);
        light += star.corona.rgb * falls * max(streams, 0.0) * (1.0 - covered) * clear;
    }

    let flare_until = min(select(NOTHING, hit, rho < 1.0), select(scene, NOTHING, own));
    let hot = mix(star.light.rgb, vec3<f32>(max(star.light.r, max(star.light.g, star.light.b))), 0.3);
    light += hot * 0.5 * flare_light(star, back, turned(star.turn, middle), flare_until, pixel);

    return vec4<f32>(light * share, hidden);
}
