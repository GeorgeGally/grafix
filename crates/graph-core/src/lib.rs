//! Engine-independent, versioned typed graph foundation.
//! No Bevy, GPU, browser or editor dependencies.
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use serde::{Deserialize, Serialize};

pub const FORMAT_VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PortType {
    Bool, Integer, Float, Vec2, Vec3, Vec4, Color, Transform,
    Geometry, InstanceSet, ParticleState, VectorField3d,
    Texture2d, Material, SceneElement, Scene, RenderTarget,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PortSpec {
    pub name: String,
    pub kind: PortType,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NodeSpec {
    pub type_id: String,
    pub schema_version: u32,
    pub inputs: Vec<PortSpec>,
    pub outputs: Vec<PortSpec>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Node {
    pub id: String,
    pub type_id: String,
    pub schema_version: u32,
    #[serde(default)]
    pub params: BTreeMap<String, serde_json::Value>,
    #[serde(default)]
    pub x: f64,
    #[serde(default)]
    pub y: f64,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Edge {
    pub from_node: String,
    pub from_port: String,
    pub to_node: String,
    pub to_port: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Graph {
    pub format_version: u32,
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
}

impl Default for Graph {
    fn default() -> Self {
        Self { format_version: FORMAT_VERSION, nodes: Vec::new(), edges: Vec::new() }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GraphError {
    UnsupportedFormat(u32),
    DuplicateNode(String),
    UnknownNodeType(String),
    UnsupportedNodeVersion(String),
    MissingNode(String),
    MissingPort(String, String),
    TypeMismatch(PortType, PortType),
    DuplicateInput(String, String),
    DuplicateEdge,
    Cycle,
}

impl Graph {
    /// Validate all references and types, and return deterministic execution order.
    /// Feedback loops require a future explicit stateful boundary; implicit cycles
    /// are intentionally rejected.
    pub fn compile(&self, registry: &BTreeMap<String, NodeSpec>) -> Result<Vec<String>, GraphError> {
        if self.format_version != FORMAT_VERSION {
            return Err(GraphError::UnsupportedFormat(self.format_version));
        }
        let mut nodes = BTreeMap::new();
        for node in &self.nodes {
            if nodes.insert(node.id.as_str(), node).is_some() {
                return Err(GraphError::DuplicateNode(node.id.clone()));
            }
            let spec = registry.get(&node.type_id)
                .ok_or_else(|| GraphError::UnknownNodeType(node.type_id.clone()))?;
            if spec.schema_version != node.schema_version {
                return Err(GraphError::UnsupportedNodeVersion(node.id.clone()));
            }
        }
        let mut incoming = BTreeMap::<&str, usize>::new();
        let mut outgoing = BTreeMap::<&str, Vec<&str>>::new();
        for id in nodes.keys() { incoming.insert(id, 0); }
        let mut occupied = BTreeSet::new();
        let mut seen = BTreeSet::new();
        for edge in &self.edges {
            if !seen.insert(edge) { return Err(GraphError::DuplicateEdge); }
            let source = nodes.get(edge.from_node.as_str())
                .ok_or_else(|| GraphError::MissingNode(edge.from_node.clone()))?;
            let target = nodes.get(edge.to_node.as_str())
                .ok_or_else(|| GraphError::MissingNode(edge.to_node.clone()))?;
            let source_spec = &registry[&source.type_id];
            let target_spec = &registry[&target.type_id];
            let out = source_spec.outputs.iter().find(|p| p.name == edge.from_port)
                .ok_or_else(|| GraphError::MissingPort(source.id.clone(), edge.from_port.clone()))?;
            let input = target_spec.inputs.iter().find(|p| p.name == edge.to_port)
                .ok_or_else(|| GraphError::MissingPort(target.id.clone(), edge.to_port.clone()))?;
            if out.kind != input.kind {
                return Err(GraphError::TypeMismatch(out.kind.clone(), input.kind.clone()));
            }
            if !occupied.insert((&edge.to_node, &edge.to_port)) {
                return Err(GraphError::DuplicateInput(edge.to_node.clone(), edge.to_port.clone()));
            }
            *incoming.get_mut(target.id.as_str()).expect("validated node") += 1;
            outgoing.entry(source.id.as_str()).or_default().push(target.id.as_str());
        }
        let mut ready: VecDeque<&str> = incoming.iter()
            .filter_map(|(&id, &count)| (count == 0).then_some(id)).collect();
        let mut order = Vec::with_capacity(nodes.len());
        while let Some(id) = ready.pop_front() {
            order.push(id.to_owned());
            if let Some(children) = outgoing.get(id) {
                for &child in children {
                    let count = incoming.get_mut(child).expect("validated edge");
                    *count -= 1;
                    if *count == 0 { ready.push_back(child); }
                }
            }
        }
        if order.len() != nodes.len() { return Err(GraphError::Cycle); }
        Ok(order)
    }

    /// All nodes affected by a change, including the changed node.
    pub fn affected(&self, id: &str) -> BTreeSet<String> {
        let mut result = BTreeSet::new();
        let mut pending = vec![id.to_owned()];
        while let Some(current) = pending.pop() {
            if result.insert(current.clone()) {
                pending.extend(self.edges.iter()
                    .filter(|e| e.from_node == current).map(|e| e.to_node.clone()));
            }
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn spec(id: &str, input: Option<PortType>, output: Option<PortType>) -> NodeSpec {
        NodeSpec { type_id: id.into(), schema_version: 1,
            inputs: input.into_iter().map(|kind| PortSpec { name: "in".into(), kind }).collect(),
            outputs: output.into_iter().map(|kind| PortSpec { name: "out".into(), kind }).collect() }
    }
    fn node(id: &str, kind: &str) -> Node {
        Node { id: id.into(), type_id: kind.into(), schema_version: 1,
            params: BTreeMap::new(), x: 0.0, y: 0.0 }
    }
    fn edge(from: &str, to: &str) -> Edge {
        Edge { from_node: from.into(), from_port: "out".into(),
            to_node: to.into(), to_port: "in".into() }
    }
    fn registry() -> BTreeMap<String, NodeSpec> {
        BTreeMap::from([
            ("source".into(), spec("source", None, Some(PortType::Float))),
            ("pass".into(), spec("pass", Some(PortType::Float), Some(PortType::Float))),
            ("geometry".into(), spec("geometry", None, Some(PortType::Geometry))),
        ])
    }
    #[test]
    fn orders_and_invalidates() {
        let graph = Graph { nodes: vec![node("b", "pass"), node("a", "source")],
            edges: vec![edge("a", "b")], ..Graph::default() };
        assert_eq!(graph.compile(&registry()).unwrap(), vec!["a", "b"]);
        assert_eq!(graph.affected("a"), BTreeSet::from(["a".into(), "b".into()]));
        let encoded = serde_json::to_string(&graph).unwrap();
        assert_eq!(serde_json::from_str::<Graph>(&encoded).unwrap(), graph);
    }
    #[test]
    fn rejects_cycles() {
        let graph = Graph { nodes: vec![node("a", "pass"), node("b", "pass")],
            edges: vec![edge("a", "b"), edge("b", "a")], ..Graph::default() };
        assert_eq!(graph.compile(&registry()), Err(GraphError::Cycle));
    }
    #[test]
    fn rejects_type_mismatch() {
        let graph = Graph { nodes: vec![node("a", "geometry"), node("b", "pass")],
            edges: vec![edge("a", "b")], ..Graph::default() };
        assert!(matches!(graph.compile(&registry()), Err(GraphError::TypeMismatch(..))));
    }
    #[test]
    fn rejects_duplicate_inputs_and_missing_nodes() {
        let mut graph = Graph { nodes: vec![node("a", "source"), node("b", "pass"), node("c", "source")],
            edges: vec![edge("a", "b"), edge("c", "b")], ..Graph::default() };
        assert!(matches!(graph.compile(&registry()), Err(GraphError::DuplicateInput(..))));
        graph.edges = vec![edge("missing", "b")];
        assert!(matches!(graph.compile(&registry()), Err(GraphError::MissingNode(..))));
    }
}
