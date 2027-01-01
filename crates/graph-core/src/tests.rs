use super::*;
use serde_json::{Value, json};
use std::collections::BTreeSet;

fn link(doc: &mut Document, from: &str, from_port: &str, to: &str, to_port: &str) {
    doc.edges.push(Edge::new(from, from_port, to, to_port));
}

fn unlink(doc: &mut Document, to: &str, to_port: &str) {
    doc.edges
        .retain(|e| !(e.to.node == to && e.to.port == to_port));
}

fn node_mut<'a>(doc: &'a mut Document, id: &str) -> &'a mut Node {
    doc.nodes.iter_mut().find(|n| n.id == id).unwrap()
}

fn set(doc: &mut Document, id: &str, name: &str, value: Value) {
    node_mut(doc, id).params.insert(name.into(), value);
}

fn item<'a>(controls: &'a Controls, id: &str) -> &'a SceneItemDesc {
    controls.scene_items.iter().find(|i| i.id == id).unwrap()
}

/// Evaluate a document at `time` with the given inputs, one frame.
fn at(doc: &Document, time: f32, live: &LiveInputs) -> (Controls, Evaluation) {
    let validated = validate(doc).unwrap();
    compile_at(
        doc,
        &validated,
        Frame {
            time,
            delta: 1.0 / 60.0,
        },
        live,
        &mut SignalState::default(),
    )
}

#[test]
fn demo_compiles_to_live_renderer_controls() {
    let doc = Document::demo();
    let p = compile(&doc).unwrap();
    assert!(p.field_visible);
    assert_eq!(p.scene_items.len(), 2);
    assert_eq!(p.clone_sets.len(), 1);
    assert_eq!(p.clone_sets[0].count, 2000);
    assert_eq!(p.clone_sets[0].mode, "custom");
    assert_eq!(p.post.bloom, 0.18);
    assert_eq!(p.params["bloom"], 0.18);
    assert_eq!(p.post.vignette, 0.35);
    assert_eq!(validate(&doc).unwrap().order.len(), doc.nodes.len());
    let saved = serde_json::to_string(&doc).unwrap();
    assert_eq!(serde_json::from_str::<Document>(&saved).unwrap(), doc);
}

#[test]
fn removing_a_connection_deactivates_its_output() {
    let mut doc = Document::demo();
    unlink(&mut doc, "scene", "clones");
    assert!(compile(&doc).unwrap().clone_sets.is_empty());
    doc.edges.retain(|e| e.from.node != "model");
    assert!(
        compile(&doc)
            .unwrap()
            .scene_items
            .iter()
            .all(|i| i.id != "model")
    );
    unlink(&mut doc, "output", "effects");
    assert_eq!(compile(&doc).unwrap().post, PostDesc::default());
}

#[test]
fn invalid_ports_and_duplicates_are_rejected() {
    let mut doc = Document::demo();
    link(&mut doc, "cube", "geometry", "output", "scene");
    assert!(validate(&doc).unwrap_err().0.contains("incompatible ports"));
    doc.edges.pop();
    doc.edges.push(doc.edges[0].clone());
    assert!(validate(&doc).unwrap_err().0.contains("duplicate"));
    doc.edges.pop();
    // Only number parameters are sockets: an enum is not.
    doc.nodes.push(Node::new("lfo", "animation.lfo", 0.0, 0.0));
    link(&mut doc, "lfo", "value", "clones", "mode");
    assert!(validate(&doc).unwrap_err().0.contains("unknown input"));
}

#[test]
fn cycles_and_invalid_parameters_fail() {
    let mut doc = Document::demo();
    doc.nodes.push(Node::new("a", "animation.lfo", 0.0, 800.0));
    doc.nodes.push(Node::new("b", "signal.math", 0.0, 900.0));
    link(&mut doc, "a", "value", "b", "a");
    link(&mut doc, "b", "value", "a", "frequency");
    assert_eq!(validate(&doc).unwrap_err().0, "graph contains a cycle");
    doc.edges.pop();
    set(&mut doc, "model", "spin_speed", json!(99.0));
    assert!(validate(&doc).unwrap_err().0.contains("out of range"));
}

#[test]
fn every_connected_cloner_renders_independently() {
    let mut doc = Document::demo();
    set(&mut doc, "clones", "count", json!(7654));
    set(&mut doc, "clones", "mode", json!("builtin"));
    doc.nodes.push(
        Node::new("second", "clone.cloner", 100.0, 900.0)
            .with("layout", json!("grid"))
            .with("columns", json!(10))
            .with("rows", json!(6))
            .with("layers", json!(5)),
    );
    // A detached cloner is editable but does not render.
    assert_eq!(compile(&doc).unwrap().clone_sets.len(), 1);
    link(&mut doc, "cube", "geometry", "second", "source");
    link(&mut doc, "second", "instances", "scene", "clones");
    let sets = compile(&doc).unwrap().clone_sets;
    assert_eq!(sets.len(), 2);
    assert_eq!((sets[0].count, sets[0].mode.as_str()), (7654, "builtin"));
    assert_eq!(
        (sets[1].count, sets[1].distribution),
        (300, CloneDistribution::Grid)
    );
    assert_eq!(sets[1].mode, "custom");
}

#[test]
fn spatial_settings_compile_to_renderer_and_stay_backward_compatible() {
    let mut doc = Document::demo();
    set(&mut doc, "model", "position_x", json!(4.25));
    set(&mut doc, "model", "rotation_y", json!(90.0));
    set(&mut doc, "model", "scale_x", json!(32.0));
    set(&mut doc, "cube", "position_y", json!(2.0));
    set(&mut doc, "clones", "rotation_z", json!(22.0));
    let result = compile(&doc).unwrap();
    let model = item(&result, "model");
    assert_eq!(model.transform.position[0], 4.25);
    assert_eq!(model.transform.rotation[1], 90.0);
    assert_eq!(model.transform.scale[0], 32.0);
    assert_eq!(item(&result, "cube").transform.position[1], 2.0);
    assert_eq!(result.clone_sets[0].transform.rotation[2], 22.0);
    assert_eq!(result.clone_sets[0].source_transform.position[1], 2.0);
    // Older saved graphs omit these keys: default physical transforms survive.
    doc.nodes.iter_mut().for_each(|n| {
        n.params.retain(|k, _| {
            !k.starts_with("position_") && !k.starts_with("rotation_") && !k.starts_with("scale_")
        })
    });
    let prior = compile(&doc).unwrap();
    assert_eq!(item(&prior, "model").transform.scale, [100.0; 3]);
    assert_eq!(item(&prior, "cube").transform.scale, [1.0; 3]);
}

#[test]
fn two_cubes_with_independent_materials_and_transforms_compile() {
    let mut doc = Document::demo();
    doc.nodes.push(
        Node::new("cube-two", "geometry.shape", 140.0, 750.0).with("position_x", json!(3.25)),
    );
    doc.nodes.push(
        Node::new("mat-red", "material.pbr", 50.0, 950.0)
            .with("base_color", json!([1.0, 0.1, 0.2])),
    );
    link(&mut doc, "mat-red", "material", "cube-two", "material");
    link(&mut doc, "cube-two", "geometry", "scene", "geometry");
    let result = compile(&doc).unwrap();
    assert_eq!(item(&result, "cube-two").transform.position[0], 3.25);
    assert_eq!(
        item(&result, "cube-two").material.base_color,
        [1.0, 0.1, 0.2]
    );
    assert_eq!(
        item(&result, "cube").material.base_color,
        MaterialDesc::default().base_color
    );
}

#[test]
fn typed_parameter_bounds_and_multiport_duplicate_rules() {
    let mut doc = Document::demo();
    set(&mut doc, "material", "base_color", json!([1.0, 0.4]));
    assert!(validate(&doc).unwrap_err().0.contains("RGB channels"));
    set(&mut doc, "material", "base_color", json!([1.0, 0.4, 0.2]));
    set(&mut doc, "cube", "visible", json!(0));
    assert!(validate(&doc).unwrap_err().0.contains("boolean"));
    set(&mut doc, "cube", "visible", json!(false));
    assert!(!item(&compile(&doc).unwrap(), "cube").visible);
    let repeat = doc
        .edges
        .iter()
        .find(|e| e.from.node == "cube" && e.to.port == "geometry")
        .unwrap()
        .clone();
    doc.edges.push(repeat);
    assert!(validate(&doc).unwrap_err().0.contains("duplicate"));
}

