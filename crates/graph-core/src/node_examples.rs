//! One example per node type: a small graph where that node is the obvious
//! subject and its settings visibly matter. A node whose best example is
//! already a showcase is marked there (`Example::featuring`); the rest are
//! built here. `every_node_type_has_one_example` fails when a registry node
//! has none.

use serde_json::json;

use crate::{Document, Example, ExampleAsset, examples::Build};

/// An original low-poly model for the Imported GLB example.
const TOTEM: ExampleAsset = ExampleAsset {
    id: "d7c632a6eab90a57590dbe24f9a15711c9bdc5f7ed655ddd5f90ed2e5b05d191",
    file: "examples/totem.glb",
    kind: "glb",
    media_type: "model/gltf-binary",
    name: "Totem",
};

/// An original generated picture for the Image example.
const DUNES: ExampleAsset = ExampleAsset {
    id: "36bfeed79c2cae9f9497c97644f0849f7e958da1d661102ed12eba1c72ae828c",
    file: "examples/dunes.png",
    kind: "image",
    media_type: "image/png",
    name: "Dunes",
};

/// An original generated loop for the Video example.
const RIPPLES: ExampleAsset = ExampleAsset {
    id: "35103d070af3a96af1b5056968a7bba504051e4d990672eda6a557bceed36fa5",
    file: "examples/ripples.mp4",
    kind: "video",
    media_type: "video/mp4",
    name: "Ripples",
};

/// A wide floor with its own matte material.
fn floor(b: &mut Build, color: [f64; 3], roughness: f64) {
    b.node(
        "ground",
        "material.pbr",
        json!({"base_color": color, "metallic": 0.0, "roughness": roughness}),
    )
    .node(
        "floor",
        "geometry.shape",
        json!({"shape": "plane", "width": 80.0, "depth": 80.0}),
    )
    .feed("ground", "floor")
    .show(&["floor"]);
}

fn imported_glb(name: &str) -> Document {
    let mut b = Build::stage(
        json!({"distance": 9.5, "pitch": 6.0, "yaw": 28.0, "target_y": 2.4, "fov": 38.0, "auto_orbit": 7.0}),
        json!({"ambient_brightness": 30.0, "ambient_color": [0.6, 0.7, 1.0], "background": [0.01, 0.011, 0.016]}),
    );
    b.node(
        "model",
        "asset.glb",
        json!({"asset_ref": TOTEM.id, "spin_speed": -0.25, "position_y": 0.5}),
    )
    .node(
        "plinth",
        "geometry.shape",
        json!({"shape": "cylinder", "radius": 1.6, "height": 0.5, "position_y": 0.25}),
    )
    .node(
        "key",
        "lighting.spot",
        json!({"intensity": 4500000.0, "color": [1.0, 0.9, 0.78], "inner_angle": 12.0, "outer_angle": 26.0,
            "range": 30.0, "position_x": 2.5, "position_y": 9.0, "position_z": 3.5, "rotation_x": -66.0, "rotation_y": 35.0}),
    )
    .node(
        "rim",
        "lighting.point",
        json!({"color": [0.25, 0.55, 1.0], "intensity": 600000.0, "range": 16.0,
            "position_x": -3.5, "position_y": 3.0, "position_z": -3.5}),
    )
    .node("bloom", "fx.bloom", json!({"amount": 0.12}))
    .node("vignette", "fx.vignette", json!({"amount": 0.5}))
    .show(&["model", "plinth", "key", "rim"])
    .effect("bloom")
    .effect("vignette");
    floor(&mut b, [0.03, 0.03, 0.035], 0.3);
    b.feed("ground", "plinth");
    b.finish(name, 30.0)
}

fn geometry(name: &str) -> Document {
    let mut b = Build::stage(
        json!({"distance": 14.0, "pitch": 23.0, "yaw": 0.0, "target_y": 1.3, "fov": 36.0}),
        json!({"ambient_brightness": 70.0, "ambient_color": [0.6, 0.75, 1.0], "background": [0.012, 0.03, 0.045]}),
    );
    // All seven shapes: five in a row, the word behind them, on a plane.
    b.node(
        "clay",
        "material.pbr",
        json!({"base_color": [0.86, 0.83, 0.78], "metallic": 0.0, "roughness": 0.8}),
    )
    .node(
        "signal",
        "material.pbr",
        json!({"base_color": [0.95, 0.3, 0.08], "metallic": 0.0, "roughness": 0.45}),
    )
    .node(
        "slate",
        "material.pbr",
        json!({"base_color": [0.07, 0.27, 0.38], "metallic": 0.0, "roughness": 0.9}),
    )
    .node(
        "cube",
        "geometry.shape",
        json!({"shape": "cube", "width": 1.5, "height": 1.5, "depth": 1.5,
            "position_x": -4.4, "position_y": 0.75, "rotation_y": 28.0}),
    )
    .node(
        "sphere",
        "geometry.shape",
        json!({"shape": "sphere", "radius": 0.85, "segments": 64, "rings": 48,
            "position_x": -2.2, "position_y": 0.85}),
    )
    .node(
        "cylinder",
        "geometry.shape",
        json!({"shape": "cylinder", "radius": 0.62, "height": 2.4, "position_y": 1.2}),
    )
    .node(
        "cone",
        "geometry.shape",
        json!({"shape": "cone", "radius": 0.85, "height": 2.1, "position_x": 2.2, "position_y": 1.05}),
    )
    .node(
        "torus",
        "geometry.shape",
        json!({"shape": "torus", "inner_radius": 0.5, "outer_radius": 1.0,
            "position_x": 4.5, "position_y": 1.0, "rotation_x": 90.0, "rotation_y": -28.0}),
    )
    .node(
        "text",
        "geometry.shape",
        json!({"shape": "text", "text": "SHAPE", "size": 1.5, "depth": 0.4,
            "position_y": 2.9, "position_z": -2.6}),
    )
    .node(
        "plane",
        "geometry.shape",
        json!({"shape": "plane", "width": 80.0, "depth": 80.0}),
    )
    .node(
        "sun",
        "lighting.directional",
        json!({"intensity": 8000.0, "color": [1.0, 0.9, 0.78], "rotation_x": -34.0, "rotation_y": 48.0}),
    );
    for shape in ["cube", "sphere", "cylinder", "cone", "torus"] {
        b.feed("clay", shape);
    }
    b.feed("signal", "text")
        .feed("slate", "plane")
        .show(&[
            "cube", "sphere", "cylinder", "cone", "torus", "text", "plane", "sun",
        ])
        .keys(
            "camera",
            "yaw",
            &[(0.0, -20.0), (10.0, 20.0), (20.0, -20.0)],
        );
    b.finish(name, 20.0)
}

fn twist(name: &str) -> Document {
    let mut b = Build::stage(
        json!({"distance": 13.5, "pitch": 22.0, "yaw": 16.0, "target_y": 2.6, "fov": 40.0}),
        json!({"ambient_brightness": 70.0, "ambient_color": [0.4, 0.55, 1.0], "background": [0.012, 0.012, 0.02]}),
    );
    b.node(
        "word",
        "geometry.shape",
        json!({"shape": "text", "text": "TWISTED", "size": 2.0, "depth": 0.45, "position_y": 2.6}),
    )
    .node(
        "lacquer",
        "material.pbr",
        json!({"base_color": [0.95, 0.24, 0.16], "metallic": 0.1, "roughness": 0.3, "clearcoat": 0.8}),
    )
    .node(
        "twist",
        "deform.twist",
        json!({"axis": "x", "angle": 0.0, "falloff": 1.0}),
    )
    .node(
        "wind",
        "animation.lfo",
        json!({"frequency": 0.08, "minimum": -230.0, "maximum": 230.0}),
    )
    .node(
        "key",
        "lighting.directional",
        json!({"intensity": 8000.0, "color": [1.0, 0.93, 0.85], "rotation_x": -38.0, "rotation_y": 30.0}),
    )
    .feed("lacquer", "word")
    .feed("word", "twist")
    .drive("wind", "twist", "angle")
    .show(&["twist", "key"])
    .keys("camera", "yaw", &[(0.0, 18.0), (12.5, -18.0), (25.0, 18.0)]);
    floor(&mut b, [0.05, 0.06, 0.1], 1.0);
    b.finish(name, 25.0)
}

