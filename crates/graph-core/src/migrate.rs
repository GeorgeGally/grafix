//! Saved-format upgrades. Each step takes the raw JSON of one format and
//! rewrites it into the next; `upgrade` bumps `format_version`.

use serde_json::{Value, json};
use std::collections::BTreeMap;

use crate::{GraphError, err};

/// Format 1 to 2:
/// - the Output's fixed bloom, aberration and vignette inputs became one
///   `effects` stack;
/// - LFO minimum and maximum were fractions of the driven parameter's range
///   and are now absolute values, so they are rescaled for what they drive;
/// - the inert Add node became Math (add);
/// - cloners gained `auto_size`, on for every format 1 cloner because
///   format 1 always shrank copies as their count grew;
/// - the primitive nodes (Cube, Sphere, ...) became one Geometry node with
///   a `shape`, and the four cloners one Cloner with a `layout`. Settings an
///   old node left at its own default are written out, so it looks the same.
pub(crate) fn v1_to_v2(value: &mut Value) -> Result<(), GraphError> {
    let malformed = || err("not a grafix document: nodes and edges must be arrays");
    let types: BTreeMap<String, String> = value["nodes"]
        .as_array()
        .ok_or_else(malformed)?
        .iter()
        .filter_map(|n| Some((n["id"].as_str()?.to_owned(), n["type"].as_str()?.to_owned())))
        .collect();
    let type_of = |id: &Value| id.as_str().and_then(|id| types.get(id)).map(String::as_str);

    let edges = value["edges"].as_array_mut().ok_or_else(malformed)?;
    for edge in edges.iter_mut() {
        if type_of(&edge["to"]["node"]) == Some("render.output")
            && matches!(
                edge["to"]["port"].as_str(),
                Some("bloom" | "aberration" | "vignette")
            )
        {
            edge["to"]["port"] = json!("effects");
        }
    }

    // Which range scale each LFO feeds. v1 effect ranges: bloom and vignette
    // 0..1, aberration 0..0.05.
    let mut targets: BTreeMap<String, Vec<(usize, f64)>> = BTreeMap::new();
    for (i, edge) in edges.iter().enumerate() {
        if type_of(&edge["from"]["node"]) != Some("animation.lfo") {
            continue;
        }
        let scale = match type_of(&edge["to"]["node"]) {
            Some("fx.aberration") => 0.05,
            Some("fx.bloom" | "fx.vignette") => 1.0,
            _ => continue,
        };
        let lfo = edge["from"]["node"].as_str().unwrap_or_default().to_owned();
        targets.entry(lfo).or_default().push((i, scale));
    }

    let nodes = value["nodes"].as_array_mut().ok_or_else(malformed)?;
    let mut copies = Vec::new();
    let mut repoint = Vec::new();
    for node in nodes.iter_mut() {
        if node["type"]
            .as_str()
            .is_some_and(|t| t.starts_with("clone."))
        {
            node["params"]["auto_size"] = json!(true);
        }
        fold_variant(node);
        if node["type"] == "math.add" {
            node["type"] = json!("signal.math");
            node["params"]["operation"] = json!("add");
            continue;
        }
        let Some(id) = node["id"].as_str().map(str::to_owned) else {
            continue;
        };
        let Some(feeds) = targets.get(&id) else {
            continue;
        };
        let rescale = |node: &mut Value, scale: f64| {
            for (name, default) in [("minimum", 0.0), ("maximum", 0.6)] {
                let v = node["params"][name].as_f64().unwrap_or(default);
                node["params"][name] = json!(v * scale);
            }
        };
        let original = node.clone();
        rescale(node, feeds[0].1);
        // An LFO that drove ranges of different sizes becomes one LFO per size.
        let mut by_scale: Vec<(f64, String)> = vec![(feeds[0].1, id.clone())];
        for &(edge, scale) in feeds {
            let target = match by_scale.iter().find(|(s, _)| *s == scale) {
                Some((_, existing)) => existing.clone(),
                None => {
                    let copy_id = format!("{id}-{}", by_scale.len());
                    let mut copy = original.clone();
                    copy["id"] = json!(copy_id);
                    copy["ui"]["y"] = json!(
                        original["ui"]["y"].as_f64().unwrap_or(0.0) + 90.0 * by_scale.len() as f64
                    );
                    rescale(&mut copy, scale);
                    copies.push(copy);
                    by_scale.push((scale, copy_id.clone()));
                    copy_id
                }
            };
            if target != id {
                repoint.push((edge, target));
            }
        }
    }
    nodes.extend(copies);
    let edges = value["edges"].as_array_mut().ok_or_else(malformed)?;
    for (edge, id) in repoint {
        edges[edge]["from"]["node"] = json!(id);
    }
    Ok(())
}

