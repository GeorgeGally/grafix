//! Browser entry point. JS calls `start(canvasSelector, assetRoot)` once, then
//! loads graphs, feeds live inputs (audio bands, pointer, MIDI, video
//! frames) and reads `telemetry`.
//!
//! Commands are queued and applied by the engine at a frame boundary; nothing
//! here touches the ECS directly, and no GPU data crosses the boundary.

#[cfg(target_arch = "wasm32")]
mod web {
    use std::cell::RefCell;

    use graphics_bevy::{
        CommandQueue, EngineCommand, EngineConfig, EngineTelemetry, InstancingMode, LoadedGraph,
        ParamKey, TextureUpload,
    };
    use wasm_bindgen::prelude::*;

    #[wasm_bindgen(inline_js = "export function report_fatal(message) {
        window.dispatchEvent(new CustomEvent('grafix:fatal', { detail: message }));
    }")]
    extern "C" {
        fn report_fatal(message: &str);
    }

    struct Handles {
        queue: CommandQueue,
        telemetry: EngineTelemetry,
        graph: RefCell<graph_core::Document>,
    }

    thread_local! {
        static HANDLES: RefCell<Option<Handles>> = const { RefCell::new(None) };
    }

    fn with_handles<R>(f: impl FnOnce(&Handles) -> R) -> Result<R, JsValue> {
        HANDLES.with(|h| {
            h.borrow()
                .as_ref()
                .map(f)
                .ok_or_else(|| JsValue::from_str("engine not started"))
        })
    }

    /// Starts the engine on an existing canvas. Returns once the app is
    /// scheduled; Bevy then runs from the browser's animation frames.
    #[wasm_bindgen]
    pub fn start(canvas_selector: String, asset_root: String) -> Result<(), JsValue> {
        if HANDLES.with(|h| h.borrow().is_some()) {
            return Err(JsValue::from_str("engine already started"));
        }
        std::panic::set_hook(Box::new(|info| {
            console_error_panic_hook::hook(info);
            report_fatal(&info.to_string());
        }));
        let (mut app, queue, telemetry) = graphics_bevy::build_app(&EngineConfig {
            canvas: Some(canvas_selector),
            asset_root,
            window_size: None,
            demo_scene: false,
        });
        HANDLES.with(|h| {
            *h.borrow_mut() = Some(Handles {
                queue,
                telemetry,
                graph: RefCell::new(graph_core::Document::demo()),
            })
        });
        app.run();
        Ok(())
    }

    /// Sets one live parameter. Unknown names are an error, not a no-op.
    #[wasm_bindgen]
    pub fn set_param(name: &str, value: f64) -> Result<(), JsValue> {
        let key = ParamKey::parse(name)
            .ok_or_else(|| JsValue::from_str(&format!("unknown parameter: {name}")))?;
        with_handles(|h| {
            h.queue.push(EngineCommand::SetParam {
                key,
                value: value as f32,
            })
        })
    }

    /// `mode` is one of `off`, `builtin`, `unbatched`, `custom`.
    #[wasm_bindgen]
    pub fn set_instancing(mode: &str, count: u32) -> Result<(), JsValue> {
        let mode = InstancingMode::parse(mode)
            .ok_or_else(|| JsValue::from_str(&format!("unknown instancing mode: {mode}")))?;
        with_handles(|h| h.queue.push(EngineCommand::SetInstancing { mode, count }))
    }

    #[wasm_bindgen]
    pub fn set_animate_clones(animate: bool) -> Result<(), JsValue> {
        with_handles(|h| h.queue.push(EngineCommand::SetAnimateClones(animate)))
    }

    /// Returns the most recent Bevy-selected graph node, if any.
    /// Inject a validated binary GLB into the in-memory uploads source.
    /// Browser storage is managed by the host, not by this transient WASM heap.
    #[wasm_bindgen]
    pub fn upload_glb(id: &str, bytes: Vec<u8>) -> Result<(), JsValue> {
        with_handles(|handles| {
            handles
                .queue
                .upload_glb(id, bytes)
                .map_err(|error| JsValue::from_str(&error))
        })?
    }

    #[wasm_bindgen]
    pub fn set_playback(
        seconds: f32,
        playing: bool,
        rate: f32,
        duration: f32,
    ) -> Result<(), JsValue> {
        if !seconds.is_finite() || !rate.is_finite() || !duration.is_finite() {
            return Err(JsValue::from_str("playback values must be finite"));
        }
        with_handles(|h| {
            h.queue.push(EngineCommand::SetPlayback(
                graphics_bevy::commands::PlaybackClock {
                    seconds,
                    playing,
                    rate,
                    duration,
                    delta: 0.0,
                    revision: 0,
                },
            ))
        })
    }

    #[wasm_bindgen]
    pub fn take_selection() -> Result<Option<String>, JsValue> {
        with_handles(|h| h.queue.take_selection())
    }

    /// Show on-object handles on node `id` (none when absent) for `tool`:
    /// `position`, `rotation` or `scale`. `x`, `y`, `z` is where the node
    /// says it is, for nodes drawn without an object of their own.
    #[wasm_bindgen]
    pub fn set_handles(
        id: Option<String>,
        tool: &str,
        x: f32,
        y: f32,
        z: f32,
    ) -> Result<(), JsValue> {
        let tool = match tool {
            "rotation" => graphics_bevy::handles::HandleTool::Rotation,
            "scale" => graphics_bevy::handles::HandleTool::Scale,
            _ => graphics_bevy::handles::HandleTool::Position,
        };
        with_handles(|h| {
            h.queue
                .set_handles(graphics_bevy::handles::HandleTarget::new(
                    id,
                    tool,
                    [x, y, z],
                ))
        })
    }

    /// Handle drags since the last call, as a JSON array of
    /// `{phase, axis, delta}`. Poll every frame while the editor is open.
    #[wasm_bindgen]
    pub fn take_handle_events() -> Result<String, JsValue> {
        with_handles(|h| {
            serde_json::to_string(&h.queue.take_handle_events()).unwrap_or_else(|_| "[]".into())
        })
    }

    /// Offline rendering: freezes time, then draws one frame that advances
    /// it by `seconds` (0 draws the current moment). Call again for each
    /// frame once `rendered_frames` has counted the last one.
    #[wasm_bindgen]
    pub fn render_step(seconds: f32) -> Result<(), JsValue> {
        with_handles(|h| h.queue.render_steps().step(seconds))
    }

    /// Frames drawn on request since the render began.
    #[wasm_bindgen]
    pub fn rendered_frames() -> Result<u32, JsValue> {
        with_handles(|h| h.queue.render_steps().done())
    }

    /// Ends an offline render: time follows the real clock again.
    #[wasm_bindgen]
    pub fn render_end() -> Result<(), JsValue> {
        with_handles(|h| h.queue.render_steps().end())
    }

    #[wasm_bindgen]
    pub fn frame_node(id: &str) -> Result<(), JsValue> {
        with_handles(|h| h.queue.push(EngineCommand::FrameNode(id.to_owned())))
    }

    #[wasm_bindgen]
    pub fn reset_camera() -> Result<(), JsValue> {
        with_handles(|h| h.queue.push(EngineCommand::ResetCamera))
    }

    /// Latest telemetry snapshot as JSON. Poll at a low rate.
    #[wasm_bindgen]
    pub fn telemetry() -> Result<String, JsValue> {
        with_handles(|h| h.telemetry.snapshot_json())
    }

    /// Signal node values by node ID, as JSON: cheap enough to read every frame.
    #[wasm_bindgen]
    pub fn signal_values() -> Result<String, JsValue> {
        with_handles(|h| h.telemetry.signals_json())
    }

    /// Rust-owned typed node registry for the Svelte Flow palette and inspector.
    #[wasm_bindgen]
    pub fn graph_schema() -> String {
        serde_json::to_string(&graph_core::registry()).unwrap_or_else(|_| "[]".into())
    }

    /// Execution status is derived from the validated graph rather than
    /// guessed from a coloured cable in the Svelte editor.
    #[wasm_bindgen]
    pub fn graph_status() -> Result<String, JsValue> {
        with_handles(|h| {
            let doc = h.graph.borrow();
            graph_core::execution_status(&doc)
                .map(|statuses| serde_json::to_string(&statuses).unwrap_or_default())
                .map_err(|e| JsValue::from_str(&e.to_string()))
        })?
    }

    /// IDs of the nodes an edit to `node_id` reaches, itself included, as a
    /// JSON array. Empty when the node is not in the current graph.
    #[wasm_bindgen]
    pub fn graph_downstream(node_id: &str) -> Result<String, JsValue> {
        with_handles(|h| {
            let doc = h.graph.borrow();
            serde_json::to_string(&graph_core::downstream(&doc, node_id)).unwrap_or_default()
        })
    }

    /// The shipped example projects as `[{slug, title, document}]`.
    #[wasm_bindgen]
    pub fn example_graphs() -> String {
        serde_json::to_string(&graph_core::examples()).unwrap_or_else(|_| "[]".into())
    }

    /// The default composition reproduces the Gate A scene, but as a graph.
    #[wasm_bindgen]
    pub fn default_graph() -> String {
        serde_json::to_string(&graph_core::Document::demo()).unwrap_or_default()
    }

    fn error(e: impl ToString) -> JsValue {
        JsValue::from_str(&e.to_string())
    }

    /// Validate the entire graph before accepting it. Connection changes are
    /// atomic: invalid edits cannot replace the last working scene. Projects
    /// saved in an older supported format are upgraded on the way in. The
    /// engine evaluates it every frame from then on.
    #[wasm_bindgen]
    pub fn load_graph(json: &str) -> Result<(), JsValue> {
        let document = graph_core::Document::from_json(json).map_err(error)?;
        let loaded = LoadedGraph::new(document.clone()).map_err(error)?;
        with_handles(|h| {
            h.graph.replace(document);
            h.queue.push(EngineCommand::LoadGraph(Box::new(loaded)));
        })
    }

    /// A saved project in the format this build writes, so the editor edits
    /// the same document the engine plays.
    #[wasm_bindgen]
    pub fn upgrade_graph(json: &str) -> Result<String, JsValue> {
        graph_core::Document::upgrade_json(json).map_err(error)
    }

    /// Audio analysis from the host, each band 0..1.
    #[wasm_bindgen]
    pub fn set_audio(
        level: f32,
        bass: f32,
        mid: f32,
        treble: f32,
        beat: f32,
    ) -> Result<(), JsValue> {
        with_handles(|h| {
            h.queue
                .push(EngineCommand::SetAudio(graph_core::AudioBands {
                    level,
                    bass,
                    mid,
                    treble,
                    beat,
                }))
        })
    }

    /// Pointer over the viewport, -1..1 with +y up.
    #[wasm_bindgen]
    pub fn set_pointer(x: f32, y: f32) -> Result<(), JsValue> {
        with_handles(|h| h.queue.push(EngineCommand::SetPointer([x, y])))
    }

    /// A MIDI control change: channel 1..16, controller 0..127, value 0..127.
    #[wasm_bindgen]
    pub fn set_midi(channel: u8, controller: u8, value: u8) -> Result<(), JsValue> {
        if !(1..=16).contains(&channel) || controller > 127 || value > 127 {
            return Err(JsValue::from_str(
                "MIDI channel 1-16, controller and value 0-127",
            ));
        }
        with_handles(|h| {
            h.queue.push(EngineCommand::SetMidi {
                channel,
                controller,
                value: f32::from(value) / 127.0,
            })
        })
    }

    /// RGBA8 pixels for an image, video or camera texture node.
    #[wasm_bindgen]
    pub fn upload_texture(
        node_id: &str,
        width: u32,
        height: u32,
        rgba: Vec<u8>,
    ) -> Result<(), JsValue> {
        let upload = TextureUpload::new(node_id, width, height, rgba).map_err(error)?;
        with_handles(|h| h.queue.push(EngineCommand::UploadTexture(upload)))
    }

    /// One-parameter command for continuous slider edits. The graph remains
    /// Rust-validated; no entire JSON document crosses the bridge per change.
    #[wasm_bindgen]
    pub fn set_node_param(node_id: &str, key: &str, value: f64) -> Result<(), JsValue> {
        if !value.is_finite() {
            return Err(JsValue::from_str("non-finite parameter"));
        }
        with_handles(|h| {
            let mut candidate = h.graph.borrow().clone();
            let node = candidate
                .nodes
                .iter_mut()
                .find(|n| n.id == node_id)
                .ok_or_else(|| JsValue::from_str("node does not exist"))?;
            node.params.insert(key.to_owned(), serde_json::json!(value));
            let loaded = LoadedGraph::new(candidate.clone()).map_err(error)?;
            h.graph.replace(candidate);
            h.queue.push(EngineCommand::LoadGraph(Box::new(loaded)));
            Ok::<(), JsValue>(())
        })?
    }

    /// Parameter names and ranges, so the UI is generated from Rust's list.
    #[wasm_bindgen]
    pub fn param_schema() -> String {
        let entries: Vec<String> = ParamKey::ALL
            .iter()
            .map(|key| {
                let (min, max) = key.range();
                format!(r#"{{"name":"{}","min":{min},"max":{max}}}"#, key.name())
            })
            .collect();
        format!("[{}]", entries.join(","))
    }
}