#[test]
fn bundled_v1_preset_opens_upgraded_into_stable_scene_ids() {
    let fixture = include_str!("../../../assets/presets/two-material-cubes.grafix.json");
    let doc = Document::from_json(fixture).unwrap();
    assert_eq!(doc.format_version, FORMAT_VERSION);
    let result = compile(&doc).unwrap();
    assert_eq!(result.scene_items.len(), 2);
    assert_eq!(result.scene_lights.len(), 2);
    assert_eq!(result.scene_items[0].id, "cube-red");
    assert_eq!(result.scene_items[0].transform.position[0], -2.0);
    assert_eq!(result.scene_items[1].transform.position[0], 2.0);
    assert_ne!(
        result.scene_items[0].material,
        result.scene_items[1].material
    );
    assert!(result.clone_sets.is_empty());
}

#[test]
fn connected_cloner_inherits_source_material_and_textures() {
    let mut doc = Document::demo();
    set(
        &mut doc,
        "material",
        "base_color",
        json!([0.92, 0.12, 0.08]),
    );
    set(&mut doc, "material", "metallic", json!(0.8));
    doc.nodes
        .push(Node::new("checks", "texture.pattern", 0.0, 0.0));
    link(&mut doc, "checks", "texture", "material", "base_texture");
    let compiled = compile(&doc).unwrap();
    let linked = compiled.clone_sets[0]
        .material
        .clone()
        .expect("source material");
    assert_eq!(linked.base_color, [0.92, 0.12, 0.08]);
    assert_eq!(linked.metallic, 0.8);
    assert_eq!(linked.base_texture.as_deref(), Some("checks"));
    assert_eq!(item(&compiled, "cube").material, linked);
    // Two users of one texture share one texture source.
    assert_eq!(compiled.textures.len(), 1);
    assert!(matches!(
        compiled.textures[0].source,
        TextureSource::Pattern { .. }
    ));
    unlink(&mut doc, "cube", "material");
    assert!(compile(&doc).unwrap().clone_sets[0].material.is_none());
}

#[test]
fn execution_status_explains_fast_material_approximation_and_unconnected_nodes() {
    let mut doc = Document::demo();
    let statuses = execution_status(&doc).unwrap();
    assert_eq!(
        statuses.iter().find(|s| s.id == "material").unwrap().state,
        "partial"
    );
    assert_eq!(
        statuses.iter().find(|s| s.id == "model").unwrap().state,
        "active"
    );
    doc.nodes
        .push(Node::new("scratch", "geometry.shape", 10.0, 100.0));
    assert_eq!(
        execution_status(&doc).unwrap().last().unwrap().state,
        "inactive"
    );
    set(&mut doc, "clones", "mode", json!("builtin"));
    let material = execution_status(&doc).unwrap();
    assert_eq!(
        material.iter().find(|s| s.id == "material").unwrap().state,
        "active"
    );
}

#[test]
fn human_readable_labels_roundtrip_without_breaking_legacy_graphs() {
    let mut doc = Document::demo();
    doc.nodes[0].label = Some("Hero boombox".into());
    let restored = Document::from_json(&serde_json::to_string(&doc).unwrap()).unwrap();
    assert_eq!(restored.nodes[0].label.as_deref(), Some("Hero boombox"));
    let mut invalid = restored;
    invalid.nodes[0].label = Some(" ".into());
    assert!(validate(&invalid).unwrap_err().0.contains("invalid label"));
}

#[test]
fn every_cloner_layout_compiles_its_own_distribution() {
    for (id, layout, expected, count) in [
        // A new grid is a flat 10 x 10 square; its count is ignored.
        ("grid", "grid", CloneDistribution::Grid, 100),
        ("radial", "ring", CloneDistribution::Radial, 500),
        ("spiral", "spiral", CloneDistribution::Spiral, 500),
    ] {
        let mut doc = Document::demo();
        doc.nodes
            .push(Node::new(id, "clone.cloner", 80.0, 800.0).with("layout", json!(layout)));
        unlink(&mut doc, "scene", "clones");
        link(&mut doc, "cube", "geometry", id, "source");
        link(&mut doc, id, "instances", "scene", "clones");
        let result = compile(&doc).unwrap();
        assert_eq!(result.clone_sets[0].distribution, expected);
        assert_eq!(result.clone_sets[0].count, count);
    }
}

#[test]
fn every_primitive_and_text_compiles_with_independent_geometry() {
    let mut doc = Document::demo();
    for (name, shape) in [
        ("sphere", "sphere"),
        ("cylinder", "cylinder"),
        ("cone", "cone"),
        ("plane", "plane"),
        ("torus", "torus"),
        ("words", "text"),
    ] {
        doc.nodes
            .push(Node::new(name, "geometry.shape", 10.0, 850.0).with("shape", json!(shape)));
        link(&mut doc, name, "geometry", "scene", "geometry");
        link(&mut doc, "material", "material", name, "material");
    }
    set(&mut doc, "words", "text", json!("HELLO\nWORLD"));
    let result = compile(&doc).unwrap();
    let kinds: Vec<_> = result.scene_items.iter().map(|o| o.shape.kind).collect();
    use SceneKind::*;
    assert_eq!(
        kinds,
        vec![Model, Cube, Sphere, Cylinder, Cone, Plane, Torus, Text]
    );
    assert_eq!(item(&result, "plane").shape.geometry.width, 1.0);
    let text = item(&result, "words").shape.text.clone().unwrap();
    assert_eq!(text.text, "HELLO\nWORLD");
    assert_eq!(text.align, 1);
    set(&mut doc, "words", "text", json!("bad\u{7}"));
    assert!(validate(&doc).unwrap_err().0.contains("control codes"));
    set(&mut doc, "words", "text", json!("ok"));
    set(&mut doc, "torus", "inner_radius", json!(1.0));
    assert!(validate(&doc).unwrap_err().0.contains("must exceed"));
}

#[test]
fn blank_scene_has_no_demo_geometry_and_owns_ambient_and_background() {
    let mut doc = Document::demo();
    doc.edges
        .retain(|e| e.to.node != "scene" || e.to.port == "scene");
    set(&mut doc, "scene", "show_grid", json!(false));
    set(&mut doc, "scene", "ambient_brightness", json!(25.0));
    set(&mut doc, "scene", "ambient_color", json!([0.3, 0.4, 0.5]));
    set(&mut doc, "scene", "background", json!([0.1, 0.0, 0.2]));
    let rendered = compile(&doc).unwrap();
    assert!(rendered.scene_items.is_empty() && rendered.scene_lights.is_empty());
    assert!(!rendered.show_grid);
    assert_eq!(rendered.ambient_brightness, 25.0);
    assert_eq!(rendered.ambient_color, [0.3, 0.4, 0.5]);
    assert_eq!(rendered.background, [0.1, 0.0, 0.2]);
}

#[test]
fn any_number_parameter_can_be_driven_by_a_signal() {
    let mut doc = Document::demo();
    // A square LFO is 1 for the first half of each cycle, 0 for the second.
    doc.nodes.push(
        Node::new("lfo", "animation.lfo", 0.0, 900.0)
            .with("shape", json!("square"))
            .with("frequency", json!(1.0))
            .with("minimum", json!(-3.0))
            .with("maximum", json!(5.0)),
    );
    link(&mut doc, "lfo", "value", "cube", "position_y");
    link(&mut doc, "lfo", "value", "camera", "distance");
    link(&mut doc, "lfo", "value", "bloom", "amount");
    let (high, evaluation) = at(&doc, 0.25, &LiveInputs::default());
    assert_eq!(item(&high, "cube").transform.position[1], 5.0);
    assert_eq!(high.camera.unwrap().orbit.distance, 5.0);
    // Values are clamped to the driven parameter's range.
    assert_eq!(high.post.bloom, 1.0);
    assert_eq!(evaluation.driven["cube.position_y"], 5.0);
    assert_eq!(evaluation.signals["lfo"], 5.0);
    let (low, _) = at(&doc, 0.75, &LiveInputs::default());
    assert_eq!(item(&low, "cube").transform.position[1], -3.0);
    assert_eq!(low.camera.unwrap().orbit.distance, 0.5);
    assert_eq!(low.post.bloom, 0.0);
    // The saved document never changes.
    assert_eq!(
        item(&compile(&doc).unwrap(), "cube").transform.position[1],
        0.0
    );
}

