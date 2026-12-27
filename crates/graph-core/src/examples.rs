//! Example projects shipped with the editor. The showcases each show off a
//! different part of the engine, and every node type has one example that
//! shows what that node does (see `node_examples`). Built here rather than
//! as JSON files so every example is validated and projected by the test
//! suite whenever the schema changes.

use serde::Serialize;
use serde_json::{Value, json};

use crate::{
    AnimationKey, AnimationTrack, DataType, Document, Edge, FORMAT_VERSION, Node, node_examples,
    spec,
};

#[derive(Clone, Debug, Serialize)]
pub struct Example {
    pub slug: &'static str,
    pub title: &'static str,
    /// Listed in the gallery of showcases. The rest are found through the
    /// node they are the example for.
    pub showcase: bool,
    /// The node type this is the example for. Showcases that feature no
    /// node in particular have none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub feature: Option<Feature>,
    /// Bundled files the project's asset references point at.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub assets: Vec<ExampleAsset>,
    pub document: Document,
}

/// The node an example is about.
#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
pub struct Feature {
    /// Registry type id.
    pub node_type: &'static str,
    /// ID of that node in the example's document, for the editor to select.
    pub node: &'static str,
}

/// A file under `assets/` that an example needs in the browser's library,
/// named there by `id`: the SHA-256 of its bytes, which is also what the
/// project's `asset_ref` holds.
#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
pub struct ExampleAsset {
    pub id: &'static str,
    /// Path below `assets/`.
    pub file: &'static str,
    /// `glb`, `image` or `video`.
    pub kind: &'static str,
    /// MIME type.
    pub media_type: &'static str,
    pub name: &'static str,
}

impl Example {
    pub(crate) fn showcase(slug: &'static str, title: &'static str, document: Document) -> Self {
        Self {
            slug,
            title,
            showcase: true,
            feature: None,
            assets: Vec::new(),
            document,
        }
    }

    /// An example built for one node type, titled after it. `node` is the
    /// ID of that node in the document.
    pub(crate) fn for_node(
        slug: &'static str,
        node_type: &'static str,
        node: &'static str,
        build: fn(&str) -> Document,
    ) -> Self {
        let title = spec(node_type).map_or(node_type, |s| s.title);
        Self {
            showcase: false,
            ..Self::showcase(slug, title, build(title)).featuring(node_type, node)
        }
    }

    /// Marks this as the example for `node_type`, whose node here is `node`.
    pub(crate) fn featuring(mut self, node_type: &'static str, node: &'static str) -> Self {
        self.feature = Some(Feature { node_type, node });
        self
    }

    pub(crate) fn with_asset(mut self, asset: ExampleAsset) -> Self {
        self.assets.push(asset);
        self
    }
}

pub(crate) struct Build {
    nodes: Vec<Node>,
    edges: Vec<Edge>,
    tracks: Vec<AnimationTrack>,
}

impl Build {
    /// Every example renders through a Scene, an Orbit Camera and an Output.
    pub(crate) fn new(camera: &[(&str, Value)], scene: &[(&str, Value)]) -> Self {
        let mut build = Self {
            nodes: Vec::new(),
            edges: Vec::new(),
            tracks: Vec::new(),
        };
        build
            .add("scene", "scene.compose", 690.0, 40.0, scene)
            .add("camera", "camera.orbit", 690.0, 330.0, camera)
            .add("output", "render.output", 920.0, 40.0, &[])
            .wire("scene", "scene", "output", "scene")
            .wire("camera", "camera", "output", "camera");
        build
    }

    /// The same stage, with the camera and scene settings as JSON objects.
    pub(crate) fn stage(camera: Value, scene: Value) -> Self {
        let mut build = Self {
            nodes: Vec::new(),
            edges: Vec::new(),
            tracks: Vec::new(),
        };
        build
            .node("scene", "scene.compose", scene)
            .node("camera", "camera.orbit", camera)
            .node("output", "render.output", json!({}))
            .wire("scene", "scene", "output", "scene")
            .wire("camera", "camera", "output", "camera");
        build
    }

    fn add(
        &mut self,
        id: &str,
        type_id: &str,
        x: f32,
        y: f32,
        params: &[(&str, Value)],
    ) -> &mut Self {
        let mut node = Node::new(id, type_id, x, y);
        for (name, value) in params {
            node = node.with(name, value.clone());
        }
        self.nodes.push(node);
        self
    }

    /// A node with `params` given as a JSON object. The editor arranges an
    /// example's graph when it opens, so the position only keeps cards apart
    /// in a saved copy.
    pub(crate) fn node(&mut self, id: &str, type_id: &str, params: Value) -> &mut Self {
        let index = self.nodes.len() as f32;
        let mut node = Node::new(
            id,
            type_id,
            230.0 * (index % 4.0),
            110.0 * (index / 4.0).floor(),
        );
        for (name, value) in params.as_object().into_iter().flatten() {
            node = node.with(name, value.clone());
        }
        self.nodes.push(node);
        self
    }

    pub(crate) fn wire(
        &mut self,
        from: &str,
        from_port: &str,
        to: &str,
        to_port: &str,
    ) -> &mut Self {
        self.edges.push(Edge::new(from, from_port, to, to_port));
        self
    }

    fn output_of(&self, id: &str) -> (&'static str, DataType) {
        let node = self.nodes.iter().find(|n| n.id == id);
        let port = node
            .and_then(|n| spec(&n.type_id))
            .and_then(|s| s.outputs.first());
        let port = port.unwrap_or_else(|| panic!("{id} has no output"));
        (port.name, port.data_type)
    }

    /// Connects `from`'s output to the first input of `to` that takes it: a
    /// material into a shape, a shape into a cloner or a deformer, an
    /// effector into a cloner, a texture into a material's base texture.
    pub(crate) fn feed(&mut self, from: &str, to: &str) -> &mut Self {
        let (port, data_type) = self.output_of(from);
        let target = self.nodes.iter().find(|n| n.id == to);
        let input = target
            .and_then(|n| spec(&n.type_id))
            .and_then(|s| s.inputs.iter().find(|p| p.data_type == data_type))
            .unwrap_or_else(|| panic!("{to} takes nothing from {from}"))
            .name;
        self.wire(from, port, to, input)
    }

    /// Puts each of `ids` in the Scene.
    pub(crate) fn show(&mut self, ids: &[&str]) -> &mut Self {
        for id in ids {
            self.feed(id, "scene");
        }
        self
    }

    /// A modifier driving a number parameter.
    pub(crate) fn drive(&mut self, from: &str, to: &str, parameter: &str) -> &mut Self {
        self.wire(from, "value", to, parameter)
    }

    /// Keyframes for one number setting, eased in and out.
    pub(crate) fn keys(&mut self, node: &str, parameter: &str, keys: &[(f32, f32)]) -> &mut Self {
        self.tracks.push(AnimationTrack {
            node: node.into(),
            parameter: parameter.into(),
            interpolation: "smooth".into(),
            keys: keys
                .iter()
                .map(|&(time, value)| AnimationKey { time, value })
                .collect(),
        });
        self
    }

    pub(crate) fn effect(&mut self, id: &str) -> &mut Self {
        self.wire(id, "effect", "output", "effects")
    }

    pub(crate) fn finish(&mut self, name: &str, duration: f32) -> Document {
        // Modifier and input cards are named for what they do ("Bass",
        // "Orbit x"), so a patch with five LFOs still reads.
        for node in &mut self.nodes {
            let modifier = ["animation.", "signal.", "input."]
                .iter()
                .any(|family| node.type_id.starts_with(family));
            if modifier && node.label.is_none() {
                let words = node.id.replace('_', " ");
                let mut chars = words.chars();
                node.label = chars
                    .next()
                    .map(|first| first.to_uppercase().chain(chars).collect());
            }
        }
        Document {
            format_version: FORMAT_VERSION,
            name: name.into(),
            nodes: std::mem::take(&mut self.nodes),
            edges: std::mem::take(&mut self.edges),
            tracks: std::mem::take(&mut self.tracks),
            timeline: Some(crate::Timeline {
                duration,
                fps: None,
            }),
            frames: Vec::new(),
            output: None,
        }
    }
}

