//! The node registry: every node type, its typed sockets and parameters.
//! The editor palette and inspector are generated from this list, and a node
//! is only listed when the renderer actually evaluates it.

use serde::Serialize;
use serde_json::{Value, json};
use std::sync::OnceLock;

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
    Particles,
    Environment,
}

#[derive(Clone, Debug, Serialize)]
pub struct PortSpec {
    pub name: &'static str,
    pub data_type: DataType,
    /// Accepts any number of connections (a Scene's objects, a cloner's
    /// effectors, the Output's effect stack).
    #[serde(skip_serializing_if = "is_false")]
    pub multiple: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct ParamSpec {
    pub name: &'static str,
    /// `number`, `enum`, `bool`, `color`, `asset_ref` or `text`.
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
    /// Whole numbers only (counts, seeds, segments).
    #[serde(skip_serializing_if = "is_false")]
    pub integer: bool,
    /// For a node with a `variant` choice: the variants that use this
    /// setting. Empty means every variant.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub shown_for: Vec<&'static str>,
}

fn is_false(value: &bool) -> bool {
    !*value
}

impl ParamSpec {
    /// Every number parameter is also a Float input socket with the same
    /// name: connect any signal to drive it live.
    pub fn modulatable(&self) -> bool {
        self.kind == "number"
    }

    fn group(mut self, group: &'static str) -> Self {
        self.group = group;
        self
    }

    fn unit(mut self, unit: &'static str) -> Self {
        self.unit = Some(unit);
        self
    }

    fn only(mut self, variants: &[&'static str]) -> Self {
        self.shown_for = variants.to_vec();
        self
    }

    /// Whether this setting applies to `variant` of its node.
    pub fn applies_to(&self, variant: &str) -> bool {
        self.shown_for.is_empty() || self.shown_for.contains(&variant)
    }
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
    /// The choice parameter that picks what this node is (a Geometry
    /// node's shape, a Cloner's layout); other settings list the variants
    /// they apply to.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub variant: Option<&'static str>,
}

impl NodeSpec {
    pub fn param(&self, name: &str) -> Option<&ParamSpec> {
        self.params.iter().find(|p| p.name == name)
    }

    /// The input socket `name`: a declared input, or the Float socket of a
    /// number parameter.
    pub fn input_port(&self, name: &str) -> Option<(DataType, bool)> {
        if let Some(port) = self.inputs.iter().find(|p| p.name == name) {
            return Some((port.data_type, port.multiple));
        }
        self.param(name)
            .filter(|p| p.modulatable())
            .map(|_| (DataType::Float, false))
    }

    pub fn output_port(&self, name: &str) -> Option<DataType> {
        self.outputs
            .iter()
            .find(|p| p.name == name)
            .map(|p| p.data_type)
    }

