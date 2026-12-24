//! Example projects, one per capability, shipped with the editor. Built
//! here rather than as JSON files so every example is validated and
//! projected by the test suite whenever the schema changes.

use serde::Serialize;
use serde_json::{Value, json};

use crate::{Document, Edge, FORMAT_VERSION, Node};

#[derive(Clone, Debug, Serialize)]
pub struct Example {
    pub slug: &'static str,
    pub title: &'static str,
    pub document: Document,
}

struct Build {
    nodes: Vec<Node>,
    edges: Vec<Edge>,
}

impl Build {
    /// Every example renders through a Scene, an Orbit Camera and an Output.
    fn new(camera: &[(&str, Value)], scene: &[(&str, Value)]) -> Self {
        let mut build = Self {
            nodes: Vec::new(),
            edges: Vec::new(),
        };
        build
            .add("scene", "scene.compose", 690.0, 40.0, scene)
            .add("camera", "camera.orbit", 690.0, 330.0, camera)
            .add("output", "render.output", 920.0, 40.0, &[])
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

    fn wire(&mut self, from: &str, from_port: &str, to: &str, to_port: &str) -> &mut Self {
        self.edges.push(Edge::new(from, from_port, to, to_port));
        self
    }

    /// A modifier driving a number parameter.
    fn drive(&mut self, from: &str, to: &str, parameter: &str) -> &mut Self {
        self.wire(from, "value", to, parameter)
    }

    fn effect(&mut self, id: &str) -> &mut Self {
        self.wire(id, "effect", "output", "effects")
    }

    fn finish(&mut self, name: &str, duration: f32) -> Document {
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
            tracks: Vec::new(),
            timeline: Some(crate::Timeline { duration }),
        }
    }
}