fn particle_fountain() -> Document {
    let mut b = Build::new(
        &[
            ("distance", json!(10.5)),
            ("pitch", json!(8.0)),
            ("target_y", json!(2.8)),
            ("auto_orbit", json!(6.0)),
        ],
        &[
            ("ambient_brightness", json!(30.0)),
            ("background", json!([0.01, 0.01, 0.02])),
        ],
    );
    b.add(
        "fountain",
        "particles.emitter",
        230.0,
        0.0,
        &[
            ("rate", json!(6000.0)),
            ("lifetime", json!(3.5)),
            ("shape", json!("disc")),
            ("emitter_size", json!(0.3)),
            ("speed", json!(6.0)),
            ("spread", json!(14.0)),
            ("gravity", json!(-4.0)),
            ("drag", json!(0.3)),
            ("turbulence", json!(1.2)),
            ("size", json!(0.05)),
            ("size_end", json!(0.01)),
            ("color", json!([1.0, 0.55, 0.2])),
            ("color_end", json!([0.3, 0.2, 1.0])),
            ("brightness", json!(6.0)),
        ],
    )
    .add(
        "embers",
        "particles.emitter",
        230.0,
        110.0,
        &[
            ("rate", json!(800.0)),
            ("lifetime", json!(5.0)),
            ("shape", json!("sphere")),
            ("emitter_size", json!(2.5)),
            ("speed", json!(0.6)),
            ("spread", json!(180.0)),
            ("gravity", json!(0.4)),
            ("turbulence", json!(2.5)),
            ("size", json!(0.03)),
            ("color", json!([1.0, 0.8, 0.5])),
            ("color_end", json!([1.0, 0.3, 0.1])),
            ("brightness", json!(3.0)),
            ("position_y", json!(2.5)),
            ("seed", json!(7.0)),
        ],
    )
    .add(
        "pulse",
        "animation.lfo",
        0.0,
        0.0,
        &[
            ("frequency", json!(0.2)),
            ("minimum", json!(4.5)),
            ("maximum", json!(7.5)),
        ],
    )
    .add(
        "floor",
        "geometry.shape",
        230.0,
        220.0,
        &[
            ("shape", json!("plane")),
            ("width", json!(30.0)),
            ("depth", json!(30.0)),
        ],
    )
    .add(
        "ground",
        "material.pbr",
        0.0,
        220.0,
        &[
            ("base_color", json!([0.05, 0.05, 0.06])),
            ("roughness", json!(0.35)),
            ("metallic", json!(0.6)),
        ],
    )
    .add(
        "air",
        "environment.atmosphere",
        460.0,
        220.0,
        &[
            ("fog_density", json!(0.035)),
            ("fog_color", json!([0.02, 0.02, 0.04])),
            ("sky_horizon", json!([0.06, 0.03, 0.08])),
        ],
    )
    .add(
        "bloom",
        "fx.bloom",
        920.0,
        160.0,
        &[("amount", json!(0.35))],
    )
    .add(
        "vignette",
        "fx.vignette",
        920.0,
        250.0,
        &[("amount", json!(0.4))],
    )
    .drive("pulse", "fountain", "speed")
    .wire("fountain", "particles", "scene", "particles")
    .wire("embers", "particles", "scene", "particles")
    .wire("ground", "material", "floor", "material")
    .wire("floor", "geometry", "scene", "geometry")
    .wire("air", "environment", "scene", "environment")
    .effect("bloom")
    .effect("vignette");
    b.finish("Particle Fountain", 12.0)
}

fn light_rig() -> Document {
    let mut b = Build::new(
        &[
            ("distance", json!(16.0)),
            ("pitch", json!(28.0)),
            ("target_y", json!(0.5)),
            ("auto_orbit", json!(-5.0)),
        ],
        &[
            ("ambient_brightness", json!(15.0)),
            ("background", json!([0.0, 0.0, 0.0])),
        ],
    );
    b.add(
        "floor",
        "geometry.shape",
        230.0,
        0.0,
        &[
            ("shape", json!("plane")),
            ("width", json!(24.0)),
            ("depth", json!(24.0)),
        ],
    )
    .add(
        "concrete",
        "material.pbr",
        0.0,
        0.0,
        &[
            ("base_color", json!([0.5, 0.5, 0.52])),
            ("roughness", json!(0.7)),
            ("metallic", json!(0.0)),
        ],
    )
    .add(
        "pillar",
        "geometry.shape",
        0.0,
        110.0,
        &[
            ("shape", json!("cylinder")),
            ("radius", json!(0.3)),
            ("height", json!(2.4)),
            ("position_y", json!(1.2)),
        ],
    )
    .add(
        "pillars",
        "clone.cloner",
        230.0,
        110.0,
        &[
            ("layout", json!("ring")),
            ("count", json!(10.0)),
            ("radius", json!(6.0)),
            ("mode", json!("builtin")),
            ("position_y", json!(-1.0)),
        ],
    )
    .add(
        "orb",
        "geometry.shape",
        230.0,
        220.0,
        &[
            ("shape", json!("sphere")),
            ("radius", json!(0.9)),
            ("position_y", json!(1.0)),
            ("segments", json!(64.0)),
            ("rings", json!(48.0)),
        ],
    )
    .add(
        "chrome",
        "material.pbr",
        0.0,
        220.0,
        &[
            ("base_color", json!([0.9, 0.9, 0.92])),
            ("metallic", json!(1.0)),
            ("roughness", json!(0.12)),
        ],
    )
    .add(
        "spot",
        "lighting.spot",
        460.0,
        0.0,
        &[
            ("intensity", json!(4000000.0)),
            ("color", json!([1.0, 0.88, 0.7])),
            ("inner_angle", json!(14.0)),
            ("outer_angle", json!(26.0)),
            ("range", json!(30.0)),
            ("position_y", json!(9.0)),
        ],
    )
    .add(
        "red",
        "lighting.point",
        460.0,
        110.0,
        &[
            ("color", json!([1.0, 0.18, 0.08])),
            ("intensity", json!(700000.0)),
            ("range", json!(14.0)),
            ("position_y", json!(1.5)),
            ("shadows", json!(true)),
        ],
    )
    .add(
        "blue",
        "lighting.point",
        460.0,
        220.0,
        &[
            ("color", json!([0.15, 0.4, 1.0])),
            ("intensity", json!(700000.0)),
            ("range", json!(14.0)),
            ("position_y", json!(1.5)),
            ("shadows", json!(true)),
        ],
    )
    .add(
        "red_x",
        "animation.lfo",
        230.0,
        330.0,
        &[
            ("frequency", json!(0.12)),
            ("minimum", json!(-5.0)),
            ("maximum", json!(5.0)),
        ],
    )
    .add(
        "red_z",
        "animation.lfo",
        230.0,
        420.0,
        &[
            ("frequency", json!(0.12)),
            ("phase", json!(0.25)),
            ("minimum", json!(-5.0)),
            ("maximum", json!(5.0)),
        ],
    )
    .add(
        "blue_x",
        "animation.lfo",
        0.0,
        330.0,
        &[
            ("frequency", json!(0.12)),
            ("phase", json!(0.5)),
            ("minimum", json!(-5.0)),
            ("maximum", json!(5.0)),
        ],
    )
    .add(
        "blue_z",
        "animation.lfo",
        0.0,
        420.0,
        &[
            ("frequency", json!(0.12)),
            ("phase", json!(0.75)),
            ("minimum", json!(-5.0)),
            ("maximum", json!(5.0)),
        ],
    )
    .add(
        "bloom",
        "fx.bloom",
        920.0,
        160.0,
        &[("amount", json!(0.15))],
    )
    .wire("concrete", "material", "floor", "material")
    .wire("concrete", "material", "pillar", "material")
    .wire("chrome", "material", "orb", "material")
    .wire("floor", "geometry", "scene", "geometry")
    .wire("orb", "geometry", "scene", "geometry")
    .wire("pillar", "geometry", "pillars", "source")
    .wire("pillars", "instances", "scene", "clones")
    .wire("spot", "light", "scene", "light")
    .wire("red", "light", "scene", "light")
    .wire("blue", "light", "scene", "light")
    .drive("red_x", "red", "position_x")
    .drive("red_z", "red", "position_z")
    .drive("blue_x", "blue", "position_x")
    .drive("blue_z", "blue", "position_z")
    .effect("bloom");
    b.finish("Light Rig", 16.0)
}

fn type_specimen() -> Document {
    let mut b = Build::new(
        &[
            // Nearly front-on: from the side, deep letters hide each other.
            ("distance", json!(14.0)),
            ("yaw", json!(8.0)),
            ("pitch", json!(6.0)),
            ("target_y", json!(1.2)),
        ],
        &[
            ("ambient_brightness", json!(60.0)),
            ("background", json!([0.02, 0.02, 0.03])),
        ],
    );
    b.add(
        "title",
        "geometry.shape",
        0.0,
        0.0,
        &[
            ("shape", json!("text")),
            ("text", json!("GRAFIX")),
            ("size", json!(2.2)),
            ("depth", json!(0.7)),
            ("position_y", json!(2.2)),
        ],
    )
    .add(
        "subtitle",
        "geometry.shape",
        0.0,
        110.0,
        &[
            ("shape", json!("text")),
            ("text", json!("LIVE VISUALS")),
            ("size", json!(0.7)),
            ("depth", json!(0.2)),
            ("pixel_gap", json!(0.25)),
            ("position_y", json!(0.2)),
        ],
    )
    .add(
        "twist",
        "deform.twist",
        230.0,
        0.0,
        &[("axis", json!("x")), ("angle", json!(0.0))],
    )
    .add(
        "sway",
        "animation.lfo",
        0.0,
        220.0,
        &[
            ("frequency", json!(0.12)),
            ("minimum", json!(-32.0)),
            ("maximum", json!(32.0)),
        ],
    )
    .add(
        "neon",
        "material.pbr",
        0.0,
        330.0,
        &[
            ("base_color", json!([0.3, 0.06, 0.16])),
            ("emissive_color", json!([1.0, 0.25, 0.55])),
            ("emissive_strength", json!(1.6)),
            ("metallic", json!(0.5)),
            ("roughness", json!(0.3)),
        ],
    )
    .add(
        "chalk",
        "material.pbr",
        230.0,
        330.0,
        &[
            ("base_color", json!([0.9, 0.92, 0.95])),
            ("roughness", json!(0.6)),
        ],
    )
    .add(
        "key",
        "lighting.point",
        460.0,
        200.0,
        &[
            ("position_z", json!(5.0)),
            ("position_y", json!(3.0)),
            ("intensity", json!(1200000.0)),
            ("range", json!(20.0)),
        ],
    )
    .add("bloom", "fx.bloom", 920.0, 160.0, &[("amount", json!(0.3))])
    .wire("neon", "material", "title", "material")
    .wire("chalk", "material", "subtitle", "material")
    .wire("title", "geometry", "twist", "source")
    .wire("twist", "geometry", "scene", "geometry")
    .wire("subtitle", "geometry", "scene", "geometry")
    .drive("sway", "twist", "angle")
    .wire("key", "light", "scene", "light")
    .effect("bloom");
    b.finish("Type Specimen", 16.0)
}

