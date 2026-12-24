// GPU particles with no simulation state. Slot i is born at i / rate and
// reborn every lifetime; each life draws fresh random numbers from
// (slot, life, seed). Position is the closed-form solution of motion under
// gravity and linear drag, plus a turbulence offset, so any time can be
// evaluated directly: the timeline seeks, pauses and loops exactly.
import bevy_pbr::render::{
    mesh_view_bindings::{view, globals},
    view_transformations::position_world_to_clip,
};

struct Particles {
    world_from_emitter: mat4x4<f32>,
    // rate, lifetime, shape, emitter size
    emission: vec4<f32>,
    // speed, spread (radians), gravity, drag
    motion: vec4<f32>,
    // turbulence, turbulence scale, seed, slot count
    turbulence: vec4<f32>,
    // size, end size, brightness, additive
    size: vec4<f32>,
    color: vec4<f32>,
    color_end: vec4<f32>,
    // global-time coefficient, offset
    playback: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0)
var<uniform> particles: Particles;

struct Vertex {
    // xy: quad corner in -1..1, z: particle slot.
    @location(0) position: vec3<f32>,
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) corner: vec2<f32>,
    @location(1) color: vec4<f32>,
};

const TAU: f32 = 6.2831853;

fn hash(n: u32) -> f32 {
    var x = n;
    x ^= x >> 16u;
    x *= 0x7feb352du;
    x ^= x >> 15u;
    x *= 0x846ca68bu;
    x ^= x >> 16u;
    return f32(x) / 4294967295.0;
}

fn hash3(p: vec3<f32>) -> f32 {
    return fract(sin(dot(p, vec3<f32>(127.1, 311.7, 74.7))) * 43758.5453);
}

fn value_noise(p: vec3<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let x00 = mix(hash3(i), hash3(i + vec3<f32>(1.0, 0.0, 0.0)), u.x);
    let x10 = mix(hash3(i + vec3<f32>(0.0, 1.0, 0.0)), hash3(i + vec3<f32>(1.0, 1.0, 0.0)), u.x);
    let x01 = mix(hash3(i + vec3<f32>(0.0, 0.0, 1.0)), hash3(i + vec3<f32>(1.0, 0.0, 1.0)), u.x);
    let x11 = mix(hash3(i + vec3<f32>(0.0, 1.0, 1.0)), hash3(i + vec3<f32>(1.0, 1.0, 1.0)), u.x);
    return mix(mix(x00, x10, u.y), mix(x01, x11, u.y), u.z);
}

fn noise_vector(p: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(
        value_noise(p),
        value_noise(p + vec3<f32>(31.4, 17.1, 5.9)),
        value_noise(p + vec3<f32>(-11.7, 43.3, 23.6)),
    ) * 2.0 - 1.0;
}

// A point of the emitter's shape, in emitter space.
fn spawn_point(shape: u32, size: f32, r0: f32, r1: f32, r2: f32) -> vec3<f32> {
    let angle = r0 * TAU;
    let around = vec3<f32>(cos(angle), 0.0, sin(angle));
    if (shape == 1u) {
        // Sphere volume, uniform by volume.
        let z = r1 * 2.0 - 1.0;
        let ring = sqrt(max(0.0, 1.0 - z * z));
        return vec3<f32>(ring * cos(angle), z, ring * sin(angle)) * size * pow(r2, 0.3333);
    }
    if (shape == 2u) {
        // Ring of radius `size`.
        return around * size;
    }
    if (shape == 3u) {
        // Box with half-extent `size`.
        return (vec3<f32>(r0, r1, r2) * 2.0 - 1.0) * size;
    }
    if (shape == 4u) {
        // Disc, uniform by area.
        return around * size * sqrt(r1);
    }
    return vec3<f32>(0.0);
}

@vertex
fn vertex(vertex: Vertex) -> VertexOutput {
    var out: VertexOutput;
    out.corner = vertex.position.xy;
    let slot = u32(vertex.position.z + 0.5);
    let rate = particles.emission.x;
    let lifetime = particles.emission.y;
    let t = globals.time * particles.playback.x + particles.playback.y;
    let since = t - f32(slot) / rate;
    if (since < 0.0 || f32(slot) >= particles.turbulence.w) {
        // Not born yet: a zero-area quad off the near plane.
        out.clip_position = vec4<f32>(0.0, 0.0, -1.0, 1.0);
        out.color = vec4<f32>(0.0);
        return out;
    }
    let life = floor(since / lifetime);
    let age = since - life * lifetime;
    let seed = (slot * 0x9e3779b9u) ^ (u32(life) * 0x85ebca6bu)
        ^ (u32(particles.turbulence.z) * 0xc2b2ae35u);
    let r0 = hash(seed);
    let r1 = hash(seed + 1u);
    let r2 = hash(seed + 2u);
    let r3 = hash(seed + 3u);
    let r4 = hash(seed + 4u);
    let r5 = hash(seed + 5u);
    let r6 = hash(seed + 6u);

    let origin = spawn_point(u32(particles.emission.z + 0.5), particles.emission.w, r0, r1, r2);
    // Direction in a cone of half-angle `spread` around the emitter's up.
    let cos_theta = mix(1.0, cos(particles.motion.y), r3);
    let sin_theta = sqrt(max(0.0, 1.0 - cos_theta * cos_theta));
    let phi = r4 * TAU;
    let direction = vec3<f32>(sin_theta * cos(phi), cos_theta, sin_theta * sin(phi));
    let speed = particles.motion.x * (0.75 + 0.5 * r5);

    let world_origin = (particles.world_from_emitter * vec4<f32>(origin, 1.0)).xyz;
    let velocity = (particles.world_from_emitter * vec4<f32>(direction * speed, 0.0)).xyz;
    let gravity = vec3<f32>(0.0, particles.motion.z, 0.0);
    let drag = particles.motion.w;
    var position: vec3<f32>;
    if (drag > 0.001) {
        // v(a) = (v0 - g/d) e^(-d a) + g/d, integrated.
        let terminal = gravity / drag;
        position = world_origin + terminal * age + (velocity - terminal) * (1.0 - exp(-drag * age)) / drag;
    } else {
        position = world_origin + velocity * age + 0.5 * gravity * age * age;
    }
    let swirl = noise_vector(position * particles.turbulence.y + vec3<f32>(t * 0.3, r6 * 7.0, 0.0));
    position += swirl * particles.turbulence.x * age * 0.5;

    let progress = age / lifetime;
    let size = mix(particles.size.x, particles.size.y, progress) * (0.6 + 0.8 * r6);
    let right = view.world_from_view[0].xyz;
    let up = view.world_from_view[1].xyz;
    let corner = position + (right * vertex.position.x + up * vertex.position.y) * size;
    out.clip_position = position_world_to_clip(corner);
    // Fade in quickly, out over the last quarter of life.
    let fade = smoothstep(0.0, 0.06, progress) * (1.0 - smoothstep(0.75, 1.0, progress));
    let color = mix(particles.color.rgb, particles.color_end.rgb, progress) * particles.size.z;
    out.color = vec4<f32>(color, fade);
    return out;
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let r2 = dot(in.corner, in.corner);
    if (r2 > 1.0) {
        discard;
    }
    let soft = 1.0 - r2;
    let alpha = soft * soft * in.color.a;
    if (particles.size.w > 0.5) {
        // Additive, premultiplied with zero alpha: light adds to what is
        // behind and never darkens it.
        return vec4<f32>(in.color.rgb * alpha, 0.0);
    }
    return vec4<f32>(in.color.rgb, alpha);
}
