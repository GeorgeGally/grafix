//! Engine-independent procedural document, schema, type checking, live
//! signal evaluation and compilation. No Bevy, DOM, WebGPU or JavaScript
//! types belong in this crate.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

mod examples;
mod migrate;
mod node_examples;
mod project;
mod registry;
mod signals;
mod validate;

#[cfg(test)]
mod tests;

pub use examples::*;
pub use project::*;
pub use registry::*;
pub use signals::*;
pub use validate::*;

/// Format written by this build.
pub const FORMAT_VERSION: u32 = 3;
/// Oldest saved format this build can still upgrade and open.
pub const OLDEST_FORMAT_VERSION: u32 = 1;

/// Upgrades a raw saved document by exactly one format version.
type Migration = fn(&mut Value) -> Result<(), GraphError>;

/// `MIGRATIONS[i]` upgrades format `OLDEST_FORMAT_VERSION + i` to the next
/// one. Append a step whenever `FORMAT_VERSION` is bumped.
const MIGRATIONS: &[Migration] = &[migrate::v1_to_v2, migrate::v2_to_v3];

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
    /// Keyframed parameters. Any number parameter of any node can be keyed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tracks: Vec<AnimationTrack>,
    /// Loop length of the timeline. Missing in older projects.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeline: Option<Timeline>,
    /// Titled backdrops the editor draws behind groups of nodes. They only
    /// organise the graph; evaluation ignores them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub frames: Vec<NodeFrame>,
    /// The picture the project is made for. Missing means it fills whatever
    /// window shows it; set, the editor frames the viewport to its aspect.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output: Option<OutputFormat>,
}

/// Output picture size in pixels.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct OutputFormat {
    pub width: u32,
    pub height: u32,
}

/// Output sizes accepted: big enough to see, small enough for a GPU texture.
pub const OUTPUT_SIZE: std::ops::RangeInclusive<u32> = 16..=8192;

/// Colours a frame may take, muted so cards stay readable on top.
pub const FRAME_COLORS: &[&str] = &["grey", "blue", "teal", "green", "amber", "rose", "violet"];

/// A titled rectangle in graph space, drawn behind the nodes it covers.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct NodeFrame {
    pub id: String,
    pub label: String,
    /// One of `FRAME_COLORS`; empty means grey.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub color: String,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct Timeline {
    pub duration: f32,
}

/// Keys for one number parameter of one node.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct AnimationTrack {
    pub node: String,
    pub parameter: String,
    /// `linear` (default), `step` or `smooth` (ease in and out).
    #[serde(default)]
    pub interpolation: String,
    pub keys: Vec<AnimationKey>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct AnimationKey {
    pub time: f32,
    pub value: f32,
}

