//! Projection of the reachable graph into renderer descriptors. These are
//! graph-owned descriptions with stable node IDs, not engine entities; the
//! renderer diffs them against what it already shows.

use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeMap;

use crate::{
    DEFAULT_PATH, Document, GraphError, Node, Validated, color, flag, input, inputs, number,
    option, validate,
};

/// Editable transform in world units, rotation in degrees (YXZ order).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spatial {
    pub position: [f32; 3],
    pub rotation: [f32; 3],
    pub scale: [f32; 3],
}

impl Default for Spatial {
    fn default() -> Self {
        Self {
            position: [0.0; 3],
            rotation: [0.0; 3],
            scale: [1.0; 3],
        }
    }
}

pub(crate) fn spatial(node: &Node, defaults: Spatial) -> Spatial {
    let mut result = defaults;
    for (prefix, target) in [
        ("position", &mut result.position),
        ("rotation", &mut result.rotation),
        ("scale", &mut result.scale),
    ] {
        for (i, axis) in ["x", "y", "z"].into_iter().enumerate() {
            target[i] = number(node, &format!("{prefix}_{axis}"), target[i]);
        }
    }
    result
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OrbitSettings {
    pub target: [f32; 3],
    pub distance: f32,
    pub yaw: f32,
    pub pitch: f32,
}

impl Default for OrbitSettings {
    fn default() -> Self {
        Self {
            target: [0.0, 1.0, 0.0],
            distance: 12.0,
            yaw: 34.377,
            pitch: 16.043,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CameraDesc {
    pub orbit: OrbitSettings,
    /// Vertical field of view in degrees.
    pub fov: f32,
    pub shake: f32,
    pub shake_speed: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SceneKind {
    Cube,
    Sphere,
    Cylinder,
    Cone,
    Plane,
    Torus,
    Text,
    Model,
}

pub fn scene_kind(node: &Node) -> Option<SceneKind> {
    match node.type_id.as_str() {
        "geometry.shape" => Some(match option(node, "shape", "cube") {
            "sphere" => SceneKind::Sphere,
            "cylinder" => SceneKind::Cylinder,
            "cone" => SceneKind::Cone,
            "plane" => SceneKind::Plane,
            "torus" => SceneKind::Torus,
            "text" => SceneKind::Text,
            _ => SceneKind::Cube,
        }),
        "asset.boombox" | "asset.glb" => Some(SceneKind::Model),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GeometryDesc {
    pub width: f32,
    pub height: f32,
    pub depth: f32,
    pub radius: f32,
    pub inner_radius: f32,
    pub outer_radius: f32,
    pub segments: u32,
    pub rings: u32,
}

impl Default for GeometryDesc {
    fn default() -> Self {
        Self {
            width: 1.0,
            height: 1.0,
            depth: 1.0,
            radius: 0.5,
            inner_radius: 0.35,
            outer_radius: 0.65,
            segments: 32,
            rings: 20,
        }
    }
}

fn geometry_for(node: &Node) -> GeometryDesc {
    let d = GeometryDesc::default();
    GeometryDesc {
        width: number(node, "width", d.width),
        height: number(node, "height", d.height),
        depth: number(node, "depth", d.depth),
        radius: number(node, "radius", d.radius),
        inner_radius: number(node, "inner_radius", d.inner_radius),
        outer_radius: number(node, "outer_radius", d.outer_radius),
        segments: number(node, "segments", d.segments as f32) as u32,
        rings: number(node, "rings", d.rings as f32) as u32,
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct TextDesc {
    pub text: String,
    pub size: f32,
    pub depth: f32,
    pub letter_spacing: f32,
    pub line_spacing: f32,
    pub pixel_gap: f32,
    /// 0 left, 1 centre, 2 right.
    pub align: u8,
}

fn text_for(node: &Node) -> Option<TextDesc> {
    (scene_kind(node) == Some(SceneKind::Text)).then(|| TextDesc {
        text: node
            .params
            .get("text")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("GRAFIX")
            .to_owned(),
        size: number(node, "size", 1.0),
        depth: number(node, "depth", 1.0),
        letter_spacing: number(node, "letter_spacing", 1.0),
        line_spacing: number(node, "line_spacing", 1.0),
        pixel_gap: number(node, "pixel_gap", 0.0),
        align: match option(node, "align", "center") {
            "left" => 0,
            "right" => 2,
            _ => 1,
        },
    })
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TwistDesc {
    pub angle: f32,
    /// 0 = X, 1 = Y, 2 = Z
    pub axis: u8,
    pub falloff: f32,
}

/// One step of a deformer chain, applied in order from the source mesh out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DeformDesc {
    Twist(TwistDesc),
    /// Displacement along normals. `phase` is the animated noise offset.
    Noise {
        amplitude: f32,
        scale: f32,
        phase: f32,
        seed: u32,
    },
}

/// Everything that decides a mesh's vertices.
#[derive(Clone, Debug, PartialEq)]
pub struct ShapeDesc {
    pub kind: SceneKind,
    pub geometry: GeometryDesc,
    pub text: Option<TextDesc>,
    pub deforms: Vec<DeformDesc>,
}

impl ShapeDesc {
    pub fn cube() -> Self {
        Self {
            kind: SceneKind::Cube,
            geometry: GeometryDesc::default(),
            text: None,
            deforms: Vec::new(),
        }
    }
}

/// The primitive at the root of a deformer chain.
pub(crate) fn resolve_base<'a>(doc: &'a Document, node: &'a Node) -> Option<&'a Node> {
    let mut current = node;
    for _ in 0..64 {
        if scene_kind(current).is_some_and(|k| k != SceneKind::Model) {
            return Some(current);
        }
        if !current.type_id.starts_with("deform.") {
            return None;
        }
        current = input(doc, &current.id, "source")?;
    }
    None
}

fn resolve_shape<'a>(
    doc: &'a Document,
    node: &'a Node,
    time: f32,
) -> Option<(&'a Node, ShapeDesc)> {
    let mut deforms = Vec::new();
    let mut current = node;
    for _ in 0..64 {
        if let Some(kind) = scene_kind(current).filter(|k| *k != SceneKind::Model) {
            deforms.reverse();
            return Some((
                current,
                ShapeDesc {
                    kind,
                    geometry: geometry_for(current),
                    text: text_for(current),
                    deforms,
                },
            ));
        }
        deforms.push(match current.type_id.as_str() {
            "deform.twist" => DeformDesc::Twist(TwistDesc {
                angle: number(current, "angle", 90.0),
                axis: match option(current, "axis", "y") {
                    "x" => 0,
                    "z" => 2,
                    _ => 1,
                },
                falloff: number(current, "falloff", 1.0),
            }),
            "deform.noise" => DeformDesc::Noise {
                amplitude: number(current, "amplitude", 0.2),
                scale: number(current, "scale", 2.0),
                phase: time * number(current, "speed", 0.5),
                seed: number(current, "seed", 1.0) as u32,
            },
            _ => return None,
        });
        current = input(doc, &current.id, "source")?;
    }
    None
}

#[derive(Clone, Debug, PartialEq)]
pub struct MaterialDesc {
    pub base_color: [f32; 3],
    pub metallic: f32,
    pub roughness: f32,
    pub emissive_color: [f32; 3],
    pub emissive_strength: f32,
    pub opacity: f32,
    pub clearcoat: f32,
    pub texture_scale: f32,
    pub unlit: bool,
    pub double_sided: bool,
    /// IDs of texture nodes, resolved through `Controls::textures`.
    pub base_texture: Option<String>,
    pub emissive_texture: Option<String>,
}

impl Default for MaterialDesc {
    fn default() -> Self {
        Self {
            base_color: [0.66, 0.82, 0.96],
            metallic: 0.35,
            roughness: 0.42,
            emissive_color: [0.0; 3],
            emissive_strength: 0.0,
            opacity: 1.0,
            clearcoat: 0.0,
            texture_scale: 1.0,
            unlit: false,
            double_sided: false,
            base_texture: None,
            emissive_texture: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum TextureSource {
    /// The engine's GPU compute field.
    Field,
    Pattern {
        pattern: String,
        color_a: [f32; 3],
        color_b: [f32; 3],
        repeat: f32,
    },
    /// Pixels supplied by the host for an imported image.
    Image { asset: String },
    /// Frames supplied by the host while a video plays.
    Video { asset: String, speed: f32 },
    /// Frames supplied by the host from a camera.
    Webcam { mirror: bool },
}

#[derive(Clone, Debug, PartialEq)]
pub struct TextureDesc {
    pub id: String,
    pub source: TextureSource,
}

fn texture_for(node: &Node) -> Option<TextureSource> {
    let asset = || {
        node.params
            .get("asset_ref")
            .and_then(serde_json::Value::as_str)
            .filter(|id| !id.is_empty())
            .map(str::to_owned)
    };
    Some(match node.type_id.as_str() {
        "field.compute2d" => TextureSource::Field,
        "texture.pattern" => TextureSource::Pattern {
            pattern: option(node, "pattern", "checker").to_owned(),
            color_a: color(node, "color_a", [0.95; 3]),
            color_b: color(node, "color_b", [0.08, 0.09, 0.11]),
            repeat: number(node, "repeat", 8.0),
        },
        "texture.image" => TextureSource::Image { asset: asset()? },
        "texture.video" => TextureSource::Video {
            asset: asset()?,
            speed: number(node, "speed", 1.0),
        },
        "texture.webcam" => TextureSource::Webcam {
            mirror: flag(node, "mirror", true),
        },
        _ => return None,
    })
}

fn material_for(
    doc: &Document,
    geometry: &Node,
    textures: &mut Vec<TextureDesc>,
) -> Option<MaterialDesc> {
    let node = input(doc, &geometry.id, "material").filter(|n| n.type_id == "material.pbr")?;
    let d = MaterialDesc::default();
    let mut texture = |port: &str| {
        let source = input(doc, &node.id, port)?;
        let kind = texture_for(source)?;
        if !textures.iter().any(|t| t.id == source.id) {
            textures.push(TextureDesc {
                id: source.id.clone(),
                source: kind,
            });
        }
        Some(source.id.clone())
    };
    let base_texture = texture("base_texture");
    let emissive_texture = texture("emissive_texture");
    Some(MaterialDesc {
        base_color: color(node, "base_color", d.base_color),
        metallic: number(node, "metallic", d.metallic),
        roughness: number(node, "roughness", d.roughness),
        emissive_color: color(node, "emissive_color", d.emissive_color),
        emissive_strength: number(node, "emissive_strength", d.emissive_strength),
        opacity: number(node, "opacity", d.opacity),
        clearcoat: number(node, "clearcoat", d.clearcoat),
        texture_scale: number(node, "texture_scale", d.texture_scale),
        unlit: flag(node, "unlit", false),
        double_sided: flag(node, "double_sided", false),
        base_texture,
        emissive_texture,
    })
}

#[derive(Clone, Debug, PartialEq)]
pub struct SceneItemDesc {
    pub id: String,
    pub shape: ShapeDesc,
    /// GLB scene path for models; `None` with a Model shape is the demo model.
    pub asset_path: Option<String>,
    pub transform: Spatial,
    pub visible: bool,
    pub material: MaterialDesc,
    pub spin_speed: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LightKind {
    Directional,
    Point,
    Spot,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LightDesc {
    pub id: String,
    pub kind: LightKind,
    pub transform: Spatial,
    /// Lux for sun lights, lumens for point and spot lights.
    pub intensity: f32,
    pub color: [f32; 3],
    pub enabled: bool,
    pub shadows: bool,
    pub range: f32,
    pub radius: f32,
    /// Degrees from the spot axis.
    pub inner_angle: f32,
    pub outer_angle: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CloneDistribution {
    #[default]
    Fibonacci,
    Grid,
    Radial,
    Spiral,
    Line,
    Path,
    Surface,
    Scatter,
}

/// What a surface layout scatters copies over.
#[derive(Clone, Debug, PartialEq)]
pub enum CloneSurface {
    /// A procedural shape, placed by its own transform.
    Shape {
        shape: ShapeDesc,
        transform: Spatial,
    },
    /// A model in the scene, by node id; its meshes are read once loaded.
    Model(String),
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq)]
pub struct RandomEffectorDesc {
    pub seed: u32,
    pub jitter: f32,
    pub scale_variation: f32,
}

/// Flowing noise displacement evaluated per clone on the GPU from time.
#[derive(Clone, Copy, Debug, Serialize, PartialEq)]
pub struct NoiseEffectorDesc {
    pub amplitude: f32,
    pub scale: f32,
    pub speed: f32,
    pub scale_amount: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CloneSetDesc {
    pub id: String,
    pub distribution: CloneDistribution,
    pub count: u32,
    /// `custom`, `builtin` or `unbatched`.
    pub mode: String,
    pub animate: bool,
    /// Shrink copies as the count grows, instead of keeping the source size.
    pub auto_size: bool,
    pub radius: f32,
    pub spacing: f32,
    /// Grid columns (x), rows (y) and layers (z).
    pub grid: [u32; 3],
    /// Line length along x.
    pub length: f32,
    /// Points a path layout passes through.
    pub points: Vec<[f32; 3]>,
    /// Scatter box width and depth (its height is `height`).
    pub width: f32,
    pub depth: f32,
    /// Seed for the surface and scatter layouts.
    pub seed: u32,
    /// `None` scatters a surface layout over a sphere of `radius`.
    pub surface: Option<CloneSurface>,
    /// Each copy turns (degrees, about the cloner's up axis) and grows by
    /// this much more than the one before.
    pub step_rotation: f32,
    pub step_scale: f32,
    /// Another Cloner's set, placed whole at each copy of this one. Its
    /// shape and material are the ones drawn.
    pub nested: Option<Box<CloneSetDesc>>,
    pub height: f32,
    pub turns: f32,
    pub transform: Spatial,
    /// The source primitive's own transform, applied to every copy.
    pub source_transform: Spatial,
    pub shape: ShapeDesc,
    /// `None` keeps the procedural clone palette.
    pub material: Option<MaterialDesc>,
    pub random: Option<RandomEffectorDesc>,
    pub noise: Option<NoiseEffectorDesc>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ParticleDesc {
    pub id: String,
    pub rate: f32,
    pub lifetime: f32,
    /// 0 point, 1 sphere, 2 ring, 3 box, 4 disc.
    pub shape: u32,
    pub emitter_size: f32,
    pub speed: f32,
    /// Cone half-angle in degrees around the emitter's up axis.
    pub spread: f32,
    pub gravity: f32,
    pub drag: f32,
    pub turbulence: f32,
    pub turbulence_scale: f32,
    pub size: f32,
    pub size_end: f32,
    pub color: [f32; 3],
    pub color_end: [f32; 3],
    pub brightness: f32,
    pub additive: bool,
    pub seed: u32,
    pub transform: Spatial,
    pub visible: bool,
}

impl ParticleDesc {
    /// Particles alive at once: the GPU buffer size.
    pub fn capacity(&self) -> u32 {
        ((self.rate * self.lifetime).ceil() as u32).clamp(1, 250_000)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FogDesc {
    /// 1 linear, 2 exponential, 3 exponential squared.
    pub mode: u8,
    pub color: [f32; 3],
    pub density: f32,
    pub start: f32,
    pub end: f32,
    pub sun_glow: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SkyDesc {
    pub top: [f32; 3],
    pub horizon: [f32; 3],
    pub bottom: [f32; 3],
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EnvironmentDesc {
    pub fog: Option<FogDesc>,
    pub sky: Option<SkyDesc>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GradeDesc {
    pub exposure: f32,
    pub contrast: f32,
    pub saturation: f32,
    pub hue_shift: f32,
    pub tint: [f32; 3],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct KaleidoDesc {
    pub segments: f32,
    pub rotation: f32,
    pub zoom: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FeedbackDesc {
    pub amount: f32,
    pub zoom: f32,
    pub rotation: f32,
    pub hue_drift: f32,
}

/// The Output's effect stack. Effects apply in a fixed order regardless of
/// connection order: feedback, kaleidoscope, pixelate, aberration, grade,
/// vignette, grain; bloom is part of the HDR pass.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PostDesc {
    pub bloom: f32,
    pub aberration: f32,
    pub vignette: f32,
    pub grade: Option<GradeDesc>,
    pub grain: Option<(f32, f32)>,
    pub kaleido: Option<KaleidoDesc>,
    pub pixelate: Option<f32>,
    pub feedback: Option<FeedbackDesc>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Controls {
    /// Engine parameters by name (bloom, aberration, vignette, field speed
    /// and scale), shared with the benchmark path.
    pub params: BTreeMap<String, f32>,
    pub scene_items: Vec<SceneItemDesc>,
    pub scene_lights: Vec<LightDesc>,
    pub clone_sets: Vec<CloneSetDesc>,
    pub particles: Vec<ParticleDesc>,
    pub textures: Vec<TextureDesc>,
    pub environment: EnvironmentDesc,
    pub post: PostDesc,
    pub camera: Option<CameraDesc>,
    pub show_grid: bool,
    pub ambient_brightness: f32,
    pub ambient_color: [f32; 3],
    pub background: [f32; 3],
    pub field_visible: bool,
    pub field_transform: Spatial,
}

impl Default for Controls {
    fn default() -> Self {
        Self {
            params: BTreeMap::from([
                ("bloom".to_owned(), 0.0),
                ("aberration".to_owned(), 0.0),
                ("vignette".to_owned(), 0.0),
                ("field_speed".to_owned(), 0.6),
                ("field_scale".to_owned(), 4.0),
            ]),
            scene_items: Vec::new(),
            scene_lights: Vec::new(),
            clone_sets: Vec::new(),
            particles: Vec::new(),
            textures: Vec::new(),
            environment: EnvironmentDesc::default(),
            post: PostDesc::default(),
            camera: None,
            show_grid: false,
            ambient_brightness: 120.0,
            ambient_color: [0.75, 0.82, 1.0],
            background: [0.015, 0.017, 0.022],
            field_visible: false,
            field_transform: Spatial {
                position: [0.0, 2.4, -4.0],
                ..Spatial::default()
            },
        }
    }
}

/// Validate and project at time zero with no live inputs, bypassed nodes
/// taken out.
pub fn compile(doc: &Document) -> Result<Controls, GraphError> {
    validate(doc)?;
    let doc = crate::without_bypassed(doc);
    let validated = validate(&doc)?;
    Ok(project(&doc, &validated, 0.0))
}

fn light_for(node: &Node) -> Option<LightDesc> {
    let (kind, defaults) = match node.type_id.as_str() {
        "lighting.directional" => (
            LightKind::Directional,
            Spatial {
                position: [4.0, 7.0, 3.0],
                rotation: [-54.0, 53.0, 0.0],
                ..Spatial::default()
            },
        ),
        "lighting.point" => (
            LightKind::Point,
            Spatial {
                position: [0.0, 3.0, 2.0],
                ..Spatial::default()
            },
        ),
        "lighting.spot" => (
            LightKind::Spot,
            Spatial {
                position: [0.0, 6.0, 0.0],
                rotation: [-90.0, 0.0, 0.0],
                ..Spatial::default()
            },
        ),
        _ => return None,
    };
    Some(LightDesc {
        id: node.id.clone(),
        kind,
        transform: spatial(node, defaults),
        intensity: number(
            node,
            "intensity",
            match kind {
                LightKind::Directional => 8000.0,
                LightKind::Point => 400_000.0,
                LightKind::Spot => 1_500_000.0,
            },
        ),
        color: color(node, "color", [1.0; 3]),
        enabled: flag(node, "enabled", true),
        shadows: flag(node, "shadows", kind != LightKind::Point),
        range: number(node, "range", 20.0),
        radius: number(node, "radius", 0.05),
        inner_angle: number(node, "inner_angle", 18.0),
        outer_angle: number(node, "outer_angle", 30.0),
    })
}

/// Parses "x y z, x y z, ..." into points; malformed entries are skipped.
pub fn parse_points(text: &str) -> Vec<[f32; 3]> {
    text.split([',', ';', '\n'])
        .filter_map(|point| {
            let v: Vec<f32> = point
                .split_whitespace()
                .map(str::parse::<f32>)
                .collect::<Result<_, _>>()
                .ok()?;
            (v.len() == 3 && v.iter().all(|c| c.is_finite())).then(|| [v[0], v[1], v[2]])
        })
        .collect()
}

/// A Cloner nested inside another this many deep at most.
const MAX_NESTING: usize = 4;

fn clone_set_for(
    doc: &Document,
    cloner: &Node,
    time: f32,
    textures: &mut Vec<TextureDesc>,
) -> Option<CloneSetDesc> {
    clone_set_at(doc, cloner, time, textures, 0)
}

fn clone_set_at(
    doc: &Document,
    cloner: &Node,
    time: f32,
    textures: &mut Vec<TextureDesc>,
    depth: usize,
) -> Option<CloneSetDesc> {
    let nested = (depth < MAX_NESTING)
        .then(|| input(doc, &cloner.id, "clones"))
        .flatten()
        .filter(|inner| inner.type_id == "clone.cloner")
        .and_then(|inner| clone_set_at(doc, inner, time, textures, depth + 1))
        .map(Box::new);
    // The source shape wins; the nested set's is used only with no source.
    let resolved =
        input(doc, &cloner.id, "source").and_then(|source| resolve_shape(doc, source, time));
    let (shape, source_transform, material) = match (&resolved, &nested) {
        (Some((base, shape)), _) => (
            shape.clone(),
            spatial(base, Spatial::default()),
            material_for(doc, base, textures),
        ),
        (None, Some(inner)) => (
            inner.shape.clone(),
            inner.source_transform,
            inner.material.clone(),
        ),
        (None, None) => return None,
    };
    let mut random = None;
    let mut noise = None;
    for effector in inputs(doc, &cloner.id, "effector") {
        match effector.type_id.as_str() {
            "effector.random" => {
                random = Some(RandomEffectorDesc {
                    seed: number(effector, "seed", 1.0) as u32,
                    jitter: number(effector, "jitter", 0.4),
                    scale_variation: number(effector, "scale_variation", 0.2),
                })
            }
            "effector.noise" => {
                noise = Some(NoiseEffectorDesc {
                    amplitude: number(effector, "amplitude", 0.6),
                    scale: number(effector, "scale", 0.6),
                    speed: number(effector, "speed", 0.5),
                    scale_amount: number(effector, "scale_amount", 0.5),
                })
            }
            _ => {}
        }
    }
    let distribution = match option(cloner, "layout", "sphere") {
        "grid" => CloneDistribution::Grid,
        "ring" => CloneDistribution::Radial,
        "spiral" => CloneDistribution::Spiral,
        "line" => CloneDistribution::Line,
        "path" => CloneDistribution::Path,
        "surface" => CloneDistribution::Surface,
        "scatter" => CloneDistribution::Scatter,
        _ => CloneDistribution::Fibonacci,
    };
    let grid = [
        number(cloner, "columns", 10.0).max(1.0) as u32,
        number(cloner, "rows", 10.0).max(1.0) as u32,
        number(cloner, "layers", 1.0).max(1.0) as u32,
    ];
    let count = match distribution {
        CloneDistribution::Grid => grid.iter().product(),
        _ => number(cloner, "count", 500.0) as u32,
    };
    let surface = match distribution {
        CloneDistribution::Surface => input(doc, &cloner.id, "model")
            .filter(|model| scene_kind(model) == Some(SceneKind::Model))
            .map(|model| CloneSurface::Model(model.id.clone()))
            .or_else(|| {
                let node = input(doc, &cloner.id, "surface")?;
                let (base, shape) = resolve_shape(doc, node, time)?;
                Some(CloneSurface::Shape {
                    shape,
                    transform: spatial(base, Spatial::default()),
                })
            }),
        _ => None,
    };
    let points = match distribution {
        CloneDistribution::Path => parse_points(
            cloner
                .params
                .get("points")
                .and_then(Value::as_str)
                .unwrap_or(DEFAULT_PATH),
        ),
        _ => Vec::new(),
    };
    Some(CloneSetDesc {
        id: cloner.id.clone(),
        distribution,
        count,
        mode: option(cloner, "mode", "custom").to_owned(),
        animate: option(cloner, "animate", "off") == "on",
        auto_size: flag(cloner, "auto_size", false),
        radius: number(cloner, "radius", 3.4),
        spacing: number(cloner, "spacing", 0.7),
        grid,
        length: number(cloner, "length", 8.0),
        points,
        width: number(cloner, "width", 8.0),
        depth: number(cloner, "depth", 8.0),
        seed: number(cloner, "seed", 1.0) as u32,
        surface,
        step_rotation: number(cloner, "step_rotation", 0.0),
        step_scale: number(cloner, "step_scale", 0.0),
        nested,
        height: number(cloner, "height", 4.0),
        turns: number(cloner, "turns", 4.0),
        transform: spatial(cloner, Spatial::default()),
        source_transform,
        shape,
        material,
        random,
        noise,
    })
}

/// A Cloner's set with every setting at its registry default (a sphere of
/// 500 cubes).
impl Default for CloneSetDesc {
    fn default() -> Self {
        Self {
            id: String::new(),
            distribution: CloneDistribution::Fibonacci,
            count: 500,
            mode: "custom".into(),
            animate: false,
            auto_size: false,
            radius: 3.4,
            spacing: 0.7,
            grid: [10, 10, 1],
            length: 8.0,
            points: parse_points(DEFAULT_PATH),
            width: 8.0,
            depth: 8.0,
            seed: 1,
            surface: None,
            step_rotation: 0.0,
            step_scale: 0.0,
            nested: None,
            height: 4.0,
            turns: 4.0,
            transform: Spatial::default(),
            source_transform: Spatial::default(),
            shape: ShapeDesc::cube(),
            material: None,
            random: None,
            noise: None,
        }
    }
}

fn particles_for(node: &Node) -> ParticleDesc {
    ParticleDesc {
        id: node.id.clone(),
        rate: number(node, "rate", 2000.0),
        lifetime: number(node, "lifetime", 3.0),
        shape: match option(node, "shape", "point") {
            "sphere" => 1,
            "ring" => 2,
            "box" => 3,
            "disc" => 4,
            _ => 0,
        },
        emitter_size: number(node, "emitter_size", 0.5),
        speed: number(node, "speed", 2.5),
        spread: number(node, "spread", 25.0),
        gravity: number(node, "gravity", -1.5),
        drag: number(node, "drag", 0.4),
        turbulence: number(node, "turbulence", 1.0),
        turbulence_scale: number(node, "turbulence_scale", 0.8),
        size: number(node, "size", 0.06),
        size_end: number(node, "size_end", 0.0),
        color: color(node, "color", [1.0, 0.62, 0.25]),
        color_end: color(node, "color_end", [0.35, 0.2, 1.0]),
        brightness: number(node, "brightness", 4.0),
        additive: option(node, "blend", "additive") == "additive",
        seed: number(node, "seed", 1.0) as u32,
        transform: spatial(node, Spatial::default()),
        visible: flag(node, "visible", true),
    }
}

fn environment_for(node: &Node) -> EnvironmentDesc {
    let fog = match option(node, "fog", "exponential") {
        "linear" => Some(1),
        "exponential" => Some(2),
        "exponential_squared" => Some(3),
        _ => None,
    }
    .map(|mode| FogDesc {
        mode,
        color: color(node, "fog_color", [0.07, 0.08, 0.11]),
        density: number(node, "fog_density", 0.06),
        start: number(node, "fog_start", 5.0),
        end: number(node, "fog_end", 40.0),
        sun_glow: number(node, "sun_glow", 0.4),
    });
    let sky = flag(node, "sky", true).then(|| SkyDesc {
        top: color(node, "sky_top", [0.02, 0.03, 0.07]),
        horizon: color(node, "sky_horizon", [0.16, 0.12, 0.2]),
        bottom: color(node, "sky_bottom", [0.01, 0.01, 0.015]),
    });
    EnvironmentDesc { fog, sky }
}

fn wrap_degrees(angle: f32) -> f32 {
    (angle + 180.0).rem_euclid(360.0) - 180.0
}

/// Project a validated document at `time` seconds into renderer controls.
/// Only nodes that reach the output contribute.
pub fn project(doc: &Document, validated: &Validated, time: f32) -> Controls {
    let mut out = Controls::default();
    let Some(renderer) = doc
        .nodes
        .iter()
        .find(|n| n.type_id == "render.output" && validated.active.contains(&n.id))
    else {
        return out;
    };
    if let Some(scene) = input(doc, &renderer.id, "scene").filter(|n| n.type_id == "scene.compose")
    {
        out.show_grid = flag(scene, "show_grid", false);
        out.ambient_color = color(scene, "ambient_color", [0.75, 0.82, 1.0]);
        out.ambient_brightness = number(scene, "ambient_brightness", 120.0);
        out.background = color(scene, "background", out.background);
        for model in inputs(doc, &scene.id, "model") {
            let uploaded = model.type_id == "asset.glb";
            let path = model
                .params
                .get("asset_ref")
                .and_then(serde_json::Value::as_str)
                .filter(|id| !id.is_empty())
                .map(|id| format!("uploads://{id}.glb"));
            if uploaded && path.is_none() {
                continue;
            }
            out.scene_items.push(SceneItemDesc {
                id: model.id.clone(),
                shape: ShapeDesc {
                    kind: SceneKind::Model,
                    ..ShapeDesc::cube()
                },
                asset_path: path,
                transform: spatial(
                    model,
                    if uploaded {
                        Spatial::default()
                    } else {
                        Spatial {
                            position: [0.0, 1.0, 0.0],
                            scale: [100.0; 3],
                            ..Spatial::default()
                        }
                    },
                ),
                visible: flag(model, "visible", true),
                material: MaterialDesc::default(),
                spin_speed: number(model, "spin_speed", if uploaded { 0.0 } else { 0.35 }),
            });
        }
        for node in inputs(doc, &scene.id, "geometry") {
            let Some((base, shape)) = resolve_shape(doc, node, time) else {
                continue;
            };
            let material = material_for(doc, base, &mut out.textures).unwrap_or_default();
            out.scene_items.push(SceneItemDesc {
                id: node.id.clone(),
                shape,
                asset_path: None,
                transform: spatial(base, Spatial::default()),
                visible: flag(base, "visible", true),
                material,
                spin_speed: 0.0,
            });
        }
        out.scene_lights = inputs(doc, &scene.id, "light")
            .into_iter()
            .filter_map(light_for)
            .collect();
        for cloner in inputs(doc, &scene.id, "clones") {
            if let Some(set) = clone_set_for(doc, cloner, time, &mut out.textures) {
                out.clone_sets.push(set);
            }
        }
        out.particles = inputs(doc, &scene.id, "particles")
            .into_iter()
            .filter(|n| n.type_id == "particles.emitter")
            .map(particles_for)
            .collect();
        if let Some(field) =
            input(doc, &scene.id, "field").filter(|n| n.type_id == "field.compute2d")
        {
            out.field_visible = true;
            out.field_transform = spatial(field, out.field_transform);
        }
        if let Some(environment) =
            input(doc, &scene.id, "environment").filter(|n| n.type_id == "environment.atmosphere")
        {
            out.environment = environment_for(environment);
        }
    }
    // One compute field drives every display of it; the first one wins.
    if let Some(field) = doc
        .nodes
        .iter()
        .find(|n| n.type_id == "field.compute2d" && validated.active.contains(&n.id))
    {
        out.params
            .insert("field_speed".into(), number(field, "speed", 0.6));
        out.params
            .insert("field_scale".into(), number(field, "scale", 4.0));
    }
    if let Some(camera) = input(doc, &renderer.id, "camera").filter(|n| n.type_id == "camera.orbit")
    {
        let defaults = OrbitSettings::default();
        out.camera = Some(CameraDesc {
            orbit: OrbitSettings {
                target: [
                    number(camera, "target_x", defaults.target[0]),
                    number(camera, "target_y", defaults.target[1]),
                    number(camera, "target_z", defaults.target[2]),
                ],
                distance: number(camera, "distance", defaults.distance),
                yaw: wrap_degrees(
                    number(camera, "yaw", defaults.yaw) + number(camera, "auto_orbit", 0.0) * time,
                ),
                pitch: number(camera, "pitch", defaults.pitch),
            },
            fov: number(camera, "fov", 45.0),
            shake: number(camera, "shake", 0.0),
            shake_speed: number(camera, "shake_speed", 1.0),
        });
    }
    for effect in inputs(doc, &renderer.id, "effects") {
        let post = &mut out.post;
        match effect.type_id.as_str() {
            "fx.bloom" => post.bloom = number(effect, "amount", 0.18),
            "fx.aberration" => post.aberration = number(effect, "amount", 0.006),
            "fx.vignette" => post.vignette = number(effect, "amount", 0.35),
            "fx.grade" => {
                post.grade = Some(GradeDesc {
                    exposure: number(effect, "exposure", 0.0),
                    contrast: number(effect, "contrast", 1.0),
                    saturation: number(effect, "saturation", 1.0),
                    hue_shift: number(effect, "hue_shift", 0.0),
                    tint: color(effect, "tint", [1.0; 3]),
                })
            }
            "fx.grain" => {
                post.grain = Some((number(effect, "amount", 0.08), number(effect, "size", 1.5)))
            }
            "fx.kaleido" => {
                post.kaleido = Some(KaleidoDesc {
                    segments: number(effect, "segments", 6.0),
                    rotation: number(effect, "rotation", 0.0),
                    zoom: number(effect, "zoom", 1.0),
                })
            }
            "fx.pixelate" => post.pixelate = Some(number(effect, "cell_size", 8.0)),
            "fx.feedback" => {
                post.feedback = Some(FeedbackDesc {
                    amount: number(effect, "amount", 0.85),
                    zoom: number(effect, "zoom", 1.01),
                    rotation: number(effect, "rotation", 0.3),
                    hue_drift: number(effect, "hue_drift", 0.0),
                })
            }
            _ => {}
        }
    }
    let post = out.post;
    out.params.insert("bloom".into(), post.bloom);
    out.params.insert("aberration".into(), post.aberration);
    out.params.insert("vignette".into(), post.vignette);
    out
}
