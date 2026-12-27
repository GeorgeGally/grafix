//! Structural validation, independent of any graphics device. Partial graphs
//! are allowed; malformed connections, out-of-range values and cycles are not.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use crate::{
    DataType, Document, FORMAT_VERSION, FRAME_COLORS, GraphError, Node, NodeSpec, err, number,
    option, spec,
};

/// Proof that a document validated, with what evaluation needs.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Validated {
    /// Execution order: every node precedes everything it feeds.
    pub order: Vec<String>,
    /// Nodes that reach the render output.
    pub active: BTreeSet<String>,
}

const MAX_TEXT: usize = 500;

fn check_param(node: &Node, spec: &NodeSpec, name: &str, value: &Value) -> Result<(), GraphError> {
    let param = spec
        .param(name)
        .ok_or_else(|| err(format!("unknown parameter {}.{}", node.id, name)))?;
    let id = &node.id;
    match param.kind {
        "number" => {
            let n = value
                .as_f64()
                .ok_or_else(|| err(format!("{id}.{name} must be a number")))?;
            if !n.is_finite()
                || (param.integer && n.fract() != 0.0)
                || param.min.is_some_and(|min| n < min)
                || param.max.is_some_and(|max| n > max)
            {
                return Err(err(format!("{id}.{name} is out of range")));
            }
        }
        "bool" => {
            if !value.is_boolean() {
                return Err(err(format!("{id}.{name} must be a boolean")));
            }
        }
        "color" => {
            let channels = value
                .as_array()
                .ok_or_else(|| err(format!("{id}.{name} must be an RGB array")))?;
            if channels.len() != 3
                || channels.iter().any(|channel| {
                    channel
                        .as_f64()
                        .is_none_or(|n| !n.is_finite() || !(0.0..=1.0).contains(&n))
                })
            {
                return Err(err(format!("{id}.{name} needs three RGB channels in 0..1")));
            }
        }
        "asset_ref" => {
            let asset = value
                .as_str()
                .ok_or_else(|| err(format!("{id}.{name} must be an asset ID")))?;
            if !asset.is_empty()
                && (asset.len() != 64
                    || !asset
                        .bytes()
                        .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase()))
            {
                return Err(err(format!("{id}.{name} needs a SHA-256 asset ID")));
            }
        }
        "enum" => {
            let selection = value
                .as_str()
                .ok_or_else(|| err(format!("{id}.{name} must be a choice")))?;
            if !param.options.contains(&selection) {
                return Err(err(format!("{id}.{name} is an unknown choice")));
            }
        }
        "text" => {
            let text = value
                .as_str()
                .ok_or_else(|| err(format!("{id}.{name} must be text")))?;
            if text.chars().count() > MAX_TEXT || text.chars().any(|c| c.is_control() && c != '\n')
            {
                return Err(err(format!(
                    "{id}.{name} must be at most {MAX_TEXT} characters without control codes"
                )));
            }
        }
        _ => return Err(err("unsupported parameter schema")),
    }
    Ok(())
}