    /// Signal nodes compute one Float value per frame.
    pub fn is_signal(&self) -> bool {
        self.outputs.len() == 1 && self.outputs[0].data_type == DataType::Float
    }
}

fn node(
    type_id: &'static str,
    title: &'static str,
    category: &'static str,
    description: &'static str,
) -> NodeSpec {
    NodeSpec {
        type_id,
        title,
        category,
        description,
        inputs: vec![],
        outputs: vec![],
        params: vec![],
        variant: None,
    }
}

impl NodeSpec {
    fn input(mut self, name: &'static str, data_type: DataType) -> Self {
        self.inputs.push(PortSpec {
            name,
            data_type,
            multiple: false,
        });
        self
    }
    fn inputs_many(mut self, name: &'static str, data_type: DataType) -> Self {
        self.inputs.push(PortSpec {
            name,
            data_type,
            multiple: true,
        });
        self
    }
    fn output(mut self, name: &'static str, data_type: DataType) -> Self {
        self.outputs.push(PortSpec {
            name,
            data_type,
            multiple: false,
        });
        self
    }
    fn with(mut self, params: impl IntoIterator<Item = ParamSpec>) -> Self {
        self.params.extend(params);
        self
    }
    /// Position, rotation (degrees, YXZ) and scale, grouped as Transform.
    fn transform(self, position: [f64; 3], rotation: [f64; 3], scale: [f64; 3]) -> Self {
        const NAMES: [[&str; 3]; 3] = [
            ["position_x", "position_y", "position_z"],
            ["rotation_x", "rotation_y", "rotation_z"],
            ["scale_x", "scale_y", "scale_z"],
        ];
        let mut params = Vec::new();
        for (row, (values, (low, high))) in
            NAMES
                .iter()
                .zip([position, rotation, scale].into_iter().zip([
                    (-100.0, 100.0),
                    (-360.0, 360.0),
                    (0.001, 1000.0),
                ]))
        {
            for (&name, value) in row.iter().zip(values) {
                let mut p = num(name, value, low, high).group("Transform");
                p.unit = match row[0] {
                    "position_x" => Some("m"),
                    "rotation_x" => Some("°"),
                    _ => None,
                };
                params.push(p);
            }
        }
        self.with(params)
    }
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
        integer: false,
        shown_for: vec![],
    }
}
fn int(name: &'static str, default: f64, min: f64, max: f64) -> ParamSpec {
    ParamSpec {
        integer: true,
        shown_for: vec![],
        ..num(name, default, min, max)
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
        integer: false,
        shown_for: vec![],
    }
}
fn toggle(name: &'static str, default: bool) -> ParamSpec {
    ParamSpec {
        kind: "bool",
        default: json!(default),
        min: None,
        max: None,
        ..choice(name, "", vec![])
    }
}
fn rgb(name: &'static str, default: [f64; 3]) -> ParamSpec {
    ParamSpec {
        kind: "color",
        default: json!(default),
        min: Some(0.0),
        max: Some(1.0),
        ..choice(name, "", vec![])
    }
    .group("Appearance")
}
fn text(name: &'static str, default: &'static str) -> ParamSpec {
    ParamSpec {
        kind: "text",
        default: json!(default),
        min: None,
        max: None,
        ..choice(name, "", vec![])
    }
}
fn asset(name: &'static str) -> ParamSpec {
    ParamSpec {
        kind: "asset_ref",
        default: json!(""),
        min: None,
        max: None,
        ..choice(name, "", vec![])
    }
    .group("Resource")
}
fn visible() -> ParamSpec {
    toggle("visible", true).group("Object")
}

const ORIGIN: [f64; 3] = [0.0; 3];
const UNIT: [f64; 3] = [1.0; 3];

/// Shared source of truth for the palette, the inspector and validation.
pub fn registry() -> &'static [NodeSpec] {
    static REGISTRY: OnceLock<Vec<NodeSpec>> = OnceLock::new();
    REGISTRY.get_or_init(build)
}

pub fn spec(type_id: &str) -> Option<&'static NodeSpec> {
    registry().iter().find(|s| s.type_id == type_id)
}

const SHAPES: [&str; 7] = [
    "cube", "sphere", "cylinder", "cone", "plane", "torus", "text",
];

/// One Geometry node for every primitive: the shape is a setting, and
/// each size setting shows for the shapes that use it.
fn geometry() -> NodeSpec {
    let mut spec = node(
        "geometry.shape",
        "Geometry",
        "Geometry",
        "A cube, sphere, cylinder, cone, plane, torus or extruded text.",
    )
    .input("material", DataType::Material)
    .output("geometry", DataType::Geometry)
    .with([choice("shape", "cube", SHAPES.to_vec()), visible()])
    .with([
        num("width", 1.0, 0.01, 100.0).only(&["cube", "plane"]),
        num("height", 1.0, 0.01, 100.0).only(&["cube", "cylinder", "cone"]),
        num("depth", 1.0, 0.01, 100.0).only(&["cube", "plane", "text"]),
        num("radius", 0.5, 0.01, 30.0).only(&["sphere", "cylinder", "cone"]),
        int("segments", 32.0, 3.0, 128.0).only(&["sphere"]),
        int("rings", 20.0, 2.0, 128.0).only(&["sphere"]),
        num("inner_radius", 0.35, 0.01, 30.0).only(&["torus"]),
        num("outer_radius", 0.65, 0.02, 40.0).only(&["torus"]),
        text("text", "GRAFIX").only(&["text"]),
        num("size", 1.0, 0.05, 20.0).only(&["text"]),
        num("letter_spacing", 1.0, 0.0, 4.0).only(&["text"]),
        num("line_spacing", 1.0, 0.5, 4.0).only(&["text"]),
        num("pixel_gap", 0.0, 0.0, 0.8).only(&["text"]),
        choice("align", "center", vec!["left", "center", "right"]).only(&["text"]),
    ])
    .transform(ORIGIN, ORIGIN, UNIT);
    spec.variant = Some("shape");
    spec
}

