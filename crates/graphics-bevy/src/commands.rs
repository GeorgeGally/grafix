//! The host -> engine command boundary and per-frame graph evaluation.
//!
//! Hosts push commands from any call site; the engine applies them once per
//! frame at a safe point (`PreUpdate`), coalescing bursts such as slider
//! drags so only the final value lands. The loaded graph is then evaluated
//! at the playback time with the latest live inputs, so keyframes,
//! modifiers, audio, MIDI and the pointer move the scene every frame.

use std::{
    collections::VecDeque,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

use bevy::{asset::io::memory::Dir, ecs::system::SystemParam, prelude::*};
use graph_core::{
    AudioBands, CameraDesc, CloneSetDesc, Controls, Document, EnvironmentDesc, Evaluation, Frame,
    GraphError, LightDesc, LiveInputs, ParticleDesc, PostDesc, SceneItemDesc, SignalState, Spatial,
    TextureDesc, Validated,
};
use serde::Serialize;

use crate::{
    instancing::{InstancingMode, InstancingRequest},
    textures::{PendingUploads, TextureUpload},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ParamKey {
    LightIntensity,
    SpinSpeed,
    Bloom,
    Aberration,
    Vignette,
    FieldSpeed,
    FieldScale,
}

impl ParamKey {
    pub const ALL: [ParamKey; 7] = [
        ParamKey::LightIntensity,
        ParamKey::SpinSpeed,
        ParamKey::Bloom,
        ParamKey::Aberration,
        ParamKey::Vignette,
        ParamKey::FieldSpeed,
        ParamKey::FieldScale,
    ];

    pub fn name(self) -> &'static str {
        match self {
            ParamKey::LightIntensity => "light_intensity",
            ParamKey::SpinSpeed => "spin_speed",
            ParamKey::Bloom => "bloom",
            ParamKey::Aberration => "aberration",
            ParamKey::Vignette => "vignette",
            ParamKey::FieldSpeed => "field_speed",
            ParamKey::FieldScale => "field_scale",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|key| key.name() == name)
    }

    /// Valid range; values outside it are clamped.
    pub fn range(self) -> (f32, f32) {
        match self {
            ParamKey::LightIntensity => (0.0, 30_000.0),
            ParamKey::SpinSpeed => (-3.0, 3.0),
            ParamKey::Bloom => (0.0, 1.0),
            ParamKey::Aberration => (0.0, 0.05),
            ParamKey::Vignette => (0.0, 1.0),
            ParamKey::FieldSpeed => (0.0, 3.0),
            ParamKey::FieldScale => (1.0, 12.0),
        }
    }
}

/// Live engine parameters shared by the demo scene, the benchmark and the
/// graph (which writes bloom, aberration, vignette and the field's speed
/// and scale).
#[derive(Resource, Clone, Copy, Debug, PartialEq, Serialize)]
pub struct EngineParams {
    pub light_intensity: f32,
    pub spin_speed: f32,
    pub bloom: f32,
    pub aberration: f32,
    pub vignette: f32,
    pub field_speed: f32,
    pub field_scale: f32,
}

impl Default for EngineParams {
    fn default() -> Self {
        Self {
            light_intensity: 8_000.0,
            spin_speed: 0.35,
            bloom: 0.18,
            aberration: 0.006,
            vignette: 0.35,
            field_speed: 0.6,
            field_scale: 4.0,
        }
    }
}

impl EngineParams {
    pub fn get(&self, key: ParamKey) -> f32 {
        match key {
            ParamKey::LightIntensity => self.light_intensity,
            ParamKey::SpinSpeed => self.spin_speed,
            ParamKey::Bloom => self.bloom,
            ParamKey::Aberration => self.aberration,
            ParamKey::Vignette => self.vignette,
            ParamKey::FieldSpeed => self.field_speed,
            ParamKey::FieldScale => self.field_scale,
        }
    }

    pub fn set(&mut self, key: ParamKey, value: f32) {
        let (lo, hi) = key.range();
        let value = if value.is_finite() {
            value.clamp(lo, hi)
        } else {
            lo
        };
        let slot = match key {
            ParamKey::LightIntensity => &mut self.light_intensity,
            ParamKey::SpinSpeed => &mut self.spin_speed,
            ParamKey::Bloom => &mut self.bloom,
            ParamKey::Aberration => &mut self.aberration,
            ParamKey::Vignette => &mut self.vignette,
            ParamKey::FieldSpeed => &mut self.field_speed,
            ParamKey::FieldScale => &mut self.field_scale,
        };
        *slot = value;
    }
}

/// A document that passed validation, with what evaluation needs.
#[derive(Clone, Debug)]
pub struct LoadedGraph {
    pub document: Document,
    pub validated: Validated,
}

impl LoadedGraph {
    /// Validates `document`, then keeps it with its bypassed nodes taken
    /// out: that is what the engine evaluates.
    pub fn new(document: Document) -> Result<Self, GraphError> {
        graph_core::validate(&document)?;
        let document = graph_core::without_bypassed(&document).into_owned();
        let validated = graph_core::validate(&document)?;
        Ok(Self {
            document,
            validated,
        })
    }
}

#[derive(Clone, Debug)]
pub enum EngineCommand {
    SetParam {
        key: ParamKey,
        value: f32,
    },
    /// Benchmark override: one clone set at a fixed mode and count.
    SetInstancing {
        mode: InstancingMode,
        count: u32,
    },
    SetAnimateClones(bool),
    ResetCamera,
    FrameNode(String),
    SetPlayback(PlaybackClock),
    LoadGraph(Box<LoadedGraph>),
    SetAudio(AudioBands),
    /// Pointer over the viewport, -1..1 on each axis.
    SetPointer([f32; 2]),
    /// A MIDI control change, value already normalised to 0..1.
    SetMidi {
        channel: u8,
        controller: u8,
        value: f32,
    },
    UploadTexture(TextureUpload),
}

/// Shared evaluation clock: transport changes never modify authored parameters.
#[derive(Resource, Clone, Copy, Debug, PartialEq, Serialize)]
pub struct PlaybackClock {
    pub seconds: f32,
    pub playing: bool,
    pub rate: f32,
    pub duration: f32,
    #[serde(skip)]
    pub delta: f32,
    /// Incremented only on seek/play/rate edits and loop transitions.
    #[serde(skip)]
    pub revision: u64,
}

impl Default for PlaybackClock {
    fn default() -> Self {
        Self {
            seconds: 0.0,
            playing: true,
            rate: 1.0,
            duration: 12.0,
            delta: 0.0,
            revision: 0,
        }
    }
}

/// The graph the engine is playing, and the memory its modifiers keep
/// between frames (smoothing). Smoothing survives edits so a slider drag
/// does not make driven values jump.
#[derive(Resource, Default)]
pub struct ActiveGraph {
    graph: Option<LoadedGraph>,
    dynamic: bool,
    revision: u64,
    signals: SignalState,
}

impl ActiveGraph {
    pub fn document(&self) -> Option<&Document> {
        self.graph.as_ref().map(|g| &g.document)
    }
}

/// Latest audio bands, pointer and MIDI values from the host.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct Live(pub LiveInputs);

/// Benchmark override of the clone sets; cleared when a graph loads.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct BenchOverride(pub Option<InstancingRequest>);

/// Scene objects and lights the graph shows. `active` is false until a
/// graph loads, which keeps the native demo scene visible.
#[derive(Resource, Clone, Debug, PartialEq)]
pub struct GraphScene {
    pub active: bool,
    pub items: Vec<SceneItemDesc>,
    pub lights: Vec<LightDesc>,
    pub show_grid: bool,
    pub ambient_brightness: f32,
    pub ambient_color: [f32; 3],
    pub background: [f32; 3],
    pub field_visible: bool,
    pub field_transform: Spatial,
}

impl Default for GraphScene {
    fn default() -> Self {
        let controls = Controls::default();
        Self {
            active: false,
            items: Vec::new(),
            lights: Vec::new(),
            show_grid: false,
            ambient_brightness: controls.ambient_brightness,
            ambient_color: controls.ambient_color,
            background: controls.background,
            // The demo scene shows the compute field.
            field_visible: true,
            field_transform: controls.field_transform,
        }
    }
}

#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct GraphClones(pub Vec<CloneSetDesc>);

#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct GraphParticles(pub Vec<ParticleDesc>);

#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct GraphTextures(pub Vec<TextureDesc>);

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct GraphEnvironment(pub EnvironmentDesc);

/// The output's effect stack. Only applied while a graph is active.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct GraphPost(pub PostDesc);

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct GraphCamera(pub Option<CameraDesc>);

/// Modifier outputs and the parameter values they drove this frame.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct GraphEvaluation(pub Evaluation);

/// Thread-safe FIFO shared between the host bridge and the engine.
#[derive(Resource, Clone)]
pub struct CommandQueue(
    Arc<Mutex<VecDeque<EngineCommand>>>,
    Arc<Mutex<VecDeque<String>>>,
    Dir,
    /// The node whose on-object handles are shown, and with which tool.
    Arc<Mutex<crate::handles::HandleTarget>>,
    /// Handle drags, delivered to the host, which edits the node.
    Arc<Mutex<Vec<crate::handles::HandleEvent>>>,
    /// Frame-by-frame time for offline renders.
    crate::render_step::RenderSteps,
);

impl Default for CommandQueue {
    fn default() -> Self {
        Self(
            Arc::default(),
            Arc::default(),
            Dir::new(PathBuf::new()),
            Arc::default(),
            Arc::default(),
            Default::default(),
        )
    }
}

impl CommandQueue {
    /// Shared memory directory powering the registered uploads asset source.
    pub fn uploads_dir(&self) -> Dir {
        self.2.clone()
    }

    pub fn upload_glb(&self, id: &str, bytes: Vec<u8>) -> Result<(), String> {
        if id.len() != 64
            || !id
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        {
            return Err("asset ID must be a lower-case SHA-256 hex digest".into());
        }
        if bytes.len() < 20
            || bytes.len() > 50_000_000
            || &bytes[0..4] != b"glTF"
            || u32::from_le_bytes(bytes[4..8].try_into().unwrap()) != 2
            || u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize != bytes.len()
        {
            return Err("invalid GLB header or asset exceeds 50 MB".into());
        }
        self.2.insert_asset(Path::new(&format!("{id}.glb")), bytes);
        Ok(())
    }

    pub fn push(&self, command: EngineCommand) {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push_back(command);
    }

    /// Delivered by the Bevy viewport picker, consumed by the browser host.
    pub fn report_selection(&self, id: String) {
        let mut queue = self.1.lock().unwrap_or_else(|e| e.into_inner());
        queue.clear(); // Latest click wins.
        queue.push_back(id);
    }

    pub fn take_selection(&self) -> Option<String> {
        self.1.lock().unwrap_or_else(|e| e.into_inner()).pop_front()
    }

    /// Show handles on `target.id` (none when `None`) for `target.tool`.
    pub fn set_handles(&self, target: crate::handles::HandleTarget) {
        *self.3.lock().unwrap_or_else(|e| e.into_inner()) = target;
    }

    pub fn handles(&self) -> crate::handles::HandleTarget {
        self.3.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn report_handle(&self, event: crate::handles::HandleEvent) {
        self.4.lock().unwrap_or_else(|e| e.into_inner()).push(event);
    }

    pub fn take_handle_events(&self) -> Vec<crate::handles::HandleEvent> {
        std::mem::take(&mut *self.4.lock().unwrap_or_else(|e| e.into_inner()))
    }

    /// Frame-by-frame time for offline renders.
    pub fn render_steps(&self) -> &crate::render_step::RenderSteps {
        &self.5
    }

    fn drain(&self) -> Vec<EngineCommand> {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .drain(..)
            .collect()
    }
}

/// Raised for one frame when the host asks to re-frame the camera.
#[derive(Message, Clone, Copy, Debug)]
pub struct ResetCameraRequest;

#[derive(Message, Clone, Debug)]
pub struct FrameNodeRequest(pub String);

pub(crate) struct CommandsPlugin {
    pub queue: CommandQueue,
}

impl Plugin for CommandsPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(self.queue.clone())
            .init_resource::<EngineParams>()
            .init_resource::<PlaybackClock>()
            .init_resource::<ActiveGraph>()
            .init_resource::<Live>()
            .init_resource::<BenchOverride>()
            .init_resource::<PendingUploads>()
            .init_resource::<GraphScene>()
            .init_resource::<GraphClones>()
            .init_resource::<GraphParticles>()
            .init_resource::<GraphTextures>()
            .init_resource::<GraphEnvironment>()
            .init_resource::<GraphPost>()
            .init_resource::<GraphCamera>()
            .init_resource::<GraphEvaluation>()
            .add_message::<ResetCameraRequest>()
            .add_message::<FrameNodeRequest>()
            .add_systems(
                PreUpdate,
                (apply_commands, advance_playback, evaluate_graph).chain(),
            );
    }
}