/// Relations between parameters of one node.
fn check_node(node: &Node) -> Result<(), GraphError> {
    let id = &node.id;
    match node.type_id.as_str() {
        "geometry.shape"
            if option(node, "shape", "cube") == "torus"
                && number(node, "inner_radius", 0.35) >= number(node, "outer_radius", 0.65) =>
        {
            Err(err(format!("{id}.outer_radius must exceed inner_radius")))
        }
        "lighting.spot"
            if number(node, "inner_angle", 18.0) > number(node, "outer_angle", 30.0) =>
        {
            Err(err(format!("{id}.inner_angle must not exceed outer_angle")))
        }
        "environment.atmosphere"
            if option(node, "fog", "exponential") == "linear"
                && number(node, "fog_start", 5.0) >= number(node, "fog_end", 40.0) =>
        {
            Err(err(format!("{id}.fog_end must exceed fog_start")))
        }
        _ => Ok(()),
    }
}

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
    if let Some(timeline) = doc.timeline
        && !(timeline.duration.is_finite() && (1.0..=120.0).contains(&timeline.duration))
    {
        return Err(err("timeline duration must be 1 to 120 seconds"));
    }
    if let Some(fps) = doc.timeline.and_then(|timeline| timeline.fps)
        && !(fps.is_finite() && crate::FRAME_RATE.contains(&fps))
    {
        return Err(err("frame rate must be 1 to 240 frames per second"));
    }
    if let Some(output) = doc.output
        && !(crate::OUTPUT_SIZE.contains(&output.width)
            && crate::OUTPUT_SIZE.contains(&output.height))
    {
        return Err(err("output size must be 16 to 8192 pixels on each side"));
    }
    let mut nodes: BTreeMap<&str, &'static NodeSpec> = BTreeMap::new();
    for node in &doc.nodes {
        if node
            .label
            .as_ref()
            .is_some_and(|label| label.trim().is_empty() || label.chars().count() > 80)
        {
            return Err(err(format!("invalid label for {}", node.id)));
        }
        if node.id.is_empty() || node.id.len() > 128 || nodes.contains_key(node.id.as_str()) {
            return Err(err(format!("invalid or duplicate node id: {}", node.id)));
        }
        if !node.ui.x.is_finite() || !node.ui.y.is_finite() {
            return Err(err(format!("invalid position for {}", node.id)));
        }
        let spec = spec(&node.type_id)
            .ok_or_else(|| err(format!("unknown node type {}", node.type_id)))?;
        if node.version != 1 {
            return Err(err(format!("unsupported node version: {}", node.id)));
        }
        for (name, value) in &node.params {
            check_param(node, spec, name, value)?;
        }
        check_node(node)?;
        nodes.insert(node.id.as_str(), spec);
    }

    let mut destinations = BTreeSet::new();
    let mut outgoing: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    let mut incoming: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    let mut indegree: BTreeMap<&str, usize> =
        doc.nodes.iter().map(|n| (n.id.as_str(), 0)).collect();
    let mut unique_edges = BTreeSet::new();
    let mut effect_types: BTreeSet<(&str, &str)> = BTreeSet::new();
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
        let source_type = source_spec.output_port(&edge.from.port).ok_or_else(|| {
            err(format!(
                "unknown output {}.{}",
                edge.from.node, edge.from.port
            ))
        })?;
        let (target_type, multiple) = target_spec
            .input_port(&edge.to.port)
            .ok_or_else(|| err(format!("unknown input {}.{}", edge.to.node, edge.to.port)))?;
        if source_type != target_type {
            return Err(err(format!(
                "incompatible ports: {}.{} -> {}.{}",
                edge.from.node, edge.from.port, edge.to.node, edge.to.port
            )));
        }
        if source_type == DataType::Effect
            && !effect_types.insert((edge.to.node.as_str(), source_spec.type_id))
        {
            return Err(err(format!(
                "{} already has a {} effect",
                edge.to.node, source_spec.title
            )));
        }
        if !multiple && !destinations.insert((edge.to.node.as_str(), edge.to.port.as_str())) {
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

    if doc.frames.len() > 256 {
        return Err(err("graph exceeds 256 frames"));
    }
    let mut framed = BTreeSet::new();
    for frame in &doc.frames {
        let sized = [frame.x, frame.y, frame.width, frame.height]
            .iter()
            .all(|v| v.is_finite() && v.abs() <= 1.0e6)
            && frame.width >= 40.0
            && frame.height >= 40.0;
        if frame.id.is_empty()
            || frame.id.len() > 64
            || !framed.insert(frame.id.as_str())
            || frame.label.chars().count() > 80
            || !(frame.color.is_empty() || FRAME_COLORS.contains(&frame.color.as_str()))
            || !sized
        {
            return Err(err(format!("invalid frame {}", frame.id)));
        }
    }

    if doc.tracks.len() > 256 {
        return Err(err("animation exceeds 256 tracks"));
    }
    let mut tracked = BTreeSet::new();
    for track in &doc.tracks {
        if !tracked.insert((track.node.as_str(), track.parameter.as_str())) {
            return Err(err("duplicate animation track"));
        }
        let spec = nodes
            .get(track.node.as_str())
            .ok_or_else(|| err(format!("track references missing node {}", track.node)))?;
        let param = spec
            .param(&track.parameter)
            .filter(|p| p.kind == "number")
            .ok_or_else(|| {
                err(format!(
                    "unsupported animation target {}.{}",
                    track.node, track.parameter
                ))
            })?;
        if !["", "linear", "step", "smooth"].contains(&track.interpolation.as_str())
            || track.keys.is_empty()
            || track.keys.len() > 256
        {
            return Err(err(
                "animation needs 1..256 keys and linear, step or smooth interpolation",
            ));
        }
        let mut previous = -1.0_f32;
        for key in &track.keys {
            if !key.time.is_finite()
                || key.time < 0.0
                || key.time > 120.0
                || key.time <= previous
                || !key.value.is_finite()
                || param.min.is_some_and(|min| (key.value as f64) < min)
                || param.max.is_some_and(|max| (key.value as f64) > max)
            {
                return Err(err(format!(
                    "invalid animation key in {}.{}",
                    track.node, track.parameter
                )));
            }
            previous = key.time;
        }
    }

    let outputs: Vec<&str> = doc
        .nodes
        .iter()
        .filter(|n| n.type_id == "render.output")
        .map(|n| n.id.as_str())
        .collect();
    if outputs.len() > 1 {
        return Err(err("only one render.output is supported"));
    }
    let mut active: BTreeSet<String> = BTreeSet::new();
    let mut stack = outputs;
    while let Some(id) = stack.pop() {
        if active.insert(id.to_owned()) {
            stack.extend(incoming.get(id).into_iter().flatten().copied());
        }
    }
    Ok(Validated { order, active })
}