fn kaleido_grade() -> Document {
    let mut b = Build::new(
        &[("distance", json!(9.0)), ("auto_orbit", json!(12.0))],
        &[("ambient_brightness", json!(100.0))],
    );
    b.add(
        "shard",
        "geometry.shape",
        0.0,
        0.0,
        &[
            ("shape", json!("cone")),
            ("radius", json!(0.06)),
            ("height", json!(0.2)),
        ],
    )
    .add(
        "paint",
        "material.pbr",
        0.0,
        96.0,
        &[
            ("base_color", json!([0.2, 0.7, 1.0])),
            ("emissive_color", json!([0.2, 0.5, 1.0])),
            ("emissive_strength", json!(1.5)),
        ],
    )
    .add(
        "scatter",
        "effector.random",
        0.0,
        192.0,
        &[("jitter", json!(1.2)), ("scale_variation", json!(0.6))],
    )
    .add(
        "cluster",
        "clone.cloner",
        230.0,
        0.0,
        &[
            ("layout", json!("sphere")),
            ("animate", json!("on")),
            ("count", json!(1500.0)),
            ("radius", json!(2.6)),
        ],
    )
    .add(
        "sun",
        "lighting.directional",
        460.0,
        300.0,
        &[("intensity", json!(6000.0))],
    )
    .add(
        "hue",
        "animation.lfo",
        460.0,
        420.0,
        &[
            ("shape", json!("triangle")),
            ("frequency", json!(0.05)),
            ("minimum", json!(-90.0)),
            ("maximum", json!(90.0)),
        ],
    )
    .add(
        "spin",
        "animation.lfo",
        690.0,
        420.0,
        &[
            ("shape", json!("saw")),
            ("frequency", json!(0.03)),
            ("minimum", json!(-180.0)),
            ("maximum", json!(180.0)),
        ],
    )
    .add(
        "glitch",
        "animation.lfo",
        920.0,
        420.0,
        &[
            ("shape", json!("square")),
            ("frequency", json!(0.25)),
            ("minimum", json!(1.0)),
            ("maximum", json!(10.0)),
        ],
    )
    .add(
        "kaleido",
        "fx.kaleido",
        920.0,
        160.0,
        &[("segments", json!(8.0)), ("zoom", json!(1.3))],
    )
    .add(
        "grade",
        "fx.grade",
        920.0,
        250.0,
        &[
            ("contrast", json!(1.25)),
            ("saturation", json!(1.35)),
            ("tint", json!([1.0, 0.92, 0.85])),
        ],
    )
    .add("pixelate", "fx.pixelate", 920.0, 340.0, &[])
    .add(
        "grain",
        "fx.grain",
        1150.0,
        160.0,
        &[("amount", json!(0.012))],
    )
    .add(
        "vignette",
        "fx.vignette",
        1150.0,
        250.0,
        &[("amount", json!(0.5))],
    )
    .add(
        "bloom",
        "fx.bloom",
        1150.0,
        340.0,
        &[("amount", json!(0.25))],
    )
    .wire("paint", "material", "shard", "material")
    .wire("shard", "geometry", "cluster", "source")
    .wire("scatter", "effector", "cluster", "effector")
    .wire("cluster", "instances", "scene", "clones")
    .wire("sun", "light", "scene", "light")
    .drive("hue", "grade", "hue_shift")
    .drive("spin", "kaleido", "rotation")
    .drive("glitch", "pixelate", "cell_size")
    .effect("kaleido")
    .effect("grade")
    .effect("pixelate")
    .effect("grain")
    .effect("vignette")
    .effect("bloom");
    b.finish("Kaleido Grade", 20.0)
}

fn echoes() -> Document {
    let mut b = Build::new(
        &[
            ("distance", json!(10.0)),
            ("pitch", json!(60.0)),
            ("target_y", json!(0.0)),
        ],
        &[
            ("ambient_brightness", json!(0.0)),
            ("background", json!([0.0, 0.0, 0.0])),
        ],
    );
    b.add(
        "chip",
        "geometry.shape",
        0.0,
        0.0,
        &[
            ("shape", json!("cube")),
            ("width", json!(0.25)),
            ("height", json!(0.25)),
            ("depth", json!(0.25)),
        ],
    )
    .add(
        "hot",
        "material.pbr",
        0.0,
        96.0,
        &[
            ("base_color", json!([0.0, 0.0, 0.0])),
            ("emissive_color", json!([1.0, 0.6, 0.15])),
            ("emissive_strength", json!(8.0)),
        ],
    )
    .add(
        "ring",
        "clone.cloner",
        230.0,
        0.0,
        &[
            ("layout", json!("ring")),
            ("count", json!(12.0)),
            ("radius", json!(3.0)),
        ],
    )
    .add(
        "spin",
        "animation.lfo",
        0.0,
        200.0,
        &[
            ("shape", json!("saw")),
            ("frequency", json!(0.1)),
            ("minimum", json!(-180.0)),
            ("maximum", json!(180.0)),
        ],
    )
    .add(
        "swell",
        "animation.lfo",
        0.0,
        290.0,
        &[
            ("frequency", json!(0.07)),
            ("minimum", json!(1.0)),
            ("maximum", json!(3.8)),
        ],
    )
    .add(
        "trails",
        "fx.feedback",
        920.0,
        160.0,
        &[
            ("amount", json!(0.94)),
            ("zoom", json!(1.012)),
            ("rotation", json!(0.4)),
            ("hue_drift", json!(1.5)),
        ],
    )
    .add("bloom", "fx.bloom", 920.0, 250.0, &[("amount", json!(0.3))])
    .wire("hot", "material", "chip", "material")
    .wire("chip", "geometry", "ring", "source")
    .wire("ring", "instances", "scene", "clones")
    .drive("spin", "ring", "rotation_y")
    .drive("swell", "ring", "radius")
    .effect("trails")
    .effect("bloom");
    b.finish("Echoes", 30.0)
}