fn finite_or(value: f32, fallback: f32) -> f32 {
    if value.is_finite() { value } else { fallback }
}

fn apply_commands(
    queue: Res<CommandQueue>,
    mut params: ResMut<EngineParams>,
    mut bench: ResMut<BenchOverride>,
    mut graph: ResMut<ActiveGraph>,
    mut live: ResMut<Live>,
    mut uploads: ResMut<PendingUploads>,
    mut playback: ResMut<PlaybackClock>,
    mut reset_camera: MessageWriter<ResetCameraRequest>,
    mut frame_node: MessageWriter<FrameNodeRequest>,
) {
    let commands = queue.drain();
    if commands.is_empty() {
        return;
    }
    let mut next_params = *params;
    let mut next_bench = *bench;
    let mut next_live = live.0.clone();
    let mut next_playback = *playback;
    for command in commands {
        match command {
            EngineCommand::SetParam { key, value } => next_params.set(key, value),
            EngineCommand::SetInstancing { mode, count } => {
                let mut request = next_bench.0.unwrap_or_default();
                request.mode = mode;
                request.count = count.min(mode.max_count());
                next_bench.0 = Some(request);
            }
            EngineCommand::SetAnimateClones(animate) => {
                let mut request = next_bench.0.unwrap_or_default();
                request.animate = animate;
                next_bench.0 = Some(request);
            }
            EngineCommand::ResetCamera => {
                reset_camera.write(ResetCameraRequest);
            }
            EngineCommand::FrameNode(id) => {
                frame_node.write(FrameNodeRequest(id));
            }
            EngineCommand::SetPlayback(next) => {
                if next.seconds.is_finite() && next.rate.is_finite() && next.duration.is_finite() {
                    let duration = next.duration.clamp(1.0, 120.0);
                    next_playback = PlaybackClock {
                        seconds: next.seconds.clamp(0.0, duration),
                        playing: next.playing,
                        rate: next.rate.clamp(0.1, 4.0),
                        duration,
                        delta: 0.0,
                        revision: playback.revision.wrapping_add(1),
                    };
                }
            }
            EngineCommand::LoadGraph(loaded) => {
                graph.dynamic = graph_core::is_dynamic(&loaded.document);
                graph.graph = Some(*loaded);
                graph.revision = graph.revision.wrapping_add(1);
                next_bench.0 = None;
            }
            EngineCommand::SetAudio(bands) => {
                next_live.audio = AudioBands {
                    level: finite_or(bands.level, 0.0).clamp(0.0, 1.0),
                    bass: finite_or(bands.bass, 0.0).clamp(0.0, 1.0),
                    mid: finite_or(bands.mid, 0.0).clamp(0.0, 1.0),
                    treble: finite_or(bands.treble, 0.0).clamp(0.0, 1.0),
                    beat: finite_or(bands.beat, 0.0).clamp(0.0, 1.0),
                };
            }
            EngineCommand::SetPointer(pointer) => {
                next_live.pointer = pointer.map(|v| finite_or(v, 0.0).clamp(-1.0, 1.0));
            }
            EngineCommand::SetMidi {
                channel,
                controller,
                value,
            } => {
                next_live.midi.insert(
                    graph_core::midi_key(channel, controller),
                    finite_or(value, 0.0).clamp(0.0, 1.0),
                );
            }
            EngineCommand::UploadTexture(upload) => {
                uploads.0.insert(upload.id.clone(), upload);
            }
        }
    }
    // Only mark changed when something actually changed, so change-detection
    // driven systems stay idle during no-op bursts.
    params.set_if_neq(next_params);
    bench.set_if_neq(next_bench);
    live.set_if_neq(Live(next_live));
    playback.set_if_neq(next_playback);
}