#[test]
fn modifiers_chain_in_graph_order() {
    let mut doc = Document::demo();
    doc.nodes
        .push(Node::new("time", "signal.time", 0.0, 0.0).with("speed", json!(2.0)));
    doc.nodes.push(
        Node::new("double", "signal.math", 0.0, 0.0)
            .with("operation", json!("multiply"))
            .with("b", json!(10.0)),
    );
    doc.nodes.push(
        Node::new("remap", "signal.remap", 0.0, 0.0)
            .with("in_min", json!(0.0))
            .with("in_max", json!(100.0))
            .with("out_min", json!(1.0))
            .with("out_max", json!(3.0)),
    );
    link(&mut doc, "time", "value", "double", "a");
    link(&mut doc, "double", "value", "remap", "value");
    link(&mut doc, "remap", "value", "cube", "scale_x");
    // time 2.5 -> 5 -> 50 -> halfway between 1 and 3.
    let (controls, evaluation) = at(&doc, 2.5, &LiveInputs::default());
    assert_eq!(evaluation.signals["double"], 50.0);
    assert_eq!(item(&controls, "cube").transform.scale[0], 2.0);
    // Remap clamps by default.
    let (clamped, _) = at(&doc, 40.0, &LiveInputs::default());
    assert_eq!(item(&clamped, "cube").transform.scale[0], 3.0);
}

#[test]
fn math_operations_follow_their_names() {
    let cases = [
        ("add", 6.0, 3.0, 9.0),
        ("subtract", 6.0, 3.0, 3.0),
        ("multiply", 6.0, 3.0, 18.0),
        ("divide", 6.0, 3.0, 2.0),
        ("divide", 6.0, 0.0, 0.0),
        ("min", 6.0, 3.0, 3.0),
        ("max", 6.0, 3.0, 6.0),
        ("power", 2.0, 3.0, 8.0),
        ("modulo", 7.0, 3.0, 1.0),
        ("modulo", -1.0, 3.0, 2.0),
    ];
    for (operation, a, b, expected) in cases {
        let mut doc = Document::demo();
        doc.nodes.push(
            Node::new("m", "signal.math", 0.0, 0.0)
                .with("operation", json!(operation))
                .with("a", json!(a))
                .with("b", json!(b)),
        );
        let (_, evaluation) = at(&doc, 0.0, &LiveInputs::default());
        assert_eq!(evaluation.signals["m"], expected, "{operation} {a} {b}");
    }
}

#[test]
fn lfo_shapes_hit_their_textbook_values() {
    let mut doc = Document::demo();
    for (id, shape) in [
        ("sine", "sine"),
        ("tri", "triangle"),
        ("saw", "saw"),
        ("sq", "square"),
    ] {
        doc.nodes.push(
            Node::new(id, "animation.lfo", 0.0, 0.0)
                .with("shape", json!(shape))
                .with("frequency", json!(1.0)),
        );
    }
    let value = |t: f32, id: &str| at(&doc, t, &LiveInputs::default()).1.signals[id];
    assert!((value(0.25, "sine") - 1.0).abs() < 1e-5);
    assert!((value(0.75, "sine") - 0.0).abs() < 1e-5);
    assert!((value(0.5, "tri") - 1.0).abs() < 1e-5);
    assert!((value(0.25, "saw") - 0.25).abs() < 1e-5);
    assert_eq!(value(0.4, "sq"), 1.0);
    assert_eq!(value(0.6, "sq"), 0.0);
}

#[test]
fn smoothing_rises_and_falls_with_its_own_time_constants() {
    let mut doc = Document::demo();
    doc.nodes.push(
        Node::new("s", "signal.smooth", 0.0, 0.0)
            .with("rise", json!(1.0))
            .with("fall", json!(0.0)),
    );
    doc.nodes
        .push(Node::new("audio", "input.audio", 0.0, 0.0).with("band", json!("level")));
    link(&mut doc, "audio", "value", "s", "value");
    let validated = validate(&doc).unwrap();
    let mut state = SignalState::default();
    let mut step = |level: f32, delta: f32| {
        let live = LiveInputs {
            audio: AudioBands {
                level,
                ..AudioBands::default()
            },
            ..LiveInputs::default()
        };
        compile_at(
            &doc,
            &validated,
            Frame { time: 0.0, delta },
            &live,
            &mut state,
        )
        .1
        .signals["s"]
    };
    assert_eq!(step(0.0, 0.0), 0.0);
    // One time constant: 1 - 1/e of the way up.
    let risen = step(1.0, 1.0);
    assert!((risen - (1.0 - (-1.0f32).exp())).abs() < 1e-5, "{risen}");
    // Zero fall time drops at once.
    assert_eq!(step(0.0, 1.0 / 60.0), 0.0);
}

#[test]
fn live_inputs_feed_audio_pointer_and_midi_nodes() {
    let mut doc = Document::demo();
    doc.nodes.push(
        Node::new("bass", "input.audio", 0.0, 0.0)
            .with("gain", json!(2.0))
            .with("minimum", json!(1.0))
            .with("maximum", json!(3.0)),
    );
    doc.nodes.push(Node::new("px", "input.pointer", 0.0, 0.0));
    doc.nodes.push(
        Node::new("knob", "input.midi", 0.0, 0.0)
            .with("channel", json!(2))
            .with("controller", json!(74)),
    );
    let mut live = LiveInputs {
        audio: AudioBands {
            bass: 0.25,
            ..AudioBands::default()
        },
        pointer: [0.5, -1.0],
        ..LiveInputs::default()
    };
    live.midi.insert(midi_key(2, 74), 0.5);
    let (_, evaluation) = at(&doc, 0.0, &live);
    assert_eq!(evaluation.signals["bass"], 2.0);
    assert_eq!(evaluation.signals["px"], 0.5);
    assert_eq!(evaluation.signals["knob"], 0.5);
    assert_eq!(midi_key(1, 0), 0);
    assert_eq!(midi_key(16, 127), 2047);
}

#[test]
fn integer_parameters_round_when_driven_and_reject_fractions_when_saved() {
    let mut doc = Document::demo();
    set(&mut doc, "clones", "count", json!(12.5));
    assert!(validate(&doc).unwrap_err().0.contains("out of range"));
    set(&mut doc, "clones", "count", json!(12.0));
    doc.nodes
        .push(Node::new("t", "signal.time", 0.0, 0.0).with("speed", json!(100.0)));
    link(&mut doc, "t", "value", "clones", "count");
    let (controls, _) = at(&doc, 1.234, &LiveInputs::default());
    assert_eq!(controls.clone_sets[0].count, 123);
}

#[test]
fn keyframes_animate_any_number_parameter() {
    let mut doc = Document::demo();
    let keys = |a: f32, b: f32| {
        vec![
            AnimationKey {
                time: 0.0,
                value: a,
            },
            AnimationKey {
                time: 2.0,
                value: b,
            },
        ]
    };
    doc.tracks.push(AnimationTrack {
        node: "cube".into(),
        parameter: "position_y".into(),
        interpolation: "linear".into(),
        keys: keys(0.0, 4.0),
    });
    doc.tracks.push(AnimationTrack {
        node: "material".into(),
        parameter: "roughness".into(),
        interpolation: "step".into(),
        keys: keys(0.2, 0.9),
    });
    doc.tracks.push(AnimationTrack {
        node: "camera".into(),
        parameter: "yaw".into(),
        interpolation: "smooth".into(),
        keys: keys(0.0, 100.0),
    });
    doc.tracks.push(AnimationTrack {
        node: "light".into(),
        parameter: "intensity".into(),
        interpolation: "".into(),
        keys: keys(0.0, 1000.0),
    });
    let (mid, _) = at(&doc, 1.0, &LiveInputs::default());
    assert_eq!(item(&mid, "cube").transform.position[1], 2.0);
    assert_eq!(item(&mid, "cube").material.roughness, 0.2);
    assert_eq!(mid.camera.unwrap().orbit.yaw, 50.0);
    assert_eq!(mid.scene_lights[0].intensity, 500.0);
    // Smooth eases: a quarter of the way in time is less than a quarter in value.
    let (early, _) = at(&doc, 0.5, &LiveInputs::default());
    assert!((early.camera.unwrap().orbit.yaw - 15.625).abs() < 1e-3);
    let (end, _) = at(&doc, 3.0, &LiveInputs::default());
    assert_eq!(item(&end, "cube").material.roughness, 0.9);
    let restored = Document::from_json(&serde_json::to_string(&doc).unwrap()).unwrap();
    assert_eq!(restored, doc);
    doc.tracks[0].keys[1].time = 0.0;
    assert!(validate(&doc).unwrap_err().0.contains("animation key"));
    doc.tracks[0].keys[1].time = 2.0;
    doc.tracks[0].parameter = "visible".into();
    assert!(
        validate(&doc)
            .unwrap_err()
            .0
            .contains("unsupported animation target")
    );
}

