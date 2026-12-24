//! Live evaluation. Keyframes set parameters from the timeline, then signal
//! nodes (modifiers and inputs) are evaluated in graph order and drive any
//! number parameter they are connected to. The result is an ordinary
//! document, so every node can be animated without bespoke wiring.

use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::BTreeMap;

use crate::{
    Controls, Document, Node, Validated, flag, number, option, project, sample_track, spec,
};

/// Frequency bands of the live audio source, each 0..1.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AudioBands {
    pub level: f32,
    pub bass: f32,
    pub mid: f32,
    pub treble: f32,
    /// 1 on a detected beat, decaying to 0.
    pub beat: f32,
}

/// Values the host feeds in every frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LiveInputs {
    pub audio: AudioBands,
    /// Pointer over the viewport, -1..1 on each axis, +y up.
    pub pointer: [f32; 2],
    /// MIDI controller values 0..1, keyed by `midi_key(channel, controller)`.
    pub midi: BTreeMap<u16, f32>,
}

/// `channel` is 1..16, `controller` 0..127.
pub fn midi_key(channel: u8, controller: u8) -> u16 {
    (u16::from(channel.clamp(1, 16)) - 1) * 128 + u16::from(controller.min(127))
}

/// State carried between frames (smoothing).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SignalState {
    smooth: BTreeMap<String, f32>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Frame {
    /// Timeline seconds.
    pub time: f32,
    /// Wall-clock seconds since the previous evaluation.
    pub delta: f32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Evaluation {
    /// Output of every signal node, by node ID.
    pub signals: BTreeMap<String, f32>,
    /// Every parameter driven this frame, keyed `node.parameter`.
    pub driven: BTreeMap<String, f32>,
}

/// Whether the projection changes over time or with live inputs, so the
/// renderer must re-evaluate every frame.
pub fn is_dynamic(doc: &Document) -> bool {
    !doc.tracks.is_empty()
        || doc.edges.iter().any(|edge| {
            doc.node(&edge.from.node)
                .and_then(|n| spec(&n.type_id))
                .is_some_and(|s| s.is_signal())
        })
        || doc.nodes.iter().any(|node| {
            (node.type_id == "deform.noise" && number(node, "speed", 0.5) != 0.0)
                || (node.type_id == "camera.orbit" && number(node, "auto_orbit", 0.0) != 0.0)
        })
}

fn hash(n: i64) -> f32 {
    let mut x = (n as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    x ^= x >> 32;
    x = x.wrapping_mul(0xD6E8_FEB8_6659_FD93);
    x ^= x >> 32;
    (x >> 40) as f32 / (1u64 << 24) as f32
}

/// Smooth value noise in 0..1.
fn noise(x: f32) -> f32 {
    let octave = |x: f32| {
        let i = x.floor();
        let f = x - i;
        let u = f * f * (3.0 - 2.0 * f);
        let a = hash(i as i64);
        let b = hash(i as i64 + 1);
        a + (b - a) * u
    };
    0.65 * octave(x) + 0.35 * octave(x * 2.13 + 17.0)
}

fn lfo(shape: &str, phase: f32) -> f32 {
    let p = phase - phase.floor();
    match shape {
        "triangle" => 1.0 - (2.0 * p - 1.0).abs(),
        "saw" => p,
        "square" => {
            if p < 0.5 {
                1.0
            } else {
                0.0
            }
        }
        "random" => hash(phase.floor() as i64),
        _ => 0.5 + 0.5 * (std::f32::consts::TAU * phase).sin(),
    }
}

fn ranged(node: &Node, unit: f32) -> f32 {
    let low = number(node, "minimum", 0.0);
    let high = number(node, "maximum", 1.0);
    low + (high - low) * unit
}

fn compute(node: &Node, frame: Frame, live: &LiveInputs, state: &mut SignalState) -> f32 {
    let t = frame.time;
    match node.type_id.as_str() {
        "animation.lfo" => ranged(
            node,
            lfo(
                option(node, "shape", "sine"),
                t * number(node, "frequency", 0.25) + number(node, "phase", 0.0),
            ),
        ),
        "signal.noise" => ranged(
            node,
            noise(t * number(node, "speed", 0.5) + number(node, "seed", 1.0) * 31.7),
        ),
        "signal.math" => {
            let (a, b) = (number(node, "a", 0.0), number(node, "b", 0.0));
            match option(node, "operation", "add") {
                "subtract" => a - b,
                "multiply" => a * b,
                "divide" => {
                    if b == 0.0 {
                        0.0
                    } else {
                        a / b
                    }
                }
                "min" => a.min(b),
                "max" => a.max(b),
                "power" => a.powf(b),
                "modulo" => {
                    if b == 0.0 {
                        0.0
                    } else {
                        a.rem_euclid(b)
                    }
                }
                _ => a + b,
            }
        }
        "signal.remap" => {
            let (low, high) = (number(node, "in_min", 0.0), number(node, "in_max", 1.0));
            let mut unit = if high == low {
                0.0
            } else {
                (number(node, "value", 0.0) - low) / (high - low)
            };
            if flag(node, "clamp", true) {
                unit = unit.clamp(0.0, 1.0);
            }
            let (out_low, out_high) = (number(node, "out_min", 0.0), number(node, "out_max", 1.0));
            out_low + (out_high - out_low) * unit
        }
        "signal.smooth" => {
            let target = number(node, "value", 0.0);
            let previous = *state.smooth.get(&node.id).unwrap_or(&target);
            let tau = if target > previous {
                number(node, "rise", 0.05)
            } else {
                number(node, "fall", 0.4)
            };
            let next = if tau <= 0.0 {
                target
            } else {
                previous + (target - previous) * (1.0 - (-frame.delta.max(0.0) / tau).exp())
            };
            state.smooth.insert(node.id.clone(), next);
            next
        }
        "signal.time" => number(node, "offset", 0.0) + t * number(node, "speed", 1.0),
        "input.audio" => {
            let bands = live.audio;
            let band = match option(node, "band", "bass") {
                "level" => bands.level,
                "mid" => bands.mid,
                "treble" => bands.treble,
                "beat" => bands.beat,
                _ => bands.bass,
            };
            ranged(node, (band * number(node, "gain", 1.0)).clamp(0.0, 1.0))
        }
        "input.pointer" => {
            let axis = usize::from(option(node, "axis", "x") == "y");
            ranged(node, (live.pointer[axis].clamp(-1.0, 1.0) + 1.0) * 0.5)
        }
        "input.midi" => {
            let key = midi_key(
                number(node, "channel", 1.0) as u8,
                number(node, "controller", 1.0) as u8,
            );
            ranged(
                node,
                live.midi.get(&key).copied().unwrap_or(0.0).clamp(0.0, 1.0),
            )
        }
        _ => 0.0,
    }
}

fn set_number(node: &mut Node, name: &str, value: f32) -> Option<f32> {
    let param = spec(&node.type_id)?
        .param(name)
        .filter(|p| p.modulatable())?;
    if !value.is_finite() {
        return None;
    }
    let mut v = f64::from(value);
    if let Some(min) = param.min {
        v = v.max(min);
    }
    if let Some(max) = param.max {
        v = v.min(max);
    }
    if param.integer {
        v = v.round();
    }
    node.params.insert(name.to_owned(), json!(v));
    Some(v as f32)
}

/// The document as it is at `frame`: keyframes applied, then every signal
/// connection, in execution order so chained modifiers see fresh values.
pub fn evaluate(
    doc: &Document,
    validated: &Validated,
    frame: Frame,
    live: &LiveInputs,
    state: &mut SignalState,
) -> (Document, Evaluation) {
    let mut working = doc.clone();
    let index: BTreeMap<String, usize> = working
        .nodes
        .iter()
        .enumerate()
        .map(|(i, n)| (n.id.clone(), i))
        .collect();
    for track in &doc.tracks {
        if let (Some(value), Some(&i)) = (sample_track(track, frame.time), index.get(&track.node)) {
            set_number(&mut working.nodes[i], &track.parameter, value);
        }
    }
    let mut evaluation = Evaluation::default();
    for id in &validated.order {
        let Some(&i) = index.get(id) else { continue };
        let Some(node_spec) = spec(&working.nodes[i].type_id) else {
            continue;
        };
        for edge in doc.edges.iter().filter(|e| &e.to.node == id) {
            if node_spec.inputs.iter().any(|p| p.name == edge.to.port) {
                continue;
            }
            if let Some(&value) = evaluation.signals.get(&edge.from.node)
                && let Some(applied) = set_number(&mut working.nodes[i], &edge.to.port, value)
            {
                evaluation
                    .driven
                    .insert(format!("{id}.{}", edge.to.port), applied);
            }
        }
        if node_spec.is_signal() {
            let value = compute(&working.nodes[i], frame, live, state);
            evaluation
                .signals
                .insert(id.clone(), if value.is_finite() { value } else { 0.0 });
        }
    }
    (working, evaluation)
}

/// Evaluate and project in one step.
pub fn compile_at(
    doc: &Document,
    validated: &Validated,
    frame: Frame,
    live: &LiveInputs,
    state: &mut SignalState,
) -> (Controls, Evaluation) {
    let (evaluated, evaluation) = evaluate(doc, validated, frame, live, state);
    (project(&evaluated, validated, frame.time), evaluation)
}