fn advance_playback(time: Res<Time>, mut clock: ResMut<PlaybackClock>) {
    let mut next = *clock;
    next.delta = if next.playing {
        time.delta_secs().min(0.1) * next.rate
    } else {
        0.0
    };
    if next.delta > 0.0 {
        let elapsed = next.seconds + next.delta;
        if elapsed >= next.duration {
            next.revision = next.revision.wrapping_add(1);
        }
        next.seconds = elapsed.rem_euclid(next.duration);
    }
    clock.set_if_neq(next);
}

/// Everything one evaluation writes. Each resource only reports a change
/// when its value differs, so a modulated bloom does not rebuild clones.
#[derive(SystemParam)]
struct GraphOutputs<'w> {
    params: ResMut<'w, EngineParams>,
    scene: ResMut<'w, GraphScene>,
    clones: ResMut<'w, GraphClones>,
    particles: ResMut<'w, GraphParticles>,
    textures: ResMut<'w, GraphTextures>,
    environment: ResMut<'w, GraphEnvironment>,
    post: ResMut<'w, GraphPost>,
    camera: ResMut<'w, GraphCamera>,
    evaluation: ResMut<'w, GraphEvaluation>,
}

/// The benchmark's clone set: a Sphere Cloner of cubes, or the first of the
/// graph's clone sets at the benchmark's mode and count.
fn bench_clones(request: InstancingRequest, graph: Vec<CloneSetDesc>) -> Vec<CloneSetDesc> {
    let Some(mode) = request.mode.graph_name() else {
        return Vec::new();
    };
    let base = graph.into_iter().next().unwrap_or_else(|| CloneSetDesc {
        id: "bench".into(),
        count: 0,
        mode: String::new(),
        animate: true,
        auto_size: true,
        ..CloneSetDesc::default()
    });
    vec![CloneSetDesc {
        count: request.count,
        mode: mode.into(),
        animate: request.animate,
        ..base
    }]
}