#[test]
fn deformers_chain_from_the_source_outwards() {
    let mut doc = Document::demo();
    doc.nodes
        .push(Node::new("twist", "deform.twist", 200.0, 750.0).with("axis", json!("z")));
    doc.nodes
        .push(Node::new("noise", "deform.noise", 300.0, 750.0).with("speed", json!(2.0)));
    link(&mut doc, "cube", "geometry", "twist", "source");
    link(&mut doc, "twist", "geometry", "noise", "source");
    link(&mut doc, "noise", "geometry", "scene", "geometry");
    let (controls, _) = at(&doc, 1.5, &LiveInputs::default());
    let shape = &item(&controls, "noise").shape;
    assert_eq!(shape.kind, SceneKind::Cube);
    assert!(matches!(
        shape.deforms[0],
        DeformDesc::Twist(TwistDesc { axis: 2, .. })
    ));
    assert!(matches!(shape.deforms[1], DeformDesc::Noise { phase, .. } if phase == 3.0));
    assert!(is_dynamic(&doc));
    unlink(&mut doc, "twist", "source");
    assert!(
        compile(&doc)
            .unwrap()
            .scene_items
            .iter()
            .all(|i| i.id != "noise")
    );
    let status = execution_status(&doc).unwrap();
    assert_eq!(
        status.iter().find(|s| s.id == "twist").unwrap().state,
        "incomplete"
    );
}

#[test]
fn bypassed_nodes_pass_their_input_through_or_drop_out() {
    let mut doc = Document::demo();
    doc.nodes
        .push(Node::new("twist", "deform.twist", 200.0, 750.0).with("axis", json!("z")));
    doc.nodes.push(
        Node::new("lfo", "animation.lfo", 0.0, 900.0)
            .with("shape", json!("square"))
            .with("minimum", json!(2.0))
            .with("maximum", json!(2.0)),
    );
    unlink(&mut doc, "scene", "geometry");
    link(&mut doc, "cube", "geometry", "twist", "source");
    link(&mut doc, "twist", "geometry", "scene", "geometry");
    link(&mut doc, "lfo", "value", "cube", "position_y");
    doc.tracks.push(AnimationTrack {
        node: "twist".into(),
        parameter: "angle".into(),
        interpolation: String::new(),
        keys: vec![AnimationKey {
            time: 0.0,
            value: 45.0,
        }],
    });
    assert!(matches!(
        without_bypassed(&doc),
        std::borrow::Cow::Borrowed(_)
    ));
    let on = compile(&doc).unwrap();
    assert_eq!(item(&on, "twist").shape.deforms.len(), 1);
    assert_eq!(on.post.bloom, 0.18);

    // A deformer hands its source on untouched; an effect and a modifier
    // with nothing to pass simply stop applying.
    for id in ["twist", "bloom", "lfo"] {
        node_mut(&mut doc, id).bypass = true;
    }
    let evaluated = without_bypassed(&doc);
    assert!(evaluated.tracks.is_empty());
    let (off, evaluation) = at(&evaluated, 0.25, &LiveInputs::default());
    assert!(off.scene_items.iter().all(|i| i.id != "twist"));
    assert!(item(&off, "cube").shape.deforms.is_empty());
    assert_eq!(item(&off, "cube").transform.position[1], 0.0);
    assert!(evaluation.signals.is_empty());
    assert_eq!(off.post.bloom, 0.0);
    assert_eq!(off.clone_sets.len(), 1);
    assert_eq!(compile(&doc).unwrap(), off);

    let status = execution_status(&doc).unwrap();
    let state = |id: &str| status.iter().find(|s| s.id == id).unwrap().state;
    assert_eq!(state("twist"), "bypassed");
    assert_eq!(state("bloom"), "bypassed");
    assert_eq!(state("cube"), "active");

    // The switch is saved with the project, and off by default.
    let saved = serde_json::to_string(&doc).unwrap();
    assert_eq!(Document::from_json(&saved).unwrap(), doc);
    assert_eq!(saved.matches("\"bypass\":true").count(), 3);
    assert!(
        !serde_json::to_string(&Document::demo())
            .unwrap()
            .contains("bypass")
    );
}

#[test]
fn effectors_apply_only_when_linked_to_a_live_cloner() {
    let mut doc = Document::demo();
    doc.nodes
        .push(Node::new("random", "effector.random", 140.0, 920.0).with("seed", json!(42.0)));
    doc.nodes
        .push(Node::new("flow", "effector.noise", 140.0, 990.0).with("amplitude", json!(2.0)));
    assert!(compile(&doc).unwrap().clone_sets[0].random.is_none());
    link(&mut doc, "random", "effector", "clones", "effector");
    link(&mut doc, "flow", "effector", "clones", "effector");
    let set = compile(&doc).unwrap().clone_sets[0].clone();
    assert_eq!(set.random.unwrap().seed, 42);
    assert_eq!(set.noise.unwrap().amplitude, 2.0);
    set_seed_fraction_is_rejected(&mut doc);
}

fn set_seed_fraction_is_rejected(doc: &mut Document) {
    set(doc, "random", "seed", json!(3.5));
    assert!(validate(doc).unwrap_err().0.contains("range"));
}

#[test]
fn imported_glb_compiles_to_real_resource_path_and_invalid_ids_reject() {
    let mut doc = Document::demo();
    let hash = "a".repeat(64);
    doc.nodes
        .push(Node::new("imported", "asset.glb", 200.0, 850.0).with("asset_ref", json!(hash)));
    link(&mut doc, "imported", "object", "scene", "model");
    let compiled = compile(&doc).unwrap();
    assert_eq!(
        item(&compiled, "imported").asset_path.as_deref(),
        Some(format!("uploads://{hash}.glb").as_str())
    );
    set(&mut doc, "imported", "asset_ref", json!("../unsafe.glb"));
    assert!(validate(&doc).unwrap_err().0.contains("asset ID"));
}

#[test]
fn lights_particles_atmosphere_camera_and_effects_compile() {
    let mut doc = Document::demo();
    doc.nodes
        .push(Node::new("bulb", "lighting.point", 0.0, 0.0).with("range", json!(7.0)));
    doc.nodes
        .push(Node::new("spot", "lighting.spot", 0.0, 0.0).with("outer_angle", json!(40.0)));
    doc.nodes.push(
        Node::new("sparks", "particles.emitter", 0.0, 0.0)
            .with("rate", json!(1000.0))
            .with("lifetime", json!(2.5)),
    );
    doc.nodes
        .push(Node::new("air", "environment.atmosphere", 0.0, 0.0));
    for (id, kind) in [
        ("grade", "fx.grade"),
        ("grain", "fx.grain"),
        ("kaleido", "fx.kaleido"),
        ("pixel", "fx.pixelate"),
        ("trails", "fx.feedback"),
    ] {
        doc.nodes.push(Node::new(id, kind, 0.0, 0.0));
        link(&mut doc, id, "effect", "output", "effects");
    }
    link(&mut doc, "bulb", "light", "scene", "light");
    link(&mut doc, "spot", "light", "scene", "light");
    link(&mut doc, "sparks", "particles", "scene", "particles");
    link(&mut doc, "air", "environment", "scene", "environment");
    set(&mut doc, "camera", "fov", json!(70.0));
    set(&mut doc, "camera", "auto_orbit", json!(10.0));
    let (c, _) = at(&doc, 2.0, &LiveInputs::default());
    let kinds: Vec<_> = c.scene_lights.iter().map(|l| l.kind).collect();
    assert_eq!(
        kinds,
        vec![LightKind::Directional, LightKind::Point, LightKind::Spot]
    );
    assert_eq!(c.scene_lights[1].range, 7.0);
    assert_eq!(c.scene_lights[2].outer_angle, 40.0);
    assert_eq!(c.particles.len(), 1);
    assert_eq!(c.particles[0].capacity(), 2500);
    assert_eq!(c.environment.fog.unwrap().mode, 2);
    assert!(c.environment.sky.is_some());
    let camera = c.camera.unwrap();
    assert_eq!(camera.fov, 70.0);
    assert!((camera.orbit.yaw - 54.377).abs() < 1e-3);
    assert!(c.post.grade.is_some() && c.post.grain.is_some() && c.post.kaleido.is_some());
    assert_eq!(c.post.pixelate, Some(8.0));
    assert_eq!(c.post.feedback.unwrap().amount, 0.85);
    // One effect of each kind per output.
    doc.nodes.push(Node::new("grade2", "fx.grade", 0.0, 0.0));
    link(&mut doc, "grade2", "effect", "output", "effects");
    assert!(
        validate(&doc)
            .unwrap_err()
            .0
            .contains("already has a Colour Grade")
    );
    doc.edges.pop();
    set(&mut doc, "spot", "inner_angle", json!(60.0));
    assert!(validate(&doc).unwrap_err().0.contains("inner_angle"));
}