/// A star, three rings of planets and a belt of rock, each ring
/// turned by its own LFO. Every period divides the 40 s loop, so it is
/// seamless; the camera's auto-orbit makes one full turn per loop.
fn orrery() -> Document {
    let mut b = Build::new(
        &[
            ("distance", json!(14.5)),
            ("pitch", json!(26.0)),
            ("target_y", json!(0.6)),
            ("fov", json!(40.0)),
            ("auto_orbit", json!(9.0)),
        ],
        &[
            ("ambient_brightness", json!(12.0)),
            ("ambient_color", json!([0.5, 0.6, 1.0])),
            ("background", json!([0.004, 0.005, 0.012])),
        ],
    );
    b.add(
        "star",
        "geometry.shape",
        230.0,
        0.0,
        &[
            ("shape", json!("sphere")),
            ("radius", json!(1.1)),
            ("segments", json!(64.0)),
            ("rings", json!(48.0)),
            ("position_y", json!(1.0)),
        ],
    )
    .add(
        "corona",
        "material.pbr",
        0.0,
        0.0,
        &[
            ("base_color", json!([1.0, 0.55, 0.2])),
            ("emissive_color", json!([1.0, 0.5, 0.16])),
            ("emissive_strength", json!(14.0)),
            ("unlit", json!(true)),
        ],
    )
    .add(
        "starlight",
        "lighting.point",
        460.0,
        0.0,
        &[
            ("color", json!([1.0, 0.72, 0.45])),
            ("intensity", json!(6000000.0)),
            ("range", json!(40.0)),
            ("radius", json!(1.0)),
            ("position_x", json!(0.0)),
            ("position_y", json!(1.0)),
            ("position_z", json!(0.0)),
        ],
    );
    // (id, shape, size, colour, roughness, count, radius, seconds per orbit)
    let bodies: [(&str, &str, f64, [f64; 3], f64, f64, f64, f64); 4] = [
        (
            "inner",
            "sphere",
            0.2,
            [0.75, 0.32, 0.18],
            0.8,
            3.0,
            2.6,
            10.0,
        ),
        (
            "ocean",
            "sphere",
            0.36,
            [0.12, 0.42, 0.75],
            0.35,
            2.0,
            4.0,
            20.0,
        ),
        (
            "belt",
            "cube",
            0.07,
            [0.55, 0.5, 0.46],
            0.9,
            700.0,
            6.0,
            40.0,
        ),
        (
            "giant",
            "sphere",
            0.75,
            [0.85, 0.7, 0.48],
            0.6,
            1.0,
            8.6,
            -40.0,
        ),
    ];
    for (i, (id, shape, size, color, roughness, count, radius, period)) in
        bodies.into_iter().enumerate()
    {
        let y = 110.0 + i as f32 * 110.0;
        let body = format!("{id}_body");
        let surface = format!("{id}_surface");
        let orbit = format!("{id}_orbit");
        let mut shape_params = vec![("shape", json!(shape))];
        if shape == "cube" {
            shape_params.extend([
                ("width", json!(size)),
                ("height", json!(size)),
                ("depth", json!(size)),
            ]);
        } else {
            shape_params.extend([
                ("radius", json!(size)),
                ("segments", json!(48.0)),
                ("rings", json!(32.0)),
            ]);
        }
        let (low, high) = if period > 0.0 {
            (-180.0, 180.0)
        } else {
            (180.0, -180.0)
        };
        b.add(
            &surface,
            "material.pbr",
            0.0,
            y,
            &[
                ("base_color", json!(color)),
                ("roughness", json!(roughness)),
                ("metallic", json!(0.0)),
            ],
        )
        .add(&body, "geometry.shape", 230.0, y, &shape_params)
        .add(
            &orbit,
            "animation.lfo",
            230.0,
            y + 55.0,
            &[
                ("shape", json!("saw")),
                ("frequency", json!(1.0 / period.abs())),
                ("minimum", json!(low)),
                ("maximum", json!(high)),
            ],
        )
        .add(
            id,
            "clone.cloner",
            460.0,
            y,
            &[
                ("layout", json!("ring")),
                ("count", json!(count)),
                ("radius", json!(radius)),
                ("mode", json!("builtin")),
            ],
        )
        .wire(&surface, "material", &body, "material")
        .wire(&body, "geometry", id, "source")
        .drive(&orbit, id, "rotation_y")
        .wire(id, "instances", "scene", "clones");
    }
    b.add(
        "rubble",
        "effector.random",
        230.0,
        550.0,
        &[("jitter", json!(0.45)), ("scale_variation", json!(0.7))],
    )
    .add(
        "speck",
        "geometry.shape",
        0.0,
        550.0,
        &[
            ("shape", json!("cube")),
            ("width", json!(0.08)),
            ("height", json!(0.08)),
            ("depth", json!(0.08)),
        ],
    )
    .add(
        "scatter",
        "effector.random",
        230.0,
        650.0,
        &[("jitter", json!(9.0)), ("scale_variation", json!(0.6))],
    )
    .add(
        "starfield",
        "clone.cloner",
        460.0,
        550.0,
        &[
            ("layout", json!("sphere")),
            ("count", json!(1800.0)),
            ("radius", json!(30.0)),
            ("scale_x", json!(1.5)),
            ("scale_y", json!(1.5)),
            ("scale_z", json!(1.5)),
        ],
    )
    .add(
        "starshine",
        "material.pbr",
        0.0,
        650.0,
        &[
            ("base_color", json!([0.0, 0.0, 0.0])),
            ("emissive_color", json!([0.75, 0.82, 1.0])),
            ("emissive_strength", json!(3.0)),
        ],
    )
    .add("bloom", "fx.bloom", 920.0, 160.0, &[("amount", json!(0.3))])
    .add(
        "vignette",
        "fx.vignette",
        920.0,
        250.0,
        &[("amount", json!(0.5))],
    )
    .wire("corona", "material", "star", "material")
    .wire("star", "geometry", "scene", "geometry")
    .wire("starlight", "light", "scene", "light")
    .wire("rubble", "effector", "belt", "effector")
    .wire("starshine", "material", "speck", "material")
    .wire("speck", "geometry", "starfield", "source")
    .wire("scatter", "effector", "starfield", "effector")
    .wire("starfield", "instances", "scene", "clones")
    .effect("bloom")
    .effect("vignette");
    b.finish("Orrery", 40.0)
}

/// Streaks rushing past a camera that looks straight down a ring of
/// particles, smeared outwards by zooming feedback.
fn hyperspace() -> Document {
    let mut b = Build::new(
        &[
            ("distance", json!(4.0)),
            ("pitch", json!(85.0)),
            ("yaw", json!(0.0)),
            ("target_y", json!(0.0)),
            ("fov", json!(70.0)),
            ("auto_orbit", json!(20.0)),
        ],
        &[
            ("ambient_brightness", json!(0.0)),
            ("background", json!([0.0, 0.0, 0.01])),
        ],
    );
    b.add(
        "streaks",
        "particles.emitter",
        230.0,
        0.0,
        &[
            ("rate", json!(5000.0)),
            ("lifetime", json!(2.2)),
            ("shape", json!("ring")),
            ("emitter_size", json!(3.5)),
            ("speed", json!(20.0)),
            ("spread", json!(4.0)),
            ("gravity", json!(0.0)),
            ("drag", json!(0.0)),
            ("turbulence", json!(0.4)),
            ("size", json!(0.012)),
            ("size_end", json!(0.03)),
            ("color", json!([0.55, 0.75, 1.0])),
            ("color_end", json!([1.0, 0.45, 0.95])),
            ("brightness", json!(7.0)),
            ("position_y", json!(-36.0)),
        ],
    )
    .add(
        "dust",
        "particles.emitter",
        230.0,
        110.0,
        &[
            ("rate", json!(1500.0)),
            ("lifetime", json!(2.2)),
            ("shape", json!("ring")),
            ("emitter_size", json!(6.0)),
            ("speed", json!(18.0)),
            ("spread", json!(2.0)),
            ("gravity", json!(0.0)),
            ("drag", json!(0.0)),
            ("turbulence", json!(0.0)),
            ("size", json!(0.008)),
            ("size_end", json!(0.02)),
            ("color", json!([1.0, 1.0, 1.0])),
            ("color_end", json!([0.5, 0.8, 1.0])),
            ("brightness", json!(5.0)),
            ("position_y", json!(-36.0)),
            ("seed", json!(9.0)),
        ],
    )
    .add(
        "surge",
        "animation.lfo",
        0.0,
        200.0,
        &[
            ("frequency", json!(1.0 / 6.0)),
            ("minimum", json!(1.02)),
            ("maximum", json!(1.06)),
        ],
    )
    .add(
        "trails",
        "fx.feedback",
        920.0,
        160.0,
        &[
            ("amount", json!(0.75)),
            ("zoom", json!(1.04)),
            ("rotation", json!(0.5)),
            ("hue_drift", json!(1.5)),
        ],
    )
    .add(
        "bloom",
        "fx.bloom",
        920.0,
        250.0,
        &[("amount", json!(0.25))],
    )
    .add(
        "aberration",
        "fx.aberration",
        920.0,
        340.0,
        &[("amount", json!(0.006))],
    )
    .add(
        "vignette",
        "fx.vignette",
        920.0,
        430.0,
        &[("amount", json!(0.6))],
    )
    .wire("streaks", "particles", "scene", "particles")
    .wire("dust", "particles", "scene", "particles")
    .drive("surge", "trails", "zoom")
    .effect("trails")
    .effect("bloom")
    .effect("aberration")
    .effect("vignette");
    b.finish("Hyperspace", 18.0)
}