fn pbr_material(name: &str) -> Document {
    let mut b = Build::stage(
        json!({"distance": 9.5, "pitch": 8.0, "yaw": 12.0, "target_y": 1.25, "fov": 34.0}),
        json!({"ambient_brightness": 55.0, "ambient_color": [0.7, 0.8, 1.0], "background": [0.008, 0.009, 0.012]}),
    );
    // Four surfaces side by side: metal, clearcoat, glow and glass.
    b.node(
        "gold",
        "material.pbr",
        json!({"base_color": [1.0, 0.72, 0.3], "metallic": 1.0, "roughness": 0.3}),
    )
    .node(
        "lacquer",
        "material.pbr",
        json!({"base_color": [0.62, 0.02, 0.05], "metallic": 0.0, "roughness": 0.55, "clearcoat": 1.0}),
    )
    .node(
        "glow",
        "material.pbr",
        json!({"base_color": [0.0, 0.0, 0.0], "emissive_color": [0.15, 0.85, 1.0], "emissive_strength": 4.0}),
    )
    .node(
        "glass",
        "material.pbr",
        json!({"base_color": [0.6, 0.85, 1.0], "metallic": 0.0, "roughness": 0.05, "opacity": 0.25}),
    )
    .node(
        "rubber",
        "material.pbr",
        json!({"base_color": [0.05, 0.05, 0.06], "metallic": 0.0, "roughness": 0.9}),
    )
    .node(
        "floor",
        "geometry.shape",
        json!({"shape": "plane", "width": 80.0, "depth": 80.0}),
    )
    .node(
        "sun",
        "lighting.directional",
        json!({"intensity": 8500.0, "color": [1.0, 0.94, 0.86], "rotation_x": -42.0, "rotation_y": 35.0}),
    )
    .node(
        "fill",
        "lighting.point",
        json!({"color": [0.45, 0.65, 1.0], "intensity": 1200000.0, "range": 22.0,
            "position_x": -5.0, "position_y": 3.5, "position_z": 4.0}),
    )
    .feed("rubber", "floor")
    .show(&["floor", "sun", "fill"]);
    for (index, material) in ["gold", "lacquer", "glow", "glass"].into_iter().enumerate() {
        let ball = format!("{material}_ball");
        b.node(
            &ball,
            "geometry.shape",
            json!({"shape": "sphere", "radius": 0.9, "segments": 64, "rings": 48,
                "position_x": index as f64 * 2.3 - 3.45, "position_y": 0.9}),
        )
        .feed(material, &ball)
        .show(&[&ball]);
    }
    b.node("bloom", "fx.bloom", json!({"amount": 0.2}))
        .effect("bloom")
        .keys("camera", "yaw", &[(0.0, 24.0), (10.0, -24.0), (20.0, 24.0)]);
    b.finish(name, 20.0)
}

fn compute_field(name: &str) -> Document {
    let mut b = Build::stage(
        json!({"distance": 9.5, "pitch": 3.0, "yaw": 0.0, "target_y": 2.7, "fov": 42.0}),
        json!({"ambient_brightness": 0.0, "background": [0.0, 0.0, 0.0]}),
    );
    // The field twice: as its own panel in the Scene, and glowing through a
    // material on the orb in front of it.
    b.node(
        "field",
        "field.compute2d",
        json!({"speed": 1.2, "scale": 4.0, "position_y": 3.0, "position_z": -4.5,
            "scale_x": 2.6, "scale_y": 1.6}),
    )
    .node(
        "plasma",
        "material.pbr",
        json!({"base_color": [0.0, 0.0, 0.0], "emissive_color": [1.0, 0.3, 0.75], "emissive_strength": 4.0,
            "roughness": 0.3}),
    )
    .node(
        "orb",
        "geometry.shape",
        json!({"shape": "sphere", "radius": 1.3, "segments": 64, "rings": 48, "position_y": 2.3}),
    )
    .node(
        "zoom",
        "animation.lfo",
        json!({"frequency": 0.05, "minimum": 2.0, "maximum": 9.0}),
    )
    .node("bloom", "fx.bloom", json!({"amount": 0.3}))
    .wire("field", "texture", "plasma", "emissive_texture")
    .feed("plasma", "orb")
    .drive("zoom", "field", "scale")
    .show(&["field", "orb"])
    .effect("bloom")
    .keys("camera", "yaw", &[(0.0, -22.0), (10.0, 22.0), (20.0, -22.0)]);
    b.finish(name, 20.0)
}

fn pattern(name: &str) -> Document {
    let mut b = Build::stage(
        json!({"distance": 11.0, "pitch": 20.0, "yaw": 30.0, "target_y": 1.2, "fov": 36.0, "auto_orbit": 6.0}),
        json!({"ambient_brightness": 420.0, "ambient_color": [1.0, 0.97, 0.92], "background": [0.75, 0.7, 0.6]}),
    );
    b.node(
        "dots",
        "texture.pattern",
        json!({"pattern": "dots", "color_a": [0.98, 0.78, 0.1], "color_b": [0.1, 0.2, 0.75], "repeat": 10.0}),
    )
    .node(
        "stripes",
        "texture.pattern",
        json!({"pattern": "stripes", "color_a": [0.93, 0.9, 0.82], "color_b": [0.88, 0.14, 0.1], "repeat": 12.0}),
    )
    .node(
        "checker",
        "texture.pattern",
        json!({"pattern": "checker", "color_a": [0.93, 0.9, 0.82], "color_b": [0.07, 0.07, 0.09], "repeat": 32.0}),
    )
    .node(
        "dotted",
        "material.pbr",
        json!({"base_color": [1.0, 1.0, 1.0], "metallic": 0.0, "roughness": 0.45}),
    )
    .node(
        "striped",
        "material.pbr",
        json!({"base_color": [1.0, 1.0, 1.0], "metallic": 0.0, "roughness": 0.45}),
    )
    .node(
        "tiled",
        "material.pbr",
        json!({"base_color": [1.0, 1.0, 1.0], "metallic": 0.0, "roughness": 0.6}),
    )
    .node(
        "ball",
        "geometry.shape",
        json!({"shape": "sphere", "radius": 1.3, "segments": 64, "rings": 48,
            "position_x": -1.5, "position_y": 1.3, "position_z": 0.4}),
    )
    .node(
        "post",
        "geometry.shape",
        json!({"shape": "cylinder", "radius": 0.75, "height": 3.4,
            "position_x": 1.5, "position_y": 1.7, "position_z": -0.6}),
    )
    .node(
        "floor",
        "geometry.shape",
        json!({"shape": "plane", "width": 40.0, "depth": 40.0}),
    )
    .node(
        "sun",
        "lighting.directional",
        json!({"intensity": 9000.0, "rotation_x": -42.0, "rotation_y": 50.0}),
    )
    .feed("dots", "dotted")
    .feed("stripes", "striped")
    .feed("checker", "tiled")
    .feed("dotted", "ball")
    .feed("striped", "post")
    .feed("tiled", "floor")
    .show(&["ball", "post", "floor", "sun"]);
    b.finish(name, 30.0)
}

fn image(name: &str) -> Document {
    let mut b = Build::stage(
        json!({"distance": 9.0, "pitch": 2.0, "yaw": 20.0, "target_y": 2.7, "fov": 40.0}),
        json!({"ambient_brightness": 45.0, "ambient_color": [0.8, 0.85, 1.0], "background": [0.01, 0.01, 0.012]}),
    );
    b.node("picture", "texture.image", json!({"asset_ref": DUNES.id}))
        .node(
            "print",
            "material.pbr",
            json!({"base_color": [1.0, 1.0, 1.0], "metallic": 0.0, "roughness": 0.7}),
        )
        .node(
            "canvas",
            "geometry.shape",
            json!({"shape": "cube", "width": 3.2, "height": 4.0, "depth": 0.12, "position_y": 2.8}),
        )
        .node(
            "plaster",
            "material.pbr",
            json!({"base_color": [0.62, 0.6, 0.57], "metallic": 0.0, "roughness": 0.9}),
        )
        .node(
            "wall",
            "geometry.shape",
            json!({"shape": "cube", "width": 40.0, "height": 16.0, "depth": 0.3,
                "position_y": 8.0, "position_z": -0.25}),
        )
        .node(
            "picture_light",
            "lighting.spot",
            json!({"intensity": 3200000.0, "color": [1.0, 0.9, 0.76], "inner_angle": 14.0, "outer_angle": 30.0,
                "range": 20.0, "position_y": 8.0, "position_z": 4.5, "rotation_x": -49.0}),
        )
        .feed("picture", "print")
        .feed("print", "canvas")
        .feed("plaster", "wall")
        .show(&["canvas", "wall", "picture_light"])
        .keys("camera", "yaw", &[(0.0, 24.0), (9.0, -24.0), (18.0, 24.0)]);
    floor(&mut b, [0.09, 0.07, 0.055], 0.45);
    b.finish(name, 18.0)
}