#[test]
fn dynamic_documents_are_detected() {
    let mut doc = Document::demo();
    assert!(!is_dynamic(&doc));
    doc.nodes.push(Node::new("lfo", "animation.lfo", 0.0, 0.0));
    assert!(!is_dynamic(&doc), "an unconnected modifier changes nothing");
    link(&mut doc, "lfo", "value", "cube", "position_x");
    assert!(is_dynamic(&doc));
    doc.edges.pop();
    set(&mut doc, "camera", "auto_orbit", json!(5.0));
    assert!(is_dynamic(&doc));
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
}

/// A format-1 project as the previous release saved it: bloom, aberration
/// and vignette on their own Output inputs, one LFO driving all three with
/// minimum/maximum as fractions of each effect's range, and an inert Add.
fn v1_project() -> Value {
    let node = |id: &str, ty: &str, params: Value| json!({"id": id, "type": ty, "version": 1, "params": params, "ui": {"x": 0, "y": 0}});
    let edge = |a: &str, b: &str, c: &str, d: &str| json!({"from": {"node": a, "port": b}, "to": {"node": c, "port": d}});
    json!({
        "format_version": 1,
        "name": "Old",
        "nodes": [
            node("scene", "scene.compose", json!({})),
            node("camera", "camera.orbit", json!({})),
            node("bloom", "fx.bloom", json!({"amount": 0.18})),
            node("chromatic", "fx.aberration", json!({"amount": 0.006})),
            node("vignette", "fx.vignette", json!({"amount": 0.35})),
            node("lfo", "animation.lfo", json!({"frequency": 0.25, "minimum": 0.0, "maximum": 0.6})),
            node("sum", "math.add", json!({})),
            node("output", "render.output", json!({})),
        ],
        "edges": [
            edge("scene", "scene", "output", "scene"),
            edge("camera", "camera", "output", "camera"),
            edge("bloom", "effect", "output", "bloom"),
            edge("chromatic", "effect", "output", "aberration"),
            edge("vignette", "effect", "output", "vignette"),
            edge("lfo", "value", "bloom", "amount"),
            edge("lfo", "value", "chromatic", "amount"),
            edge("lfo", "value", "vignette", "amount"),
        ],
    })
}

#[test]
fn format_one_projects_look_the_same_after_upgrade() {
    let doc = Document::from_json(&v1_project().to_string()).unwrap();
    assert_eq!(doc.format_version, FORMAT_VERSION);
    assert!(
        doc.edges
            .iter()
            .filter(|e| e.to.node == "output")
            .all(|e| ["scene", "camera", "effects"].contains(&e.to.port.as_str()))
    );
    assert_eq!(doc.node("sum").unwrap().type_id, "signal.math");
    assert_eq!(option(doc.node("sum").unwrap(), "operation", ""), "add");
    // Format 1 evaluated effect = lo + (min + (max-min)(0.5+0.5 sin)) (hi-lo)
    // with bloom and vignette on 0..1 and aberration on 0..0.05. At t = 1 s a
    // 0.25 Hz sine peaks, so the old engine showed 0.6, 0.03 and 0.6.
    let (peak, _) = at(&doc, 1.0, &LiveInputs::default());
    assert!((peak.post.bloom - 0.6).abs() < 1e-5);
    assert!((peak.post.vignette - 0.6).abs() < 1e-5);
    assert!(
        (peak.post.aberration - 0.03).abs() < 1e-6,
        "{}",
        peak.post.aberration
    );
    // The aberration needed its own copy of the LFO.
    assert_eq!(
        doc.nodes
            .iter()
            .filter(|n| n.type_id == "animation.lfo")
            .count(),
        2
    );
    let (trough, _) = at(&doc, 3.0, &LiveInputs::default());
    assert!(trough.post.bloom.abs() < 1e-5 && trough.post.aberration.abs() < 1e-6);
}

#[test]
fn downstream_lists_every_node_an_edit_reaches() {
    let doc = Document::demo();
    assert_eq!(
        downstream(&doc, "material"),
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
    let order = validate(&doc).unwrap().order;
    let position = |id: &str| order.iter().position(|n| n == id).unwrap();
    for edge in &doc.edges {
        assert!(position(&edge.from.node) < position(&edge.to.node));
    }
}

#[test]
fn registry_lists_every_family_with_unique_types_and_modulatable_numbers() {
    let specs = registry();
    let mut seen = BTreeSet::new();
    for spec in specs {
        assert!(seen.insert(spec.type_id), "duplicate {}", spec.type_id);
        for param in &spec.params {
            assert!(
                param.default.is_number() == (param.kind == "number"),
                "{}.{}",
                spec.type_id,
                param.name
            );
            assert!(
                spec.inputs.iter().all(|p| p.name != param.name),
                "{}.{} shadows a socket",
                spec.type_id,
                param.name
            );
        }
        // Defaults always validate.
        if spec.type_id == "render.output" {
            continue;
        }
        let mut doc = Document::demo();
        doc.nodes.push(Node::new("probe", spec.type_id, 0.0, 0.0));
        validate(&doc).unwrap_or_else(|e| panic!("{}: {e}", spec.type_id));
    }
    let categories: BTreeSet<_> = specs.iter().map(|s| s.category).collect();
    for family in [
        "Particles",
        "Modifiers",
        "Inputs",
        "Lights",
        "Environment",
        "Post FX",
        "Textures",
        "Deformers",
        "Effectors",
        "Cloners",
    ] {
        assert!(categories.contains(family), "{family}");
    }
}

#[test]
fn every_example_opens_validates_and_renders_something() {
    let examples = crate::examples();
    assert!(examples.len() >= 11);
    let mut slugs = std::collections::BTreeSet::new();
    for example in &examples {
        assert!(
            slugs.insert(example.slug),
            "duplicate slug {}",
            example.slug
        );
        // Through the same door a saved project takes.
        let json = serde_json::to_string(&example.document).unwrap();
        let document = Document::from_json(&json)
            .unwrap_or_else(|e| panic!("{} does not open: {e}", example.slug));
        let validated = validate(&document).unwrap();
        // Every node in an example is wired into the output.
        for node in &document.nodes {
            assert!(
                validated.active.contains(&node.id),
                "{}: {} is not connected",
                example.slug,
                node.id
            );
        }
        let controls = compile(&document).unwrap();
        let visible =
            controls.scene_items.len() + controls.clone_sets.len() + controls.particles.len();
        assert!(visible > 0, "{} renders nothing", example.slug);
        assert!(controls.camera.is_some(), "{} has no camera", example.slug);
    }
}

#[test]
fn each_capability_has_an_example_that_uses_it() {
    let examples = crate::examples();
    let uses = |slug: &str, type_id: &str| {
        examples
            .iter()
            .find(|e| e.slug == slug)
            .unwrap_or_else(|| panic!("no example {slug}"))
            .document
            .nodes
            .iter()
            .any(|n| n.type_id == type_id)
    };
    assert!(uses("particle-fountain", "particles.emitter"));
    assert!(uses("orrery", "animation.lfo") && uses("orrery", "effector.random"));
    assert!(uses("pulse", "input.audio") && uses("pulse", "signal.math"));
    assert!(uses("light-rig", "lighting.spot") && uses("light-rig", "lighting.point"));
    assert!(uses("firefly-forest", "environment.atmosphere"));
    assert!(uses("firefly-forest", "signal.noise"));
    assert!(uses("molten", "texture.pattern") && uses("molten", "deform.noise"));
    assert!(uses("showroom", "asset.boombox"));
    assert!(examples.iter().any(|e| {
        e.slug == "type-specimen"
            && e.document
                .nodes
                .iter()
                .any(|n| n.type_id == "geometry.shape" && n.params["shape"] == "text")
    }));
    for effect in ["fx.grade", "fx.grain", "fx.kaleido", "fx.pixelate"] {
        assert!(uses("kaleido-grade", effect), "{effect}");
    }
    assert!(uses("echoes", "fx.feedback") && uses("hyperspace", "fx.feedback"));
    assert!(uses("vortex", "effector.noise"));
    // Timeline keys: the camera moves in Showroom, and Unfold keys a
    // cloner, an effector, a material and the camera.
    let keyed = |slug: &str| {
        let doc = &examples.iter().find(|e| e.slug == slug).unwrap().document;
        doc.tracks
            .iter()
            .map(|t| t.node.as_str())
            .collect::<std::collections::BTreeSet<_>>()
    };
    assert!(keyed("showroom").contains("camera"));
    assert!(keyed("unfold").is_superset(&["block", "burst", "enamel", "camera"].into()));
}

/// Adding a node type to the registry means giving it an example: one built
/// for it in `node_examples.rs`, or a showcase marked with `featuring`.
#[test]
fn every_node_type_has_one_example() {
    let examples = crate::examples();
    for spec in registry() {
        let mut featuring = examples
            .iter()
            .filter(|e| e.feature.is_some_and(|f| f.node_type == spec.type_id));
        let example = featuring.next().unwrap_or_else(|| {
            panic!(
                "{} ({}) has no example: build one in node_examples.rs",
                spec.title, spec.type_id
            )
        });
        assert!(
            featuring.next().is_none(),
            "{} has more than one example",
            spec.type_id
        );
        // The editor selects this node when the example opens; the test
        // above proves it is wired into the output.
        let node = example.feature.unwrap().node;
        let featured = example
            .document
            .node(node)
            .unwrap_or_else(|| panic!("{}: no node {node}", example.slug));
        assert_eq!(featured.type_id, spec.type_id, "{}", example.slug);
    }
    for example in &examples {
        if let Some(feature) = example.feature {
            assert!(spec(feature.node_type).is_some(), "{}", example.slug);
        }
        // An example built for one node keeps its graph small enough to
        // read at a glance.
        assert!(
            example.showcase || example.document.nodes.len() <= 16,
            "{} has {} nodes",
            example.slug,
            example.document.nodes.len()
        );
    }
}

/// SHA-256, to check bundled example files against their asset IDs.
fn sha256_hex(bytes: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut state: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let mut message = bytes.to_vec();
    message.push(0x80);
    while message.len() % 64 != 56 {
        message.push(0);
    }
    message.extend_from_slice(&(bytes.len() as u64 * 8).to_be_bytes());
    for block in message.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for (i, word) in block.as_chunks::<4>().0.iter().enumerate() {
            w[i] = u32::from_be_bytes(*word);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = state;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let t1 = h
                .wrapping_add(s1)
                .wrapping_add((e & f) ^ (!e & g))
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let t2 = s0.wrapping_add((a & b) ^ (a & c) ^ (b & c));
            (h, g, f, e, d, c, b, a) = (g, f, e, d.wrapping_add(t1), c, b, a, t1.wrapping_add(t2));
        }
        for (value, add) in state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
            *value = value.wrapping_add(add);
        }
    }
    state.iter().map(|word| format!("{word:08x}")).collect()
}