const LAYOUTS: [&str; 8] = [
    "sphere", "grid", "ring", "spiral", "line", "path", "surface", "scatter",
];
/// Layouts that take a plain count of copies (a grid's is its size).
const COUNTED: &[&str] = &[
    "sphere", "ring", "spiral", "line", "path", "surface", "scatter",
];

/// One Cloner for every layout: copies of a source shape (or of another
/// Cloner's whole set) over a sphere, a grid, a ring, a spiral, a line, a
/// path through points, the surface of a shape or model, or scattered at
/// random through a box.
fn cloner() -> NodeSpec {
    let mut spec = node(
        "clone.cloner",
        "Cloner",
        "Cloners",
        "Copies a shape, or another cloner's copies, over a sphere, a grid, a ring, a spiral, \
         a line, a path, a surface or a random volume.",
    )
    .input("source", DataType::Geometry)
    // Another Cloner's copies: each copy here places that whole set.
    .input("clones", DataType::InstanceSet)
    // What the surface layout scatters over: a shape, or a model.
    .input("surface", DataType::Geometry)
    .input("model", DataType::SceneObject)
    .inputs_many("effector", DataType::Effector)
    .output("instances", DataType::InstanceSet)
    .with([
        choice("layout", "sphere", LAYOUTS.to_vec()),
        int("count", 500.0, 0.0, 100_000.0).only(COUNTED),
        // A grid is always complete: its count is columns x rows x layers.
        // New grids are a flat square wall facing the default camera.
        int("columns", 10.0, 1.0, 100.0).only(&["grid"]),
        int("rows", 10.0, 1.0, 100.0).only(&["grid"]),
        int("layers", 1.0, 1.0, 100.0).only(&["grid"]),
        num("radius", 3.4, 0.1, 30.0).only(&["sphere", "ring", "spiral", "surface"]),
        num("spacing", 0.7, 0.05, 10.0).only(&["grid"]),
        num("length", 8.0, 0.1, 200.0).only(&["line"]),
        // Points the path passes through, as "x y z" separated by commas.
        text("points", DEFAULT_PATH).only(&["path"]),
        num("width", 8.0, 0.1, 200.0).only(&["scatter"]),
        num("height", 4.0, 0.0, 60.0).only(&["spiral", "scatter"]),
        num("depth", 8.0, 0.1, 200.0).only(&["scatter"]),
        num("turns", 4.0, 0.1, 64.0).only(&["spiral"]),
        int("seed", 1.0, 0.0, 9999.0).only(&["surface", "scatter"]),
        // Off keeps every copy at its source's size; on shrinks copies as
        // the count grows, as format 1 always did.
        toggle("auto_size", false),
        // Each copy turns and grows by this much more than the one before.
        num("step_rotation", 0.0, -360.0, 360.0)
            .unit("°")
            .group("Step"),
        num("step_scale", 0.0, -0.1, 0.1).group("Step"),
        choice("mode", "custom", vec!["custom", "builtin", "unbatched"]).group("Rendering"),
        choice("animate", "off", vec!["on", "off"]).group("Rendering"),
    ])
    .transform(ORIGIN, ORIGIN, UNIT);
    spec.variant = Some("layout");
    spec
}

/// A gentle S through five points, lifted off the floor.
pub const DEFAULT_PATH: &str = "-4 1 0, -2 2.5 1.5, 0 1 0, 2 2.5 -1.5, 4 1 0";

