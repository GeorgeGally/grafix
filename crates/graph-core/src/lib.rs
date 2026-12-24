//! Engine-independent procedural document, schema, type checking and compilation.
//! No Bevy, DOM, WebGPU or JavaScript types belong in this crate.
//! Only explicitly supported operations are executable; other node families
//! will be added as their renderer backends ship.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

/// Format written by this build.
pub const FORMAT_VERSION: u32 = 1;
/// Oldest saved format this build can still upgrade and open.
pub const OLDEST_FORMAT_VERSION: u32 = 1;

/// Upgrades a raw saved document by exactly one format version.
type Migration = fn(&mut Value) -> Result<(), GraphError>;

/// `MIGRATIONS[i]` upgrades format `OLDEST_FORMAT_VERSION + i` to the next
/// one. Append a step whenever `FORMAT_VERSION` is bumped.
const MIGRATIONS: &[Migration] = &[];

const _: () = assert!(
    MIGRATIONS.len() as u32 == FORMAT_VERSION - OLDEST_FORMAT_VERSION,
    "every format bump needs exactly one migration step"
);

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Document {
    pub format_version: u32,
    pub name: String,
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
    /// Authored animation tracks. Missing in historical v1 documents.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tracks: Vec<AnimationTrack>,
}

/// A bounded scalar curve targeting a visible graph node's numeric property.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct AnimationTrack {
    pub node: String,
    pub parameter: String,
    #[serde(default)]
    pub interpolation: String,
    pub keys: Vec<AnimationKey>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct AnimationKey {
    pub time: f32,
    pub value: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CompiledTrack {
    pub item_id: String,
    pub parameter: String,
    pub interpolation: String,
    pub keys: Vec<AnimationKey>,
}

pub fn sample_track(track: &CompiledTrack, seconds: f32) -> Option<f32> {
    let first = *track.keys.first()?;
    if seconds <= first.time {
        return Some(first.value);
    }
    for pair in track.keys.windows(2) {
        let [a, b] = [pair[0], pair[1]];
        if seconds <= b.time {
            if track.interpolation == "step" {
                return Some(a.value);
            }
            let t = ((seconds - a.time) / (b.time - a.time)).clamp(0.0, 1.0);
            return Some(a.value + (b.value - a.value) * t);
        }
    }
    track.keys.last().map(|key| key.value)
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Node {
    pub id: String,
    /// Human-readable name; omit when using the registry title.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(rename = "type")]
    pub type_id: String,
    #[serde(default = "one")]
    pub version: u32,
    #[serde(default)]
    pub params: BTreeMap<String, Value>,
    #[serde(default)]
    pub ui: Position,
}

fn one() -> u32 {
    1
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Position {
    pub x: f32,
    pub y: f32,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct PortRef {
    pub node: String,
    pub port: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Edge {
    pub from: PortRef,
    pub to: PortRef,
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DataType {
    Geometry,
    Effector,
    Material,
    SceneObject,
    InstanceSet,
    Texture2D,
    Light,
    Scene,
    Camera,
    Effect,
    Float,
}

#[derive(Clone, Debug, Serialize)]
pub struct PortSpec {
    pub name: &'static str,
    pub data_type: DataType,
}

#[derive(Clone, Debug, Serialize)]
pub struct ParamSpec {
    pub name: &'static str,
    pub kind: &'static str,
    pub default: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<&'static str>,
    pub group: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unit: Option<&'static str>,
}

#[derive(Clone, Debug, Serialize)]
pub struct NodeSpec {
    pub type_id: &'static str,
    pub title: &'static str,
    pub category: &'static str,
    pub description: &'static str,
    pub inputs: Vec<PortSpec>,
    pub outputs: Vec<PortSpec>,
    pub params: Vec<ParamSpec>,
}

fn port(name: &'static str, data_type: DataType) -> PortSpec {
    PortSpec { name, data_type }
}
fn num(name: &'static str, default: f64, min: f64, max: f64) -> ParamSpec {
    ParamSpec {
        name,
        kind: "number",
        default: json!(default),
        min: Some(min),
        max: Some(max),
        options: vec![],
        group: "General",
        unit: None,
    }
}
fn choice(name: &'static str, default: &'static str, options: Vec<&'static str>) -> ParamSpec {
    ParamSpec {
        name,
        kind: "enum",
        default: json!(default),
        min: None,
        max: None,
        options,
        group: "General",
        unit: None,
    }
}
fn toggle(name: &'static str, default: bool) -> ParamSpec {
    ParamSpec {
        name,
        kind: "bool",
        default: json!(default),
        min: None,
        max: None,
        options: vec![],
        group: "General",
        unit: None,
    }
}
fn rgb(name: &'static str, default: [f64; 3]) -> ParamSpec {
    ParamSpec {
        name,
        kind: "color",
        default: json!(default),
        min: Some(0.0),
        max: Some(1.0),
        options: vec![],
        group: "Appearance",
        unit: None,
    }
}

fn spatial_params(position: [f64; 3], scale: [f64; 3], rotation: [f64; 3]) -> Vec<ParamSpec> {
    let mut result = Vec::new();
    for (prefix, values, low, high) in [
        ("position", position, -100.0, 100.0),
        ("rotation", rotation, -360.0, 360.0),
        ("scale", scale, 0.001, 1000.0),
    ] {
        for (axis, value) in ["x", "y", "z"].into_iter().zip(values) {
            let key = format!("{prefix}_{axis}");
            // Static keys are shared by each schema; we deliberately use a
            // fixed set of strings rather than leaking dynamically allocated names.
            let name = match (prefix, axis) {
                ("position", "x") => "position_x",
                ("position", "y") => "position_y",
                ("position", "z") => "position_z",
                ("rotation", "x") => "rotation_x",
                ("rotation", "y") => "rotation_y",
                ("rotation", "z") => "rotation_z",
                ("scale", "x") => "scale_x",
                ("scale", "y") => "scale_y",
                ("scale", "z") => "scale_z",
                _ => unreachable!("{key}"),
            };
            result.push(num(name, value, low, high));
        }
    }
    result
}

/// Registry is the source of the editor's node palette and parameter inspectors.
/// A node is only listed if it has an actual runtime implementation.
pub fn registry() -> Vec<NodeSpec> {
    use DataType::*;
    let mut specs = vec![
        NodeSpec {
            type_id: "asset.boombox",
            title: "GLB Model",
            category: "3D",
            description: "The licensed BoomBox glTF asset used by the renderer proof.",
            inputs: vec![],
            outputs: vec![port("object", SceneObject)],
            params: vec![num("spin_speed", 0.35, -3.0, 3.0), toggle("visible", true)],
        },
        NodeSpec {
            type_id: "asset.glb",
            title: "Imported GLB",
            category: "3D",
            description: "A browser-imported binary glTF asset with persistent resource identity.",
            inputs: vec![],
            outputs: vec![port("object", SceneObject)],
            params: vec![
                ParamSpec {
                    name: "asset_ref",
                    kind: "asset_ref",
                    default: json!(""),
                    min: None,
                    max: None,
                    options: vec![],
                    group: "Resource",
                    unit: None,
                },
                num("spin_speed", 0.0, -3.0, 3.0),
                toggle("visible", true),
            ],
        },
        NodeSpec {
            type_id: "geometry.cube",
            title: "Cube",
            category: "3D",
            description: "Editable cube geometry with optional PBR material.",
            inputs: vec![port("material", Material)],
            outputs: vec![port("geometry", Geometry)],
            params: vec![
                toggle("visible", true),
                num("width", 1.0, 0.01, 100.0),
                num("height", 1.0, 0.01, 100.0),
                num("depth", 1.0, 0.01, 100.0),
            ],
        },
        NodeSpec {
            type_id: "geometry.sphere",
            title: "Sphere",
            category: "3D",
            description: "UV sphere with editable radius and mesh resolution.",
            inputs: vec![port("material", Material)],
            outputs: vec![port("geometry", Geometry)],
            params: vec![
                toggle("visible", true),
                num("radius", 0.5, 0.01, 30.0),
                num("segments", 32.0, 3.0, 128.0),
                num("rings", 20.0, 2.0, 128.0),
            ],
        },
        NodeSpec {
            type_id: "geometry.cylinder",
            title: "Cylinder",
            category: "3D",
            description: "A shaded cylinder with radius and height.",
            inputs: vec![port("material", Material)],
            outputs: vec![port("geometry", Geometry)],
            params: vec![
                toggle("visible", true),
                num("radius", 0.5, 0.01, 30.0),
                num("height", 1.0, 0.01, 100.0),
            ],
        },
        NodeSpec {
            type_id: "geometry.plane",
            title: "Plane",
            category: "3D",
            description: "A materialized plane with width and depth.",
            inputs: vec![port("material", Material)],
            outputs: vec![port("geometry", Geometry)],
            params: vec![
                toggle("visible", true),
                num("width", 2.0, 0.01, 100.0),
                num("depth", 2.0, 0.01, 100.0),
            ],
        },
        NodeSpec {
            type_id: "geometry.torus",
            title: "Torus",
            category: "3D",
            description: "A ring with independent inner and outer radii.",
            inputs: vec![port("material", Material)],
            outputs: vec![port("geometry", Geometry)],
            params: vec![
                toggle("visible", true),
                num("inner_radius", 0.35, 0.01, 30.0),
                num("outer_radius", 0.65, 0.02, 40.0),
            ],
        },
        NodeSpec {
            type_id: "deform.twist",
            title: "Twist Deformer",
            category: "Deformers",
            description: "Twist an incoming procedural mesh along a chosen local axis.",
            inputs: vec![port("source", Geometry)],
            outputs: vec![port("geometry", Geometry)],
            params: vec![
                num("angle", 90.0, -720.0, 720.0),
                choice("axis", "y", vec!["x", "y", "z"]),
                num("falloff", 1.0, 0.1, 4.0),
            ],
        },
        NodeSpec {
            type_id: "material.pbr",
            title: "PBR Material",
            category: "Materials",
            description: "Physically-based material for connected geometry.",
            inputs: vec![],
            outputs: vec![port("material", Material)],
            params: vec![
                rgb("base_color", [0.66, 0.82, 0.96]),
                num("metallic", 0.35, 0.0, 1.0),
                num("roughness", 0.42, 0.02, 1.0),
                rgb("emissive_color", [0.0, 0.0, 0.0]),
                num("emissive_strength", 0.0, 0.0, 10.0),
            ],
        },
        NodeSpec {
            type_id: "effector.random",
            title: "Random Effector",
            category: "Effectors",
            description: "Deterministically jitter and resize each clone with a seed.",
            inputs: vec![],
            outputs: vec![port("effector", Effector)],
            params: vec![
                num("seed", 1.0, 0.0, 1_000_000.0),
                num("jitter", 0.4, 0.0, 10.0),
                num("scale_variation", 0.2, 0.0, 0.95),
            ],
        },
        NodeSpec {
            type_id: "clone.fibonacci",
            title: "Fibonacci Cloner",
            category: "Cloning",
            description: "GPU-instanced copies in an even spherical distribution.",
            inputs: vec![port("source", Geometry), port("effector", Effector)],
            outputs: vec![port("instances", InstanceSet)],
            params: vec![
                num("count", 2000.0, 0.0, 100000.0),
                choice("mode", "custom", vec!["custom", "builtin", "unbatched"]),
                choice("animate", "on", vec!["on", "off"]),
            ],
        },
        NodeSpec {
            type_id: "clone.grid",
            title: "Grid Cloner",
            category: "Cloning",
            description: "Distribute editable cube instances in a 3D grid.",
            inputs: vec![port("source", Geometry), port("effector", Effector)],
            outputs: vec![port("instances", InstanceSet)],
            params: vec![
                num("count", 125.0, 0.0, 100000.0),
                num("spacing", 0.7, 0.05, 10.0),
                choice("mode", "custom", vec!["custom", "builtin", "unbatched"]),
                choice("animate", "off", vec!["on", "off"]),
            ],
        },
        NodeSpec {
            type_id: "clone.radial",
            title: "Radial Cloner",
            category: "Cloning",
            description: "Distribute editable cube instances around a ring.",
            inputs: vec![port("source", Geometry), port("effector", Effector)],
            outputs: vec![port("instances", InstanceSet)],
            params: vec![
                num("count", 80.0, 0.0, 100000.0),
                num("radius", 3.4, 0.1, 30.0),
                choice("mode", "custom", vec!["custom", "builtin", "unbatched"]),
                choice("animate", "off", vec!["on", "off"]),
            ],
        },
        NodeSpec {
            type_id: "lighting.directional",
            title: "Key Light",
            category: "Lighting",
            description: "PBR directional light and shadows.",
            inputs: vec![],
            outputs: vec![port("light", Light)],
            params: vec![
                num("intensity", 8000.0, 0.0, 30000.0),
                rgb("color", [1.0, 1.0, 1.0]),
                toggle("enabled", true),
            ],
        },
        NodeSpec {
            type_id: "field.compute2d",
            title: "Compute Field 2D",
            category: "Fields",
            description: "The working 2D GPU procedural texture. Not a voxel fluid solver.",
            inputs: vec![],
            outputs: vec![port("texture", Texture2D)],
            params: vec![num("speed", 0.6, 0.0, 3.0), num("scale", 4.0, 1.0, 12.0)],
        },
        NodeSpec {
            type_id: "scene.compose",
            title: "Scene",
            category: "Rendering",
            description: "Collects scene objects, instances, lights and field display.",
            inputs: vec![
                port("model", SceneObject),
                port("geometry", Geometry),
                port("clones", InstanceSet),
                port("light", Light),
                port("field", Texture2D),
            ],
            outputs: vec![port("scene", Scene)],
            params: vec![
                toggle("show_grid", false),
                rgb("ambient_color", [0.75, 0.82, 1.0]),
                num("ambient_brightness", 120.0, 0.0, 2000.0),
            ],
        },
        NodeSpec {
            type_id: "camera.orbit",
            title: "Orbit Camera",
            category: "Rendering",
            description: "Interactive orbit and perspective camera.",
            inputs: vec![],
            outputs: vec![port("camera", Camera)],
            params: vec![
                num("target_x", 0.0, -100.0, 100.0),
                num("target_y", 1.0, -100.0, 100.0),
                num("target_z", 0.0, -100.0, 100.0),
                num("distance", 12.0, 1.5, 60.0),
                num("yaw", 34.377, -180.0, 180.0),
                num("pitch", 16.043, -85.0, 85.0),
            ],
        },
        NodeSpec {
            type_id: "fx.bloom",
            title: "Bloom",
            category: "Rendering",
            description: "HDR bloom post-effect.",
            inputs: vec![port("amount", Float)],
            outputs: vec![port("effect", Effect)],
            params: vec![num("amount", 0.18, 0.0, 1.0)],
        },
        NodeSpec {
            type_id: "fx.aberration",
            title: "Chromatic Aberration",
            category: "Rendering",
            description: "RGB lens offset; supports numeric LFO modulation.",
            inputs: vec![port("amount", Float)],
            outputs: vec![port("effect", Effect)],
            params: vec![num("amount", 0.006, 0.0, 0.05)],
        },
        NodeSpec {
            type_id: "fx.vignette",
            title: "Vignette",
            category: "Rendering",
            description: "Soft edge falloff; supports numeric LFO modulation.",
            inputs: vec![port("amount", Float)],
            outputs: vec![port("effect", Effect)],
            params: vec![num("amount", 0.35, 0.0, 1.0)],
        },
        NodeSpec {
            type_id: "animation.lfo",
            title: "LFO",
            category: "Data",
            description: "Time-driven sine signal for a connected numeric parameter.",
            inputs: vec![],
            outputs: vec![port("value", Float)],
            params: vec![
                num("frequency", 0.25, 0.0, 10.0),
                num("minimum", 0.0, 0.0, 1.0),
                num("maximum", 0.6, 0.0, 1.0),
            ],
        },
        NodeSpec {
            type_id: "math.add",
            title: "Add",
            category: "Data",
            description: "Reserved float data operator (validated but not yet evaluated).",
            inputs: vec![port("a", Float), port("b", Float)],
            outputs: vec![port("value", Float)],
            params: vec![],
        },
        NodeSpec {
            type_id: "render.output",
            title: "Output",
            category: "Rendering",
            description: "Final camera, scene and post-effects presented in the viewport.",
            inputs: vec![
                port("scene", Scene),
                port("camera", Camera),
                port("bloom", Effect),
                port("aberration", Effect),
                port("vignette", Effect),
            ],
            outputs: vec![],
            params: vec![],
        },
    ];
    // Spatial nodes use the same editable Position/Rotation/Scale interface.
    // The GLB demo asset is authored ~2 cm wide, so its default scale is 100.
    for spec in &mut specs {
        let defaults = match spec.type_id {
            "asset.boombox" => Some(([0.0, 1.0, 0.0], [100.0; 3], [0.0; 3])),
            "asset.glb" => Some(([0.0; 3], [1.0; 3], [0.0; 3])),
            "geometry.cube" | "geometry.sphere" | "geometry.cylinder" | "geometry.plane"
            | "geometry.torus" => Some(([0.0; 3], [1.0; 3], [0.0; 3])),
            "clone.fibonacci" | "clone.grid" | "clone.radial" => {
                Some(([0.0; 3], [1.0; 3], [0.0; 3]))
            }
            "field.compute2d" => Some(([0.0, 2.4, -4.0], [1.0; 3], [0.0; 3])),
            "lighting.directional" => Some(([4.0, 7.0, 3.0], [1.0; 3], [-54.0, 53.0, 0.0])),
            _ => None,
        };
        if let Some((position, scale, rotation)) = defaults {
            spec.params
                .extend(spatial_params(position, scale, rotation));
        }
    }
    for spec in &mut specs {
        for p in &mut spec.params {
            p.group = if p.name.starts_with("position_")
                || p.name.starts_with("rotation_")
                || p.name.starts_with("scale_")
            {
                "Transform"
            } else if [
                "base_color",
                "metallic",
                "roughness",
                "emissive_color",
                "emissive_strength",
                "color",
                "ambient_color",
            ]
            .contains(&p.name)
            {
                "Appearance"
            } else if ["visible", "enabled"].contains(&p.name) {
                "Object"
            } else {
                "General"
            };
            if p.name.starts_with("rotation_") || ["yaw", "pitch"].contains(&p.name) {
                p.unit = Some("°");
            } else if p.name.starts_with("position_") || p.name == "distance" {
                p.unit = Some("m");
            }
        }
    }
    specs
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GraphError(pub String);

impl std::fmt::Display for GraphError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for GraphError {}

fn err(message: impl Into<String>) -> GraphError {
    GraphError(message.into())
}

/// Upgrade a raw saved document from `version` to `FORMAT_VERSION`.
fn upgrade(value: &mut Value, migrations: &[Migration], newest: u32) -> Result<(), GraphError> {
    let version = value
        .get("format_version")
        .and_then(Value::as_u64)
        .ok_or_else(|| err("not a grafix document: format_version is missing"))?;
    if version > u64::from(newest) {
        return Err(err(format!(
            "this project was saved by a newer grafix (format {version}); \
             this build opens formats {OLDEST_FORMAT_VERSION} to {newest}"
        )));
    }
    if version < u64::from(OLDEST_FORMAT_VERSION) {
        return Err(err(format!("unsupported graph format version {version}")));
    }
    for step in &migrations[(version - u64::from(OLDEST_FORMAT_VERSION)) as usize..] {
        step(value)?;
        let next = value
            .get("format_version")
            .and_then(Value::as_u64)
            .map_or(0, |v| v + 1);
        value["format_version"] = json!(next);
    }
    Ok(())
}

impl Document {
    /// Open a saved project: upgrade any supported older format to the
    /// current one, then validate it. Saving always writes `FORMAT_VERSION`.
    pub fn from_json(source: &str) -> Result<Self, GraphError> {
        let mut value: Value =
            serde_json::from_str(source).map_err(|e| err(format!("not a grafix document: {e}")))?;
        upgrade(&mut value, MIGRATIONS, FORMAT_VERSION)?;
        let document: Document = serde_json::from_value(value)
            .map_err(|e| err(format!("not a grafix document: {e}")))?;
        validate(&document)?;
        Ok(document)
    }
}

/// Every node whose result can change when `id` changes: `id` itself and
/// everything it feeds, directly or through other nodes. This is the set a
/// renderer must re-evaluate after an edit, and what the editor highlights.
pub fn downstream(doc: &Document, id: &str) -> BTreeSet<String> {
    let mut affected = BTreeSet::new();
    if !doc.nodes.iter().any(|node| node.id == id) {
        return affected;
    }
    let mut pending = vec![id];
    while let Some(current) = pending.pop() {
        if affected.insert(current.to_owned()) {
            pending.extend(
                doc.edges
                    .iter()
                    .filter(|edge| edge.from.node == current)
                    .map(|edge| edge.to.node.as_str()),
            );
        }
    }
    affected
}

#[derive(Debug)]
pub struct Validated {
    pub order: Vec<String>,
    pub active: BTreeSet<String>,
}

/// Structural validation happens independently of a graphics device.
/// Partial graphs are allowed, but malformed connections and cycles are not.
pub fn validate(doc: &Document) -> Result<Validated, GraphError> {
    if doc.format_version != FORMAT_VERSION {
        return Err(err(format!(
            "unsupported graph format version {}",
            doc.format_version
        )));
    }
    if doc.nodes.len() > 2000 || doc.edges.len() > 8000 {
        return Err(err(
            "graph exceeds the safety limit (2000 nodes / 8000 edges)",
        ));
    }
    let specs = registry();
    let mut seen = BTreeSet::new();
    let mut nodes = BTreeMap::new();
    for node in &doc.nodes {
        if node
            .label
            .as_ref()
            .is_some_and(|label| label.trim().is_empty() || label.chars().count() > 80)
        {
            return Err(err(format!("invalid label for {}", node.id)));
        }
        if node.id.is_empty() || node.id.len() > 128 || !seen.insert(node.id.as_str()) {
            return Err(err(format!("invalid or duplicate node id: {}", node.id)));
        }
        if !node.ui.x.is_finite() || !node.ui.y.is_finite() {
            return Err(err(format!("invalid position for {}", node.id)));
        }
        let spec = specs
            .iter()
            .find(|s| s.type_id == node.type_id)
            .ok_or_else(|| err(format!("unknown node type {}", node.type_id)))?;
        if node.version != 1 {
            return Err(err(format!("unsupported node version: {}", node.id)));
        }
        for (name, value) in &node.params {
            let param = spec
                .params
                .iter()
                .find(|p| p.name == name)
                .ok_or_else(|| err(format!("unknown parameter {}.{}", node.id, name)))?;
            match param.kind {
                "number" => {
                    let n = value
                        .as_f64()
                        .ok_or_else(|| err(format!("{}.{} must be a number", node.id, name)))?;
                    if !n.is_finite()
                        || (["count", "segments", "rings", "seed"].contains(&name.as_str())
                            && n.fract() != 0.0)
                        || param.min.is_some_and(|min| n < min)
                        || param.max.is_some_and(|max| n > max)
                    {
                        return Err(err(format!("{}.{} is out of range", node.id, name)));
                    }
                }
                "bool" => {
                    if !value.is_boolean() {
                        return Err(err(format!("{}.{} must be a boolean", node.id, name)));
                    }
                }
                "color" => {
                    let channels = value
                        .as_array()
                        .ok_or_else(|| err(format!("{}.{} must be an RGB array", node.id, name)))?;
                    if channels.len() != 3
                        || channels.iter().any(|channel| {
                            channel
                                .as_f64()
                                .is_none_or(|n| !n.is_finite() || !(0.0..=1.0).contains(&n))
                        })
                    {
                        return Err(err(format!(
                            "{}.{} needs three RGB channels in 0..1",
                            node.id, name
                        )));
                    }
                }
                "asset_ref" => {
                    let id = value
                        .as_str()
                        .ok_or_else(|| err(format!("{}.{} must be an asset ID", node.id, name)))?;
                    if !id.is_empty()
                        && (id.len() != 64
                            || !id
                                .bytes()
                                .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase()))
                    {
                        return Err(err(format!(
                            "{}.{} needs a SHA-256 asset ID",
                            node.id, name
                        )));
                    }
                }
                "enum" => {
                    let selection = value
                        .as_str()
                        .ok_or_else(|| err(format!("{}.{} must be a choice", node.id, name)))?;
                    if !param.options.contains(&selection) {
                        return Err(err(format!("{}.{} is an unknown choice", node.id, name)));
                    }
                }
                _ => return Err(err("unsupported parameter schema")),
            }
        }
        if node.type_id == "geometry.torus"
            && number(node, "inner_radius", 0.35) >= number(node, "outer_radius", 0.65)
        {
            return Err(err(format!(
                "{}.outer_radius must exceed inner_radius",
                node.id
            )));
        }
        nodes.insert(node.id.as_str(), spec);
    }

    let mut destinations = BTreeSet::new();
    let mut outgoing: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    let mut incoming: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    let mut indegree: BTreeMap<&str, usize> =
        doc.nodes.iter().map(|n| (n.id.as_str(), 0)).collect();
    let mut unique_edges = BTreeSet::new();
    for edge in &doc.edges {
        if !unique_edges.insert((
            &edge.from.node,
            &edge.from.port,
            &edge.to.node,
            &edge.to.port,
        )) {
            return Err(err("input already connected (duplicate graph connection)"));
        }
        let source_spec = nodes
            .get(edge.from.node.as_str())
            .ok_or_else(|| err(format!("missing source node {}", edge.from.node)))?;
        let target_spec = nodes
            .get(edge.to.node.as_str())
            .ok_or_else(|| err(format!("missing target node {}", edge.to.node)))?;
        let source_port = source_spec
            .outputs
            .iter()
            .find(|p| p.name == edge.from.port)
            .ok_or_else(|| {
                err(format!(
                    "unknown output {}.{}",
                    edge.from.node, edge.from.port
                ))
            })?;
        let target_port = target_spec
            .inputs
            .iter()
            .find(|p| p.name == edge.to.port)
            .ok_or_else(|| err(format!("unknown input {}.{}", edge.to.node, edge.to.port)))?;
        // Effect output sockets are intentionally typed as Effect, but each
        // output slot has its own renderer contract.
        if target_spec.type_id == "render.output" {
            let expected = match edge.to.port.as_str() {
                "bloom" => Some("fx.bloom"),
                "aberration" => Some("fx.aberration"),
                "vignette" => Some("fx.vignette"),
                _ => None,
            };
            if expected.is_some_and(|type_id| source_spec.type_id != type_id) {
                return Err(err(format!(
                    "wrong effect type for output.{}: {}",
                    edge.to.port, source_spec.type_id
                )));
            }
        }
        if source_port.data_type != target_port.data_type {
            return Err(err(format!(
                "incompatible ports: {}.{} -> {}.{}",
                edge.from.node, edge.from.port, edge.to.node, edge.to.port
            )));
        }
        let is_multi = target_spec.type_id == "scene.compose"
            && ["model", "geometry", "light"].contains(&edge.to.port.as_str());
        if !is_multi && !destinations.insert((edge.to.node.as_str(), edge.to.port.as_str())) {
            return Err(err(format!(
                "input already connected: {}.{}",
                edge.to.node, edge.to.port
            )));
        }
        outgoing
            .entry(&edge.from.node)
            .or_default()
            .push(&edge.to.node);
        incoming
            .entry(&edge.to.node)
            .or_default()
            .push(&edge.from.node);
        *indegree
            .get_mut(edge.to.node.as_str())
            .expect("target exists") += 1;
    }
    let mut ready: BTreeSet<&str> = indegree
        .iter()
        .filter_map(|(&id, &count)| (count == 0).then_some(id))
        .collect();
    let mut order = Vec::with_capacity(doc.nodes.len());
    while let Some(id) = ready.pop_first() {
        order.push(id.to_owned());
        for &target in outgoing.get(id).into_iter().flatten() {
            let count = indegree.get_mut(target).expect("connected node");
            *count -= 1;
            if *count == 0 {
                ready.insert(target);
            }
        }
    }
    if order.len() != doc.nodes.len() {
        return Err(err("graph contains a cycle"));
    }

    if doc.tracks.len() > 128 {
        return Err(err("animation exceeds 128 tracks"));
    }
    let mut tracked = BTreeSet::new();
    for track in &doc.tracks {
        if !tracked.insert((track.node.as_str(), track.parameter.as_str())) {
            return Err(err("duplicate animation track"));
        }
        let node = doc
            .nodes
            .iter()
            .find(|n| n.id == track.node)
            .ok_or_else(|| err(format!("track references missing node {}", track.node)))?;
        let valid_target = (node.type_id.starts_with("geometry.")
            && ["position_", "rotation_", "scale_"]
                .iter()
                .any(|prefix| track.parameter.starts_with(prefix))
            && ["x", "y", "z"].contains(&track.parameter.rsplit('_').next().unwrap_or("")))
            || (node.type_id == "material.pbr"
                && ["metallic", "roughness", "emissive_strength"]
                    .contains(&track.parameter.as_str()));
        if !valid_target
            || !specs.iter().any(|spec| {
                spec.type_id == node.type_id
                    && spec
                        .params
                        .iter()
                        .any(|param| param.name == track.parameter && param.kind == "number")
            })
        {
            return Err(err(format!(
                "unsupported animation target {}.{}",
                track.node, track.parameter
            )));
        }
        if !["", "linear", "step"].contains(&track.interpolation.as_str())
            || track.keys.is_empty()
            || track.keys.len() > 256
        {
            return Err(err(
                "animation needs 1..256 keys and linear or step interpolation",
            ));
        }
        let mut previous = -1.0_f32;
        let range = specs
            .iter()
            .find(|spec| spec.type_id == node.type_id)
            .unwrap()
            .params
            .iter()
            .find(|param| param.name == track.parameter)
            .unwrap();
        for key in &track.keys {
            if !key.time.is_finite()
                || key.time < 0.0
                || key.time > 120.0
                || key.time <= previous
                || !key.value.is_finite()
                || range.min.is_some_and(|min| (key.value as f64) < min)
                || range.max.is_some_and(|max| (key.value as f64) > max)
            {
                return Err(err(format!(
                    "invalid animation key in {}.{}",
                    track.node, track.parameter
                )));
            }
            previous = key.time;
        }
    }

    let mut active: BTreeSet<String> = BTreeSet::new();
    let mut stack: Vec<&str> = doc
        .nodes
        .iter()
        .filter(|n| n.type_id == "render.output")
        .map(|n| n.id.as_str())
        .collect();
    if stack.len() > 1 {
        return Err(err("only one render.output is supported"));
    }
    while let Some(id) = stack.pop() {
        if active.insert(id.to_owned()) {
            stack.extend(incoming.get(id).into_iter().flatten().copied());
        }
    }
    Ok(Validated { order, active })
}

#[derive(Clone, Debug, PartialEq)]
pub struct Lfo {
    pub frequency: f32,
    pub minimum: f32,
    pub maximum: f32,
}

/// Editable transform in world units, rotation in degrees. The graph document
/// remains source-of-truth; this is a compiled renderer projection.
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

fn spatial(node: &Node, defaults: Spatial) -> Spatial {
    let mut result = defaults;
    for (prefix, target) in [
        ("position", &mut result.position),
        ("rotation", &mut result.rotation),
        ("scale", &mut result.scale),
    ] {
        for (i, axis) in ["x", "y", "z"].into_iter().enumerate() {
            let name = format!("{prefix}_{axis}");
            target[i] = number(node, &name, target[i]);
        }
    }
    result
}

/// Renderable results with stable graph-owned IDs. These are *not* Bevy
/// entity identifiers; the renderer resolves them to its own stable entities.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SceneKind {
    Cube,
    Sphere,
    Cylinder,
    Plane,
    Torus,
    Model,
}

pub fn scene_kind(type_id: &str) -> Option<SceneKind> {
    match type_id {
        "geometry.cube" => Some(SceneKind::Cube),
        "geometry.sphere" => Some(SceneKind::Sphere),
        "geometry.cylinder" => Some(SceneKind::Cylinder),
        "geometry.plane" => Some(SceneKind::Plane),
        "geometry.torus" => Some(SceneKind::Torus),
        "asset.boombox" => Some(SceneKind::Model),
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
    let defaults = GeometryDesc::default();
    GeometryDesc {
        width: number(
            node,
            "width",
            if node.type_id == "geometry.plane" {
                2.0
            } else {
                defaults.width
            },
        ),
        height: number(node, "height", defaults.height),
        depth: number(
            node,
            "depth",
            if node.type_id == "geometry.plane" {
                2.0
            } else {
                defaults.depth
            },
        ),
        radius: number(node, "radius", defaults.radius),
        inner_radius: number(node, "inner_radius", defaults.inner_radius),
        outer_radius: number(node, "outer_radius", defaults.outer_radius),
        segments: number(node, "segments", defaults.segments as f32) as u32,
        rings: number(node, "rings", defaults.rings as f32) as u32,
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MaterialDesc {
    pub base_color: [f32; 3],
    pub metallic: f32,
    pub roughness: f32,
    pub emissive_color: [f32; 3],
    pub emissive_strength: f32,
}

impl Default for MaterialDesc {
    fn default() -> Self {
        Self {
            base_color: [0.66, 0.82, 0.96],
            metallic: 0.35,
            roughness: 0.42,
            emissive_color: [0.0; 3],
            emissive_strength: 0.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TwistDesc {
    pub angle: f32,
    /// 0 = X, 1 = Y, 2 = Z
    pub axis: u8,
    pub falloff: f32,
}

fn resolve_geometry<'a>(
    doc: &'a Document,
    node: &'a Node,
) -> Option<(&'a Node, Option<TwistDesc>)> {
    if scene_kind(&node.type_id).is_some_and(|kind| kind != SceneKind::Model) {
        return Some((node, None));
    }
    if node.type_id != "deform.twist" {
        return None;
    }
    let source = input(doc, &node.id, "source")?;
    if !scene_kind(&source.type_id).is_some_and(|kind| kind != SceneKind::Model) {
        return None;
    }
    Some((
        source,
        Some(TwistDesc {
            angle: number(node, "angle", 90.0),
            axis: match option(node, "axis", "y") {
                "x" => 0,
                "z" => 2,
                _ => 1,
            },
            falloff: number(node, "falloff", 1.0),
        }),
    ))
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq)]
pub struct RandomEffectorDesc {
    pub seed: u32,
    pub jitter: f32,
    pub scale_variation: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SceneItemDesc {
    pub id: String,
    pub kind: SceneKind,
    pub geometry: GeometryDesc,
    pub twist: Option<TwistDesc>,
    pub asset_path: Option<String>,
    pub transform: Spatial,
    pub visible: bool,
    pub material: MaterialDesc,
    pub spin_speed: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LightDesc {
    pub id: String,
    pub transform: Spatial,
    pub intensity: f32,
    pub color: [f32; 3],
    pub enabled: bool,
}

/// States the editor can trust. "active" means graph execution reaches this
/// node; "partial" denotes a renderer-specific approximation, and
/// "incomplete" denotes a missing required source.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct NodeExecutionStatus {
    pub id: String,
    pub state: &'static str,
    pub message: &'static str,
}

pub fn execution_status(doc: &Document) -> Result<Vec<NodeExecutionStatus>, GraphError> {
    let valid = validate(doc)?;
    let mut approximate_materials = BTreeSet::new();
    for cloner in doc.nodes.iter().filter(|n| {
        n.type_id.starts_with("clone.")
            && valid.active.contains(&n.id)
            && option(n, "mode", "custom") == "custom"
    }) {
        if let Some(source) = input(doc, &cloner.id, "source") {
            if source.type_id == "geometry.cube" {
                if let Some(material) = input(doc, &source.id, "material") {
                    approximate_materials.insert(material.id.as_str());
                }
            }
        }
    }
    Ok(doc
        .nodes
        .iter()
        .map(|node| {
            let (state, message) = if !valid.active.contains(&node.id) {
                ("inactive", "Not connected to output")
            } else if node.type_id == "asset.glb"
                && node
                    .params
                    .get("asset_ref")
                    .and_then(Value::as_str)
                    .is_none_or(str::is_empty)
            {
                ("incomplete", "Import a GLB file to assign this resource")
            } else if node.type_id == "deform.twist" && input(doc, &node.id, "source").is_none() {
                ("incomplete", "Connect procedural geometry to Twist source")
            } else if node.type_id == "math.add" {
                ("unsupported", "Math Add has no runtime evaluator yet")
            } else if node.type_id.starts_with("clone.") && input(doc, &node.id, "source").is_none()
            {
                ("incomplete", "Connect geometry to the Cloner source")
            } else if approximate_materials.contains(node.id.as_str()) {
                ("partial", "Fast GPU clone mode approximates PBR lighting")
            } else {
                ("active", "Connected to render output")
            };
            NodeExecutionStatus {
                id: node.id.clone(),
                state,
                message,
            }
        })
        .collect())
}

#[derive(Clone, Debug, PartialEq)]
pub struct Controls {
    pub params: BTreeMap<String, f32>,
    pub scene_items: Vec<SceneItemDesc>,
    pub scene_lights: Vec<LightDesc>,
    pub animation_tracks: Vec<CompiledTrack>,
    pub show_grid: bool,
    pub ambient_brightness: f32,
    pub ambient_color: [f32; 3],
    pub model_visible: bool,
    pub cube_visible: bool,
    pub field_visible: bool,
    pub model_transform: Spatial,
    pub cube_transform: Spatial,
    pub cloner_transform: Spatial,
    pub field_transform: Spatial,
    pub light_transform: Spatial,
    pub camera_settings: Option<OrbitSettings>,
    pub clone_mode: String,
    pub clone_count: u32,
    pub clone_animate: bool,
    /// Distribution parameters are compiled only from the connected cloner.
    pub clone_distribution: String,
    pub clone_radius: f32,
    pub clone_spacing: f32,
    pub clone_source_kind: SceneKind,
    pub clone_source_geometry: GeometryDesc,
    pub clone_source_twist: Option<TwistDesc>,
    pub clone_random: Option<RandomEffectorDesc>,
    /// Source geometry material compiled for both instancing backends.
    /// None preserves the original procedural clone palette.
    pub clone_material: Option<MaterialDesc>,
    pub bloom_lfo: Option<Lfo>,
    pub aberration_lfo: Option<Lfo>,
    pub vignette_lfo: Option<Lfo>,
}

fn input<'a>(doc: &'a Document, node: &str, port: &str) -> Option<&'a Node> {
    let source = doc
        .edges
        .iter()
        .find(|e| e.to.node == node && e.to.port == port)?;
    doc.nodes.iter().find(|n| n.id == source.from.node)
}

fn number(node: &Node, name: &str, default: f32) -> f32 {
    node.params
        .get(name)
        .and_then(Value::as_f64)
        .map_or(default, |n| n as f32)
}

fn flag(node: &Node, name: &str, default: bool) -> bool {
    node.params
        .get(name)
        .and_then(Value::as_bool)
        .unwrap_or(default)
}

fn color(node: &Node, name: &str, default: [f32; 3]) -> [f32; 3] {
    node.params
        .get(name)
        .and_then(Value::as_array)
        .and_then(|v| {
            if v.len() != 3 {
                return None;
            }
            Some([
                v[0].as_f64()? as f32,
                v[1].as_f64()? as f32,
                v[2].as_f64()? as f32,
            ])
        })
        .unwrap_or(default)
}

fn material_for(doc: &Document, cube: &Node) -> MaterialDesc {
    let Some(node) = input(doc, &cube.id, "material") else {
        return MaterialDesc::default();
    };
    if node.type_id != "material.pbr" {
        return MaterialDesc::default();
    }
    let defaults = MaterialDesc::default();
    MaterialDesc {
        base_color: color(node, "base_color", defaults.base_color),
        metallic: number(node, "metallic", defaults.metallic),
        roughness: number(node, "roughness", defaults.roughness),
        emissive_color: color(node, "emissive_color", defaults.emissive_color),
        emissive_strength: number(node, "emissive_strength", defaults.emissive_strength),
    }
}

fn inputs<'a>(doc: &'a Document, node: &str, port: &str) -> Vec<&'a Node> {
    doc.edges
        .iter()
        .filter(|e| e.to.node == node && e.to.port == port)
        .filter_map(|e| doc.nodes.iter().find(|n| n.id == e.from.node))
        .collect()
}

fn option<'a>(node: &'a Node, name: &str, default: &'a str) -> &'a str {
    node.params
        .get(name)
        .and_then(Value::as_str)
        .unwrap_or(default)
}

/// Compile only nodes reachable from render.output into the currently supported
/// Bevy scene controls. This is an actual renderer projection, not UI-only nodes.
pub fn compile(doc: &Document) -> Result<Controls, GraphError> {
    let validated = validate(doc)?;
    let mut params = BTreeMap::from([
        ("light_intensity".to_owned(), 0.0),
        ("spin_speed".to_owned(), 0.0),
        ("bloom".to_owned(), 0.0),
        ("aberration".to_owned(), 0.0),
        ("vignette".to_owned(), 0.0),
        ("field_speed".to_owned(), 0.6),
        ("field_scale".to_owned(), 4.0),
    ]);
    let mut output = Controls {
        params: BTreeMap::new(),
        scene_items: Vec::new(),
        scene_lights: Vec::new(),
        animation_tracks: Vec::new(),
        show_grid: false,
        ambient_brightness: 120.0,
        ambient_color: [0.75, 0.82, 1.0],
        model_visible: false,
        cube_visible: false,
        field_visible: false,
        model_transform: Spatial {
            position: [0.0, 1.0, 0.0],
            scale: [100.0; 3],
            ..Spatial::default()
        },
        cube_transform: Spatial::default(),
        cloner_transform: Spatial::default(),
        field_transform: Spatial {
            position: [0.0, 2.4, -4.0],
            ..Spatial::default()
        },
        light_transform: Spatial {
            position: [4.0, 7.0, 3.0],
            rotation: [-54.0, 53.0, 0.0],
            ..Spatial::default()
        },
        camera_settings: None,
        clone_mode: "off".into(),
        clone_count: 0,
        clone_animate: false,
        clone_distribution: "fibonacci".into(),
        clone_radius: 3.4,
        clone_spacing: 0.7,
        clone_source_kind: SceneKind::Cube,
        clone_source_geometry: GeometryDesc::default(),
        clone_source_twist: None,
        clone_random: None,
        clone_material: None,
        bloom_lfo: None,
        aberration_lfo: None,
        vignette_lfo: None,
    };
    let Some(renderer) = doc.nodes.iter().find(|n| n.type_id == "render.output") else {
        output.params = params;
        return Ok(output);
    };
    if !validated.active.contains(&renderer.id) {
        output.params = params;
        return Ok(output);
    }
    if let Some(scene) = input(doc, &renderer.id, "scene") {
        if scene.type_id == "scene.compose" {
            output.show_grid = flag(scene, "show_grid", false);
            output.ambient_color = color(scene, "ambient_color", [0.75, 0.82, 1.0]);
            output.ambient_brightness = number(scene, "ambient_brightness", 120.0);
            for model in inputs(doc, &scene.id, "model") {
                if model.type_id != "asset.boombox" && model.type_id != "asset.glb" {
                    continue;
                }
                let uploaded = model.type_id == "asset.glb";
                let path = model
                    .params
                    .get("asset_ref")
                    .and_then(Value::as_str)
                    .filter(|id| !id.is_empty())
                    .map(|id| format!("uploads://{id}.glb"));
                if uploaded && path.is_none() {
                    continue;
                }
                output.scene_items.push(SceneItemDesc {
                    id: model.id.clone(),
                    kind: SceneKind::Model,
                    geometry: GeometryDesc::default(),
                    twist: None,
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
                let Some((source, twist)) = resolve_geometry(doc, node) else {
                    continue;
                };
                let Some(kind) = scene_kind(&source.type_id) else {
                    continue;
                };
                output.scene_items.push(SceneItemDesc {
                    id: node.id.clone(),
                    kind,
                    geometry: geometry_for(source),
                    twist,
                    asset_path: None,
                    transform: spatial(source, Spatial::default()),
                    visible: flag(source, "visible", true),
                    material: material_for(doc, source),
                    spin_speed: 0.0,
                });
            }
            for light in inputs(doc, &scene.id, "light") {
                if light.type_id != "lighting.directional" {
                    continue;
                }
                output.scene_lights.push(LightDesc {
                    id: light.id.clone(),
                    transform: spatial(
                        light,
                        Spatial {
                            position: [4.0, 7.0, 3.0],
                            rotation: [-54.0, 53.0, 0.0],
                            ..Spatial::default()
                        },
                    ),
                    intensity: number(light, "intensity", 8000.0),
                    color: color(light, "color", [1.0; 3]),
                    enabled: flag(light, "enabled", true),
                });
            }
            if let Some(model) = input(doc, &scene.id, "model") {
                output.model_visible = true;
                params.insert("spin_speed".into(), number(model, "spin_speed", 0.35));
                output.model_transform = spatial(model, output.model_transform);
            }
            if let Some(cube) = input(doc, &scene.id, "geometry") {
                if cube.type_id == "geometry.cube" {
                    output.cube_visible = true;
                    output.cube_transform = spatial(cube, output.cube_transform);
                }
            }
            if let Some(light) = input(doc, &scene.id, "light") {
                params.insert("light_intensity".into(), number(light, "intensity", 8000.0));
                output.light_transform = spatial(light, output.light_transform);
            }
            if let Some(field) = input(doc, &scene.id, "field") {
                output.field_visible = true;
                params.insert("field_speed".into(), number(field, "speed", 0.6));
                params.insert("field_scale".into(), number(field, "scale", 4.0));
                output.field_transform = spatial(field, output.field_transform);
            }
            if let Some(cloner) = input(doc, &scene.id, "clones") {
                if input(doc, &cloner.id, "source").is_some() {
                    output.clone_count = number(cloner, "count", 2000.0) as u32;
                    output.clone_mode = option(cloner, "mode", "custom").into();
                    output.clone_animate = option(cloner, "animate", "on") == "on";
                    output.clone_distribution = match cloner.type_id.as_str() {
                        "clone.grid" => "grid",
                        "clone.radial" => "radial",
                        _ => "fibonacci",
                    }
                    .into();
                    output.clone_radius = number(cloner, "radius", 3.4);
                    output.clone_spacing = number(cloner, "spacing", 0.7);
                    output.clone_random = input(doc, &cloner.id, "effector").and_then(|node| {
                        (node.type_id == "effector.random").then(|| RandomEffectorDesc {
                            seed: number(node, "seed", 1.0) as u32,
                            jitter: number(node, "jitter", 0.4),
                            scale_variation: number(node, "scale_variation", 0.2),
                        })
                    });
                    output.cloner_transform = spatial(cloner, output.cloner_transform);
                    if let Some(node) = input(doc, &cloner.id, "source") {
                        if let Some((source, twist)) = resolve_geometry(doc, node) {
                            if let Some(kind) = scene_kind(&source.type_id) {
                                output.cube_transform = spatial(source, output.cube_transform);
                                output.clone_source_kind = kind;
                                output.clone_source_geometry = geometry_for(source);
                                output.clone_source_twist = twist;
                                if input(doc, &source.id, "material")
                                    .is_some_and(|material| material.type_id == "material.pbr")
                                {
                                    output.clone_material = Some(material_for(doc, source));
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    if let Some(camera) = input(doc, &renderer.id, "camera") {
        output.camera_settings = Some(OrbitSettings {
            target: [
                number(camera, "target_x", 0.0),
                number(camera, "target_y", 1.0),
                number(camera, "target_z", 0.0),
            ],
            distance: number(camera, "distance", 12.0),
            yaw: number(camera, "yaw", 34.377),
            pitch: number(camera, "pitch", 16.043),
        });
        for (port, param, default) in [
            ("bloom", "bloom", 0.18),
            ("aberration", "aberration", 0.006),
            ("vignette", "vignette", 0.35),
        ] {
            if let Some(effect) = input(doc, &renderer.id, port) {
                params.insert(param.into(), number(effect, "amount", default));
                if let Some(lfo) = input(doc, &effect.id, "amount") {
                    if lfo.type_id != "animation.lfo" {
                        return Err(err("effect amount requires a working LFO source"));
                    }
                    let signal = Lfo {
                        frequency: number(lfo, "frequency", 0.25),
                        minimum: number(lfo, "minimum", 0.0),
                        maximum: number(lfo, "maximum", 0.6),
                    };
                    match port {
                        "bloom" => output.bloom_lfo = Some(signal),
                        "aberration" => output.aberration_lfo = Some(signal),
                        "vignette" => output.vignette_lfo = Some(signal),
                        _ => {}
                    }
                }
            }
        }
    }
    // Resolve material tracks to all active users of the material.
    for track in &doc.tracks {
        if !validated.active.contains(&track.node) {
            continue;
        }
        let targets: Vec<String> = if doc
            .nodes
            .iter()
            .any(|node| node.id == track.node && node.type_id == "material.pbr")
        {
            doc.edges
                .iter()
                .filter(|edge| {
                    edge.from.node == track.node
                        && edge.from.port == "material"
                        && edge.to.port == "material"
                })
                .filter(|edge| {
                    output
                        .scene_items
                        .iter()
                        .any(|item| item.id == edge.to.node)
                })
                .map(|edge| edge.to.node.clone())
                .collect()
        } else if output.scene_items.iter().any(|item| item.id == track.node) {
            vec![track.node.clone()]
        } else {
            vec![]
        };
        for target in targets {
            output.animation_tracks.push(CompiledTrack {
                item_id: target,
                parameter: track.parameter.clone(),
                interpolation: track.interpolation.clone(),
                keys: track.keys.clone(),
            });
        }
    }
    output.params = params;
    Ok(output)
}

impl Node {
    pub fn new(id: &str, type_id: &str, x: f32, y: f32) -> Self {
        let mut params = BTreeMap::new();
        if let Some(spec) = registry().into_iter().find(|s| s.type_id == type_id) {
            for parameter in spec.params {
                params.insert(parameter.name.to_owned(), parameter.default);
            }
        }
        Self {
            id: id.into(),
            label: None,
            type_id: type_id.into(),
            version: 1,
            params,
            ui: Position { x, y },
        }
    }
}

impl Document {
    pub fn demo() -> Self {
        let mut nodes = vec![
            // Five dependency columns, 230 units apart, stacked tightly so
            // the whole graph fits the editor pane at a readable zoom.
            Node::new("model", "asset.boombox", 0.0, 0.0),
            Node::new("cube", "geometry.cube", 0.0, 96.0),
            Node::new("material", "material.pbr", 0.0, 192.0),
            Node::new("field", "field.compute2d", 0.0, 288.0),
            Node::new("clones", "clone.fibonacci", 230.0, 96.0),
            Node::new("light", "lighting.directional", 230.0, 240.0),
            Node::new("scene", "scene.compose", 460.0, 40.0),
            Node::new("camera", "camera.orbit", 460.0, 240.0),
            Node::new("bloom", "fx.bloom", 690.0, 120.0),
            Node::new("chromatic", "fx.aberration", 690.0, 216.0),
            Node::new("vignette", "fx.vignette", 690.0, 312.0),
            Node::new("output", "render.output", 920.0, 40.0),
        ];
        // The default demo explicitly requests its decorative grid.
        // A fresh/empty scene starts without demo-owned geometry.
        nodes
            .iter_mut()
            .find(|n| n.id == "scene")
            .unwrap()
            .params
            .insert("show_grid".into(), json!(true));
        let connections = [
            ("model", "object", "scene", "model"),
            ("cube", "geometry", "scene", "geometry"),
            ("cube", "geometry", "clones", "source"),
            ("material", "material", "cube", "material"),
            ("clones", "instances", "scene", "clones"),
            ("light", "light", "scene", "light"),
            ("field", "texture", "scene", "field"),
            ("scene", "scene", "output", "scene"),
            ("camera", "camera", "output", "camera"),
            ("bloom", "effect", "output", "bloom"),
            ("chromatic", "effect", "output", "aberration"),
            ("vignette", "effect", "output", "vignette"),
        ];
        let edges = connections
            .into_iter()
            .map(|(a, b, c, d)| Edge {
                from: PortRef {
                    node: a.into(),
                    port: b.into(),
                },
                to: PortRef {
                    node: c.into(),
                    port: d.into(),
                },
            })
            .collect();
        Self {
            format_version: FORMAT_VERSION,
            name: "Grafix — First Composition".into(),
            nodes,
            edges,
            tracks: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn demo_compiles_to_live_renderer_controls() {
        let doc = Document::demo();
        let p = compile(&doc).unwrap();
        assert!(p.model_visible && p.field_visible);
        assert_eq!(p.clone_count, 2000);
        assert_eq!(p.clone_mode, "custom");
        assert_eq!(p.params["bloom"], 0.18);
        assert_eq!(validate(&doc).unwrap().order.len(), doc.nodes.len());
        assert_eq!(
            serde_json::from_str::<Document>(&serde_json::to_string(&doc).unwrap()).unwrap(),
            doc
        );
    }
    #[test]
    fn removing_a_connection_deactivates_its_output() {
        let mut doc = Document::demo();
        doc.edges
            .retain(|e| !(e.from.node == "clones" && e.to.node == "scene"));
        assert_eq!(compile(&doc).unwrap().clone_mode, "off");
        doc.edges
            .retain(|e| !(e.from.node == "model" && e.to.node == "scene"));
        assert!(!compile(&doc).unwrap().model_visible);
    }
    #[test]
    fn invalid_ports_and_duplicates_are_rejected() {
        let mut doc = Document::demo();
        doc.edges.push(Edge {
            from: PortRef {
                node: "cube".into(),
                port: "geometry".into(),
            },
            to: PortRef {
                node: "output".into(),
                port: "scene".into(),
            },
        });
        assert!(validate(&doc).unwrap_err().0.contains("incompatible ports"));
        doc.edges.pop();
        doc.edges.push(doc.edges[0].clone());
        assert!(validate(&doc).unwrap_err().0.contains("already connected"));
    }
    #[test]
    fn cycles_and_invalid_parameters_fail() {
        let mut doc = Document::demo();
        doc.nodes.push(Node::new("math", "math.add", 60.0, 800.0));
        doc.edges.push(Edge {
            from: PortRef {
                node: "math".into(),
                port: "value".into(),
            },
            to: PortRef {
                node: "math".into(),
                port: "a".into(),
            },
        });
        assert_eq!(validate(&doc).unwrap_err().0, "graph contains a cycle");
        doc.edges.pop();
        doc.nodes[0].params.insert("spin_speed".into(), json!(99.0));
        assert!(validate(&doc).unwrap_err().0.contains("out of range"));
    }
    #[test]
    fn fibonacci_settings_reach_bevy_only_for_connected_cloner() {
        let mut document = Document::demo();
        let original = document
            .nodes
            .iter_mut()
            .find(|n| n.id == "clones")
            .unwrap();
        original.params.insert("count".into(), json!(7654));
        original.params.insert("mode".into(), json!("builtin"));
        let compiled = compile(&document).unwrap();
        assert_eq!(compiled.clone_count, 7654);
        assert_eq!(compiled.clone_mode, "builtin");

        let mut extra = Node::new("second-cloner", "clone.fibonacci", 100.0, 900.0);
        extra.params.insert("count".into(), json!(300));
        document.nodes.push(extra);
        // A detached node is editable but does not alter the rendered output.
        assert_eq!(compile(&document).unwrap().clone_count, 7654);

        document
            .edges
            .retain(|e| !(e.to.node == "scene" && e.to.port == "clones"));
        document.edges.push(Edge {
            from: PortRef {
                node: "cube".into(),
                port: "geometry".into(),
            },
            to: PortRef {
                node: "second-cloner".into(),
                port: "source".into(),
            },
        });
        document.edges.push(Edge {
            from: PortRef {
                node: "second-cloner".into(),
                port: "instances".into(),
            },
            to: PortRef {
                node: "scene".into(),
                port: "clones".into(),
            },
        });
        assert_eq!(compile(&document).unwrap().clone_count, 300);
        assert_eq!(compile(&document).unwrap().clone_mode, "custom");
    }

    #[test]
    fn spatial_settings_compile_to_renderer_and_stay_backward_compatible() {
        let mut doc = Document::demo();
        let model = doc.nodes.iter_mut().find(|n| n.id == "model").unwrap();
        model.params.insert("position_x".into(), json!(4.25));
        model.params.insert("rotation_y".into(), json!(90.0));
        model.params.insert("scale_x".into(), json!(32.0));
        let cube = doc.nodes.iter_mut().find(|n| n.id == "cube").unwrap();
        cube.params.insert("position_y".into(), json!(2.0));
        cube.params.insert("scale_z".into(), json!(2.5));
        let cloner = doc.nodes.iter_mut().find(|n| n.id == "clones").unwrap();
        cloner.params.insert("rotation_z".into(), json!(22.0));
        let result = compile(&doc).unwrap();
        assert_eq!(result.model_transform.position[0], 4.25);
        assert_eq!(result.model_transform.rotation[1], 90.0);
        assert_eq!(result.model_transform.scale[0], 32.0);
        assert_eq!(result.cube_transform.position[1], 2.0);
        assert_eq!(result.cube_transform.scale[2], 2.5);
        assert_eq!(result.cloner_transform.rotation[2], 22.0);
        assert!(result.cube_visible);
        // Older saved graphs omit these keys: default physical transforms must survive.
        doc.nodes.iter_mut().for_each(|n| {
            n.params.retain(|k, _| {
                !k.starts_with("position_")
                    && !k.starts_with("rotation_")
                    && !k.starts_with("scale_")
            })
        });
        let prior = compile(&doc).unwrap();
        assert_eq!(prior.model_transform.scale, [100.0; 3]);
        assert_eq!(prior.cube_transform.scale, [1.0; 3]);
    }

    #[test]
    fn spatial_ranges_are_validated_and_unconnected_objects_are_inactive() {
        let mut doc = Document::demo();
        doc.nodes
            .iter_mut()
            .find(|n| n.id == "model")
            .unwrap()
            .params
            .insert("scale_z".into(), json!(0.0));
        assert!(validate(&doc).unwrap_err().0.contains("out of range"));
        doc.nodes
            .iter_mut()
            .find(|n| n.id == "model")
            .unwrap()
            .params
            .insert("scale_z".into(), json!(1.0));
        doc.edges.retain(|e| {
            !(e.from.node == "cube" && e.to.node == "scene" && e.to.port == "geometry")
        });
        assert!(!compile(&doc).unwrap().cube_visible);
        assert_eq!(compile(&doc).unwrap().clone_count, 2000);
    }

    #[test]
    fn two_cubes_with_independent_materials_and_transforms_compile() {
        let mut doc = Document::demo();
        let mut second = Node::new("cube-two", "geometry.cube", 140.0, 750.0);
        second.params.insert("position_x".into(), json!(3.25));
        doc.nodes.push(second);
        let mut red = Node::new("mat-red", "material.pbr", 50.0, 950.0);
        red.params
            .insert("base_color".into(), json!([1.0, 0.1, 0.2]));
        doc.nodes.push(red);
        doc.edges.push(Edge {
            from: PortRef {
                node: "mat-red".into(),
                port: "material".into(),
            },
            to: PortRef {
                node: "cube-two".into(),
                port: "material".into(),
            },
        });
        doc.edges.push(Edge {
            from: PortRef {
                node: "cube-two".into(),
                port: "geometry".into(),
            },
            to: PortRef {
                node: "scene".into(),
                port: "geometry".into(),
            },
        });
        let result = compile(&doc).unwrap();
        let cubes: Vec<_> = result
            .scene_items
            .iter()
            .filter(|i| i.kind == SceneKind::Cube)
            .collect();
        assert_eq!(cubes.len(), 2);
        assert_eq!(cubes[0].id, "cube");
        assert_eq!(cubes[1].id, "cube-two");
        assert_eq!(cubes[1].transform.position[0], 3.25);
        assert_eq!(cubes[1].material.base_color, [1.0, 0.1, 0.2]);
        assert_eq!(
            cubes[0].material.base_color,
            MaterialDesc::default().base_color
        );
        assert!(validate(&doc).is_ok());
        // Replacing the material must not change the other item's style.
        let first = result.scene_items[0].clone();
        assert_eq!(compile(&doc).unwrap().scene_items[0], first);
    }

    #[test]
    fn typed_parameter_bounds_and_multiport_duplicate_rules() {
        let mut doc = Document::demo();
        doc.nodes
            .iter_mut()
            .find(|n| n.id == "material")
            .unwrap()
            .params
            .insert("base_color".into(), json!([1.0, 0.4]));
        assert!(validate(&doc).unwrap_err().0.contains("RGB channels"));
        doc.nodes
            .iter_mut()
            .find(|n| n.id == "material")
            .unwrap()
            .params
            .insert("base_color".into(), json!([1.0, 0.4, 0.2]));
        doc.nodes
            .iter_mut()
            .find(|n| n.id == "cube")
            .unwrap()
            .params
            .insert("visible".into(), json!(0));
        assert!(validate(&doc).unwrap_err().0.contains("boolean"));
        doc.nodes
            .iter_mut()
            .find(|n| n.id == "cube")
            .unwrap()
            .params
            .insert("visible".into(), json!(false));
        assert!(
            !compile(&doc)
                .unwrap()
                .scene_items
                .iter()
                .find(|i| i.id == "cube")
                .unwrap()
                .visible
        );
        doc.edges.push(
            doc.edges
                .iter()
                .find(|e| e.from.node == "cube" && e.to.node == "scene" && e.to.port == "geometry")
                .unwrap()
                .clone(),
        );
        assert!(validate(&doc).unwrap_err().0.contains("duplicate"));
    }

    #[test]
    fn two_object_preset_compiles_into_stable_scene_ids() {
        let fixture = include_str!("../../../assets/presets/two-material-cubes.grafix.json");
        let doc: Document = serde_json::from_str(fixture).unwrap();
        let result = compile(&doc).unwrap();
        assert_eq!(result.scene_items.len(), 2);
        assert_eq!(result.scene_lights.len(), 2);
        assert_eq!(result.scene_items[0].id, "cube-red");
        assert_eq!(result.scene_items[1].id, "cube-blue");
        assert_eq!(result.scene_items[0].transform.position[0], -2.0);
        assert_eq!(result.scene_items[1].transform.position[0], 2.0);
        assert_ne!(
            result.scene_items[0].material,
            result.scene_items[1].material
        );
        assert!(result.scene_items.iter().all(|item| item.visible));
        assert_eq!(result.clone_mode, "off");
    }

    #[test]
    fn connected_cloner_inherits_source_material() {
        let mut doc = Document::demo();
        let mat = doc.nodes.iter_mut().find(|n| n.id == "material").unwrap();
        mat.params
            .insert("base_color".into(), json!([0.92, 0.12, 0.08]));
        mat.params.insert("metallic".into(), json!(0.8));
        let compiled = compile(&doc).unwrap();
        let linked = compiled.clone_material.expect("source PBR material");
        assert_eq!(linked.base_color, [0.92, 0.12, 0.08]);
        assert_eq!(linked.metallic, 0.8);
        assert_eq!(
            compiled
                .scene_items
                .iter()
                .find(|item| item.id == "cube")
                .unwrap()
                .material,
            linked
        );
        doc.edges
            .retain(|e| !(e.to.node == "cube" && e.to.port == "material"));
        assert!(compile(&doc).unwrap().clone_material.is_none());
        doc.nodes
            .push(Node::new("detached", "material.pbr", 30.0, 850.0));
        assert!(compile(&doc).unwrap().clone_material.is_none());
    }

    #[test]
    fn execution_status_explains_fast_material_approximation_and_unconnected_nodes() {
        let mut doc = Document::demo();
        let statuses = execution_status(&doc).unwrap();
        let material = statuses.iter().find(|s| s.id == "material").unwrap();
        assert_eq!(material.state, "partial");
        let model = statuses.iter().find(|s| s.id == "model").unwrap();
        assert_eq!(model.state, "active");
        let mut extra = Node::new("scratch", "geometry.cube", 10.0, 100.0);
        extra.params.insert("position_x".into(), json!(4.0));
        doc.nodes.push(extra);
        assert_eq!(
            execution_status(&doc).unwrap().last().unwrap().state,
            "inactive"
        );
        let cloner = doc.nodes.iter_mut().find(|n| n.id == "clones").unwrap();
        cloner.params.insert("mode".into(), json!("builtin"));
        assert_eq!(
            execution_status(&doc)
                .unwrap()
                .iter()
                .find(|s| s.id == "material")
                .unwrap()
                .state,
            "active"
        );
    }

    #[test]
    fn human_readable_labels_roundtrip_without_breaking_legacy_graphs() {
        let mut doc = Document::demo();
        doc.nodes[0].label = Some("Hero boombox".into());
        let saved = serde_json::to_string(&doc).unwrap();
        let restored: Document = serde_json::from_str(&saved).unwrap();
        assert_eq!(restored.nodes[0].label.as_deref(), Some("Hero boombox"));
        assert!(validate(&restored).is_ok());
        let mut invalid = restored;
        invalid.nodes[0].label = Some(" ".into());
        assert!(validate(&invalid).unwrap_err().0.contains("invalid label"));
    }

    #[test]
    fn grid_and_radial_cloners_compile_only_when_connected() {
        for (id, kind, expected) in [
            ("grid", "clone.grid", "grid"),
            ("radial", "clone.radial", "radial"),
        ] {
            let mut doc = Document::demo();
            doc.nodes.push(Node::new(id, kind, 80.0, 800.0));
            doc.edges
                .retain(|edge| !(edge.to.node == "scene" && edge.to.port == "clones"));
            doc.edges.push(Edge {
                from: PortRef {
                    node: "cube".into(),
                    port: "geometry".into(),
                },
                to: PortRef {
                    node: id.into(),
                    port: "source".into(),
                },
            });
            doc.edges.push(Edge {
                from: PortRef {
                    node: id.into(),
                    port: "instances".into(),
                },
                to: PortRef {
                    node: "scene".into(),
                    port: "clones".into(),
                },
            });
            let result = compile(&doc).unwrap();
            assert_eq!(result.clone_distribution, expected);
            assert_eq!(
                result.clone_count,
                if expected == "grid" { 125 } else { 80 }
            );
            assert!(
                execution_status(&doc)
                    .unwrap()
                    .iter()
                    .any(|status| status.id == id && status.state == "active")
            );
            doc.edges
                .retain(|edge| !(edge.to.node == "scene" && edge.to.port == "clones"));
            assert_eq!(compile(&doc).unwrap().clone_mode, "off");
        }
    }

    #[test]
    fn all_four_new_primitives_compile_with_independent_geometry_and_pbr() {
        let mut doc = Document::demo();
        for (name, kind) in [
            ("sphere", "geometry.sphere"),
            ("cylinder", "geometry.cylinder"),
            ("plane", "geometry.plane"),
            ("torus", "geometry.torus"),
        ] {
            doc.nodes.push(Node::new(name, kind, 10.0, 850.0));
            doc.edges.push(Edge {
                from: PortRef {
                    node: name.into(),
                    port: "geometry".into(),
                },
                to: PortRef {
                    node: "scene".into(),
                    port: "geometry".into(),
                },
            });
            doc.edges.push(Edge {
                from: PortRef {
                    node: "material".into(),
                    port: "material".into(),
                },
                to: PortRef {
                    node: name.into(),
                    port: "material".into(),
                },
            });
        }
        let result = compile(&doc).unwrap();
        assert_eq!(result.scene_items.len(), 6);
        assert_eq!(
            result
                .scene_items
                .iter()
                .map(|o| o.kind)
                .collect::<Vec<_>>(),
            vec![
                SceneKind::Model,
                SceneKind::Cube,
                SceneKind::Sphere,
                SceneKind::Cylinder,
                SceneKind::Plane,
                SceneKind::Torus
            ]
        );
        assert_eq!(
            result
                .scene_items
                .iter()
                .find(|o| o.id == "plane")
                .unwrap()
                .geometry
                .width,
            2.0
        );
        let torus = doc.nodes.iter_mut().find(|n| n.id == "torus").unwrap();
        torus.params.insert("inner_radius".into(), json!(1.0));
        assert!(validate(&doc).unwrap_err().0.contains("must exceed"));
    }

    #[test]
    fn blank_scene_has_no_demo_geometry_and_owns_ambient_controls() {
        let mut doc = Document::demo();
        doc.edges.retain(|e| {
            !(e.to.node == "scene"
                && ["model", "geometry", "clones", "light", "field"].contains(&e.to.port.as_str()))
        });
        let scene = doc.nodes.iter_mut().find(|n| n.id == "scene").unwrap();
        scene.params.insert("show_grid".into(), json!(false));
        scene
            .params
            .insert("ambient_brightness".into(), json!(25.0));
        scene
            .params
            .insert("ambient_color".into(), json!([0.3, 0.4, 0.5]));
        let rendered = compile(&doc).unwrap();
        assert!(rendered.scene_items.is_empty() && rendered.scene_lights.is_empty());
        assert!(!rendered.show_grid);
        assert_eq!(rendered.ambient_brightness, 25.0);
        assert_eq!(rendered.ambient_color, [0.3, 0.4, 0.5]);
    }

    #[test]
    fn one_lfo_evaluates_all_three_connected_post_effects() {
        let mut doc = Document::demo();
        doc.nodes
            .push(Node::new("lfo", "animation.lfo", 100.0, 800.0));
        for effect in ["bloom", "chromatic", "vignette"] {
            doc.edges.push(Edge {
                from: PortRef {
                    node: "lfo".into(),
                    port: "value".into(),
                },
                to: PortRef {
                    node: effect.into(),
                    port: "amount".into(),
                },
            });
        }
        let result = compile(&doc).unwrap();
        assert!(result.bloom_lfo.is_some());
        assert!(result.aberration_lfo.is_some());
        assert!(result.vignette_lfo.is_some());
        assert_eq!(result.bloom_lfo.unwrap().frequency, 0.25);
        doc.edges
            .retain(|e| e.to.node != "chromatic" || e.to.port != "amount");
        assert!(compile(&doc).unwrap().aberration_lfo.is_none());
    }

    #[test]
    fn mesh_resolution_and_instance_counts_require_integers() {
        let mut doc = Document::demo();
        doc.nodes
            .iter_mut()
            .find(|n| n.id == "clones")
            .unwrap()
            .params
            .insert("count".into(), json!(12.5));
        assert!(validate(&doc).unwrap_err().0.contains("out of range"));
        doc.nodes
            .iter_mut()
            .find(|n| n.id == "clones")
            .unwrap()
            .params
            .insert("count".into(), json!(12.0));
        doc.nodes
            .push(Node::new("s", "geometry.sphere", 30.0, 120.0));
        doc.nodes
            .iter_mut()
            .find(|n| n.id == "s")
            .unwrap()
            .params
            .insert("segments".into(), json!(12.25));
        assert!(validate(&doc).unwrap_err().0.contains("out of range"));
    }

    #[test]
    fn timeline_roundtrips_and_samples_tracks_without_mutating_base_values() {
        let mut doc = Document::demo();
        doc.tracks.push(AnimationTrack {
            node: "cube".into(),
            parameter: "position_y".into(),
            interpolation: "linear".into(),
            keys: vec![
                AnimationKey {
                    time: 0.0,
                    value: 0.0,
                },
                AnimationKey {
                    time: 2.0,
                    value: 4.0,
                },
            ],
        });
        doc.tracks.push(AnimationTrack {
            node: "material".into(),
            parameter: "roughness".into(),
            interpolation: "step".into(),
            keys: vec![
                AnimationKey {
                    time: 0.0,
                    value: 0.2,
                },
                AnimationKey {
                    time: 2.0,
                    value: 0.9,
                },
            ],
        });
        let out = compile(&doc).unwrap();
        assert_eq!(out.animation_tracks.len(), 2);
        assert_eq!(sample_track(&out.animation_tracks[0], 1.0), Some(2.0));
        assert_eq!(sample_track(&out.animation_tracks[1], 1.0), Some(0.2));
        assert_eq!(sample_track(&out.animation_tracks[1], 3.0), Some(0.9));
        let restored: Document =
            serde_json::from_str(&serde_json::to_string(&doc).unwrap()).unwrap();
        assert_eq!(restored, doc);
        assert_eq!(
            compile(&restored).unwrap().scene_items[0]
                .transform
                .position[1],
            1.0
        );
        doc.tracks[0].keys[1].time = 0.0;
        assert!(validate(&doc).unwrap_err().0.contains("animation key"));
    }

    #[test]
    fn twist_deformer_preserves_upstream_mesh_properties_and_material() {
        let mut doc = Document::demo();
        let mut twist = Node::new("twist", "deform.twist", 200.0, 750.0);
        twist.params.insert("angle".into(), json!(180.0));
        twist.params.insert("axis".into(), json!("z"));
        doc.nodes.push(twist);
        doc.edges.push(Edge {
            from: PortRef {
                node: "cube".into(),
                port: "geometry".into(),
            },
            to: PortRef {
                node: "twist".into(),
                port: "source".into(),
            },
        });
        doc.edges.retain(|edge| {
            !(edge.to.node == "scene" && edge.to.port == "geometry" && edge.from.node == "cube")
        });
        doc.edges.push(Edge {
            from: PortRef {
                node: "twist".into(),
                port: "geometry".into(),
            },
            to: PortRef {
                node: "scene".into(),
                port: "geometry".into(),
            },
        });
        let output = compile(&doc).unwrap();
        let item = output
            .scene_items
            .iter()
            .find(|item| item.id == "twist")
            .unwrap();
        assert_eq!(item.kind, SceneKind::Cube);
        assert_eq!(item.twist.unwrap().axis, 2);
        assert_eq!(item.twist.unwrap().angle, 180.0);
        assert_eq!(
            item.material,
            material_for(
                &doc,
                doc.nodes.iter().find(|node| node.id == "cube").unwrap()
            )
        );
        doc.edges
            .retain(|edge| !(edge.to.node == "twist" && edge.to.port == "source"));
        assert!(
            !compile(&doc)
                .unwrap()
                .scene_items
                .iter()
                .any(|item| item.id == "twist")
        );
        assert_eq!(
            execution_status(&doc)
                .unwrap()
                .iter()
                .find(|state| state.id == "twist")
                .unwrap()
                .state,
            "incomplete"
        );
    }

    #[test]
    fn random_effector_only_compiles_when_linked_to_active_cloner() {
        let mut doc = Document::demo();
        let mut random = Node::new("random", "effector.random", 140.0, 920.0);
        random.params.insert("seed".into(), json!(42.0));
        random.params.insert("jitter".into(), json!(2.0));
        doc.nodes.push(random);
        assert!(compile(&doc).unwrap().clone_random.is_none());
        doc.edges.push(Edge {
            from: PortRef {
                node: "random".into(),
                port: "effector".into(),
            },
            to: PortRef {
                node: "clones".into(),
                port: "effector".into(),
            },
        });
        let result = compile(&doc).unwrap();
        assert_eq!(result.clone_random.unwrap().seed, 42);
        assert_eq!(result.clone_random.unwrap().jitter, 2.0);
        doc.edges.pop();
        assert!(compile(&doc).unwrap().clone_random.is_none());
        doc.nodes
            .iter_mut()
            .find(|n| n.id == "random")
            .unwrap()
            .params
            .insert("seed".into(), json!(3.5));
        assert!(validate(&doc).unwrap_err().0.contains("range"));
    }

    #[test]
    fn imported_glb_compiles_to_real_resource_path_and_invalid_ids_reject() {
        let mut doc = Document::demo();
        let mut uploaded = Node::new("imported", "asset.glb", 200.0, 850.0);
        let hash = "a".repeat(64);
        uploaded.params.insert("asset_ref".into(), json!(hash));
        doc.nodes.push(uploaded);
        doc.edges.push(Edge {
            from: PortRef {
                node: "imported".into(),
                port: "object".into(),
            },
            to: PortRef {
                node: "scene".into(),
                port: "model".into(),
            },
        });
        let compiled = compile(&doc).unwrap();
        assert_eq!(
            compiled
                .scene_items
                .iter()
                .find(|item| item.id == "imported")
                .unwrap()
                .asset_path
                .as_deref(),
            Some(format!("uploads://{}.glb", hash).as_str())
        );
        let exported: Document =
            serde_json::from_str(&serde_json::to_string(&doc).unwrap()).unwrap();
        assert_eq!(
            compile(&exported).unwrap().scene_items.len(),
            compiled.scene_items.len()
        );
        doc.nodes
            .iter_mut()
            .find(|n| n.id == "imported")
            .unwrap()
            .params
            .insert("asset_ref".into(), json!("../unsafe.glb"));
        assert!(validate(&doc).unwrap_err().0.contains("asset ID"));
    }

    #[test]
    fn saved_projects_open_through_versioned_loading() {
        let doc = Document::demo();
        let saved = serde_json::to_string(&doc).unwrap();
        assert_eq!(Document::from_json(&saved).unwrap(), doc);

        let mut newer: Value = serde_json::from_str(&saved).unwrap();
        newer["format_version"] = json!(FORMAT_VERSION + 1);
        let message = Document::from_json(&newer.to_string()).unwrap_err().0;
        assert!(message.contains("newer grafix"), "{message}");

        let mut unversioned: Value = serde_json::from_str(&saved).unwrap();
        unversioned
            .as_object_mut()
            .unwrap()
            .remove("format_version");
        assert!(
            Document::from_json(&unversioned.to_string())
                .unwrap_err()
                .0
                .contains("format_version is missing")
        );
        assert!(
            Document::from_json("{")
                .unwrap_err()
                .0
                .contains("not a grafix")
        );

        // Opening never bypasses validation.
        let mut broken = doc.clone();
        broken.edges.push(broken.edges[0].clone());
        let broken = serde_json::to_string(&broken).unwrap();
        assert!(
            Document::from_json(&broken)
                .unwrap_err()
                .0
                .contains("duplicate")
        );
    }

    #[test]
    fn migrations_run_in_order_from_the_saved_version() {
        fn rename(value: &mut Value) -> Result<(), GraphError> {
            value["name"] = json!(format!("{}+a", value["name"].as_str().unwrap()));
            Ok(())
        }
        fn retitle(value: &mut Value) -> Result<(), GraphError> {
            value["name"] = json!(format!("{}+b", value["name"].as_str().unwrap()));
            Ok(())
        }
        let steps: &[Migration] = &[rename, retitle];
        let mut oldest = json!({ "format_version": 1, "name": "x" });
        upgrade(&mut oldest, steps, 3).unwrap();
        assert_eq!(oldest, json!({ "format_version": 3, "name": "x+a+b" }));
        let mut middle = json!({ "format_version": 2, "name": "x" });
        upgrade(&mut middle, steps, 3).unwrap();
        assert_eq!(middle, json!({ "format_version": 3, "name": "x+b" }));
        let mut current = json!({ "format_version": 3, "name": "x" });
        upgrade(&mut current, steps, 3).unwrap();
        assert_eq!(current["name"], "x");
    }

    #[test]
    fn downstream_lists_every_node_an_edit_reaches() {
        let doc = Document::demo();
        let from_material = downstream(&doc, "material");
        assert_eq!(
            from_material,
            ["material", "cube", "clones", "scene", "output"]
                .map(String::from)
                .into_iter()
                .collect()
        );
        assert_eq!(
            downstream(&doc, "output"),
            BTreeSet::from(["output".to_owned()])
        );
        assert!(downstream(&doc, "missing").is_empty());
        // Execution order always lists a node before everything it feeds.
        let order = validate(&doc).unwrap().order;
        let position = |id: &str| order.iter().position(|n| n == id).unwrap();
        for edge in &doc.edges {
            assert!(position(&edge.from.node) < position(&edge.to.node));
        }
    }

    #[test]
    fn modulation_only_activates_when_connected() {
        let mut doc = Document::demo();
        doc.nodes
            .push(Node::new("lfo", "animation.lfo", 640.0, 750.0));
        doc.edges.push(Edge {
            from: PortRef {
                node: "lfo".into(),
                port: "value".into(),
            },
            to: PortRef {
                node: "bloom".into(),
                port: "amount".into(),
            },
        });
        assert!(compile(&doc).unwrap().bloom_lfo.is_some());
        doc.edges.pop();
        assert!(compile(&doc).unwrap().bloom_lfo.is_none());
    }
}