fn video(name: &str) -> Document {
    let mut b = Build::stage(
        json!({"distance": 7.6, "pitch": 3.0, "yaw": 22.0, "target_y": 2.1, "fov": 42.0}),
        json!({"ambient_brightness": 0.0, "background": [0.0, 0.0, 0.0]}),
    );
    b.node(
        "clip",
        "texture.video",
        json!({"asset_ref": RIPPLES.id, "speed": 1.0}),
    )
    .node(
        "screen",
        "material.pbr",
        json!({"base_color": [0.0, 0.0, 0.0], "emissive_color": [1.0, 1.0, 1.0], "emissive_strength": 2.4,
            "roughness": 0.2}),
    )
    .node(
        "monitor",
        "geometry.shape",
        json!({"shape": "cube", "width": 1.6, "height": 1.6, "depth": 0.14}),
    )
    .node(
        "wall",
        "clone.cloner",
        json!({"layout": "grid", "columns": 4, "rows": 4, "layers": 1, "spacing": 1.7, "mode": "builtin",
            "scale_y": 0.5625, "position_y": 0.2}),
    )
    .node(
        "spill",
        "lighting.point",
        json!({"color": [0.3, 0.75, 1.0], "intensity": 700000.0, "range": 14.0,
            "position_y": 2.0, "position_z": 2.5}),
    )
    .node("bloom", "fx.bloom", json!({"amount": 0.22}))
    .wire("clip", "texture", "screen", "emissive_texture")
    .feed("screen", "monitor")
    .feed("monitor", "wall")
    .show(&["wall", "spill"])
    .effect("bloom")
    .keys("camera", "yaw", &[(0.0, 26.0), (8.0, -26.0), (16.0, 26.0)]);
    floor(&mut b, [0.03, 0.03, 0.035], 0.3);
    b.finish(name, 16.0)
}

fn camera_feed(name: &str) -> Document {
    let mut b = Build::stage(
        json!({"distance": 9.0, "pitch": 3.0, "yaw": 18.0, "target_y": 2.3, "fov": 42.0}),
        json!({"ambient_brightness": 10.0, "background": [0.01, 0.008, 0.012]}),
    );
    b.node("feed", "texture.webcam", json!({"mirror": true}))
        .node(
            "live",
            "material.pbr",
            json!({"base_color": [0.02, 0.02, 0.02], "emissive_color": [0.9, 0.9, 0.9], "emissive_strength": 1.0,
                "roughness": 0.25}),
        )
        .node(
            "mirror",
            "geometry.shape",
            json!({"shape": "cube", "width": 4.8, "height": 2.7, "depth": 0.16,
                "position_y": 2.6, "position_z": 0.6}),
        )
        .node(
            "tile",
            "geometry.shape",
            json!({"shape": "cube", "width": 0.72, "height": 0.72, "depth": 0.72}),
        )
        .node(
            "mosaic",
            "clone.cloner",
            json!({"layout": "grid", "columns": 14, "rows": 7, "layers": 1, "spacing": 0.8, "mode": "builtin",
                "position_z": -1.6, "position_y": -0.2}),
        )
        .node("bloom", "fx.bloom", json!({"amount": 0.15}))
        .wire("feed", "texture", "live", "emissive_texture")
        .feed("live", "mirror")
        .feed("live", "tile")
        .feed("tile", "mosaic")
        .show(&["mirror", "mosaic"])
        .effect("bloom")
        .keys("camera", "yaw", &[(0.0, 22.0), (9.0, -22.0), (18.0, 22.0)]);
    b.finish(name, 18.0)
}

fn random_effector(name: &str) -> Document {
    let mut b = Build::stage(
        json!({"distance": 11.5, "pitch": 18.0, "yaw": 32.0, "target_y": 2.1, "fov": 38.0, "auto_orbit": 9.0}),
        json!({"ambient_brightness": 150.0, "ambient_color": [0.45, 0.6, 1.0], "background": [0.008, 0.012, 0.03]}),
    );
    b.node(
        "cell",
        "geometry.shape",
        json!({"shape": "cube", "width": 0.3, "height": 0.3, "depth": 0.3}),
    )
    .node(
        "candy",
        "material.pbr",
        json!({"base_color": [1.0, 0.28, 0.32], "metallic": 0.1, "roughness": 0.4}),
    )
    .node(
        "lattice",
        "clone.cloner",
        json!({"layout": "grid", "columns": 8, "rows": 8, "layers": 8, "spacing": 0.55, "mode": "builtin"}),
    )
    .node(
        "scatter",
        "effector.random",
        json!({"seed": 7, "jitter": 0.0, "scale_variation": 0.0}),
    )
    .node(
        "sun",
        "lighting.directional",
        json!({"intensity": 9000.0, "color": [1.0, 0.92, 0.8], "rotation_x": -40.0, "rotation_y": 50.0}),
    )
    .node("bloom", "fx.bloom", json!({"amount": 0.14}))
    .feed("candy", "cell")
    .feed("cell", "lattice")
    .feed("scatter", "lattice")
    .show(&["lattice", "sun"])
    .effect("bloom")
    // Order, chaos and back: both settings are keyed on the timeline.
    .keys(
        "scatter",
        "jitter",
        &[(0.0, 0.0), (1.5, 0.0), (5.0, 1.7), (7.0, 1.7), (10.5, 0.0), (12.0, 0.0)],
    )
    .keys(
        "scatter",
        "scale_variation",
        &[(0.0, 0.0), (1.5, 0.0), (5.0, 0.9), (7.0, 0.9), (10.5, 0.0), (12.0, 0.0)],
    );
    b.finish(name, 12.0)
}

fn noise_effector(name: &str) -> Document {
    let mut b = Build::stage(
        json!({"distance": 15.0, "pitch": 16.0, "yaw": 30.0, "target_y": 0.0, "fov": 40.0, "auto_orbit": 4.0}),
        json!({"ambient_brightness": 110.0, "ambient_color": [0.5, 0.65, 1.0], "background": [0.004, 0.01, 0.02]}),
    );
    b.node(
        "block",
        "geometry.shape",
        json!({"shape": "cube", "width": 0.26, "height": 0.26, "depth": 0.26}),
    )
    .node(
        "sea",
        "clone.cloner",
        json!({"layout": "grid", "columns": 80, "rows": 1, "layers": 80, "spacing": 0.32}),
    )
    .node(
        "swell",
        "effector.noise",
        json!({"amplitude": 1.2, "scale": 0.3, "speed": 0.45, "scale_amount": 0.9}),
    )
    .node(
        "sun",
        "lighting.directional",
        json!({"intensity": 9000.0, "color": [1.0, 0.82, 0.62], "rotation_x": -24.0, "rotation_y": 120.0}),
    )
    .feed("block", "sea")
    .feed("swell", "sea")
    .show(&["sea", "sun"]);
    b.finish(name, 30.0)
}

fn sun_light(name: &str) -> Document {
    let mut b = Build::stage(
        json!({"distance": 16.0, "pitch": 13.0, "yaw": 28.0, "target_y": 1.6, "fov": 44.0}),
        json!({"ambient_brightness": 280.0, "ambient_color": [0.3, 0.42, 1.0], "background": [0.3, 0.4, 0.6]}),
    );
    b.node(
        "pillar",
        "geometry.shape",
        json!({"shape": "cube", "width": 0.55, "height": 3.2, "depth": 0.55, "position_y": 1.6}),
    )
    .node(
        "circle",
        "clone.cloner",
        json!({"layout": "ring", "count": 12, "radius": 4.6, "mode": "builtin", "position_y": -1.0}),
    )
    .node(
        "sun",
        "lighting.directional",
        json!({"intensity": 10000.0, "color": [1.0, 0.86, 0.66], "rotation_x": -26.0, "rotation_y": -180.0}),
    )
    // The day turns once per loop.
    .node("day", "signal.time", json!({"speed": 18.0, "offset": -180.0}))
    .node(
        "sky",
        "environment.atmosphere",
        json!({"fog": "off", "sky_top": [0.08, 0.32, 0.6], "sky_horizon": [0.98, 0.8, 0.62],
            "sky_bottom": [0.9, 0.7, 0.5]}),
    )
    .feed("pillar", "circle")
    .drive("day", "sun", "rotation_y")
    .show(&["circle", "sun", "sky"]);
    floor(&mut b, [0.92, 0.74, 0.56], 1.0);
    b.feed("ground", "pillar");
    b.finish(name, 20.0)
}