fn apply_controls(controls: Controls, bench: Option<InstancingRequest>, out: &mut GraphOutputs) {
    let mut params = *out.params;
    for (name, value) in &controls.params {
        if let Some(key) = ParamKey::parse(name) {
            params.set(key, *value);
        }
    }
    out.params.set_if_neq(params);
    out.scene.set_if_neq(GraphScene {
        active: true,
        items: controls.scene_items,
        lights: controls.scene_lights,
        show_grid: controls.show_grid,
        ambient_brightness: controls.ambient_brightness,
        ambient_color: controls.ambient_color,
        background: controls.background,
        field_visible: controls.field_visible,
        field_transform: controls.field_transform,
    });
    let clones = match bench {
        Some(request) => bench_clones(request, controls.clone_sets),
        None => controls.clone_sets,
    };
    out.clones.set_if_neq(GraphClones(clones));
    out.particles.set_if_neq(GraphParticles(controls.particles));
    out.textures.set_if_neq(GraphTextures(controls.textures));
    out.environment
        .set_if_neq(GraphEnvironment(controls.environment));
    out.post.set_if_neq(GraphPost(controls.post));
    out.camera.set_if_neq(GraphCamera(controls.camera));
}

/// Evaluates the graph when it changed, and every frame while anything in
/// it moves with time or live input.
fn evaluate_graph(
    time: Res<Time>,
    clock: Res<PlaybackClock>,
    live: Res<Live>,
    bench: Res<BenchOverride>,
    mut graph: ResMut<ActiveGraph>,
    mut evaluated: Local<Option<(u64, Option<InstancingRequest>)>>,
    mut out: GraphOutputs,
) {
    let stamp = (graph.revision, bench.0);
    let ActiveGraph {
        graph: loaded,
        dynamic,
        signals,
        ..
    } = &mut *graph;
    let Some(loaded) = loaded.as_ref() else {
        // No graph yet: the demo scene's clones follow the benchmark.
        let request = bench.0.unwrap_or_default();
        out.clones
            .set_if_neq(GraphClones(bench_clones(request, Vec::new())));
        return;
    };
    if !*dynamic && *evaluated == Some(stamp) {
        return;
    }
    *evaluated = Some(stamp);
    let frame = Frame {
        time: clock.seconds,
        // Real time, so live inputs keep smoothing while the timeline pauses.
        delta: time.delta_secs().min(0.1),
    };
    let (controls, evaluation) =
        graph_core::compile_at(&loaded.document, &loaded.validated, frame, &live.0, signals);
    apply_controls(controls, bench.0, &mut out);
    out.evaluation.set_if_neq(GraphEvaluation(evaluation));
}