fn effect(type_id: &'static str, title: &'static str, description: &'static str) -> NodeSpec {
    node(type_id, title, "Post FX", description).output("effect", DataType::Effect)
}

fn signal(
    type_id: &'static str,
    title: &'static str,
    category: &'static str,
    d: &'static str,
) -> NodeSpec {
    node(type_id, title, category, d).output("value", DataType::Float)
}

fn range(min_default: f64, max_default: f64) -> [ParamSpec; 2] {
    [
        num("minimum", min_default, -100_000.0, 100_000.0).group("Output"),
        num("maximum", max_default, -100_000.0, 100_000.0).group("Output"),
    ]
}

fn build() -> Vec<NodeSpec> {
    use DataType::*;
    vec![
        // Models
        node("asset.boombox", "GLB Model", "Models", "The bundled BoomBox glTF model.")
            .output("object", SceneObject)
            .with([num("spin_speed", 0.35, -3.0, 3.0), visible()])
            .transform([0.0, 1.0, 0.0], ORIGIN, [100.0; 3]),
        node("asset.glb", "Imported GLB", "Models", "A binary glTF file imported into this browser.")
            .output("object", SceneObject)
            .with([asset("asset_ref"), num("spin_speed", 0.0, -3.0, 3.0), visible()])
            .transform(ORIGIN, ORIGIN, UNIT),
        // Geometry
        geometry(),
        // Deformers
        node("deform.twist", "Twist", "Deformers", "Twist a mesh around one of its axes.")
            .input("source", Geometry)
            .output("geometry", Geometry)
            .with([
                num("angle", 90.0, -720.0, 720.0).unit("°"),
                choice("axis", "y", vec!["x", "y", "z"]),
                num("falloff", 1.0, 0.1, 4.0),
            ]),
        node("deform.noise", "Noise Deform", "Deformers", "Push a mesh's surface along its normals with flowing 3D noise.")
            .input("source", Geometry)
            .output("geometry", Geometry)
            .with([
                num("amplitude", 0.2, 0.0, 10.0),
                num("scale", 2.0, 0.01, 50.0),
                num("speed", 0.5, 0.0, 20.0),
                int("seed", 1.0, 0.0, 10_000.0),
            ]),
        // Materials
        node("material.pbr", "PBR Material", "Materials", "Physically based surface with optional textures.")
            .input("base_texture", Texture2D)
            .input("emissive_texture", Texture2D)
            .output("material", Material)
            .with([
                rgb("base_color", [0.66, 0.82, 0.96]),
                num("metallic", 0.35, 0.0, 1.0).group("Appearance"),
                num("roughness", 0.42, 0.02, 1.0).group("Appearance"),
                rgb("emissive_color", [0.0, 0.0, 0.0]),
                num("emissive_strength", 0.0, 0.0, 50.0).group("Appearance"),
                num("opacity", 1.0, 0.0, 1.0).group("Appearance"),
                num("clearcoat", 0.0, 0.0, 1.0).group("Appearance"),
                num("texture_scale", 1.0, 0.01, 100.0).group("Textures"),
                toggle("unlit", false).group("Appearance"),
                toggle("double_sided", false).group("Appearance"),
            ]),
        // Textures
        node("field.compute2d", "Compute Field", "Textures", "Animated GPU compute texture. Show it in the Scene or use it on a material.")
            .output("texture", Texture2D)
            .with([num("speed", 0.6, 0.0, 3.0), num("scale", 4.0, 1.0, 12.0)])
            .transform([0.0, 2.4, -4.0], ORIGIN, UNIT),
        node("texture.pattern", "Pattern", "Textures", "Procedural checker, stripes, dots, gradient or noise.")
            .output("texture", Texture2D)
            .with([
                choice("pattern", "checker", vec!["checker", "stripes", "dots", "gradient", "noise"]),
                rgb("color_a", [0.95, 0.95, 0.95]),
                rgb("color_b", [0.08, 0.09, 0.11]),
                num("repeat", 8.0, 1.0, 64.0),
            ]),
        node("texture.image", "Image", "Textures", "A PNG or JPEG imported into this browser.")
            .output("texture", Texture2D)
            .with([asset("asset_ref")]),
        node("texture.video", "Video", "Textures", "A looping video file imported into this browser.")
            .output("texture", Texture2D)
            .with([asset("asset_ref"), num("speed", 1.0, 0.1, 4.0)]),
        node("texture.webcam", "Camera Feed", "Textures", "Live video from this computer's camera.")
            .output("texture", Texture2D)
            .with([toggle("mirror", true)]),
        // Cloners
        cloner(),
        // Effectors
        node("effector.random", "Random Effector", "Effectors", "Seeded jitter and size variation per clone.")
            .output("effector", Effector)
            .with([
                int("seed", 1.0, 0.0, 1_000_000.0),
                num("jitter", 0.4, 0.0, 10.0),
                num("scale_variation", 0.2, 0.0, 0.95),
            ]),
        node("effector.noise", "Noise Effector", "Effectors", "Flowing noise field that moves and scales clones on the GPU.")
            .output("effector", Effector)
            .with([
                num("amplitude", 0.6, 0.0, 10.0),
                num("scale", 0.6, 0.01, 20.0),
                num("speed", 0.5, 0.0, 10.0),
                num("scale_amount", 0.5, 0.0, 2.0),
            ]),
        // Particles
        node("particles.emitter", "Particle Emitter", "Particles", "GPU particles with gravity, drag, turbulence and colour over life. Seekable on the timeline.")
            .output("particles", Particles)
            .with([
                num("rate", 2000.0, 1.0, 50_000.0).group("Emission"),
                num("lifetime", 3.0, 0.1, 30.0).group("Emission").unit("s"),
                choice("shape", "point", vec!["point", "sphere", "ring", "box", "disc"]).group("Emission"),
                num("emitter_size", 0.5, 0.0, 50.0).group("Emission"),
                num("speed", 2.5, 0.0, 50.0).group("Motion"),
                num("spread", 25.0, 0.0, 180.0).group("Motion").unit("°"),
                num("gravity", -1.5, -50.0, 50.0).group("Motion"),
                num("drag", 0.4, 0.0, 10.0).group("Motion"),
                num("turbulence", 1.0, 0.0, 20.0).group("Motion"),
                num("turbulence_scale", 0.8, 0.01, 20.0).group("Motion"),
                num("size", 0.06, 0.001, 5.0).group("Appearance"),
                num("size_end", 0.0, 0.0, 5.0).group("Appearance"),
                rgb("color", [1.0, 0.62, 0.25]),
                rgb("color_end", [0.35, 0.2, 1.0]),
                num("brightness", 4.0, 0.0, 100.0).group("Appearance"),
                choice("blend", "additive", vec!["additive", "alpha"]).group("Appearance"),
                int("seed", 1.0, 0.0, 10_000.0).group("Emission"),
                visible(),
            ])
            .transform(ORIGIN, ORIGIN, UNIT),
        // Lights
        node("lighting.directional", "Sun Light", "Lights", "Parallel light with cascaded shadows.")
            .output("light", Light)
            .with([
                num("intensity", 8000.0, 0.0, 120_000.0),
                rgb("color", [1.0, 1.0, 1.0]),
                toggle("shadows", true),
                toggle("enabled", true).group("Object"),
            ])
            .transform([4.0, 7.0, 3.0], [-54.0, 53.0, 0.0], UNIT),
        node("lighting.point", "Point Light", "Lights", "Omni light with range falloff and optional shadows.")
            .output("light", Light)
            .with([
                num("intensity", 400_000.0, 0.0, 50_000_000.0),
                rgb("color", [1.0, 0.85, 0.7]),
                num("range", 12.0, 0.1, 500.0),
                num("radius", 0.05, 0.0, 10.0),
                toggle("shadows", false),
                toggle("enabled", true).group("Object"),
            ])
            .transform([0.0, 3.0, 2.0], ORIGIN, UNIT),
        node("lighting.spot", "Spot Light", "Lights", "Cone light aimed along its rotation.")
            .output("light", Light)
            .with([
                num("intensity", 1_500_000.0, 0.0, 50_000_000.0),
                rgb("color", [1.0, 1.0, 1.0]),
                num("range", 20.0, 0.1, 500.0),
                num("inner_angle", 18.0, 0.0, 89.0).unit("°"),
                num("outer_angle", 30.0, 0.5, 89.9).unit("°"),
                toggle("shadows", true),
                toggle("enabled", true).group("Object"),
            ])
            .transform([0.0, 6.0, 0.0], [-90.0, 0.0, 0.0], UNIT),
        // Environment
        node("environment.atmosphere", "Atmosphere", "Environment", "Fog, sky gradient and sun glow around the whole scene.")
            .output("environment", Environment)
            .with([
                choice("fog", "exponential", vec!["off", "linear", "exponential", "exponential_squared"]).group("Fog"),
                rgb("fog_color", [0.07, 0.08, 0.11]).group("Fog"),
                num("fog_density", 0.06, 0.0, 2.0).group("Fog"),
                num("fog_start", 5.0, 0.0, 500.0).group("Fog"),
                num("fog_end", 40.0, 0.1, 1000.0).group("Fog"),
                num("sun_glow", 0.4, 0.0, 4.0).group("Fog"),
                toggle("sky", true).group("Sky"),
                rgb("sky_top", [0.02, 0.03, 0.07]).group("Sky"),
                rgb("sky_horizon", [0.16, 0.12, 0.2]).group("Sky"),
                rgb("sky_bottom", [0.01, 0.01, 0.015]).group("Sky"),
            ]),
        // Camera
        node("camera.orbit", "Orbit Camera", "Camera", "Orbiting perspective camera with lens, auto-orbit and handheld shake.")
            .output("camera", Camera)
            .with([
                num("target_x", 0.0, -100.0, 100.0).unit("m"),
                num("target_y", 1.0, -100.0, 100.0).unit("m"),
                num("target_z", 0.0, -100.0, 100.0).unit("m"),
                num("distance", 12.0, 0.5, 200.0).unit("m"),
                num("yaw", 34.377, -180.0, 180.0).unit("°"),
                num("pitch", 16.043, -85.0, 85.0).unit("°"),
                num("fov", 45.0, 5.0, 150.0).group("Lens").unit("°"),
                num("auto_orbit", 0.0, -180.0, 180.0).group("Motion").unit("°/s"),
                num("shake", 0.0, 0.0, 2.0).group("Motion"),
                num("shake_speed", 1.0, 0.0, 20.0).group("Motion"),
            ]),
        // Post FX
        effect("fx.bloom", "Bloom", "HDR glow around bright pixels.")
            .with([num("amount", 0.18, 0.0, 1.0)]),
        effect("fx.aberration", "Chromatic Aberration", "Splits colour channels towards the frame edge.")
            .with([num("amount", 0.006, 0.0, 0.05)]),
        effect("fx.vignette", "Vignette", "Darkens the frame edge.")
            .with([num("amount", 0.35, 0.0, 1.0)]),
        effect("fx.grade", "Colour Grade", "Exposure, contrast, saturation, hue and tint.")
            .with([
                num("exposure", 0.0, -5.0, 5.0),
                num("contrast", 1.0, 0.0, 3.0),
                num("saturation", 1.0, 0.0, 3.0),
                num("hue_shift", 0.0, -180.0, 180.0).unit("°"),
                rgb("tint", [1.0, 1.0, 1.0]),
            ]),
        effect("fx.grain", "Film Grain", "Animated luminance grain.")
            .with([num("amount", 0.08, 0.0, 1.0), num("size", 1.5, 0.5, 8.0)]),
        effect("fx.kaleido", "Kaleidoscope", "Mirror the frame into rotating segments.")
            .with([
                int("segments", 6.0, 2.0, 32.0),
                num("rotation", 0.0, -360.0, 360.0).unit("°"),
                num("zoom", 1.0, 0.1, 8.0),
            ]),
        effect("fx.pixelate", "Pixelate", "Snap the frame to a coarse pixel grid.")
            .with([num("cell_size", 8.0, 1.0, 128.0).unit("px")]),
        effect("fx.feedback", "Feedback", "Trails: each frame keeps a zoomed, rotated echo of the last one.")
            .with([
                num("amount", 0.85, 0.0, 0.99),
                num("zoom", 1.01, 0.8, 1.2),
                num("rotation", 0.3, -20.0, 20.0).unit("°"),
                num("hue_drift", 0.0, -30.0, 30.0).unit("°"),
            ]),
        // Modifiers
        signal("animation.lfo", "LFO", "Modifiers", "Repeating wave between a minimum and a maximum.")
            .with([
                choice("shape", "sine", vec!["sine", "triangle", "saw", "square", "random"]),
                num("frequency", 0.25, 0.0, 50.0).unit("Hz"),
                num("phase", 0.0, 0.0, 1.0),
            ])
            .with(range(0.0, 1.0)),
        signal("signal.noise", "Noise", "Modifiers", "Smooth wandering value.")
            .with([num("speed", 0.5, 0.0, 50.0), int("seed", 1.0, 0.0, 10_000.0)])
            .with(range(0.0, 1.0)),
        signal("signal.math", "Math", "Modifiers", "Combine two values.")
            .with([
                choice("operation", "add", vec!["add", "subtract", "multiply", "divide", "min", "max", "power", "modulo"]),
                num("a", 0.0, -100_000.0, 100_000.0),
                num("b", 0.0, -100_000.0, 100_000.0),
            ]),
        signal("signal.remap", "Remap", "Modifiers", "Map a value from one range to another.")
            .with([
                num("value", 0.0, -100_000.0, 100_000.0),
                num("in_min", 0.0, -100_000.0, 100_000.0),
                num("in_max", 1.0, -100_000.0, 100_000.0),
                num("out_min", 0.0, -100_000.0, 100_000.0),
                num("out_max", 1.0, -100_000.0, 100_000.0),
                toggle("clamp", true),
            ]),
        signal("signal.smooth", "Smooth", "Modifiers", "Ease a value towards its input with separate rise and fall times.")
            .with([
                num("value", 0.0, -100_000.0, 100_000.0),
                num("rise", 0.05, 0.0, 10.0).unit("s"),
                num("fall", 0.4, 0.0, 10.0).unit("s"),
            ]),
        signal("signal.time", "Time", "Modifiers", "Timeline seconds, scaled and offset.")
            .with([num("speed", 1.0, -100.0, 100.0), num("offset", 0.0, -100_000.0, 100_000.0)]),
        // Inputs
        signal("input.audio", "Audio", "Inputs", "Level, bass, mids, treble or beat from the live audio source.")
            .with([
                choice("band", "bass", vec!["level", "bass", "mid", "treble", "beat"]),
                num("gain", 1.0, 0.0, 20.0),
            ])
            .with(range(0.0, 1.0)),
        signal("input.pointer", "Pointer", "Inputs", "Pointer position over the viewport.")
            .with([choice("axis", "x", vec!["x", "y"])])
            .with(range(-1.0, 1.0)),
        signal("input.midi", "MIDI CC", "Inputs", "A MIDI controller knob or fader.")
            .with([int("channel", 1.0, 1.0, 16.0), int("controller", 1.0, 0.0, 127.0)])
            .with(range(0.0, 1.0)),
        // Output
        node("scene.compose", "Scene", "Output", "Collects objects, clones, particles, lights and atmosphere.")
            .inputs_many("model", SceneObject)
            .inputs_many("geometry", Geometry)
            .inputs_many("clones", InstanceSet)
            .inputs_many("particles", Particles)
            .inputs_many("light", Light)
            .input("field", Texture2D)
            .input("environment", Environment)
            .output("scene", Scene)
            .with([
                toggle("show_grid", false),
                rgb("ambient_color", [0.75, 0.82, 1.0]),
                num("ambient_brightness", 120.0, 0.0, 5000.0).group("Appearance"),
                rgb("background", [0.015, 0.017, 0.022]),
            ]),
        node("render.output", "Output", "Output", "Presents the scene through the camera and the effect stack.")
            .input("scene", Scene)
            .input("camera", Camera)
            .inputs_many("effects", Effect),
    ]
}