fn point_light(name: &str) -> Document {
    let mut b = Build::stage(
        json!({"distance": 19.0, "pitch": 24.0, "yaw": 24.0, "target_y": 1.2, "fov": 42.0, "auto_orbit": 3.0}),
        json!({"ambient_brightness": 5.0, "background": [0.0, 0.0, 0.0]}),
    );
    b.node(
        "column",
        "geometry.shape",
        json!({"shape": "cylinder", "radius": 0.24, "height": 5.0, "position_y": 2.5}),
    )
    .node(
        "hall",
        "clone.cloner",
        json!({"layout": "grid", "columns": 7, "rows": 1, "layers": 7, "spacing": 2.2, "mode": "builtin",
            "position_y": -1.1}),
    )
    .node(
        "lamp",
        "lighting.point",
        json!({"intensity": 900000.0, "color": [1.0, 0.62, 0.3], "range": 18.0, "radius": 0.1,
            "shadows": true, "position_y": 1.5, "position_z": 0.0}),
    )
    .node(
        "filament",
        "material.pbr",
        json!({"base_color": [0.0, 0.0, 0.0], "emissive_color": [1.0, 0.66, 0.32], "emissive_strength": 30.0}),
    )
    .node(
        "bulb",
        "geometry.shape",
        json!({"shape": "sphere", "radius": 0.11, "position_y": 1.5}),
    )
    // Two slow waves a quarter turn apart carry the lamp between the
    // columns; the bulb rides the same pair.
    .node(
        "drift_x",
        "animation.lfo",
        json!({"frequency": 0.07, "minimum": -3.3, "maximum": 3.3}),
    )
    .node(
        "drift_z",
        "animation.lfo",
        json!({"frequency": 0.05, "phase": 0.25, "minimum": -3.3, "maximum": 3.3}),
    )
    .node("bloom", "fx.bloom", json!({"amount": 0.3}))
    .feed("column", "hall")
    .feed("filament", "bulb")
    .drive("drift_x", "lamp", "position_x")
    .drive("drift_z", "lamp", "position_z")
    .drive("drift_x", "bulb", "position_x")
    .drive("drift_z", "bulb", "position_z")
    .show(&["hall", "lamp", "bulb"])
    .effect("bloom");
    floor(&mut b, [0.75, 0.73, 0.7], 0.85);
    b.feed("ground", "column");
    b.finish(name, 40.0)
}

fn spot_light(name: &str) -> Document {
    let mut b = Build::stage(
        json!({"distance": 10.5, "pitch": 42.0, "yaw": 0.0, "target_y": 0.2, "fov": 36.0, "auto_orbit": 6.0}),
        json!({"ambient_brightness": 0.0, "background": [0.0, 0.0, 0.0]}),
    );
    // Three spots 120 degrees apart, each aimed a step short of the centre
    // so the pools overlap into the secondary colours and white.
    for (id, color, yaw) in [
        ("red", [1.0, 0.03, 0.03], 0.0_f64),
        ("green", [0.03, 1.0, 0.03], 120.0),
        ("blue", [0.03, 0.06, 1.0], -120.0),
    ] {
        let (sin, cos) = yaw.to_radians().sin_cos();
        b.node(
            id,
            "lighting.spot",
            json!({"intensity": 6000000.0, "color": color, "range": 30.0, "inner_angle": 11.0, "outer_angle": 15.0,
                "position_x": (5.6 * sin * 1000.0).round() / 1000.0, "position_y": 7.0,
                "position_z": (5.6 * cos * 1000.0).round() / 1000.0,
                "rotation_x": -57.0, "rotation_y": yaw}),
        )
        .show(&[id]);
    }
    b.node(
        "ball",
        "geometry.shape",
        json!({"shape": "sphere", "radius": 0.8, "segments": 64, "rings": 48, "position_y": 0.8}),
    )
    .show(&["ball"]);
    floor(&mut b, [0.9, 0.9, 0.9], 0.9);
    b.feed("ground", "ball");
    b.finish(name, 60.0)
}

fn atmosphere(name: &str) -> Document {
    let mut b = Build::stage(
        json!({"distance": 10.0, "pitch": 2.0, "yaw": 0.0, "target_y": 2.8, "fov": 55.0}),
        json!({"ambient_brightness": 60.0, "ambient_color": [0.6, 0.5, 0.7], "background": [0.02, 0.02, 0.04]}),
    );
    // An avenue of slabs running away from the camera towards a low sun, so
    // the fog has depth to work on.
    b.node(
        "slab",
        "geometry.shape",
        json!({"shape": "cube", "width": 0.9, "height": 8.0, "depth": 0.9, "position_y": 4.0}),
    )
    .node(
        "avenue",
        "clone.cloner",
        json!({"layout": "grid", "columns": 8, "rows": 1, "layers": 16, "spacing": 3.4, "mode": "builtin",
            "position_y": -1.7, "position_z": -31.0}),
    )
    .node(
        "wild",
        "effector.random",
        json!({"seed": 5, "jitter": 0.5, "scale_variation": 0.4}),
    )
    .node(
        "sun",
        "lighting.directional",
        json!({"intensity": 12000.0, "color": [1.0, 0.55, 0.3], "rotation_x": -7.0, "rotation_y": 180.0}),
    )
    .node(
        "air",
        "environment.atmosphere",
        json!({"fog": "exponential_squared", "fog_density": 0.035, "fog_color": [0.6, 0.32, 0.3], "sun_glow": 2.2,
            "sky_top": [0.04, 0.05, 0.2], "sky_horizon": [1.0, 0.5, 0.3], "sky_bottom": [0.35, 0.18, 0.18]}),
    )
    .node(
        "mist",
        "animation.lfo",
        json!({"frequency": 0.06, "minimum": 0.014, "maximum": 0.06}),
    )
    .feed("slab", "avenue")
    .feed("wild", "avenue")
    .drive("mist", "air", "fog_density")
    .show(&["avenue", "sun", "air"])
    .keys("camera", "yaw", &[(0.0, -10.0), (12.0, 10.0), (24.0, -10.0)]);
    floor(&mut b, [0.05, 0.05, 0.06], 0.7);
    b.feed("ground", "slab");
    b.finish(name, 24.0)
}

fn orbit_camera(name: &str) -> Document {
    let mut b = Build::stage(
        json!({"distance": 3.0, "pitch": 0.0, "yaw": 0.0, "target_y": 2.0, "fov": 100.0, "shake": 0.05, "shake_speed": 2.0}),
        json!({"ambient_brightness": 0.0, "background": [0.0, 0.0, 0.004]}),
    );
    b.node(
        "hoop",
        "geometry.shape",
        json!({"shape": "torus", "inner_radius": 1.75, "outer_radius": 2.0, "rotation_x": 90.0}),
    )
    .node(
        "neon",
        "material.pbr",
        json!({"base_color": [0.0, 0.0, 0.0], "emissive_color": [0.15, 0.85, 1.0], "emissive_strength": 2.2}),
    )
    .node(
        "tunnel",
        "clone.cloner",
        json!({"layout": "grid", "columns": 1, "rows": 1, "layers": 16, "spacing": 2.4, "position_y": 0.8}),
    )
    .node(
        "core",
        "geometry.shape",
        json!({"shape": "sphere", "radius": 0.55, "segments": 48, "rings": 32, "position_y": 2.0}),
    )
    .node(
        "ember",
        "material.pbr",
        json!({"base_color": [0.0, 0.0, 0.0], "emissive_color": [1.0, 0.22, 0.5], "emissive_strength": 4.0}),
    )
    .node("bloom", "fx.bloom", json!({"amount": 0.2}))
    .feed("neon", "hoop")
    .feed("hoop", "tunnel")
    .feed("ember", "core")
    .show(&["tunnel", "core"])
    .effect("bloom")
    // A dolly zoom: the camera pulls back while the lens narrows, so the
    // core keeps its size and the tunnel stretches away behind it.
    .keys("camera", "distance", &[(0.0, 3.0), (6.0, 26.0), (12.0, 3.0)])
    .keys("camera", "fov", &[(0.0, 100.0), (6.0, 15.7), (12.0, 100.0)])
    .keys("camera", "yaw", &[(0.0, -6.0), (6.0, 6.0), (12.0, -6.0)]);
    b.finish(name, 12.0)
}