#[cfg(test)]
mod tests {
    use super::*;
    use graph_core::{AnimationKey, AnimationTrack, Edge, Node};
    use serde_json::json;

    fn app() -> (App, CommandQueue) {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        let queue = CommandQueue::default();
        app.add_plugins(CommandsPlugin {
            queue: queue.clone(),
        });
        (app, queue)
    }

    fn load(queue: &CommandQueue, doc: &Document) {
        queue.push(EngineCommand::LoadGraph(Box::new(
            LoadedGraph::new(doc.clone()).unwrap(),
        )));
    }

    fn item<'a>(app: &'a App, id: &str) -> &'a SceneItemDesc {
        app.world()
            .resource::<GraphScene>()
            .items
            .iter()
            .find(|item| item.id == id)
            .unwrap()
    }

    #[test]
    fn loading_a_graph_fills_the_scene_and_unplugging_restores_defaults() {
        let (mut app, queue) = app();
        let mut doc = Document::demo();
        load(&queue, &doc);
        app.update();

        let scene = app.world().resource::<GraphScene>();
        assert!(scene.active);
        assert_eq!(scene.items.len(), 2);
        assert_eq!(scene.lights.len(), 1);
        let clones = &app.world().resource::<GraphClones>().0;
        assert_eq!(clones.len(), 1);
        assert_eq!(clones[0].count, 2000);
        assert!(clones[0].material.is_some());

        doc.edges
            .retain(|edge| !(edge.to.node == "cube" && edge.to.port == "material"));
        load(&queue, &doc);
        app.update();
        assert!(
            app.world().resource::<GraphClones>().0[0]
                .material
                .is_none()
        );
        assert_eq!(app.world().resource::<GraphScene>().items.len(), 2);

        doc.edges
            .retain(|edge| !(edge.to.node == "scene" && edge.to.port == "clones"));
        load(&queue, &doc);
        app.update();
        assert!(app.world().resource::<GraphClones>().0.is_empty());
    }

    #[test]
    fn seeking_moves_keyframed_values_without_changing_the_document() {
        let (mut app, queue) = app();
        let mut doc = Document::demo();
        doc.tracks.push(AnimationTrack {
            node: "cube".into(),
            parameter: "position_y".into(),
            interpolation: "linear".into(),
            keys: vec![
                AnimationKey {
                    time: 0.0,
                    value: 0.0,
                },
                AnimationKey {
                    time: 2.0,
                    value: 4.0,
                },
            ],
        });
        load(&queue, &doc);
        for (seconds, expected) in [(1.0, 2.0), (2.0, 4.0)] {
            queue.push(EngineCommand::SetPlayback(PlaybackClock {
                seconds,
                playing: false,
                ..Default::default()
            }));
            app.update();
            assert_eq!(item(&app, "cube").transform.position[1], expected);
        }
        let graph = app.world().resource::<ActiveGraph>();
        let cube = graph.document().unwrap().node("cube").unwrap();
        assert_eq!(cube.params["position_y"], json!(0.0));
    }

    #[test]
    fn audio_from_the_host_drives_a_connected_parameter_every_frame() {
        let (mut app, queue) = app();
        let mut doc = Document::demo();
        doc.nodes.push(
            Node::new("audio", "input.audio", -230.0, 0.0)
                .with("band", json!("bass"))
                .with("minimum", json!(0.0))
                .with("maximum", json!(3.0)),
        );
        doc.edges
            .push(Edge::new("audio", "value", "cube", "position_y"));
        load(&queue, &doc);
        // Out-of-range host values are clamped, never passed through.
        for (bass, expected) in [(0.0, 0.0), (0.5, 1.5), (1.0, 3.0), (7.0, 3.0)] {
            queue.push(EngineCommand::SetAudio(AudioBands {
                bass,
                ..Default::default()
            }));
            app.update();
            let y = item(&app, "cube").transform.position[1];
            assert!((y - expected).abs() < 1e-4, "bass {bass} -> {y}");
            let driven = &app.world().resource::<GraphEvaluation>().0.driven;
            assert!((driven["cube.position_y"] - expected).abs() < 1e-4);
        }
    }

    #[test]
    fn the_benchmark_overrides_clones_until_a_graph_loads() {
        let (mut app, queue) = app();
        app.update();
        // No graph: the demo's default clone set.
        assert_eq!(app.world().resource::<GraphClones>().0[0].count, 2000);
        queue.push(EngineCommand::SetInstancing {
            mode: InstancingMode::Builtin,
            count: 500,
        });
        app.update();
        let clones = &app.world().resource::<GraphClones>().0;
        assert_eq!((clones[0].count, clones[0].mode.as_str()), (500, "builtin"));
        queue.push(EngineCommand::SetInstancing {
            mode: InstancingMode::Off,
            count: 0,
        });
        app.update();
        assert!(app.world().resource::<GraphClones>().0.is_empty());

        load(&queue, &Document::demo());
        app.update();
        let clones = &app.world().resource::<GraphClones>().0;
        assert_eq!((clones[0].count, clones[0].mode.as_str()), (2000, "custom"));
    }
}