fn particle_fountain() -> Document {
    let mut b = Build::new(
        &[
            ("distance", json!(15.0)),
            ("pitch", json!(10.0)),
            ("target_y", json!(2.5)),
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

fn signal_garden() -> Document {
    let mut b = Build::new(
        &[
            ("distance", json!(13.0)),
            ("pitch", json!(18.0)),
            ("target_y", json!(1.0)),
        ],
        &[("ambient_brightness", json!(40.0))],
    );
    b.add(
        "cube",
        "geometry.shape",
        0.0,
        0.0,
        &[
            ("shape", json!("cube")),
            ("width", json!(0.14)),
            ("height", json!(0.14)),
            ("depth", json!(0.14)),
        ],
    )
    .add(
        "skin",
        "material.pbr",
        0.0,
        96.0,
        &[
            ("base_color", json!([0.15, 0.2, 0.25])),
            ("emissive_color", json!([0.2, 0.9, 0.8])),
            ("metallic", json!(0.8)),
            ("roughness", json!(0.3)),
        ],
    )
    .add(
        "helix",
        "clone.cloner",
        230.0,
        0.0,
        &[
            ("layout", json!("spiral")),
            ("count", json!(420.0)),
            ("radius", json!(2.5)),
            ("height", json!(5.0)),
            ("turns", json!(6.0)),
            ("mode", json!("builtin")),
        ],
    )
    .add(
        "breath",
        "animation.lfo",
        0.0,
        200.0,
        &[
            ("frequency", json!(0.15)),
            ("minimum", json!(1.5)),
            ("maximum", json!(3.5)),
        ],
    )
    .add(
        "turn",
        "animation.lfo",
        0.0,
        290.0,
        &[
            ("shape", json!("saw")),
            ("frequency", json!(0.05)),
            ("minimum", json!(-180.0)),
            ("maximum", json!(180.0)),
        ],
    )
    .add(
        "wander",
        "signal.noise",
        0.0,
        380.0,
        &[("speed", json!(0.4))],
    )
    .add(
        "glow",
        "signal.math",
        230.0,
        380.0,
        &[("operation", json!("multiply")), ("b", json!(6.0))],
    )
    .add(
        "orbit_x",
        "animation.lfo",
        230.0,
        200.0,
        &[
            ("frequency", json!(0.1)),
            ("minimum", json!(-4.0)),
            ("maximum", json!(4.0)),
        ],
    )
    .add(
        "orbit_z",
        "animation.lfo",
        230.0,
        290.0,
        &[
            ("frequency", json!(0.1)),
            ("phase", json!(0.25)),
            ("minimum", json!(-4.0)),
            ("maximum", json!(4.0)),
        ],
    )
    .add(
        "lamp",
        "lighting.point",
        460.0,
        200.0,
        &[
            ("color", json!([1.0, 0.45, 0.2])),
            ("intensity", json!(900000.0)),
            ("range", json!(16.0)),
            ("position_y", json!(2.0)),
        ],
    )
    .add(
        "sun",
        "lighting.directional",
        460.0,
        300.0,
        &[("intensity", json!(2500.0))],
    )
    .add(
        "bloom",
        "fx.bloom",
        920.0,
        160.0,
        &[("amount", json!(0.25))],
    )
    .wire("skin", "material", "cube", "material")
    .wire("cube", "geometry", "helix", "source")
    .wire("helix", "instances", "scene", "clones")
    .drive("breath", "helix", "radius")
    .drive("turn", "helix", "rotation_y")
    .drive("wander", "glow", "a")
    .drive("glow", "skin", "emissive_strength")
    .drive("orbit_x", "lamp", "position_x")
    .drive("orbit_z", "lamp", "position_z")
    .wire("lamp", "light", "scene", "light")
    .wire("sun", "light", "scene", "light")
    .effect("bloom");
    b.finish("Signal Garden", 20.0)
}

fn bass_bloom() -> Document {
    let mut b = Build::new(
        &[("distance", json!(12.0)), ("auto_orbit", json!(8.0))],
        &[("ambient_brightness", json!(60.0))],
    );
    b.add(
        "bead",
        "geometry.shape",
        0.0,
        0.0,
        &[
            ("shape", json!("sphere")),
            ("radius", json!(0.5)),
            ("segments", json!(12.0)),
            ("rings", json!(8.0)),
        ],
    )
    .add(
        "skin",
        "material.pbr",
        0.0,
        96.0,
        &[
            ("base_color", json!([0.9, 0.35, 0.5])),
            ("emissive_color", json!([1.0, 0.3, 0.6])),
            ("metallic", json!(0.2)),
            ("roughness", json!(0.4)),
        ],
    )
    .add(
        "flow",
        "effector.noise",
        0.0,
        200.0,
        &[("amplitude", json!(0.3)), ("speed", json!(0.8))],
    )
    .add(
        "swarm",
        "clone.cloner",
        230.0,
        0.0,
        &[
            ("layout", json!("sphere")),
            ("animate", json!("on")),
            ("count", json!(3000.0)),
            ("radius", json!(3.4)),
            ("auto_size", json!(true)),
        ],
    )
    .add(
        "bass",
        "input.audio",
        0.0,
        300.0,
        &[
            ("band", json!("bass")),
            ("minimum", json!(0.1)),
            ("maximum", json!(1.4)),
        ],
    )
    .add(
        "beat",
        "input.audio",
        0.0,
        390.0,
        &[
            ("band", json!("beat")),
            ("minimum", json!(0.12)),
            ("maximum", json!(0.7)),
        ],
    )
    .add(
        "level",
        "input.audio",
        0.0,
        480.0,
        &[
            ("band", json!("level")),
            ("minimum", json!(1.0)),
            ("maximum", json!(1.35)),
        ],
    )
    .add(
        "treble",
        "input.audio",
        230.0,
        480.0,
        &[
            ("band", json!("treble")),
            ("minimum", json!(0.5)),
            ("maximum", json!(9.0)),
        ],
    )
    .add(
        "ease",
        "signal.smooth",
        230.0,
        390.0,
        &[("rise", json!(0.03)), ("fall", json!(0.35))],
    )
    .add(
        "sun",
        "lighting.directional",
        460.0,
        300.0,
        &[("intensity", json!(4000.0))],
    )
    .add("bloom", "fx.bloom", 920.0, 160.0, &[("amount", json!(0.2))])
    .wire("skin", "material", "bead", "material")
    .wire("bead", "geometry", "swarm", "source")
    .wire("flow", "effector", "swarm", "effector")
    .wire("swarm", "instances", "scene", "clones")
    .drive("bass", "flow", "amplitude")
    .drive("beat", "bloom", "amount")
    .drive("level", "ease", "value")
    .drive("ease", "swarm", "scale_x")
    .drive("ease", "swarm", "scale_y")
    .drive("ease", "swarm", "scale_z")
    .drive("treble", "skin", "emissive_strength")
    .wire("sun", "light", "scene", "light")
    .effect("bloom");
    b.finish("Bass Bloom", 16.0)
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

fn fog_field() -> Document {
    let mut b = Build::new(
        &[
            // Outside the outer ring, looking down across the field, so no
            // slab ever fills the frame as the camera circles.
            ("distance", json!(28.0)),
            ("pitch", json!(22.0)),
            ("target_y", json!(1.5)),
            ("auto_orbit", json!(4.0)),
        ],
        &[
            ("ambient_brightness", json!(80.0)),
            ("ambient_color", json!([0.6, 0.65, 0.8])),
        ],
    );
    b.add(
        "slab",
        "geometry.shape",
        0.0,
        0.0,
        &[
            ("shape", json!("cube")),
            ("width", json!(0.5)),
            ("height", json!(4.0)),
            ("depth", json!(0.5)),
            ("position_y", json!(2.0)),
        ],
    )
    .add(
        "stone",
        "material.pbr",
        0.0,
        96.0,
        &[
            ("base_color", json!([0.32, 0.33, 0.36])),
            ("roughness", json!(0.8)),
            ("metallic", json!(0.0)),
        ],
    );
    for (i, (radius, count)) in [(4.0, 10.0), (8.5, 20.0), (13.0, 30.0), (18.0, 40.0)]
        .into_iter()
        .enumerate()
    {
        let id = format!("ring_{}", i + 1);
        b.add(
            &id,
            "clone.cloner",
            230.0,
            i as f32 * 96.0,
            &[
                ("layout", json!("ring")),
                ("count", json!(count)),
                ("radius", json!(radius)),
                ("mode", json!("builtin")),
                ("position_y", json!(-1.0)),
                ("rotation_y", json!(i as f64 * 7.0)),
            ],
        )
        .wire("slab", "geometry", &id, "source")
        .wire(&id, "instances", "scene", "clones");
    }
    b.add(
        "floor",
        "geometry.shape",
        230.0,
        400.0,
        &[
            ("shape", json!("plane")),
            ("width", json!(80.0)),
            ("depth", json!(80.0)),
        ],
    )
    .add(
        "sun",
        "lighting.directional",
        460.0,
        300.0,
        &[
            ("intensity", json!(9000.0)),
            ("color", json!([1.0, 0.85, 0.65])),
            ("rotation_x", json!(-14.0)),
            ("rotation_y", json!(140.0)),
        ],
    )
    .add(
        "air",
        "environment.atmosphere",
        460.0,
        400.0,
        &[
            ("fog", json!("exponential_squared")),
            ("fog_density", json!(0.042)),
            ("fog_color", json!([0.55, 0.58, 0.66])),
            ("sun_glow", json!(1.4)),
            ("sky_top", json!([0.18, 0.24, 0.38])),
            ("sky_horizon", json!([0.62, 0.6, 0.62])),
            ("sky_bottom", json!([0.4, 0.4, 0.44])),
        ],
    )
    .wire("stone", "material", "slab", "material")
    .wire("stone", "material", "floor", "material")
    .wire("floor", "geometry", "scene", "geometry")
    .wire("sun", "light", "scene", "light")
    .wire("air", "environment", "scene", "environment");
    b.finish("Fog Field", 30.0)
}

fn texture_lab() -> Document {
    let mut b = Build::new(
        &[
            ("distance", json!(11.0)),
            ("pitch", json!(14.0)),
            ("target_y", json!(1.2)),
        ],
        &[
            ("ambient_brightness", json!(200.0)),
            ("show_grid", json!(true)),
        ],
    );
    b.add(
        "checker",
        "texture.pattern",
        0.0,
        0.0,
        &[
            ("pattern", json!("checker")),
            ("repeat", json!(6.0)),
            ("color_a", json!([0.95, 0.92, 0.85])),
            ("color_b", json!([0.1, 0.1, 0.12])),
        ],
    )
    .add(
        "dots",
        "texture.pattern",
        0.0,
        96.0,
        &[
            ("pattern", json!("dots")),
            ("repeat", json!(10.0)),
            ("color_a", json!([1.0, 0.5, 0.15])),
            ("color_b", json!([0.0, 0.0, 0.0])),
        ],
    )
    .add(
        "stripes",
        "texture.pattern",
        0.0,
        192.0,
        &[
            ("pattern", json!("stripes")),
            ("repeat", json!(12.0)),
            ("color_a", json!([0.2, 0.6, 1.0])),
            ("color_b", json!([0.95, 0.95, 0.95])),
        ],
    )
    .add("camera_feed", "texture.webcam", 0.0, 288.0, &[])
    .add(
        "boxed",
        "material.pbr",
        230.0,
        0.0,
        &[
            ("base_color", json!([1.0, 1.0, 1.0])),
            ("roughness", json!(0.5)),
        ],
    )
    .add(
        "lamp_skin",
        "material.pbr",
        230.0,
        96.0,
        &[
            ("base_color", json!([0.1, 0.1, 0.1])),
            ("emissive_color", json!([1.0, 1.0, 1.0])),
            ("emissive_strength", json!(4.0)),
        ],
    )
    .add(
        "ringed",
        "material.pbr",
        230.0,
        192.0,
        &[
            ("base_color", json!([1.0, 1.0, 1.0])),
            ("metallic", json!(0.6)),
            ("roughness", json!(0.25)),
        ],
    )
    .add(
        "screen_skin",
        "material.pbr",
        230.0,
        288.0,
        &[
            ("base_color", json!([0.9, 0.9, 0.9])),
            ("unlit", json!(true)),
            ("double_sided", json!(true)),
        ],
    )
    .add(
        "box",
        "geometry.shape",
        460.0,
        0.0,
        &[
            ("shape", json!("cube")),
            ("position_x", json!(-2.4)),
            ("position_y", json!(0.6)),
            ("width", json!(1.2)),
            ("height", json!(1.2)),
            ("depth", json!(1.2)),
        ],
    )
    .add(
        "ball",
        "geometry.shape",
        460.0,
        96.0,
        &[
            ("shape", json!("sphere")),
            ("position_y", json!(0.8)),
            ("radius", json!(0.8)),
            ("segments", json!(64.0)),
            ("rings", json!(40.0)),
        ],
    )
    .add(
        "ring",
        "geometry.shape",
        460.0,
        192.0,
        &[
            ("shape", json!("torus")),
            ("position_x", json!(2.4)),
            ("position_y", json!(0.8)),
            ("rotation_x", json!(70.0)),
        ],
    )
    .add(
        "screen",
        "geometry.shape",
        460.0,
        288.0,
        &[
            ("shape", json!("plane")),
            ("width", json!(6.4)),
            ("depth", json!(3.6)),
            ("position_y", json!(3.4)),
            ("position_z", json!(-2.5)),
            ("rotation_x", json!(90.0)),
        ],
    )
    .add(
        "sun",
        "lighting.directional",
        460.0,
        400.0,
        &[("intensity", json!(6000.0))],
    )
    .wire("checker", "texture", "boxed", "base_texture")
    .wire("dots", "texture", "lamp_skin", "emissive_texture")
    .wire("stripes", "texture", "ringed", "base_texture")
    .wire("camera_feed", "texture", "screen_skin", "base_texture")
    .wire("boxed", "material", "box", "material")
    .wire("lamp_skin", "material", "ball", "material")
    .wire("ringed", "material", "ring", "material")
    .wire("screen_skin", "material", "screen", "material")
    .wire("box", "geometry", "scene", "geometry")
    .wire("ball", "geometry", "scene", "geometry")
    .wire("ring", "geometry", "scene", "geometry")
    .wire("screen", "geometry", "scene", "geometry")
    .wire("sun", "light", "scene", "light");
    b.finish("Texture Lab", 12.0)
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
        &[("amount", json!(0.035))],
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

fn liquid_metal() -> Document {
    let mut b = Build::new(
        &[
            ("distance", json!(10.0)),
            ("pitch", json!(12.0)),
            ("auto_orbit", json!(10.0)),
        ],
        &[
            ("ambient_brightness", json!(250.0)),
            ("ambient_color", json!([0.7, 0.75, 0.9])),
        ],
    );
    b.add(
        "blob",
        "geometry.shape",
        0.0,
        0.0,
        &[
            ("shape", json!("sphere")),
            ("radius", json!(1.5)),
            ("segments", json!(128.0)),
            ("rings", json!(96.0)),
            ("position_y", json!(1.0)),
        ],
    )
    .add(
        "melt",
        "deform.noise",
        230.0,
        0.0,
        &[
            ("amplitude", json!(0.35)),
            ("scale", json!(1.4)),
            ("speed", json!(0.6)),
        ],
    )
    .add(
        "mercury",
        "material.pbr",
        0.0,
        110.0,
        &[
            ("base_color", json!([0.85, 0.87, 0.9])),
            ("metallic", json!(1.0)),
            ("roughness", json!(0.12)),
            ("clearcoat", json!(0.6)),
        ],
    )
    .add(
        "grain",
        "geometry.shape",
        0.0,
        220.0,
        &[
            ("shape", json!("cube")),
            ("width", json!(0.07)),
            ("height", json!(0.07)),
            ("depth", json!(0.07)),
        ],
    )
    .add(
        "drift",
        "effector.noise",
        0.0,
        320.0,
        &[
            ("amplitude", json!(0.9)),
            ("scale", json!(0.5)),
            ("speed", json!(0.35)),
            ("scale_amount", json!(0.8)),
        ],
    )
    .add(
        "dust",
        "clone.cloner",
        230.0,
        220.0,
        &[
            ("layout", json!("sphere")),
            ("count", json!(1500.0)),
            ("radius", json!(4.4)),
            ("animate", json!("off")),
        ],
    )
    .add(
        "air",
        "environment.atmosphere",
        460.0,
        420.0,
        &[
            ("fog", json!("off")),
            ("sky_top", json!([0.05, 0.07, 0.12])),
            ("sky_horizon", json!([0.35, 0.3, 0.32])),
            ("sky_bottom", json!([0.06, 0.05, 0.05])),
        ],
    )
    .add(
        "sun",
        "lighting.directional",
        460.0,
        220.0,
        &[("intensity", json!(12000.0))],
    )
    .add(
        "rim",
        "lighting.point",
        460.0,
        320.0,
        &[
            ("position_x", json!(-3.0)),
            ("position_y", json!(3.0)),
            ("position_z", json!(-3.0)),
            ("color", json!([0.3, 0.6, 1.0])),
            ("intensity", json!(1500000.0)),
            ("range", json!(18.0)),
        ],
    )
    .add(
        "bloom",
        "fx.bloom",
        920.0,
        160.0,
        &[("amount", json!(0.12))],
    )
    .wire("mercury", "material", "blob", "material")
    .wire("blob", "geometry", "melt", "source")
    .wire("melt", "geometry", "scene", "geometry")
    .wire("grain", "geometry", "dust", "source")
    .wire("drift", "effector", "dust", "effector")
    .wire("dust", "instances", "scene", "clones")
    .wire("air", "environment", "scene", "environment")
    .wire("sun", "light", "scene", "light")
    .wire("rim", "light", "scene", "light")
    .effect("bloom");
    b.finish("Liquid Metal", 20.0)
}

/// The shipped examples, in gallery order. The first is the default
/// composition.
pub fn examples() -> Vec<Example> {
    vec![
        Example {
            slug: "first-composition",
            title: "First Composition",
            document: Document::demo(),
        },
        Example {
            slug: "particle-fountain",
            title: "Particle Fountain",
            document: particle_fountain(),
        },
        Example {
            slug: "signal-garden",
            title: "Signal Garden",
            document: signal_garden(),
        },
        Example {
            slug: "bass-bloom",
            title: "Bass Bloom",
            document: bass_bloom(),
        },
        Example {
            slug: "light-rig",
            title: "Light Rig",
            document: light_rig(),
        },
        Example {
            slug: "fog-field",
            title: "Fog Field",
            document: fog_field(),
        },
        Example {
            slug: "texture-lab",
            title: "Texture Lab",
            document: texture_lab(),
        },
        Example {
            slug: "type-specimen",
            title: "Type Specimen",
            document: type_specimen(),
        },
        Example {
            slug: "kaleido-grade",
            title: "Kaleido Grade",
            document: kaleido_grade(),
        },
        Example {
            slug: "echoes",
            title: "Echoes",
            document: echoes(),
        },
        Example {
            slug: "liquid-metal",
            title: "Liquid Metal",
            document: liquid_metal(),
        },
    ]
}