fn bloom(name: &str) -> Document {
    let mut b = Build::stage(
        json!({"distance": 10.0, "pitch": 2.0, "yaw": 14.0, "target_y": 2.4, "fov": 40.0}),
        json!({"ambient_brightness": 0.0, "background": [0.004, 0.0, 0.008]}),
    );
    b.node(
        "sign",
        "geometry.shape",
        json!({"shape": "text", "text": "GLOW", "size": 1.8, "depth": 0.25, "position_y": 2.4}),
    )
    .node(
        "tube",
        "material.pbr",
        json!({"base_color": [0.05, 0.0, 0.02], "emissive_color": [1.0, 0.1, 0.45], "emissive_strength": 5.0}),
    )
    .node(
        "halo",
        "geometry.shape",
        json!({"shape": "torus", "inner_radius": 3.75, "outer_radius": 3.9,
            "position_y": 2.4, "position_z": -0.5, "rotation_x": 90.0}),
    )
    .node(
        "argon",
        "material.pbr",
        json!({"base_color": [0.0, 0.01, 0.03], "emissive_color": [0.1, 0.65, 1.0], "emissive_strength": 5.0}),
    )
    .node(
        "breathe",
        "animation.lfo",
        json!({"frequency": 0.125, "minimum": 0.02, "maximum": 0.6}),
    )
    .node("bloom", "fx.bloom", json!({"amount": 0.3}))
    .feed("tube", "sign")
    .feed("argon", "halo")
    .drive("breathe", "bloom", "amount")
    .show(&["sign", "halo"])
    .effect("bloom")
    .keys("camera", "yaw", &[(0.0, 24.0), (8.0, -24.0), (16.0, 24.0)]);
    b.finish(name, 16.0)
}

fn aberration(name: &str) -> Document {
    let mut b = Build::stage(
        json!({"distance": 7.0, "pitch": 10.0, "target_y": 1.0, "fov": 62.0, "auto_orbit": 8.0}),
        json!({"ambient_brightness": 0.0, "background": [0.0, 0.0, 0.0]}),
    );
    b.node(
        "spark",
        "geometry.shape",
        json!({"shape": "cube", "width": 0.16, "height": 0.16, "depth": 0.16}),
    )
    .node(
        "white",
        "material.pbr",
        json!({"base_color": [1.0, 1.0, 1.0], "emissive_color": [1.0, 1.0, 1.0], "emissive_strength": 2.5}),
    )
    .node(
        "cloud",
        "clone.cloner",
        json!({"layout": "sphere", "count": 700, "radius": 4.2, "animate": "on"}),
    )
    .node(
        "lens",
        "animation.lfo",
        json!({"shape": "triangle", "frequency": 0.1, "minimum": 0.0, "maximum": 0.045}),
    )
    .node("aberration", "fx.aberration", json!({"amount": 0.02}))
    .feed("white", "spark")
    .feed("spark", "cloud")
    .drive("lens", "aberration", "amount")
    .show(&["cloud"])
    .effect("aberration");
    b.finish(name, 20.0)
}

fn vignette(name: &str) -> Document {
    let mut b = Build::stage(
        json!({"distance": 9.0, "pitch": 26.0, "yaw": 20.0, "target_y": 0.9, "fov": 34.0, "auto_orbit": 5.0}),
        json!({"ambient_brightness": 380.0, "ambient_color": [1.0, 0.98, 0.95], "background": [0.8, 0.78, 0.74]}),
    );
    b.node(
        "cherry",
        "geometry.shape",
        json!({"shape": "sphere", "radius": 1.1, "segments": 64, "rings": 48, "position_y": 1.1}),
    )
    .node(
        "enamel",
        "material.pbr",
        json!({"base_color": [0.8, 0.03, 0.05], "metallic": 0.0, "roughness": 0.25, "clearcoat": 1.0}),
    )
    .node(
        "sun",
        "lighting.directional",
        json!({"intensity": 10000.0, "rotation_x": -50.0, "rotation_y": 35.0}),
    )
    .node(
        "iris",
        "animation.lfo",
        json!({"frequency": 0.1, "minimum": 0.0, "maximum": 0.9}),
    )
    .node("vignette", "fx.vignette", json!({"amount": 0.5}))
    .feed("enamel", "cherry")
    .drive("iris", "vignette", "amount")
    .show(&["cherry", "sun"])
    .effect("vignette");
    floor(&mut b, [0.9, 0.88, 0.84], 1.0);
    b.finish(name, 20.0)
}

fn grade(name: &str) -> Document {
    let mut b = Build::stage(
        json!({"distance": 9.0, "pitch": 10.0, "target_y": 1.0, "fov": 42.0, "auto_orbit": 7.0}),
        json!({"ambient_brightness": 10.0, "background": [0.0, 0.0, 0.0]}),
    );
    // White pearls under a red, a green and a blue lamp: every hue is in
    // the frame for the grade to turn.
    b.node(
        "pearl",
        "geometry.shape",
        json!({"shape": "sphere", "radius": 0.46, "segments": 32, "rings": 20}),
    )
    .node(
        "chalk",
        "material.pbr",
        json!({"base_color": [0.92, 0.92, 0.92], "metallic": 0.0, "roughness": 0.45}),
    )
    .node(
        "cluster",
        "clone.cloner",
        json!({"layout": "sphere", "count": 80, "radius": 2.7, "mode": "builtin"}),
    )
    .node(
        "hue",
        "animation.lfo",
        json!({"shape": "saw", "frequency": 0.0625, "minimum": -180.0, "maximum": 180.0}),
    )
    .node(
        "fade",
        "animation.lfo",
        json!({"frequency": 0.0625, "phase": 0.25, "minimum": 0.0, "maximum": 1.7}),
    )
    .node("grade", "fx.grade", json!({"contrast": 1.15}))
    .feed("chalk", "pearl")
    .feed("pearl", "cluster")
    .drive("hue", "grade", "hue_shift")
    .drive("fade", "grade", "saturation")
    .show(&["cluster"])
    .effect("grade");
    for (id, color, x, y, z) in [
        ("red", [1.0, 0.08, 0.05], 0.0, 2.2, 5.0),
        ("green", [0.05, 1.0, 0.1], -4.4, 0.4, -2.5),
        ("blue", [0.05, 0.15, 1.0], 4.4, 1.6, -2.5),
    ] {
        b.node(
            id,
            "lighting.point",
            json!({"color": color, "intensity": 1300000.0, "range": 18.0,
                "position_x": x, "position_y": y, "position_z": z}),
        )
        .show(&[id]);
    }
    b.finish(name, 16.0)
}

fn grain(name: &str) -> Document {
    let mut b = Build::stage(
        json!({"distance": 9.5, "pitch": 8.0, "yaw": 10.0, "target_y": 1.2, "fov": 36.0}),
        json!({"ambient_brightness": 12.0, "background": [0.012, 0.012, 0.012]}),
    );
    b.node(
        "orb",
        "geometry.shape",
        json!({"shape": "sphere", "radius": 1.2, "segments": 64, "rings": 48,
            "position_x": -0.9, "position_y": 1.2}),
    )
    .node(
        "spire",
        "geometry.shape",
        json!({"shape": "cone", "radius": 0.75, "height": 3.2,
            "position_x": 1.5, "position_y": 1.6, "position_z": -0.9}),
    )
    .node(
        "sun",
        "lighting.directional",
        json!({"intensity": 9000.0, "rotation_x": -16.0, "rotation_y": 78.0}),
    )
    .node("grain", "fx.grain", json!({"amount": 0.26, "size": 2.0}))
    .show(&["orb", "spire", "sun"])
    .effect("grain")
    .keys("camera", "yaw", &[(0.0, 18.0), (10.0, -6.0), (20.0, 18.0)]);
    floor(&mut b, [0.6, 0.6, 0.6], 0.8);
    b.feed("ground", "orb").feed("ground", "spire");
    b.finish(name, 20.0)
}

fn kaleido(name: &str) -> Document {
    let mut b = Build::stage(
        json!({"distance": 6.5, "pitch": 10.0, "target_y": 1.0, "fov": 50.0, "auto_orbit": 9.0}),
        json!({"ambient_brightness": 150.0, "background": [0.01, 0.006, 0.02]}),
    );
    b.node(
        "petal",
        "geometry.shape",
        json!({"shape": "torus", "inner_radius": 0.1, "outer_radius": 0.3}),
    )
    .node(
        "helix",
        "clone.cloner",
        json!({"layout": "spiral", "count": 260, "radius": 2.2, "height": 5.0, "turns": 5.0, "animate": "on"}),
    )
    .node(
        "sun",
        "lighting.directional",
        json!({"intensity": 8000.0, "color": [1.0, 0.9, 0.8]}),
    )
    .node(
        "turn",
        "animation.lfo",
        json!({"shape": "saw", "frequency": 0.025, "minimum": -180.0, "maximum": 180.0}),
    )
    .node(
        "breathe",
        "animation.lfo",
        json!({"frequency": 0.05, "minimum": 1.0, "maximum": 2.2}),
    )
    .node(
        "kaleido",
        "fx.kaleido",
        json!({"segments": 10, "rotation": 0.0, "zoom": 1.4}),
    )
    .node("bloom", "fx.bloom", json!({"amount": 0.2}))
    .feed("petal", "helix")
    .drive("turn", "kaleido", "rotation")
    .drive("breathe", "kaleido", "zoom")
    .show(&["helix", "sun"])
    .effect("kaleido")
    .effect("bloom");
    b.finish(name, 40.0)
}