/// Format 2 to 3: a grid Cloner filled a cube about `cbrt(count)` copies a
/// side, x then y then z, so unless the count was a perfect cube its last
/// layer was partial and lopsided (and a float cube root of 64 came out a
/// hair over 4, making it 5 wide). Grids now take columns, rows and layers
/// and are always complete. Each format 2 grid becomes the flat square grid
/// nearest its old count, adding layers only past 100 x 100.
pub(crate) fn v2_to_v3(value: &mut Value) -> Result<(), GraphError> {
    let nodes = value["nodes"]
        .as_array_mut()
        .ok_or_else(|| err("not a grafix document: nodes and edges must be arrays"))?;
    for node in nodes.iter_mut() {
        if node["type"] != "clone.cloner" || node["params"]["layout"] != "grid" {
            continue;
        }
        let count = node["params"]["count"].as_f64().unwrap_or(500.0);
        let [columns, rows, layers] = grid_for_count(count);
        node["params"]["columns"] = json!(columns);
        node["params"]["rows"] = json!(rows);
        node["params"]["layers"] = json!(layers);
    }
    Ok(())
}

/// The flat, complete grid nearest to `count` copies, in integer maths:
/// as square as it can be, one layer until a layer is 100 x 100.
pub(crate) fn grid_for_count(count: f64) -> [f64; 3] {
    const MAX: u64 = 100;
    let count = count.round().clamp(1.0, 1e6) as u64;
    let nearest = |value: u64, unit: u64| ((value + unit / 2) / unit).max(1);
    let grid = if count <= MAX * MAX {
        let columns = (1..).find(|c: &u64| c * c >= count).unwrap_or(1);
        [columns, nearest(count, columns), 1]
    } else {
        [MAX, MAX, nearest(count, MAX * MAX).min(MAX)]
    };
    grid.map(|n| n as f64)
}

/// Rewrites a separate primitive or cloner node as the Geometry or Cloner
/// variant it now is. The old types' defaults that differ from the shared
/// node's are written into the parameters when they were left unset.
pub(crate) fn fold_variant(node: &mut Value) {
    let (new_type, variant, value, defaults): (&str, &str, &str, &[(&str, Value)]) =
        match node["type"].as_str() {
            Some("geometry.cube") => ("geometry.shape", "shape", "cube", &[]),
            Some("geometry.sphere") => ("geometry.shape", "shape", "sphere", &[]),
            Some("geometry.cylinder") => ("geometry.shape", "shape", "cylinder", &[]),
            Some("geometry.cone") => ("geometry.shape", "shape", "cone", &[]),
            Some("geometry.plane") => (
                "geometry.shape",
                "shape",
                "plane",
                &[("width", json!(2.0)), ("depth", json!(2.0))],
            ),
            Some("geometry.torus") => ("geometry.shape", "shape", "torus", &[]),
            Some("geometry.text") => ("geometry.shape", "shape", "text", &[("depth", json!(0.25))]),
            Some("clone.fibonacci") => (
                "clone.cloner",
                "layout",
                "sphere",
                &[("count", json!(2000.0)), ("animate", json!("on"))],
            ),
            Some("clone.grid") => ("clone.cloner", "layout", "grid", &[("count", json!(125.0))]),
            Some("clone.radial") => ("clone.cloner", "layout", "ring", &[("count", json!(80.0))]),
            Some("clone.spiral") => (
                "clone.cloner",
                "layout",
                "spiral",
                &[("count", json!(300.0)), ("radius", json!(2.5))],
            ),
            _ => return,
        };
    node["type"] = json!(new_type);
    let params = &mut node["params"];
    if !params.is_object() {
        *params = json!({});
    }
    params[variant] = json!(value);
    for (name, default) in defaults {
        if params.get(*name).is_none() {
            params[*name] = default.clone();
        }
    }
}
