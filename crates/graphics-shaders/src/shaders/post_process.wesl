// Fullscreen post-process pass after Bevy's tonemapping, on the camera's
// HDR main texture: kaleidoscope, pixelate, chromatic aberration, feedback
// trails, colour grade, vignette and grain. Each effect is neutral at its
// default values.
import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;

@group(0) @binding(0) var screen_texture: texture_2d<f32>;
@group(0) @binding(1) var texture_sampler: sampler;

struct PostProcessSettings {
    // aberration, vignette, grain amount, grain size (px)
    lens: vec4<f32>,
    // exposure (stops), contrast, saturation, hue shift (degrees)
    grade: vec4<f32>,
    // linear tint rgb, time (s)
    tint: vec4<f32>,
    // kaleidoscope segments (0 = off), rotation (degrees), zoom, pixel cell (0 = off)
    warp: vec4<f32>,
    // feedback amount (0 = off), zoom, rotation (degrees), hue drift (degrees)
    feedback: vec4<f32>,
}
@group(0) @binding(2) var<uniform> settings: PostProcessSettings;
// Last frame's output, before grade, vignette and grain.
@group(0) @binding(3) var history_texture: texture_2d<f32>;

struct Output {
    @location(0) color: vec4<f32>,
    @location(1) history: vec4<f32>,
}

const TAU: f32 = 6.2831853;

fn rotate2(p: vec2<f32>, angle: f32) -> vec2<f32> {
    let c = cos(angle);
    let s = sin(angle);
    return vec2<f32>(c * p.x - s * p.y, s * p.x + c * p.y);
}

// Rotation around the grey axis (Rodrigues).
fn hue_rotate(color: vec3<f32>, degrees: f32) -> vec3<f32> {
    let a = radians(degrees);
    let k = vec3<f32>(0.57735027);
    let c = cos(a);
    return color * c + cross(k, color) * sin(a) + k * dot(k, color) * (1.0 - c);
}

fn hash2(p: vec2<f32>) -> f32 {
    return fract(sin(dot(p, vec2<f32>(12.9898, 78.233))) * 43758.5453);
}

// Mirror-folded wedges around the centre: seamless at every segment count.
fn kaleidoscope(uv: vec2<f32>, aspect: f32) -> vec2<f32> {
    let segments = max(round(settings.warp.x), 1.0);
    var p = (uv - 0.5) * vec2<f32>(aspect, 1.0) / max(settings.warp.z, 0.01);
    let radius = length(p);
    let wedge = TAU / segments;
    var angle = atan2(p.y, p.x) + radians(settings.warp.y);
    angle = angle - wedge * floor(angle / wedge);
    angle = abs(angle - wedge * 0.5);
    p = vec2<f32>(cos(angle), sin(angle)) * radius;
    return p / vec2<f32>(aspect, 1.0) + 0.5;
}

@fragment
fn fragment(in: FullscreenVertexOutput) -> Output {
    let size = vec2<f32>(textureDimensions(screen_texture));
    let aspect = size.x / max(size.y, 1.0);

    var uv = in.uv;
    if (settings.warp.x >= 1.0) {
        uv = kaleidoscope(uv, aspect);
    }
    if (settings.warp.w >= 1.0) {
        let cell = settings.warp.w / size;
        uv = (floor(uv / cell) + 0.5) * cell;
    }

    // Aberration grows towards the frame edge.
    let centered = uv - vec2<f32>(0.5);
    let offset = centered * settings.lens.x;
    var color = vec3<f32>(
        textureSample(screen_texture, texture_sampler, uv + offset).r,
        textureSample(screen_texture, texture_sampler, uv).g,
        textureSample(screen_texture, texture_sampler, uv - offset).b,
    );

    // Trails: last frame, zoomed and turned about the centre, kept where it
    // is brighter than the new frame and fading by `amount` each frame.
    let fb = settings.feedback;
    var back = (in.uv - 0.5) * vec2<f32>(aspect, 1.0);
    back = rotate2(back, -radians(fb.z)) / max(fb.y, 0.01);
    back = back / vec2<f32>(aspect, 1.0) + 0.5;
    let previous = hue_rotate(textureSample(history_texture, texture_sampler, back).rgb, fb.w);
    color = max(color, previous * fb.x);
    let history = vec4<f32>(color, 1.0);

    // Grade: exposure, contrast around mid grey (in a perceptual curve),
    // saturation, hue and tint.
    color = max(color * exp2(settings.grade.x), vec3<f32>(0.0));
    var encoded = sqrt(color);
    encoded = (encoded - 0.5) * settings.grade.y + 0.5;
    color = max(encoded, vec3<f32>(0.0));
    color = color * color;
    let luma = dot(color, vec3<f32>(0.2126, 0.7152, 0.0722));
    color = max(mix(vec3<f32>(luma), color, settings.grade.z), vec3<f32>(0.0));
    color = max(hue_rotate(color, settings.grade.w), vec3<f32>(0.0)) * settings.tint.rgb;

    let falloff = 1.0 - settings.lens.y * smoothstep(0.2, 0.85, length(in.uv - 0.5) * 1.4);
    color *= falloff;

    let grain_cell = floor(in.position.xy / max(settings.lens.w, 1.0));
    let grain = hash2(grain_cell + fract(settings.tint.w * 7.13) * 113.0) - 0.5;
    color = max(color + vec3<f32>(grain * settings.lens.z), vec3<f32>(0.0));

    var out: Output;
    out.color = vec4<f32>(color, 1.0);
    out.history = history;
    return out;
}