/// A night wood: a scattered grid of trunks in blue fog, fireflies drifting
/// between them and one warm lantern.
fn firefly_forest() -> Document {
    let mut b = Build::new(
        &[
            ("distance", json!(15.0)),
            ("pitch", json!(7.0)),
            ("target_y", json!(1.8)),
            ("fov", json!(50.0)),
            ("auto_orbit", json!(6.0)),
        ],
        &[
            ("ambient_brightness", json!(40.0)),
            ("ambient_color", json!([0.35, 0.5, 0.8])),
        ],
    );
    b.add(
        "trunk",
        "geometry.shape",
        230.0,
        0.0,
        &[
            ("shape", json!("cylinder")),
            ("radius", json!(0.14)),
            ("height", json!(7.0)),
            ("position_y", json!(3.5)),
        ],
    )
    .add(
        "bark",
        "material.pbr",
        0.0,
        0.0,
        &[
            ("base_color", json!([0.12, 0.1, 0.09])),
            ("roughness", json!(0.9)),
            ("metallic", json!(0.0)),
        ],
    )
    .add(
        "wild",
        "effector.random",
        0.0,
        110.0,
        &[
            ("seed", json!(4.0)),
            ("jitter", json!(0.9)),
            ("scale_variation", json!(0.4)),
        ],
    )
    .add(
        "trees",
        "clone.cloner",
        460.0,
        0.0,
        &[
            ("layout", json!("grid")),
            ("columns", json!(9.0)),
            ("rows", json!(1.0)),
            ("layers", json!(9.0)),
            ("spacing", json!(2.4)),
            ("mode", json!("builtin")),
            ("position_y", json!(-2.4)),
        ],
    )
    .add(
        "ground",
        "geometry.shape",
        230.0,
        220.0,
        &[
            ("shape", json!("plane")),
            ("width", json!(80.0)),
            ("depth", json!(80.0)),
        ],
    )
    .add(
        "moss",
        "material.pbr",
        0.0,
        220.0,
        &[
            ("base_color", json!([0.05, 0.07, 0.05])),
            ("roughness", json!(0.95)),
            ("metallic", json!(0.0)),
        ],
    )
    .add(
        "fireflies",
        "particles.emitter",
        230.0,
        330.0,
        &[
            ("rate", json!(90.0)),
            ("lifetime", json!(6.0)),
            ("shape", json!("box")),
            ("emitter_size", json!(16.0)),
            ("speed", json!(0.15)),
            ("spread", json!(180.0)),
            ("gravity", json!(0.05)),
            ("drag", json!(0.5)),
            ("turbulence", json!(1.6)),
            ("turbulence_scale", json!(0.4)),
            ("size", json!(0.07)),
            ("size_end", json!(0.03)),
            ("color", json!([1.0, 0.85, 0.35])),
            ("color_end", json!([0.55, 1.0, 0.3])),
            ("brightness", json!(12.0)),
            ("position_y", json!(1.6)),
            ("scale_y", json!(0.18)),
        ],
    )
    .add(
        "moon",
        "lighting.directional",
        460.0,
        220.0,
        &[
            ("intensity", json!(4000.0)),
            ("color", json!([0.55, 0.7, 1.0])),
            ("rotation_x", json!(-35.0)),
            ("rotation_y", json!(-120.0)),
        ],
    )
    .add(
        "lantern",
        "lighting.point",
        460.0,
        330.0,
        &[
            ("color", json!([1.0, 0.6, 0.25])),
            ("intensity", json!(500000.0)),
            ("range", json!(12.0)),
            ("position_x", json!(0.0)),
            ("position_y", json!(1.2)),
            ("position_z", json!(0.0)),
            ("shadows", json!(true)),
        ],
    )
    .add(
        "flicker",
        "signal.noise",
        230.0,
        440.0,
        &[
            ("speed", json!(3.0)),
            ("minimum", json!(8.0)),
            ("maximum", json!(13.0)),
        ],
    )
    .add(
        "air",
        "environment.atmosphere",
        460.0,
        440.0,
        &[
            ("fog", json!("exponential_squared")),
            ("fog_density", json!(0.07)),
            ("fog_color", json!([0.05, 0.08, 0.12])),
            ("sun_glow", json!(0.6)),
            ("sky_top", json!([0.01, 0.015, 0.04])),
            ("sky_horizon", json!([0.06, 0.09, 0.14])),
            ("sky_bottom", json!([0.02, 0.03, 0.04])),
        ],
    )
    .add(
        "bloom",
        "fx.bloom",
        920.0,
        160.0,
        &[("amount", json!(0.35))],
    )
    .add(
        "grade",
        "fx.grade",
        920.0,
        250.0,
        &[
            ("contrast", json!(1.1)),
            ("saturation", json!(1.1)),
            ("tint", json!([0.92, 1.0, 1.0])),
        ],
    )
    .add(
        "vignette",
        "fx.vignette",
        920.0,
        340.0,
        &[("amount", json!(0.5))],
    )
    .wire("bark", "material", "trunk", "material")
    .wire("trunk", "geometry", "trees", "source")
    .wire("wild", "effector", "trees", "effector")
    .wire("trees", "instances", "scene", "clones")
    .wire("moss", "material", "ground", "material")
    .wire("ground", "geometry", "scene", "geometry")
    .wire("fireflies", "particles", "scene", "particles")
    .wire("moon", "light", "scene", "light")
    .wire("lantern", "light", "scene", "light")
    .drive("flicker", "lantern", "range")
    .wire("air", "environment", "scene", "environment")
    .effect("bloom")
    .effect("grade")
    .effect("vignette");
    b.finish("Firefly Forest", 60.0)
}

/// The bundled model on a plinth under a spot light, filmed by a keyframed
/// camera that swings round and back on a 16 s loop.
fn showroom() -> Document {
    let mut b = Build::new(
        &[
            ("distance", json!(6.0)),
            ("pitch", json!(5.0)),
            ("yaw", json!(-40.0)),
            ("target_y", json!(1.4)),
            ("fov", json!(38.0)),
        ],
        &[
            ("ambient_brightness", json!(20.0)),
            ("background", json!([0.01, 0.01, 0.012])),
        ],
    );
    b.add(
        "boombox",
        "asset.boombox",
        230.0,
        0.0,
        &[("spin_speed", json!(0.0)), ("position_y", json!(1.6))],
    )
    .add(
        "plinth",
        "geometry.shape",
        230.0,
        110.0,
        &[
            ("shape", json!("cylinder")),
            ("radius", json!(1.5)),
            ("height", json!(0.6)),
            ("position_y", json!(0.3)),
        ],
    )
    .add(
        "plaster",
        "material.pbr",
        0.0,
        110.0,
        &[
            ("base_color", json!([0.75, 0.74, 0.72])),
            ("roughness", json!(0.55)),
            ("metallic", json!(0.0)),
        ],
    )
    .add(
        "floor",
        "geometry.shape",
        230.0,
        220.0,
        &[
            ("shape", json!("plane")),
            ("width", json!(60.0)),
            ("depth", json!(60.0)),
        ],
    )
    .add(
        "lacquer",
        "material.pbr",
        0.0,
        220.0,
        &[
            ("base_color", json!([0.02, 0.02, 0.025])),
            ("roughness", json!(0.12)),
            ("metallic", json!(0.0)),
            ("clearcoat", json!(1.0)),
        ],
    )
    .add(
        "key",
        "lighting.spot",
        460.0,
        0.0,
        &[
            ("intensity", json!(5000000.0)),
            ("color", json!([1.0, 0.9, 0.78])),
            ("inner_angle", json!(14.0)),
            ("outer_angle", json!(24.0)),
            ("range", json!(30.0)),
            ("position_y", json!(9.0)),
        ],
    )
    .add(
        "rim_left",
        "lighting.point",
        460.0,
        110.0,
        &[
            ("color", json!([1.0, 0.2, 0.55])),
            ("intensity", json!(900000.0)),
            ("range", json!(14.0)),
            ("position_x", json!(-4.0)),
            ("position_y", json!(2.6)),
            ("position_z", json!(-3.5)),
        ],
    )
    .add(
        "rim_right",
        "lighting.point",
        460.0,
        220.0,
        &[
            ("color", json!([0.2, 0.6, 1.0])),
            ("intensity", json!(900000.0)),
            ("range", json!(14.0)),
            ("position_x", json!(4.0)),
            ("position_y", json!(2.0)),
            ("position_z", json!(-3.0)),
        ],
    )
    .add(
        "air",
        "environment.atmosphere",
        460.0,
        330.0,
        &[
            ("fog_density", json!(0.05)),
            ("fog_color", json!([0.015, 0.015, 0.02])),
            ("sky", json!(false)),
        ],
    )
    .add(
        "bloom",
        "fx.bloom",
        920.0,
        160.0,
        &[("amount", json!(0.15))],
    )
    .add(
        "vignette",
        "fx.vignette",
        920.0,
        250.0,
        &[("amount", json!(0.5))],
    )
    .wire("boombox", "object", "scene", "model")
    .wire("plaster", "material", "plinth", "material")
    .wire("plinth", "geometry", "scene", "geometry")
    .wire("lacquer", "material", "floor", "material")
    .wire("floor", "geometry", "scene", "geometry")
    .wire("key", "light", "scene", "light")
    .wire("rim_left", "light", "scene", "light")
    .wire("rim_right", "light", "scene", "light")
    .wire("air", "environment", "scene", "environment")
    .effect("bloom")
    .effect("vignette")
    .keys("camera", "yaw", &[(0.0, -40.0), (8.0, 55.0), (16.0, -40.0)])
    .keys("camera", "pitch", &[(0.0, 5.0), (8.0, 18.0), (16.0, 5.0)])
    .keys(
        "camera",
        "distance",
        &[(0.0, 7.2), (4.0, 5.8), (8.0, 8.0), (12.0, 5.8), (16.0, 7.2)],
    );
    b.finish("Showroom", 16.0)
}