fn pixelate(name: &str) -> Document {
    let mut b = Build::stage(
        json!({"distance": 4.2, "pitch": 8.0, "yaw": 20.0, "target_y": 1.2, "fov": 34.0}),
        json!({"ambient_brightness": 90.0, "ambient_color": [0.6, 0.6, 1.0], "background": [0.03, 0.012, 0.07]}),
    );
    b.node(
        "radio",
        "asset.boombox",
        json!({"spin_speed": 0.5, "position_y": 1.2}),
    )
    .node(
        "sun",
        "lighting.directional",
        json!({"intensity": 9000.0, "color": [1.0, 0.9, 0.8], "rotation_x": -35.0, "rotation_y": 40.0}),
    )
    .node(
        "rim",
        "lighting.point",
        json!({"color": [1.0, 0.2, 0.6], "intensity": 900000.0, "range": 14.0,
            "position_x": -3.0, "position_y": 2.4, "position_z": -3.0}),
    )
    .node(
        "resolve",
        "animation.lfo",
        json!({"shape": "triangle", "frequency": 0.08, "minimum": 1.0, "maximum": 36.0}),
    )
    .node("pixelate", "fx.pixelate", json!({"cell_size": 12.0}))
    .drive("resolve", "pixelate", "cell_size")
    .show(&["radio", "sun", "rim"])
    .effect("pixelate");
    b.finish(name, 25.0)
}

/// Trails that stay in place, so a moving ball draws how its value changes.
fn trails(b: &mut Build) {
    b.node(
        "trails",
        "fx.feedback",
        json!({"amount": 0.9, "zoom": 1.0, "rotation": 0.0, "hue_drift": 0.0}),
    )
    .effect("trails");
}

fn lfo(name: &str) -> Document {
    let mut b = Build::stage(
        json!({"distance": 10.0, "pitch": 4.0, "yaw": 16.0, "target_y": 2.0, "fov": 38.0}),
        json!({"ambient_brightness": 90.0, "ambient_color": [0.55, 0.65, 1.0], "background": [0.01, 0.012, 0.022]}),
    );
    b.node(
        "pearl",
        "material.pbr",
        json!({"base_color": [1.0, 0.5, 0.22], "metallic": 0.0, "roughness": 0.3, "clearcoat": 0.6}),
    )
    .node(
        "sun",
        "lighting.directional",
        json!({"intensity": 9000.0, "color": [1.0, 0.95, 0.9], "rotation_x": -35.0, "rotation_y": 35.0}),
    )
    .show(&["sun"]);
    // The same speed and range in every wave shape, side by side.
    for (index, shape) in ["sine", "triangle", "saw", "square", "random"]
        .into_iter()
        .enumerate()
    {
        let ball = format!("{shape}_ball");
        b.node(
            shape,
            "animation.lfo",
            json!({"shape": shape, "frequency": 0.5, "minimum": 0.5, "maximum": 3.5}),
        )
        .node(
            &ball,
            "geometry.shape",
            json!({"shape": "sphere", "radius": 0.5, "position_x": index as f64 * 2.0 - 4.0, "position_y": 2.0}),
        )
        .feed("pearl", &ball)
        .drive(shape, &ball, "position_y")
        .show(&[&ball]);
    }
    trails(&mut b);
    b.finish(name, 16.0)
}

fn noise(name: &str) -> Document {
    let mut b = Build::stage(
        json!({"distance": 8.5, "pitch": 10.0, "target_y": 1.0, "fov": 42.0, "auto_orbit": 4.0}),
        json!({"ambient_brightness": 4.0, "background": [0.0, 0.0, 0.0]}),
    );
    b.node(
        "pebble",
        "geometry.shape",
        json!({"shape": "sphere", "radius": 0.42, "segments": 32, "rings": 20}),
    )
    .node(
        "chalk",
        "material.pbr",
        json!({"base_color": [0.85, 0.84, 0.82], "metallic": 0.0, "roughness": 0.7}),
    )
    .node(
        "shell",
        "clone.cloner",
        json!({"layout": "sphere", "count": 90, "radius": 3.0, "mode": "builtin"}),
    )
    .node(
        "lamp",
        "lighting.point",
        json!({"intensity": 500000.0, "color": [1.0, 0.7, 0.4], "range": 14.0, "shadows": true}),
    )
    .node(
        "filament",
        "material.pbr",
        json!({"base_color": [0.0, 0.0, 0.0], "emissive_color": [1.0, 0.7, 0.4], "emissive_strength": 30.0}),
    )
    .node(
        "bulb",
        "geometry.shape",
        json!({"shape": "sphere", "radius": 0.1}),
    )
    .node("bloom", "fx.bloom", json!({"amount": 0.3}))
    .feed("chalk", "pebble")
    .feed("pebble", "shell")
    .feed("filament", "bulb")
    .show(&["shell", "lamp", "bulb"])
    .effect("bloom");
    // One Noise per axis, each with its own seed, so the lamp wanders.
    for (axis, seed, low, high) in [
        ("x", 1, -3.2, 3.2),
        ("y", 2, -0.8, 2.8),
        ("z", 3, -3.2, 3.2),
    ] {
        let id = format!("wander_{axis}");
        let position = format!("position_{axis}");
        b.node(
            &id,
            "signal.noise",
            json!({"speed": 0.35, "seed": seed, "minimum": low, "maximum": high}),
        )
        .drive(&id, "lamp", &position)
        .drive(&id, "bulb", &position);
    }
    b.finish(name, 60.0)
}

fn math(name: &str) -> Document {
    let mut b = Build::stage(
        json!({"distance": 9.5, "pitch": 4.0, "yaw": 14.0, "target_y": 2.1, "fov": 38.0}),
        json!({"ambient_brightness": 90.0, "ambient_color": [0.6, 0.7, 1.0], "background": [0.01, 0.012, 0.022]}),
    );
    b.node(
        "slow",
        "animation.lfo",
        json!({"frequency": 0.12, "minimum": 0.8, "maximum": 2.6}),
    )
    .node(
        "fast",
        "animation.lfo",
        json!({"frequency": 1.1, "minimum": 0.4, "maximum": 1.1}),
    )
    .node("sum", "signal.math", json!({"operation": "add"}))
    .node(
        "sun",
        "lighting.directional",
        json!({"intensity": 9000.0, "rotation_x": -35.0, "rotation_y": 35.0}),
    )
    .drive("slow", "sum", "a")
    .drive("fast", "sum", "b")
    .show(&["sun"]);
    // Blue plus yellow makes green: the third ball rides the sum.
    for (signal, color, x, radius) in [
        ("slow", [0.1, 0.35, 1.0], -3.0, 0.5),
        ("fast", [1.0, 0.8, 0.1], -0.8, 0.5),
        ("sum", [0.15, 0.85, 0.3], 2.4, 0.75),
    ] {
        let paint = format!("{signal}_paint");
        let ball = format!("{signal}_ball");
        b.node(
            &paint,
            "material.pbr",
            json!({"base_color": color, "metallic": 0.0, "roughness": 0.35, "clearcoat": 0.5}),
        )
        .node(
            &ball,
            "geometry.shape",
            json!({"shape": "sphere", "radius": radius, "position_x": x, "position_y": 1.0}),
        )
        .feed(&paint, &ball)
        .drive(signal, &ball, "position_y")
        .show(&[&ball]);
    }
    trails(&mut b);
    b.finish(name, 25.0)
}

fn remap(name: &str) -> Document {
    let mut b = Build::stage(
        json!({"distance": 9.5, "pitch": 6.0, "yaw": 10.0, "target_y": 2.0, "fov": 38.0, "auto_orbit": 5.0}),
        json!({"ambient_brightness": 90.0, "ambient_color": [0.6, 0.7, 1.0], "background": [0.01, 0.012, 0.022]}),
    );
    // One 0..1 wave, mapped onto two opposite ranges: as one ball grows the
    // other shrinks.
    b.node("breath", "animation.lfo", json!({"frequency": 0.2}))
        .node(
            "grow",
            "signal.remap",
            json!({"in_min": 0.0, "in_max": 1.0, "out_min": 0.5, "out_max": 2.0}),
        )
        .node(
            "shrink",
            "signal.remap",
            json!({"in_min": 0.0, "in_max": 1.0, "out_min": 2.0, "out_max": 0.5}),
        )
        .node(
            "sun",
            "lighting.directional",
            json!({"intensity": 9000.0, "rotation_x": -35.0, "rotation_y": 35.0}),
        )
        .drive("breath", "grow", "value")
        .drive("breath", "shrink", "value")
        .show(&["sun"]);
    for (signal, color, x) in [
        ("grow", [1.0, 0.36, 0.2], -2.1),
        ("shrink", [0.1, 0.75, 0.8], 2.1),
    ] {
        let paint = format!("{signal}_paint");
        let ball = format!("{signal}_ball");
        b.node(
            &paint,
            "material.pbr",
            json!({"base_color": color, "metallic": 0.0, "roughness": 0.35, "clearcoat": 0.5}),
        )
        .node(
            &ball,
            "geometry.shape",
            json!({"shape": "sphere", "radius": 1.0, "segments": 64, "rings": 48, "position_x": x, "position_y": 2.0}),
        )
        .feed(&paint, &ball)
        .show(&[&ball]);
        for axis in ["scale_x", "scale_y", "scale_z"] {
            b.drive(signal, &ball, axis);
        }
    }
    b.finish(name, 20.0)
}