/// The editor's Examples gallery shows `assets/thumbs/<slug>.jpg` for every
/// example (and for the bundled Two Materials project): each must be there
/// as a real JPEG, and no picture may be left over from a removed example.
#[test]
fn every_example_has_a_gallery_picture() {
    let thumbs = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/thumbs");
    let mut expected: BTreeSet<String> = crate::examples()
        .iter()
        .map(|e| format!("{}.jpg", e.slug))
        .collect();
    expected.insert("two-materials.jpg".into());
    let present: BTreeSet<String> = std::fs::read_dir(&thumbs)
        .expect("assets/thumbs")
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(present, expected);
    for name in &expected {
        let bytes = std::fs::read(thumbs.join(name)).unwrap();
        // JPEG start-of-image marker.
        assert_eq!(&bytes[..3], &[0xFF, 0xD8, 0xFF], "{name}");
    }
}

/// An example's asset references open only if the editor can install the
/// files: each must be listed, bundled under `assets/`, and named by the
/// hash of the bytes that are there.
#[test]
fn example_assets_are_bundled_under_their_content_hash() {
    assert_eq!(
        sha256_hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    for example in crate::examples() {
        let referenced: BTreeSet<&str> = example
            .document
            .nodes
            .iter()
            .filter_map(|node| node.params.get("asset_ref")?.as_str())
            .filter(|id| !id.is_empty())
            .collect();
        let bundled: BTreeSet<&str> = example.assets.iter().map(|asset| asset.id).collect();
        assert_eq!(referenced, bundled, "{}", example.slug);
        for asset in &example.assets {
            let bytes = std::fs::read(assets.join(asset.file))
                .unwrap_or_else(|e| panic!("assets/{}: {e}", asset.file));
            assert_eq!(
                sha256_hex(&bytes),
                asset.id,
                "assets/{} changed: update its ID in node_examples.rs",
                asset.file
            );
            assert!(["glb", "image", "video"].contains(&asset.kind));
        }
    }
}

#[test]
fn format_one_cloners_keep_shrinking_copies_and_new_cloners_keep_source_size() {
    let mut v1 = serde_json::to_value(Document::demo()).unwrap();
    v1["format_version"] = serde_json::json!(1);
    for node in v1["nodes"].as_array_mut().unwrap() {
        if let Some(params) = node["params"].as_object_mut() {
            params.remove("auto_size");
        }
    }
    let upgraded = Document::from_json(&v1.to_string()).unwrap();
    assert!(compile(&upgraded).unwrap().clone_sets[0].auto_size);
    let fresh = Node::new("c", "clone.cloner", 0.0, 0.0);
    assert_eq!(fresh.params["auto_size"], serde_json::json!(false));
}

/// The editor's browser tests run against the real node registry and the
/// shipped examples through these generated files, so a registry change
/// cannot leave the UI tests on a stale copy. Regenerate with
/// `UPDATE_FIXTURES=1 cargo test -p graph-core editor_fixtures`.
#[test]
fn editor_fixtures_match_the_registry_and_examples() {
    let dir =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps/editor/tests/fixtures");
    let files = [
        (
            "graph-schema.json",
            serde_json::to_value(registry()).unwrap(),
        ),
        ("examples.json", serde_json::to_value(examples()).unwrap()),
    ];
    for (name, value) in files {
        let path = dir.join(name);
        let expected = serde_json::to_string_pretty(&value).unwrap() + "\n";
        if std::env::var_os("UPDATE_FIXTURES").is_some() {
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(&path, &expected).unwrap();
        }
        let actual = std::fs::read_to_string(&path).unwrap_or_default();
        assert!(
            actual == expected,
            "apps/editor/tests/fixtures/{name} is stale: run UPDATE_FIXTURES=1 cargo test -p graph-core editor_fixtures"
        );
    }
}

/// Format 1 had one node type per primitive and per cloner layout. They
/// open as variants of Geometry and Cloner and render exactly as they did:
/// the old types' own defaults (format 1's registry: a 2 x 2 plane, a 2000
/// copy animated sphere cloner, a 300 copy spiral of radius 2.5) are kept.
#[test]
fn format_one_primitives_and_cloners_open_as_variants_that_look_the_same() {
    let v1 = json!({
        "format_version": 1,
        "name": "legacy",
        "nodes": [
            {"id": "floor", "type": "geometry.plane", "params": {}},
            {"id": "ball", "type": "geometry.sphere", "params": {"radius": 1.5}},
            {"id": "shell", "type": "clone.fibonacci", "params": {}},
            {"id": "helix", "type": "clone.spiral", "params": {"turns": 6}},
            {"id": "rows", "type": "clone.grid", "params": {"count": 64}},
            {"id": "scene", "type": "scene.compose", "params": {}},
            {"id": "camera", "type": "camera.orbit", "params": {}},
            {"id": "output", "type": "render.output", "params": {}}
        ],
        "edges": [
            {"from": {"node": "floor", "port": "geometry"}, "to": {"node": "scene", "port": "geometry"}},
            {"from": {"node": "ball", "port": "geometry"}, "to": {"node": "shell", "port": "source"}},
            {"from": {"node": "ball", "port": "geometry"}, "to": {"node": "helix", "port": "source"}},
            {"from": {"node": "ball", "port": "geometry"}, "to": {"node": "rows", "port": "source"}},
            {"from": {"node": "shell", "port": "instances"}, "to": {"node": "scene", "port": "clones"}},
            {"from": {"node": "helix", "port": "instances"}, "to": {"node": "scene", "port": "clones"}},
            {"from": {"node": "rows", "port": "instances"}, "to": {"node": "scene", "port": "clones"}},
            {"from": {"node": "scene", "port": "scene"}, "to": {"node": "output", "port": "scene"}},
            {"from": {"node": "camera", "port": "camera"}, "to": {"node": "output", "port": "camera"}}
        ]
    });
    let doc = Document::from_json(&v1.to_string()).unwrap();
    let type_of = |id: &str| {
        doc.nodes
            .iter()
            .find(|n| n.id == id)
            .unwrap()
            .type_id
            .as_str()
    };
    assert_eq!(type_of("floor"), "geometry.shape");
    assert_eq!(type_of("shell"), "clone.cloner");
    assert_eq!(doc.edges.len(), 9);
    let result = compile(&doc).unwrap();
    let floor = item(&result, "floor");
    assert_eq!(floor.shape.kind, SceneKind::Plane);
    assert_eq!(
        (floor.shape.geometry.width, floor.shape.geometry.depth),
        (2.0, 2.0)
    );
    let set = |id: &str| result.clone_sets.iter().find(|s| s.id == id).unwrap();
    assert_eq!(set("shell").distribution, CloneDistribution::Fibonacci);
    assert_eq!(set("shell").count, 2000);
    assert!(set("shell").animate);
    assert_eq!(set("shell").shape.kind, SceneKind::Sphere);
    assert_eq!(set("shell").shape.geometry.radius, 1.5);
    assert_eq!(set("helix").distribution, CloneDistribution::Spiral);
    assert_eq!(
        (set("helix").count, set("helix").radius, set("helix").turns),
        (300, 2.5, 6.0)
    );
    assert!(!set("helix").animate);
    assert_eq!(set("rows").distribution, CloneDistribution::Grid);
    assert_eq!(set("rows").count, 64);
}

#[test]
fn changing_a_geometry_shape_keeps_its_connections_and_shared_settings() {
    let mut doc = Document::demo();
    set(&mut doc, "cube", "position_x", json!(2.0));
    set(&mut doc, "cube", "height", json!(3.0));
    set(&mut doc, "cube", "shape", json!("cylinder"));
    let result = compile(&doc).unwrap();
    // Still the cloner's source, still wearing its material.
    let clones = &result.clone_sets[0];
    assert_eq!(clones.shape.kind, SceneKind::Cylinder);
    assert_eq!(clones.shape.geometry.height, 3.0);
    assert_eq!(clones.source_transform.position[0], 2.0);
    assert!(clones.material.is_some());
}

/// Settings of a Geometry or Cloner name only variants that exist, so the
/// inspector never hides a setting for good.
#[test]
fn variant_settings_name_real_variants() {
    for spec in registry() {
        let Some(variant) = spec.variant else {
            assert!(
                spec.params.iter().all(|p| p.shown_for.is_empty()),
                "{}",
                spec.type_id
            );
            continue;
        };
        let options = &spec.param(variant).expect("variant is a setting").options;
        for param in &spec.params {
            for name in &param.shown_for {
                assert!(
                    options.contains(name),
                    "{}.{} names {name}",
                    spec.type_id,
                    param.name
                );
            }
        }
    }
}

/// Format 2 filled a grid as a cube about `cbrt(count)` copies a side,
/// leaving the last layer partial unless the count was a perfect cube.
/// Format 3 opens each as the flat square grid nearest its count.
#[test]
fn format_two_grids_become_the_nearest_complete_grid() {
    let cloner = |id: &str, params: Value| json!({"id": id, "type": "clone.cloner", "version": 1, "params": params, "ui": {"x": 0, "y": 0}});
    let project = json!({
        "format_version": 2,
        "name": "Grids",
        "nodes": [
            cloner("cube27", json!({"layout": "grid", "count": 27})),
            cloner("cube64", json!({"layout": "grid", "count": 64})),
            cloner("lopsided", json!({"layout": "grid", "count": 500, "spacing": 0.4})),
            cloner("unset", json!({"layout": "grid"})),
            cloner("pair", json!({"layout": "grid", "count": 2})),
            cloner("twenty", json!({"layout": "grid", "count": 20})),
            cloner("most", json!({"layout": "grid", "count": 100000})),
            cloner("ball", json!({"layout": "sphere", "count": 500})),
        ],
        "edges": [],
    });
    let doc = Document::from_json(&project.to_string()).unwrap();
    assert_eq!(doc.format_version, 3);
    let grid = |id: &str| {
        let node = doc.node(id).unwrap();
        ["columns", "rows", "layers"].map(|name| number(node, name, 0.0) as u32)
    };
    assert_eq!(grid("cube27"), [6, 5, 1]);
    assert_eq!(grid("cube64"), [8, 8, 1]);
    // 500 is 22.4 squared: 23 columns of 22 rows is the nearest complete grid.
    assert_eq!(grid("lopsided"), [23, 22, 1]);
    assert_eq!(grid("unset"), [23, 22, 1]);
    assert_eq!(grid("pair"), [2, 1, 1]);
    assert_eq!(grid("twenty"), [5, 4, 1]);
    // Past one 100 x 100 layer, whole layers are added.
    assert_eq!(grid("most"), [100, 100, 10]);
    // Other settings and other layouts are left alone.
    assert_eq!(number(doc.node("lopsided").unwrap(), "spacing", 0.0), 0.4);
    assert!(doc.node("ball").unwrap().params.get("columns").is_none());
}

/// The demo with its cloner switched to `layout` and `params` set.
fn demo_cloner(layout: &str, params: &[(&str, Value)]) -> (Document, CloneSetDesc) {
    let mut doc = Document::demo();
    set(&mut doc, "clones", "layout", json!(layout));
    for (name, value) in params {
        set(&mut doc, "clones", name, value.clone());
    }
    let set = compile(&doc).unwrap().clone_sets.remove(0);
    (doc, set)
}

#[test]
fn line_path_and_scatter_layouts_compile_their_settings() {
    let (_, line) = demo_cloner("line", &[("count", json!(12)), ("length", json!(5.5))]);
    assert_eq!(
        (line.distribution, line.count, line.length),
        (CloneDistribution::Line, 12, 5.5)
    );
    let (_, path) = demo_cloner(
        "path",
        &[("points", json!("0 1 0, 2 3 4;5 5 5\n bad, 1 2"))],
    );
    assert_eq!(path.distribution, CloneDistribution::Path);
    // Malformed points are skipped, not fatal.
    assert_eq!(
        path.points,
        vec![[0.0, 1.0, 0.0], [2.0, 3.0, 4.0], [5.0, 5.0, 5.0]]
    );
    let (_, unset) = demo_cloner("path", &[]);
    assert_eq!(unset.points, parse_points(DEFAULT_PATH));
    assert_eq!(unset.points.len(), 5);
    let (_, scatter) = demo_cloner(
        "scatter",
        &[
            ("width", json!(3)),
            ("height", json!(2)),
            ("depth", json!(1)),
            ("seed", json!(7)),
        ],
    );
    assert_eq!(
        (
            scatter.distribution,
            scatter.width,
            scatter.height,
            scatter.depth,
            scatter.seed
        ),
        (CloneDistribution::Scatter, 3.0, 2.0, 1.0, 7)
    );
}

#[test]
fn a_surface_layout_covers_the_connected_shape_or_model() {
    let (mut doc, bare) = demo_cloner("surface", &[]);
    assert_eq!(bare.surface, None);
    doc.nodes.push(
        Node::new("donut", "geometry.shape", 0.0, 500.0)
            .with("shape", json!("torus"))
            .with("position_y", json!(2.0)),
    );
    link(&mut doc, "donut", "geometry", "clones", "surface");
    let set = compile(&doc).unwrap().clone_sets.remove(0);
    match set.surface {
        Some(CloneSurface::Shape { shape, transform }) => {
            assert_eq!(shape.kind, SceneKind::Torus);
            assert_eq!(transform.position, [0.0, 2.0, 0.0]);
        }
        other => panic!("{other:?}"),
    }
    // A model wins over a shape when both are connected.
    link(&mut doc, "model", "object", "clones", "model");
    let set = compile(&doc).unwrap().clone_sets.remove(0);
    assert_eq!(set.surface, Some(CloneSurface::Model("model".into())));
    // Other layouts ignore what is connected for the surface.
    set_layout_and_check_no_surface(&mut doc);
}

fn set_layout_and_check_no_surface(doc: &mut Document) {
    set(doc, "clones", "layout", json!("ring"));
    assert_eq!(compile(doc).unwrap().clone_sets[0].surface, None);
}

#[test]
fn a_cloner_can_copy_another_cloner_whole() {
    let mut doc = Document::demo();
    doc.nodes.push(
        Node::new("outer", "clone.cloner", 400.0, 600.0)
            .with("layout", json!("ring"))
            .with("count", json!(6))
            .with("step_rotation", json!(60)),
    );
    // The demo cloner now feeds the outer one instead of the Scene.
    unlink(&mut doc, "scene", "clones");
    link(&mut doc, "clones", "instances", "outer", "clones");
    link(&mut doc, "outer", "instances", "scene", "clones");
    let sets = compile(&doc).unwrap().clone_sets;
    assert_eq!(sets.len(), 1);
    let outer = &sets[0];
    assert_eq!(
        (outer.id.as_str(), outer.count, outer.step_rotation),
        ("outer", 6, 60.0)
    );
    let inner = outer.nested.as_deref().expect("nested set");
    assert_eq!(inner.id, "clones");
    // With no source of its own, the outer cloner draws the inner one's shape.
    assert_eq!(outer.shape, inner.shape);
    assert_eq!(outer.material, inner.material);
    let status = execution_status(&doc).unwrap();
    let state = |id: &str| status.iter().find(|s| s.id == id).unwrap().state;
    assert_ne!(state("outer"), "incomplete");
    assert_ne!(state("clones"), "inactive");
    // A source of its own wins over the inner set's shape and material, and
    // the inner layout is still placed by each copy.
    doc.nodes.push(
        Node::new("ball", "geometry.shape", 400.0, 700.0)
            .with("shape", json!("sphere"))
            .with("radius", json!(0.7)),
    );
    link(&mut doc, "ball", "geometry", "outer", "source");
    let sets = compile(&doc).unwrap().clone_sets;
    let outer = &sets[0];
    assert_eq!(outer.shape.kind, SceneKind::Sphere);
    assert_eq!(outer.shape.geometry.radius, 0.7);
    assert!(outer.material.is_none());
    let inner = outer.nested.as_deref().expect("nested set kept");
    assert_eq!(inner.id, "clones");
    assert_ne!(inner.shape.kind, SceneKind::Sphere);
    assert!(inner.material.is_some());
    // A cloner with neither a source nor clones says what to connect.
    doc.nodes
        .push(Node::new("empty", "clone.cloner", 400.0, 800.0));
    link(&mut doc, "empty", "instances", "scene", "clones");
    let status = execution_status(&doc).unwrap();
    let empty = status.iter().find(|s| s.id == "empty").unwrap();
    assert_eq!(empty.state, "incomplete");
    assert!(empty.message.contains("clones"), "{}", empty.message);
}

/// Saved projects keep looking the same: a cloner saved before these
/// settings existed compiles with no steps, nesting or surface.
#[test]
fn an_existing_cloner_compiles_as_before() {
    let set = compile(&Document::demo()).unwrap().clone_sets.remove(0);
    assert_eq!(set.distribution, CloneDistribution::Fibonacci);
    assert_eq!((set.step_rotation, set.step_scale), (0.0, 0.0));
    assert!(set.nested.is_none() && set.surface.is_none());
}

#[test]
fn the_clone_garden_example_uses_every_new_layout() {
    let garden = examples()
        .into_iter()
        .find(|e| e.slug == "clone-garden")
        .unwrap()
        .document;
    let sets = compile(&garden).unwrap().clone_sets;
    let layout = |id: &str| sets.iter().find(|s| s.id == id).unwrap();
    assert_eq!(layout("sparks").distribution, CloneDistribution::Surface);
    assert!(matches!(
        layout("sparks").surface,
        Some(CloneSurface::Shape { .. })
    ));
    assert_eq!(layout("trail").distribution, CloneDistribution::Path);
    assert_eq!(layout("motes").distribution, CloneDistribution::Scatter);
    let crown = layout("crown");
    assert_eq!(
        crown.nested.as_deref().unwrap().distribution,
        CloneDistribution::Line
    );
}

/// The project's output size saves with it, older projects
/// without one still open, and values no GPU or player could use are refused.
#[test]
fn output_size_round_trips_and_bad_values_are_rejected() {
    let mut doc = Document::demo();
    doc.output = Some(OutputFormat {
        width: 1080,
        height: 1920,
    });
    doc.timeline = Some(Timeline { duration: 8.0 });
    let saved = serde_json::to_value(&doc).unwrap();
    assert_eq!(saved["output"], json!({ "width": 1080, "height": 1920 }));
    assert_eq!(saved["timeline"], json!({ "duration": 8.0 }));
    let opened = Document::from_json(&saved.to_string()).unwrap();
    assert_eq!(opened, doc);
    assert!(validate(&opened).is_ok());
    // Without them, a project saves exactly as before.
    let plain = serde_json::to_value(Document::demo()).unwrap();
    assert!(plain.get("output").is_none());

    for (width, height) in [(15, 1080), (1920, 8193), (0, 0)] {
        let mut bad = doc.clone();
        bad.output = Some(OutputFormat { width, height });
        let error = validate(&bad).unwrap_err().to_string();
        assert!(error.contains("output size"), "{width}x{height}: {error}");
    }
}

#[test]
fn frames_and_folded_cards_round_trip_and_bad_frames_are_rejected() {
    let mut doc = Document::demo();
    doc.frames.clear();
    node_mut(&mut doc, "bloom").ui.collapsed = true;
    doc.frames.push(NodeFrame {
        id: "post".into(),
        label: "Post FX".into(),
        color: "violet".into(),
        x: -20.0,
        y: -40.0,
        width: 320.0,
        height: 240.0,
    });
    let saved = serde_json::to_string(&doc).unwrap();
    let opened = Document::from_json(&saved).unwrap();
    assert_eq!(opened, doc);
    assert!(opened.node("bloom").unwrap().ui.collapsed);
    // A card that is not folded and a graph without frames save as before.
    let mut bare = Document::demo();
    bare.frames.clear();
    let plain = serde_json::to_value(bare).unwrap();
    assert!(plain.get("frames").is_none());
    assert!(plain["nodes"][0]["ui"].get("collapsed").is_none());

    // Frames only organise the graph: evaluation is unchanged.
    let live = LiveInputs::default();
    assert_eq!(
        at(&opened, 1.0, &live).0,
        at(&Document::demo(), 1.0, &live).0
    );

    let broken = |change: fn(&mut NodeFrame)| {
        let mut bad = doc.clone();
        change(&mut bad.frames[0]);
        validate(&bad).is_err()
    };
    assert!(broken(|f| f.width = 10.0));
    assert!(broken(|f| f.x = f32::NAN));
    assert!(broken(|f| f.color = "neon".into()));
    assert!(broken(|f| f.id.clear()));
    assert!(broken(|f| f.label = "x".repeat(81)));
    let mut twice = doc.clone();
    twice.frames.push(doc.frames[0].clone());
    assert!(validate(&twice).is_err());
}

/// The editor draws a card 196 wide and 36 + rows * 24 + 12 tall, where rows
/// is the larger of its inputs and outputs, plus its preview strip and the
/// 10 px under it (apps/editor GraphNode, wiring.ts, previews.ts): 96 for
/// image, video, camera feed and pattern cards, 56 for
/// materials, 40 for atmospheres and 36 for nodes that make a signal.
/// New sockets or previews must not push a card into its neighbours.
#[test]
fn opening_scene_cards_do_not_overlap() {
    let doc = Document::demo();
    let boxes: Vec<(&str, f32, f32, f32, f32)> = doc
        .nodes
        .iter()
        .map(|node| {
            let spec = spec(&node.type_id).unwrap();
            let rows = spec.inputs.len().max(spec.outputs.len()).max(1) as f32;
            let strip = match node.type_id.as_str() {
                "texture.image" | "texture.video" | "texture.webcam" | "texture.pattern" => 96.0,
                "material.pbr" => 56.0,
                "environment.atmosphere" => 40.0,
                _ if spec.outputs.iter().any(|p| p.data_type == DataType::Float) => 36.0,
                _ => 0.0,
            };
            let preview = if strip > 0.0 { strip + 10.0 } else { 0.0 };
            (
                node.id.as_str(),
                node.ui.x,
                node.ui.y,
                196.0,
                36.0 + rows * 24.0 + 12.0 + preview,
            )
        })
        .collect();
    for (i, a) in boxes.iter().enumerate() {
        for b in &boxes[i + 1..] {
            // At least a small gap, so cards never touch either.
            let gap = 12.0;
            let apart = a.1 + a.3 + gap <= b.1
                || b.1 + b.3 + gap <= a.1
                || a.2 + a.4 + gap <= b.2
                || b.2 + b.4 + gap <= a.2;
            assert!(apart, "{} overlaps {}", a.0, b.0);
        }
    }
}