/// A starting point rather than a show: one sphere on a seamless grey
/// floor under a soft key, a cool fill and a warm rim, with gentle haze and a
/// slowly turning camera. Swap the sphere for your own model or geometry.
fn studio() -> Document {
    let mut b = Build::new(
        &[
            ("distance", json!(7.5)),
            ("pitch", json!(12.0)),
            ("yaw", json!(-28.0)),
            ("target_y", json!(1.0)),
            ("fov", json!(35.0)),
            ("auto_orbit", json!(6.0)),
        ],
        &[
            ("ambient_brightness", json!(150.0)),
            ("ambient_color", json!([0.8, 0.85, 1.0])),
            ("background", json!([0.035, 0.036, 0.04])),
        ],
    );
    b.add(
        "subject",
        "geometry.shape",
        230.0,
        0.0,
        &[
            ("shape", json!("sphere")),
            ("radius", json!(1.0)),
            ("segments", json!(96)),
            ("rings", json!(64)),
            ("position_y", json!(1.0)),
        ],
    )
    .add(
        "surface",
        "material.pbr",
        0.0,
        0.0,
        &[
            ("base_color", json!([0.86, 0.85, 0.82])),
            ("metallic", json!(0.0)),
            ("roughness", json!(0.32)),
            ("clearcoat", json!(0.6)),
        ],
    )
    .add(
        "floor",
        "geometry.shape",
        230.0,
        110.0,
        &[
            ("shape", json!("plane")),
            ("width", json!(80.0)),
            ("depth", json!(80.0)),
        ],
    )
    .add(
        "floor_paint",
        "material.pbr",
        0.0,
        110.0,
        &[
            ("base_color", json!([0.24, 0.24, 0.25])),
            ("metallic", json!(0.0)),
            ("roughness", json!(0.6)),
        ],
    )
    .add(
        "key",
        "lighting.spot",
        460.0,
        0.0,
        &[
            ("intensity", json!(4200000.0)),
            ("color", json!([1.0, 0.95, 0.88])),
            ("inner_angle", json!(14.0)),
            ("outer_angle", json!(40.0)),
            ("range", json!(30.0)),
            ("position_x", json!(-1.2)),
            ("position_y", json!(7.0)),
            ("position_z", json!(4.0)),
            ("rotation_x", json!(-60.0)),
        ],
    )
    .add(
        "fill",
        "lighting.point",
        460.0,
        110.0,
        &[
            ("color", json!([0.62, 0.74, 1.0])),
            ("intensity", json!(500000.0)),
            ("range", json!(16.0)),
            ("position_x", json!(5.0)),
            ("position_y", json!(2.5)),
            ("position_z", json!(4.0)),
        ],
    )
    .add(
        "rim",
        "lighting.point",
        460.0,
        220.0,
        &[
            ("color", json!([1.0, 0.72, 0.45])),
            ("intensity", json!(1100000.0)),
            ("range", json!(14.0)),
            ("position_x", json!(-1.5)),
            ("position_y", json!(3.0)),
            ("position_z", json!(-4.0)),
        ],
    )
    .add(
        "air",
        "environment.atmosphere",
        460.0,
        330.0,
        &[
            ("fog_density", json!(0.035)),
            ("fog_color", json!([0.05, 0.052, 0.06])),
            ("sky_top", json!([0.03, 0.032, 0.04])),
            ("sky_horizon", json!([0.09, 0.09, 0.1])),
            ("sky_bottom", json!([0.03, 0.03, 0.033])),
            ("sun_glow", json!(0.0)),
        ],
    )
    .add(
        "bloom",
        "fx.bloom",
        920.0,
        160.0,
        &[("amount", json!(0.08))],
    )
    .add(
        "vignette",
        "fx.vignette",
        920.0,
        250.0,
        &[("amount", json!(0.35))],
    )
    .wire("surface", "material", "subject", "material")
    .wire("subject", "geometry", "scene", "geometry")
    .wire("floor_paint", "material", "floor", "material")
    .wire("floor", "geometry", "scene", "geometry")
    .wire("key", "light", "scene", "light")
    .wire("fill", "light", "scene", "light")
    .wire("rim", "light", "scene", "light")
    .wire("air", "environment", "scene", "environment")
    .effect("bloom")
    .effect("vignette");
    b.finish("Studio", 12.0)
}

/// A solid block of 512 cubes opens into a lattice, turns, bursts
/// and folds back, all on the timeline: select the Cloner, the Random
/// Effector or the camera to see their keys.
fn unfold() -> Document {
    let mut b = Build::new(
        &[
            ("distance", json!(9.0)),
            ("pitch", json!(22.0)),
            ("yaw", json!(30.0)),
            ("target_y", json!(1.3)),
            ("fov", json!(42.0)),
        ],
        &[
            ("ambient_brightness", json!(80.0)),
            ("background", json!([0.012, 0.013, 0.018])),
        ],
    );
    b.add(
        "cell",
        "geometry.shape",
        0.0,
        0.0,
        &[
            ("shape", json!("cube")),
            ("width", json!(0.27)),
            ("height", json!(0.27)),
            ("depth", json!(0.27)),
        ],
    )
    .add(
        "enamel",
        "material.pbr",
        0.0,
        110.0,
        &[
            ("base_color", json!([0.92, 0.93, 0.95])),
            ("metallic", json!(0.1)),
            ("roughness", json!(0.35)),
            ("emissive_color", json!([1.0, 0.45, 0.15])),
            ("emissive_strength", json!(0.4)),
        ],
    )
    .add(
        "burst",
        "effector.random",
        0.0,
        220.0,
        &[("seed", json!(11.0)), ("jitter", json!(0.0))],
    )
    .add(
        "block",
        "clone.cloner",
        230.0,
        0.0,
        &[
            ("layout", json!("grid")),
            ("columns", json!(8.0)),
            ("rows", json!(8.0)),
            ("layers", json!(8.0)),
            ("spacing", json!(0.3)),
            ("mode", json!("builtin")),
        ],
    )
    .add(
        "sun",
        "lighting.directional",
        460.0,
        220.0,
        &[
            ("intensity", json!(7000.0)),
            ("color", json!([1.0, 0.92, 0.82])),
        ],
    )
    .add("bloom", "fx.bloom", 920.0, 160.0, &[("amount", json!(0.2))])
    .add(
        "vignette",
        "fx.vignette",
        920.0,
        250.0,
        &[("amount", json!(0.45))],
    )
    .wire("enamel", "material", "cell", "material")
    .wire("cell", "geometry", "block", "source")
    .wire("burst", "effector", "block", "effector")
    .wire("block", "instances", "scene", "clones")
    .wire("sun", "light", "scene", "light")
    .effect("bloom")
    .effect("vignette")
    .keys(
        "block",
        "spacing",
        &[
            (0.0, 0.3),
            (1.5, 0.3),
            (4.0, 0.78),
            (9.5, 0.78),
            (12.0, 0.3),
        ],
    )
    .keys("block", "rotation_y", &[(4.0, 0.0), (6.5, 90.0)])
    .keys("burst", "jitter", &[(6.5, 0.0), (7.8, 2.2), (9.0, 0.0)])
    .keys(
        "enamel",
        "emissive_strength",
        &[(6.5, 0.4), (7.8, 6.0), (9.0, 0.4)],
    )
    .keys(
        "camera",
        "distance",
        &[(0.0, 8.0), (4.0, 12.5), (9.5, 12.5), (12.0, 8.0)],
    )
    .keys(
        "camera",
        "target_y",
        &[(0.0, 1.3), (4.0, 3.2), (9.5, 3.2), (12.0, 1.3)],
    )
    .keys("camera", "yaw", &[(0.0, 30.0), (6.0, 60.0), (12.0, 30.0)]);
    b.finish("Unfold", 12.0)
}

/// Two counter-turning helices of light seen from inside, so they read as
/// an endless tunnel falling away into fog.
fn vortex() -> Document {
    let mut b = Build::new(
        &[
            ("distance", json!(14.0)),
            ("pitch", json!(85.0)),
            ("target_y", json!(-12.0)),
            ("fov", json!(75.0)),
            ("auto_orbit", json!(30.0)),
        ],
        &[
            ("ambient_brightness", json!(0.0)),
            ("background", json!([0.0, 0.0, 0.0])),
        ],
    );
    for (i, (id, radius, emissive, spin)) in [
        ("outer", 2.6, [1.0, 0.18, 0.6], (-180.0, 180.0)),
        ("inner", 1.9, [0.15, 0.65, 1.0], (180.0, -180.0)),
    ]
    .into_iter()
    .enumerate()
    {
        let y = i as f32 * 220.0;
        let streak = format!("{id}_streak");
        let glow = format!("{id}_glow");
        let turn = format!("{id}_turn");
        b.add(
            &streak,
            "geometry.shape",
            0.0,
            y,
            &[
                ("shape", json!("cube")),
                ("width", json!(0.05)),
                ("height", json!(0.5)),
                ("depth", json!(0.05)),
            ],
        )
        .add(
            &glow,
            "material.pbr",
            0.0,
            y + 110.0,
            &[
                ("base_color", json!([0.0, 0.0, 0.0])),
                ("emissive_color", json!(emissive)),
                ("emissive_strength", json!(3.5)),
            ],
        )
        .add(
            &turn,
            "animation.lfo",
            230.0,
            y + 110.0,
            &[
                ("shape", json!("saw")),
                ("frequency", json!(0.25)),
                ("minimum", json!(spin.0)),
                ("maximum", json!(spin.1)),
            ],
        )
        .add(
            id,
            "clone.cloner",
            230.0,
            y,
            &[
                ("layout", json!("spiral")),
                ("count", json!(3000.0)),
                ("radius", json!(radius)),
                ("height", json!(60.0)),
                ("turns", json!(48.0)),
            ],
        )
        .wire(&glow, "material", &streak, "material")
        .wire(&streak, "geometry", id, "source")
        .wire("ripple", "effector", id, "effector")
        .drive(&turn, id, "rotation_y")
        .wire(id, "instances", "scene", "clones");
    }
    b.add(
        "ripple",
        "effector.noise",
        0.0,
        440.0,
        &[
            ("amplitude", json!(0.25)),
            ("scale", json!(0.35)),
            ("speed", json!(0.8)),
            ("scale_amount", json!(0.6)),
        ],
    )
    .add(
        "air",
        "environment.atmosphere",
        460.0,
        300.0,
        &[
            ("fog_density", json!(0.05)),
            ("fog_color", json!([0.01, 0.0, 0.03])),
            ("sky", json!(false)),
        ],
    )
    .add(
        "trails",
        "fx.feedback",
        920.0,
        160.0,
        &[
            ("amount", json!(0.6)),
            ("zoom", json!(0.985)),
            ("rotation", json!(-1.5)),
        ],
    )
    .add(
        "bloom",
        "fx.bloom",
        920.0,
        250.0,
        &[("amount", json!(0.35))],
    )
    .add(
        "aberration",
        "fx.aberration",
        920.0,
        340.0,
        &[("amount", json!(0.01))],
    )
    .add(
        "vignette",
        "fx.vignette",
        920.0,
        430.0,
        &[("amount", json!(0.55))],
    )
    .wire("air", "environment", "scene", "environment")
    .effect("trails")
    .effect("bloom")
    .effect("aberration")
    .effect("vignette");
    b.finish("Vortex", 12.0)
}