fn smooth(name: &str) -> Document {
    let mut b = Build::stage(
        json!({"distance": 9.0, "pitch": 6.0, "yaw": 24.0, "target_y": 2.1, "fov": 38.0}),
        json!({"ambient_brightness": 90.0, "ambient_color": [0.6, 0.7, 1.0], "background": [0.01, 0.012, 0.022]}),
    );
    // The white block jumps with the square wave; the orange one follows it
    // through Smooth, up fast and down slowly.
    b.node(
        "gate",
        "animation.lfo",
        json!({"shape": "square", "frequency": 0.25, "minimum": 0.8, "maximum": 3.4}),
    )
    .node("glide", "signal.smooth", json!({"rise": 0.12, "fall": 1.1}))
    .node(
        "sun",
        "lighting.directional",
        json!({"intensity": 9000.0, "rotation_x": -35.0, "rotation_y": 35.0}),
    )
    .drive("gate", "glide", "value")
    .show(&["sun"]);
    for (signal, color, x) in [
        ("gate", [0.85, 0.86, 0.9], -1.6),
        ("glide", [1.0, 0.45, 0.12], 1.6),
    ] {
        let paint = format!("{signal}_paint");
        let block = format!("{signal}_block");
        b.node(
            &paint,
            "material.pbr",
            json!({"base_color": color, "metallic": 0.0, "roughness": 0.4}),
        )
        .node(
            &block,
            "geometry.shape",
            json!({"shape": "cube", "width": 1.2, "height": 1.2, "depth": 1.2,
                "position_x": x, "position_y": 0.8, "rotation_y": 20.0}),
        )
        .feed(&paint, &block)
        .drive(signal, &block, "position_y")
        .show(&[&block]);
    }
    trails(&mut b);
    b.finish(name, 16.0)
}

fn time(name: &str) -> Document {
    let mut b = Build::stage(
        json!({"distance": 7.5, "pitch": 12.0, "yaw": 25.0, "target_y": 2.6, "fov": 40.0}),
        json!({"ambient_brightness": 40.0, "ambient_color": [0.5, 0.6, 1.0], "background": [0.008, 0.008, 0.014]}),
    );
    b.node(
        "brass",
        "material.pbr",
        json!({"base_color": [1.0, 0.74, 0.36], "metallic": 1.0, "roughness": 0.3}),
    )
    .node(
        "ember",
        "material.pbr",
        json!({"base_color": [0.0, 0.0, 0.0], "emissive_color": [1.0, 0.5, 0.2], "emissive_strength": 12.0}),
    )
    .node(
        "core",
        "geometry.shape",
        json!({"shape": "sphere", "radius": 0.42, "position_y": 2.6}),
    )
    .node(
        "glow",
        "lighting.point",
        json!({"intensity": 600000.0, "color": [1.0, 0.65, 0.35], "range": 14.0, "position_y": 2.6, "position_z": 0.0}),
    )
    .node("bloom", "fx.bloom", json!({"amount": 0.25}))
    .feed("ember", "core")
    .show(&["core", "glow"])
    .effect("bloom");
    // Each ring turns on its own clock; over the 12 s loop they make one,
    // two and two turns and meet where they started.
    for (clock, speed, offset, axis, inner, outer) in [
        ("slow", 30.0, 0.0, "rotation_x", 2.25, 2.5),
        ("steady", 60.0, -360.0, "rotation_z", 1.7, 1.95),
        ("quick", -60.0, 360.0, "rotation_x", 1.15, 1.4),
    ] {
        let ring = format!("{clock}_ring");
        b.node(
            clock,
            "signal.time",
            json!({"speed": speed, "offset": offset}),
        )
        .node(
            &ring,
            "geometry.shape",
            json!({"shape": "torus", "inner_radius": inner, "outer_radius": outer, "position_y": 2.6}),
        )
        .feed("brass", &ring)
        .drive(clock, &ring, axis)
        .show(&[&ring]);
    }
    b.finish(name, 12.0)
}

fn audio(name: &str) -> Document {
    let mut b = Build::stage(
        json!({"distance": 11.0, "pitch": 3.0, "yaw": 12.0, "target_y": 0.0, "fov": 40.0, "auto_orbit": 3.0}),
        json!({"ambient_brightness": 0.0, "background": [0.0, 0.004, 0.006]}),
    );
    b.node(
        "led",
        "material.pbr",
        json!({"base_color": [0.0, 0.02, 0.02], "emissive_color": [0.1, 1.0, 0.6], "emissive_strength": 3.0}),
    )
    .node(
        "beat",
        "input.audio",
        json!({"band": "beat", "minimum": 0.1, "maximum": 0.38}),
    )
    .node("bloom", "fx.bloom", json!({"amount": 0.12}))
    .drive("beat", "bloom", "amount")
    .effect("bloom");
    // One tower per band, growing with how loud its part of the sound is.
    // In silence each rests at its minimum.
    for (index, (band, gain, rest)) in [
        ("bass", 1.3, 2.2),
        ("mid", 2.2, 3.6),
        ("treble", 3.0, 2.8),
        ("level", 1.6, 1.6),
    ]
    .into_iter()
    .enumerate()
    {
        let tower = format!("{band}_tower");
        b.node(
            band,
            "input.audio",
            json!({"band": band, "gain": gain, "minimum": rest, "maximum": 7.0}),
        )
        .node(
            &tower,
            "geometry.shape",
            json!({"shape": "cube", "width": 0.5, "height": 1.0, "depth": 0.5,
                "position_x": index as f64 * 1.3 - 1.95, "scale_y": rest}),
        )
        .feed("led", &tower)
        .drive(band, &tower, "scale_y")
        .show(&[&tower]);
    }
    b.finish(name, 60.0)
}

fn pointer(name: &str) -> Document {
    let mut b = Build::stage(
        json!({"distance": 10.5, "pitch": 0.0, "yaw": 0.0, "target_y": 4.1, "fov": 40.0}),
        json!({"ambient_brightness": 6.0, "background": [0.0, 0.0, 0.0]}),
    );
    b.node(
        "brick",
        "geometry.shape",
        json!({"shape": "cube", "width": 0.42, "height": 0.42, "depth": 0.42}),
    )
    .node(
        "plaster",
        "material.pbr",
        json!({"base_color": [0.85, 0.84, 0.82], "metallic": 0.0, "roughness": 0.8}),
    )
    .node(
        "wall",
        "clone.cloner",
        json!({"layout": "grid", "columns": 34, "rows": 18, "layers": 1, "spacing": 0.46, "mode": "builtin"}),
    )
    .node(
        "relief",
        "effector.random",
        json!({"seed": 3, "jitter": 0.14, "scale_variation": 0.3}),
    )
    .node(
        "torch",
        "lighting.point",
        json!({"intensity": 220000.0, "color": [1.0, 0.8, 0.55], "range": 9.0, "radius": 0.05,
            "shadows": true, "position_y": 4.1, "position_z": 1.5}),
    )
    // Ranges match what the camera sees of the wall, so the light sits
    // under the pointer.
    .node(
        "pointer_x",
        "input.pointer",
        json!({"axis": "x", "minimum": -6.8, "maximum": 6.8}),
    )
    .node(
        "pointer_y",
        "input.pointer",
        json!({"axis": "y", "minimum": 0.3, "maximum": 7.9}),
    )
    .feed("plaster", "brick")
    .feed("brick", "wall")
    .feed("relief", "wall")
    .drive("pointer_x", "torch", "position_x")
    .drive("pointer_y", "torch", "position_y")
    .show(&["wall", "torch"]);
    b.finish(name, 60.0)
}