/// Value of a track at `seconds`: held before the first and after the last
/// key, interpolated between.
pub fn sample_track(track: &AnimationTrack, seconds: f32) -> Option<f32> {
    let first = *track.keys.first()?;
    if seconds <= first.time {
        return Some(first.value);
    }
    for pair in track.keys.windows(2) {
        let [a, b] = [pair[0], pair[1]];
        if seconds <= b.time {
            let t = ((seconds - a.time) / (b.time - a.time)).clamp(0.0, 1.0);
            let t = match track.interpolation.as_str() {
                "step" => return Some(a.value),
                "smooth" => t * t * (3.0 - 2.0 * t),
                _ => t,
            };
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
    /// Switched off: evaluation skips the node (see `without_bypassed`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub bypass: bool,
}

fn one() -> u32 {
    1
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Position {
    pub x: f32,
    pub y: f32,
    /// The card is folded to its title bar in the editor.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub collapsed: bool,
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

impl Edge {
    pub fn new(from: &str, from_port: &str, to: &str, to_port: &str) -> Self {
        Self {
            from: PortRef {
                node: from.into(),
                port: from_port.into(),
            },
            to: PortRef {
                node: to.into(),
                port: to_port.into(),
            },
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GraphError(pub String);

impl std::fmt::Display for GraphError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for GraphError {}

pub(crate) fn err(message: impl Into<String>) -> GraphError {
    GraphError(message.into())
}

/// Upgrade a raw saved document from its version to `newest`.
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

    /// The upgraded, validated document as JSON, for hosts that keep their
    /// own copy of the project.
    pub fn upgrade_json(source: &str) -> Result<String, GraphError> {
        let document = Self::from_json(source)?;
        serde_json::to_string(&document).map_err(|e| err(e.to_string()))
    }

    pub fn node(&self, id: &str) -> Option<&Node> {
        self.nodes.iter().find(|n| n.id == id)
    }
}

/// Every node whose result can change when `id` changes: `id` itself and
/// everything it feeds, directly or through other nodes. This is the set a
/// renderer must re-evaluate after an edit, and what the editor highlights.
pub fn downstream(doc: &Document, id: &str) -> BTreeSet<String> {
    let mut affected = BTreeSet::new();
    if doc.node(id).is_none() {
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

/// The document as evaluation sees it, with every bypassed node taken out.
/// Whatever feeds a bypassed node's first input of its output's type is
/// wired straight to everything that output fed, so a bypassed deformer
/// passes its geometry through and a bypassed cloner its incoming clones.
/// A node with no such input, or nothing connected to it, is as if absent.
pub fn without_bypassed(doc: &Document) -> Cow<'_, Document> {
    if !doc.nodes.iter().any(|node| node.bypass) {
        return Cow::Borrowed(doc);
    }
    let mut out = doc.clone();
    for node in doc.nodes.iter().filter(|node| node.bypass) {
        let node_spec = spec(&node.type_id);
        let through = |port: &str| {
            let data_type = node_spec?.output_port(port)?;
            let input = node_spec?
                .inputs
                .iter()
                .find(|input| input.data_type == data_type)?;
            out.edges
                .iter()
                .find(|edge| edge.to.node == node.id && edge.to.port == input.name)
                .map(|edge| edge.from.clone())
        };
        let edges: Vec<Edge> = out
            .edges
            .iter()
            .filter(|edge| edge.to.node != node.id)
            .filter_map(|edge| {
                if edge.from.node != node.id {
                    return Some(edge.clone());
                }
                through(&edge.from.port).map(|from| Edge {
                    from,
                    to: edge.to.clone(),
                })
            })
            .collect();
        out.edges.clear();
        for edge in edges {
            if !out.edges.contains(&edge) {
                out.edges.push(edge);
            }
        }
    }
    out.nodes.retain(|node| !node.bypass);
    out.tracks
        .retain(|track| out.nodes.iter().any(|node| node.id == track.node));
    Cow::Owned(out)
}

// Parameter accessors. Missing or mistyped values fall back to a default;
// validation has already rejected out-of-range values.
pub(crate) fn number(node: &Node, name: &str, default: f32) -> f32 {
    node.params
        .get(name)
        .and_then(Value::as_f64)
        .map_or(default, |n| n as f32)
}

pub(crate) fn flag(node: &Node, name: &str, default: bool) -> bool {
    node.params
        .get(name)
        .and_then(Value::as_bool)
        .unwrap_or(default)
}

pub(crate) fn color(node: &Node, name: &str, default: [f32; 3]) -> [f32; 3] {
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

pub(crate) fn option<'a>(node: &'a Node, name: &str, default: &'a str) -> &'a str {
    node.params
        .get(name)
        .and_then(Value::as_str)
        .unwrap_or(default)
}

/// First node feeding `node.port`.
pub(crate) fn input<'a>(doc: &'a Document, node: &str, port: &str) -> Option<&'a Node> {
    let source = doc
        .edges
        .iter()
        .find(|e| e.to.node == node && e.to.port == port)?;
    doc.node(&source.from.node)
}

/// Every node feeding `node.port`, in connection order.
pub(crate) fn inputs<'a>(doc: &'a Document, node: &str, port: &str) -> Vec<&'a Node> {
    doc.edges
        .iter()
        .filter(|e| e.to.node == node && e.to.port == port)
        .filter_map(|e| doc.node(&e.from.node))
        .collect()
}

/// States the editor can trust. "active" means graph execution reaches this
/// node; "partial" denotes a renderer-specific approximation,
/// "incomplete" denotes a missing required source, and "bypassed" a node
/// switched off.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct NodeExecutionStatus {
    pub id: String,
    pub state: &'static str,
    pub message: &'static str,
}

pub fn execution_status(source: &Document) -> Result<Vec<NodeExecutionStatus>, GraphError> {
    validate(source)?;
    let evaluated = without_bypassed(source);
    let doc = evaluated.as_ref();
    let valid = validate(doc)?;
    let mut approximate_materials = BTreeSet::new();
    for cloner in doc.nodes.iter().filter(|n| {
        n.type_id.starts_with("clone.")
            && valid.active.contains(&n.id)
            && option(n, "mode", "custom") == "custom"
    }) {
        if let Some(source) =
            input(doc, &cloner.id, "source").and_then(|n| project::resolve_base(doc, n))
            && let Some(material) = input(doc, &source.id, "material")
        {
            approximate_materials.insert(material.id.as_str());
        }
    }
    let empty_asset = |node: &Node| {
        node.params
            .get("asset_ref")
            .and_then(Value::as_str)
            .is_none_or(str::is_empty)
    };
    Ok(source
        .nodes
        .iter()
        .map(|node| {
            let needs_source =
                node.type_id.starts_with("deform.") || node.type_id.starts_with("clone.");
            let (state, message) = if node.bypass {
                ("bypassed", "Bypassed")
            } else if !valid.active.contains(&node.id) {
                ("inactive", "Not connected to output")
            } else if node.type_id == "asset.glb" && empty_asset(node) {
                ("incomplete", "Import a GLB file to assign this resource")
            } else if matches!(node.type_id.as_str(), "texture.image" | "texture.video")
                && empty_asset(node)
            {
                ("incomplete", "Import a file to assign this texture")
            } else if needs_source
                && input(doc, &node.id, "source").is_none()
                && input(doc, &node.id, "clones").is_none()
            {
                if node.type_id.starts_with("clone.") {
                    (
                        "incomplete",
                        "Connect geometry to the source input, or a cloner to clones",
                    )
                } else {
                    ("incomplete", "Connect geometry to the source input")
                }
            } else if approximate_materials.contains(node.id.as_str()) {
                (
                    "partial",
                    "A Fast cloner draws this with simplified lighting",
                )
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

impl Node {
    /// A node of `type_id` with every parameter at its default.
    pub fn new(id: &str, type_id: &str, x: f32, y: f32) -> Self {
        let mut params = BTreeMap::new();
        if let Some(spec) = spec(type_id) {
            for parameter in &spec.params {
                params.insert(parameter.name.to_owned(), parameter.default.clone());
            }
        }
        Self {
            id: id.into(),
            label: None,
            type_id: type_id.into(),
            version: 1,
            params,
            ui: Position {
                x,
                y,
                collapsed: false,
            },
            bypass: false,
        }
    }

    pub fn with(mut self, name: &str, value: Value) -> Self {
        self.params.insert(name.into(), value);
        self
    }
}

impl Document {
    pub fn demo() -> Self {
        let nodes = vec![
            // Dependency columns 230 units apart, stacked tightly so the
            // whole graph fits the editor pane at a readable zoom.
            Node::new("model", "asset.boombox", 0.0, 0.0),
            Node::new("cube", "geometry.shape", 0.0, 96.0),
            Node::new("material", "material.pbr", 0.0, 192.0),
            Node::new("field", "field.compute2d", 0.0, 372.0),
            Node::new("clones", "clone.cloner", 230.0, 96.0)
                .with("count", json!(2000))
                .with("animate", json!("on"))
                .with("auto_size", json!(true)),
            // A warm key against cool, low ambient light reads as a lit
            // stage rather than a flat grey test scene.
            Node::new("light", "lighting.directional", 230.0, 288.0)
                .with("color", json!([1.0, 0.88, 0.74]))
                .with("intensity", json!(9000.0)),
            // The default demo explicitly requests its decorative grid.
            Node::new("scene", "scene.compose", 460.0, 40.0)
                .with("show_grid", json!(true))
                .with("ambient_color", json!([0.55, 0.66, 1.0]))
                .with("ambient_brightness", json!(60.0))
                .with("background", json!([0.006, 0.007, 0.011])),
            Node::new("camera", "camera.orbit", 460.0, 300.0),
            Node::new("bloom", "fx.bloom", 690.0, 120.0),
            Node::new("chromatic", "fx.aberration", 690.0, 216.0),
            Node::new("vignette", "fx.vignette", 690.0, 312.0),
            Node::new("output", "render.output", 920.0, 40.0),
        ];
        let edges = [
            ("model", "object", "scene", "model"),
            ("cube", "geometry", "scene", "geometry"),
            ("cube", "geometry", "clones", "source"),
            ("material", "material", "cube", "material"),
            ("clones", "instances", "scene", "clones"),
            ("light", "light", "scene", "light"),
            ("field", "texture", "scene", "field"),
            ("scene", "scene", "output", "scene"),
            ("camera", "camera", "output", "camera"),
            ("bloom", "effect", "output", "effects"),
            ("chromatic", "effect", "output", "effects"),
            ("vignette", "effect", "output", "effects"),
        ]
        .into_iter()
        .map(|(a, b, c, d)| Edge::new(a, b, c, d))
        .collect();
        Self {
            format_version: FORMAT_VERSION,
            name: "First Composition".into(),
            nodes,
            edges,
            tracks: Vec::new(),
            timeline: None,
            output: None,
            // Titled backdrops group what the scene is made of and the look
            // laid over it, so the first graph reads at a glance.
            frames: vec![
                NodeFrame {
                    id: "sources".into(),
                    label: "Sources".into(),
                    color: "amber".into(),
                    x: -24.0,
                    y: -56.0,
                    width: 244.0,
                    height: 524.0,
                },
                NodeFrame {
                    id: "look".into(),
                    label: "Post FX".into(),
                    color: "violet".into(),
                    x: 666.0,
                    y: 64.0,
                    width: 244.0,
                    height: 368.0,
                },
            ],
        }
    }
}