/// Two rings of bars and a core that dance to sound: bass lifts the outer
/// ring, treble the inner one, the level swells the core and each beat
/// flares the bloom. A slow idle wave keeps it moving with no sound: pick
/// a source (Test beat, a file or the microphone) in the transport.
fn pulse() -> Document {
    let mut b = Build::new(
        &[
            ("distance", json!(13.5)),
            ("pitch", json!(34.0)),
            ("target_y", json!(0.8)),
            ("fov", json!(42.0)),
            ("auto_orbit", json!(10.0)),
        ],
        &[
            ("ambient_brightness", json!(20.0)),
            ("background", json!([0.006, 0.005, 0.012])),
        ],
    );
    for (i, (id, count, radius, emissive, spin, band, period)) in [
        (
            "outer",
            96.0,
            4.2,
            [1.0, 0.2, 0.55],
            (-180.0, 180.0),
            "bass",
            18.0,
        ),
        (
            "inner",
            64.0,
            2.8,
            [0.2, 0.7, 1.0],
            (180.0, -180.0),
            "treble",
            12.0,
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let y = i as f32 * 330.0;
        let bar = format!("{id}_bar");
        let glow = format!("{id}_glow");
        let turn = format!("{id}_turn");
        let lift = format!("{id}_lift");
        b.add(
            &bar,
            "geometry.shape",
            230.0,
            y,
            &[
                ("shape", json!("cube")),
                ("width", json!(0.09)),
                ("height", json!(2.0)),
                ("depth", json!(0.09)),
            ],
        )
        .add(
            &glow,
            "material.pbr",
            0.0,
            y,
            &[
                ("base_color", json!([0.05, 0.05, 0.06])),
                ("emissive_color", json!(emissive)),
                ("emissive_strength", json!(3.0)),
                ("roughness", json!(0.3)),
            ],
        )
        .add(
            band,
            "input.audio",
            0.0,
            y + 110.0,
            &[
                ("band", json!(band)),
                ("minimum", json!(0.0)),
                ("maximum", json!(1.8)),
            ],
        )
        .add(
            &lift,
            "signal.math",
            230.0,
            y + 110.0,
            &[("operation", json!("add"))],
        )
        .add(
            &turn,
            "animation.lfo",
            230.0,
            y + 220.0,
            &[
                ("shape", json!("saw")),
                ("frequency", json!(1.0 / period)),
                ("minimum", json!(spin.0)),
                ("maximum", json!(spin.1)),
            ],
        )
        .add(
            id,
            "clone.cloner",
            460.0,
            y,
            &[
                ("layout", json!("ring")),
                ("count", json!(count)),
                ("radius", json!(radius)),
                ("position_y", json!(0.0)),
            ],
        )
        .wire(&glow, "material", &bar, "material")
        .wire(&bar, "geometry", id, "source")
        .wire("variety", "effector", id, "effector")
        .drive("idle", &lift, "a")
        .drive(band, &lift, "b")
        .drive(&lift, id, "scale_y")
        .drive(&turn, id, "rotation_y")
        .wire(id, "instances", "scene", "clones");
    }
    b.add(
        "idle",
        "animation.lfo",
        0.0,
        660.0,
        &[
            ("frequency", json!(0.25)),
            ("minimum", json!(0.3)),
            ("maximum", json!(0.8)),
        ],
    )
    .add(
        "variety",
        "effector.random",
        230.0,
        660.0,
        &[
            ("seed", json!(5.0)),
            ("jitter", json!(0.0)),
            ("scale_variation", json!(0.5)),
        ],
    )
    .add(
        "core",
        "geometry.shape",
        460.0,
        660.0,
        &[
            ("shape", json!("sphere")),
            ("radius", json!(0.8)),
            ("segments", json!(64.0)),
            ("rings", json!(48.0)),
            ("position_y", json!(1.3)),
        ],
    )
    .add(
        "pearl",
        "material.pbr",
        230.0,
        770.0,
        &[
            ("base_color", json!([0.9, 0.9, 1.0])),
            ("emissive_color", json!([0.85, 0.6, 1.0])),
            ("emissive_strength", json!(2.0)),
            ("metallic", json!(0.0)),
            ("roughness", json!(0.25)),
        ],
    )
    .add(
        "level",
        "input.audio",
        0.0,
        770.0,
        &[
            ("band", json!("level")),
            ("minimum", json!(1.0)),
            ("maximum", json!(1.5)),
        ],
    )
    .add(
        "beat",
        "input.audio",
        0.0,
        880.0,
        &[
            ("band", json!("beat")),
            ("minimum", json!(0.25)),
            ("maximum", json!(0.8)),
        ],
    )
    .add(
        "floor",
        "geometry.shape",
        460.0,
        880.0,
        &[
            ("shape", json!("plane")),
            ("width", json!(40.0)),
            ("depth", json!(40.0)),
        ],
    )
    .add(
        "gloss",
        "material.pbr",
        230.0,
        880.0,
        &[
            ("base_color", json!([0.02, 0.02, 0.025])),
            ("roughness", json!(0.15)),
            ("metallic", json!(0.0)),
            ("clearcoat", json!(1.0)),
        ],
    )
    .add(
        "glow_light",
        "lighting.point",
        460.0,
        990.0,
        &[
            ("color", json!([0.85, 0.55, 1.0])),
            ("intensity", json!(1200000.0)),
            ("range", json!(14.0)),
            ("position_y", json!(1.3)),
        ],
    )
    .add(
        "bloom",
        "fx.bloom",
        920.0,
        160.0,
        &[("amount", json!(0.25))],
    )
    .add(
        "vignette",
        "fx.vignette",
        920.0,
        250.0,
        &[("amount", json!(0.5))],
    )
    .wire("pearl", "material", "core", "material")
    .wire("core", "geometry", "scene", "geometry")
    .drive("level", "core", "scale_x")
    .drive("level", "core", "scale_y")
    .drive("level", "core", "scale_z")
    .drive("beat", "bloom", "amount")
    .wire("gloss", "material", "floor", "material")
    .wire("floor", "geometry", "scene", "geometry")
    .wire("glow_light", "light", "scene", "light")
    .effect("bloom")
    .effect("vignette");
    b.finish("Pulse", 36.0)
}

/// A slowly churning ball of lava: a noise pattern on the emissive channel
/// glows through a noise-deformed crust, and embers rise off it.
fn molten() -> Document {
    let mut b = Build::new(
        &[
            ("distance", json!(9.0)),
            ("pitch", json!(10.0)),
            ("target_y", json!(1.6)),
            ("fov", json!(40.0)),
            ("auto_orbit", json!(12.0)),
        ],
        &[
            ("ambient_brightness", json!(15.0)),
            ("background", json!([0.01, 0.005, 0.004])),
        ],
    );
    b.add(
        "cracks",
        "texture.pattern",
        0.0,
        0.0,
        &[
            ("pattern", json!("noise")),
            ("repeat", json!(12.0)),
            ("color_a", json!([1.0, 0.5, 0.1])),
            ("color_b", json!([0.0, 0.0, 0.0])),
        ],
    )
    .add(
        "lava",
        "material.pbr",
        230.0,
        0.0,
        &[
            ("base_color", json!([0.02, 0.015, 0.015])),
            ("metallic", json!(0.0)),
            ("roughness", json!(0.45)),
            ("emissive_color", json!([1.0, 0.6, 0.3])),
            ("emissive_strength", json!(5.0)),
        ],
    )
    .add(
        "ball",
        "geometry.shape",
        460.0,
        0.0,
        &[
            ("shape", json!("sphere")),
            ("radius", json!(1.5)),
            ("segments", json!(128.0)),
            ("rings", json!(96.0)),
            ("position_y", json!(1.6)),
        ],
    )
    .add(
        "churn",
        "deform.noise",
        690.0,
        0.0,
        &[
            ("amplitude", json!(0.3)),
            ("scale", json!(1.3)),
            ("speed", json!(0.35)),
        ],
    )
    .add(
        "heat",
        "signal.noise",
        0.0,
        110.0,
        &[
            ("speed", json!(0.6)),
            ("minimum", json!(2.0)),
            ("maximum", json!(4.0)),
        ],
    )
    .add(
        "embers",
        "particles.emitter",
        460.0,
        110.0,
        &[
            ("rate", json!(500.0)),
            ("lifetime", json!(3.5)),
            ("shape", json!("sphere")),
            ("emitter_size", json!(1.6)),
            ("speed", json!(0.4)),
            ("spread", json!(60.0)),
            ("gravity", json!(0.9)),
            ("drag", json!(0.6)),
            ("turbulence", json!(1.4)),
            ("size", json!(0.035)),
            ("size_end", json!(0.0)),
            ("color", json!([1.0, 0.7, 0.3])),
            ("color_end", json!([1.0, 0.15, 0.05])),
            ("brightness", json!(6.0)),
            ("position_y", json!(1.6)),
        ],
    )
    .add(
        "glow",
        "lighting.point",
        460.0,
        220.0,
        &[
            ("color", json!([1.0, 0.45, 0.15])),
            ("intensity", json!(1200000.0)),
            ("range", json!(14.0)),
            ("position_y", json!(1.6)),
        ],
    )
    .add(
        "ground",
        "geometry.shape",
        460.0,
        330.0,
        &[
            ("shape", json!("plane")),
            ("width", json!(40.0)),
            ("depth", json!(40.0)),
        ],
    )
    .add(
        "basalt",
        "material.pbr",
        230.0,
        330.0,
        &[
            ("base_color", json!([0.05, 0.045, 0.045])),
            ("roughness", json!(0.75)),
            ("metallic", json!(0.0)),
        ],
    )
    .add(
        "smoke",
        "environment.atmosphere",
        460.0,
        440.0,
        &[
            ("fog_density", json!(0.06)),
            ("fog_color", json!([0.06, 0.025, 0.015])),
            ("sky", json!(false)),
        ],
    )
    .add("bloom", "fx.bloom", 920.0, 160.0, &[("amount", json!(0.3))])
    .add(
        "grade",
        "fx.grade",
        920.0,
        250.0,
        &[("contrast", json!(1.15)), ("saturation", json!(1.1))],
    )
    .add(
        "vignette",
        "fx.vignette",
        920.0,
        340.0,
        &[("amount", json!(0.55))],
    )
    .wire("cracks", "texture", "lava", "emissive_texture")
    .wire("lava", "material", "ball", "material")
    .wire("ball", "geometry", "churn", "source")
    .wire("churn", "geometry", "scene", "geometry")
    .drive("heat", "lava", "emissive_strength")
    .wire("embers", "particles", "scene", "particles")
    .wire("glow", "light", "scene", "light")
    .wire("basalt", "material", "ground", "material")
    .wire("ground", "geometry", "scene", "geometry")
    .wire("smoke", "environment", "scene", "environment")
    .effect("bloom")
    .effect("grade")
    .effect("vignette");
    b.finish("Molten", 30.0)
}

/// Every way the Cloner lays copies out beyond the basic shapes: sparks on
/// a torus's surface, a winding path of turning tiles, a scattered cloud of
/// motes, and a ring whose every copy is a whole line of cubes.
fn clone_garden() -> Document {
    let mut b = Build::new(
        &[
            ("distance", json!(16.0)),
            ("pitch", json!(24.0)),
            ("target_y", json!(1.5)),
            ("auto_orbit", json!(5.0)),
        ],
        &[("ambient_brightness", json!(120.0))],
    );
    b.add(
        "donut",
        "geometry.shape",
        0.0,
        0.0,
        &[
            ("shape", json!("torus")),
            ("position_y", json!(1.5)),
            ("rotation_x", json!(70.0)),
            ("scale_x", json!(1.6)),
            ("scale_y", json!(1.6)),
            ("scale_z", json!(1.6)),
        ],
    )
    .add(
        "spark",
        "geometry.shape",
        0.0,
        110.0,
        &[
            ("shape", json!("sphere")),
            ("scale_x", json!(0.07)),
            ("scale_y", json!(0.07)),
            ("scale_z", json!(0.07)),
        ],
    )
    .add(
        "glow",
        "material.pbr",
        0.0,
        220.0,
        &[
            ("base_color", json!([0.0, 0.0, 0.0])),
            ("emissive_color", json!([0.3, 0.8, 1.0])),
            ("emissive_strength", json!(6.0)),
        ],
    )
    .add(
        "sparks",
        "clone.cloner",
        230.0,
        0.0,
        &[("layout", json!("surface")), ("count", json!(900.0))],
    )
    .add(
        "tile",
        "geometry.shape",
        0.0,
        330.0,
        &[
            ("shape", json!("cube")),
            ("width", json!(0.5)),
            ("height", json!(0.08)),
            ("depth", json!(0.5)),
        ],
    )
    .add(
        "trail",
        "clone.cloner",
        230.0,
        200.0,
        &[
            ("layout", json!("path")),
            ("count", json!(40.0)),
            (
                "points",
                json!("-6 0.5 -4, -3 2 -5, 0 0.5 -4, 3 2 -5, 6 0.5 -4"),
            ),
            ("step_rotation", json!(9.0)),
        ],
    )
    .add(
        "mote",
        "geometry.shape",
        0.0,
        440.0,
        &[
            ("shape", json!("cone")),
            ("scale_x", json!(0.12)),
            ("scale_y", json!(0.12)),
            ("scale_z", json!(0.12)),
        ],
    )
    .add(
        "motes",
        "clone.cloner",
        230.0,
        400.0,
        &[
            ("layout", json!("scatter")),
            ("count", json!(300.0)),
            ("width", json!(14.0)),
            ("height", json!(5.0)),
            ("depth", json!(10.0)),
        ],
    )
    .add(
        "block",
        "geometry.shape",
        0.0,
        550.0,
        &[
            ("shape", json!("cube")),
            ("width", json!(0.22)),
            ("height", json!(0.22)),
            ("depth", json!(0.22)),
        ],
    )
    .add(
        "bar",
        "clone.cloner",
        230.0,
        600.0,
        &[
            ("layout", json!("line")),
            ("count", json!(5.0)),
            ("length", json!(1.2)),
            ("step_scale", json!(0.1)),
        ],
    )
    .add(
        "crown",
        "clone.cloner",
        460.0,
        600.0,
        &[
            ("layout", json!("ring")),
            ("count", json!(16.0)),
            ("radius", json!(5.5)),
            ("step_rotation", json!(22.5)),
            ("position_y", json!(-0.6)),
        ],
    )
    .wire("donut", "geometry", "scene", "geometry")
    .wire("glow", "material", "spark", "material")
    .wire("spark", "geometry", "sparks", "source")
    .wire("donut", "geometry", "sparks", "surface")
    .wire("sparks", "instances", "scene", "clones")
    .wire("tile", "geometry", "trail", "source")
    .wire("trail", "instances", "scene", "clones")
    .wire("mote", "geometry", "motes", "source")
    .wire("motes", "instances", "scene", "clones")
    .wire("block", "geometry", "bar", "source")
    .wire("bar", "instances", "crown", "clones")
    .wire("crown", "instances", "scene", "clones");
    b.finish("Clone Garden", 30.0)
}

/// The shipped examples: the showcases in gallery order (the first is the
/// default composition), then the node examples in registry order.
pub fn examples() -> Vec<Example> {
    let mut examples = vec![
        Example::showcase("first-composition", "First Composition", Document::demo()),
        Example::showcase("studio", "Studio", studio()),
        Example::showcase("vortex", "Vortex", vortex()),
        Example::showcase("orrery", "Orrery", orrery()),
        Example::showcase("firefly-forest", "Firefly Forest", firefly_forest()),
        Example::showcase("showroom", "Showroom", showroom()).featuring("asset.boombox", "boombox"),
        Example::showcase("unfold", "Unfold", unfold()).featuring("clone.cloner", "block"),
        Example::showcase("pulse", "Pulse", pulse()),
        Example::showcase("hyperspace", "Hyperspace", hyperspace())
            .featuring("particles.emitter", "streaks"),
        Example::showcase("molten", "Molten", molten()).featuring("deform.noise", "churn"),
        Example::showcase(
            "particle-fountain",
            "Particle Fountain",
            particle_fountain(),
        ),
        Example::showcase("light-rig", "Light Rig", light_rig()),
        Example::showcase("type-specimen", "Type Specimen", type_specimen()),
        Example::showcase("kaleido-grade", "Kaleido Grade", kaleido_grade()),
        Example::showcase("echoes", "Echoes", echoes()).featuring("fx.feedback", "trails"),
        Example::showcase("clone-garden", "Clone Garden", clone_garden()),
    ];
    examples.extend(node_examples::all());
    examples
}