fn midi(name: &str) -> Document {
    let mut b = Build::stage(
        json!({"distance": 13.0, "pitch": 12.0, "target_y": 1.0, "fov": 42.0, "auto_orbit": 12.0}),
        json!({"ambient_brightness": 0.0, "background": [0.006, 0.003, 0.0]}),
    );
    b.node(
        "bead",
        "geometry.shape",
        json!({"shape": "sphere", "radius": 0.07, "segments": 12, "rings": 8}),
    )
    .node(
        "amber",
        "material.pbr",
        json!({"base_color": [0.02, 0.01, 0.0], "emissive_color": [1.0, 0.6, 0.15], "emissive_strength": 5.0}),
    )
    .node(
        "helix",
        "clone.cloner",
        json!({"layout": "spiral", "count": 300, "radius": 1.8, "height": 6.0, "turns": 4.0}),
    )
    // Knobs 1 to 3 of any controller: how many beads, how tightly wound,
    // how wide. The minimums are what shows before a knob is touched.
    .node(
        "knob_1",
        "input.midi",
        json!({"channel": 1, "controller": 1, "minimum": 300.0, "maximum": 1500.0}),
    )
    .node(
        "knob_2",
        "input.midi",
        json!({"channel": 1, "controller": 2, "minimum": 4.0, "maximum": 18.0}),
    )
    .node(
        "knob_3",
        "input.midi",
        json!({"channel": 1, "controller": 3, "minimum": 1.8, "maximum": 4.6}),
    )
    .node("bloom", "fx.bloom", json!({"amount": 0.3}))
    .feed("amber", "bead")
    .feed("bead", "helix")
    .drive("knob_1", "helix", "count")
    .drive("knob_2", "helix", "turns")
    .drive("knob_3", "helix", "radius")
    .show(&["helix"])
    .effect("bloom");
    b.finish(name, 60.0)
}

fn scene(name: &str) -> Document {
    let mut b = Build::stage(
        json!({"distance": 12.0, "pitch": 14.0, "yaw": 30.0, "target_y": 1.6, "fov": 40.0, "auto_orbit": 6.0}),
        json!({"show_grid": true, "ambient_color": [0.45, 0.6, 1.0], "ambient_brightness": 120.0,
            "background": [0.01, 0.014, 0.03]}),
    );
    // One of each thing a Scene collects: a shape, clones, particles, a
    // light and an atmosphere.
    b.node(
        "monolith",
        "geometry.shape",
        json!({"shape": "cube", "width": 1.1, "height": 3.2, "depth": 1.1, "position_y": 1.6}),
    )
    .node(
        "orb",
        "geometry.shape",
        json!({"shape": "sphere", "radius": 0.22}),
    )
    .node(
        "halo",
        "clone.cloner",
        json!({"layout": "ring", "count": 20, "radius": 3.0, "position_y": -0.4}),
    )
    .node(
        "sparks",
        "particles.emitter",
        json!({"rate": 500.0, "lifetime": 2.4, "speed": 3.4, "spread": 28.0, "gravity": -3.0, "turbulence": 0.6,
            "size": 0.05, "color": [1.0, 0.7, 0.3], "color_end": [1.0, 0.2, 0.5], "brightness": 6.0,
            "position_y": 3.25}),
    )
    .node(
        "sun",
        "lighting.directional",
        json!({"intensity": 8000.0, "color": [1.0, 0.88, 0.75], "rotation_x": -38.0, "rotation_y": 50.0}),
    )
    .node(
        "air",
        "environment.atmosphere",
        json!({"fog_density": 0.03, "fog_color": [0.03, 0.05, 0.1],
            "sky_top": [0.01, 0.02, 0.08], "sky_horizon": [0.12, 0.16, 0.34], "sky_bottom": [0.01, 0.014, 0.03]}),
    )
    .node(
        "daylight",
        "animation.lfo",
        json!({"frequency": 0.08, "minimum": 15.0, "maximum": 420.0}),
    )
    .node("bloom", "fx.bloom", json!({"amount": 0.2}))
    .feed("orb", "halo")
    .drive("daylight", "scene", "ambient_brightness")
    .show(&["monolith", "halo", "sparks", "sun", "air"])
    .effect("bloom");
    b.finish(name, 25.0)
}

fn output(name: &str) -> Document {
    let mut b = Build::stage(
        json!({"distance": 5.6, "pitch": 14.0, "yaw": 20.0, "target_y": 1.6, "fov": 40.0, "auto_orbit": 12.0}),
        json!({"ambient_brightness": 15.0, "ambient_color": [0.5, 0.6, 1.0], "background": [0.006, 0.006, 0.01]}),
    );
    // The whole chain at its smallest: a Scene, a Camera and a stack of
    // effects all arrive at the Output.
    b.node(
        "planet",
        "geometry.shape",
        json!({"shape": "sphere", "radius": 0.95, "segments": 64, "rings": 48, "position_y": 1.6}),
    )
    .node(
        "ring",
        "geometry.shape",
        json!({"shape": "torus", "inner_radius": 1.45, "outer_radius": 1.75,
            "position_y": 1.6, "rotation_x": 22.0, "rotation_z": 12.0, "scale_y": 0.25}),
    )
    .node(
        "porcelain",
        "material.pbr",
        json!({"base_color": [0.9, 0.9, 0.92], "metallic": 0.0, "roughness": 0.3, "clearcoat": 1.0}),
    )
    .node(
        "warm",
        "lighting.point",
        json!({"color": [1.0, 0.3, 0.15], "intensity": 1400000.0, "range": 16.0, "shadows": true,
            "position_x": 3.5, "position_y": 3.4, "position_z": 3.0}),
    )
    .node(
        "cool",
        "lighting.point",
        json!({"color": [0.15, 0.45, 1.0], "intensity": 1800000.0, "range": 16.0,
            "position_x": -3.5, "position_y": 2.2, "position_z": -3.0}),
    )
    .node("bloom", "fx.bloom", json!({"amount": 0.25}))
    .node("aberration", "fx.aberration", json!({"amount": 0.012}))
    .node("vignette", "fx.vignette", json!({"amount": 0.6}))
    .feed("porcelain", "planet")
    .feed("porcelain", "ring")
    .show(&["planet", "ring", "warm", "cool"])
    .effect("bloom")
    .effect("aberration")
    .effect("vignette");
    b.finish(name, 30.0)
}

/// The examples built for one node each, in registry order. A node missing
/// here has a showcase for its example instead.
pub(crate) fn all() -> Vec<Example> {
    let example = Example::for_node;
    vec![
        example("node-imported-glb", "asset.glb", "model", imported_glb).with_asset(TOTEM),
        example("node-geometry", "geometry.shape", "torus", geometry),
        example("node-twist", "deform.twist", "twist", twist),
        example("node-pbr-material", "material.pbr", "lacquer", pbr_material),
        example(
            "node-compute-field",
            "field.compute2d",
            "field",
            compute_field,
        ),
        example("node-pattern", "texture.pattern", "dots", pattern),
        example("node-image", "texture.image", "picture", image).with_asset(DUNES),
        example("node-video", "texture.video", "clip", video).with_asset(RIPPLES),
        example("node-camera-feed", "texture.webcam", "feed", camera_feed),
        example(
            "node-random-effector",
            "effector.random",
            "scatter",
            random_effector,
        ),
        example(
            "node-noise-effector",
            "effector.noise",
            "swell",
            noise_effector,
        ),
        example("node-sun-light", "lighting.directional", "sun", sun_light),
        example("node-point-light", "lighting.point", "lamp", point_light),
        example("node-spot-light", "lighting.spot", "red", spot_light),
        example(
            "node-atmosphere",
            "environment.atmosphere",
            "air",
            atmosphere,
        ),
        example("node-orbit-camera", "camera.orbit", "camera", orbit_camera),
        example("node-bloom", "fx.bloom", "bloom", bloom),
        example(
            "node-chromatic-aberration",
            "fx.aberration",
            "aberration",
            aberration,
        ),
        example("node-vignette", "fx.vignette", "vignette", vignette),
        example("node-colour-grade", "fx.grade", "grade", grade),
        example("node-film-grain", "fx.grain", "grain", grain),
        example("node-kaleidoscope", "fx.kaleido", "kaleido", kaleido),
        example("node-pixelate", "fx.pixelate", "pixelate", pixelate),
        example("node-lfo", "animation.lfo", "sine", lfo),
        example("node-noise", "signal.noise", "wander_x", noise),
        example("node-math", "signal.math", "sum", math),
        example("node-remap", "signal.remap", "grow", remap),
        example("node-smooth", "signal.smooth", "glide", smooth),
        example("node-time", "signal.time", "slow", time),
        example("node-audio", "input.audio", "bass", audio),
        example("node-pointer", "input.pointer", "pointer_x", pointer),
        example("node-midi-cc", "input.midi", "knob_1", midi),
        example("node-scene", "scene.compose", "scene", scene),
        example("node-output", "render.output", "output", output),
    ]
}
