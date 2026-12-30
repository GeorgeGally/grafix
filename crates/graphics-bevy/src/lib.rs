//! Assembles the Bevy app used by both the browser bridge and the native CLI.
//!
//! The node graph itself lives in `graph-core`; this crate evaluates the
//! loaded graph every frame and turns its descriptors into Bevy entities and
//! GPU work. Hosts talk to it through a typed command queue and read a
//! telemetry snapshot.

use bevy::{
    asset::{
        AssetApp, AssetMetaCheck,
        io::{AssetSourceBuilder, memory::MemoryAssetReader},
    },
    prelude::*,
    window::WindowResolution,
};

pub mod commands;
pub mod floor;
pub mod handles;
pub mod instancing;
mod mesh;
mod noise;
pub mod orbit;
pub mod particles;
pub mod render_step;
pub mod scene;
pub mod telemetry;
pub mod textures;

pub use commands::{CommandQueue, EngineCommand, EngineParams, LoadedGraph, ParamKey};
pub use instancing::InstancingMode;
pub use telemetry::{EngineTelemetry, RenderCapabilities, TelemetrySnapshot};
pub use textures::TextureUpload;

/// How the host wants the engine window set up.
#[derive(Clone, Debug, Default)]
pub struct EngineConfig {
    /// CSS selector of an existing `<canvas>` (web only).
    pub canvas: Option<String>,
    /// Asset root: a URL path on the web, a directory natively.
    pub asset_root: String,
    /// Initial window size for native runs.
    pub window_size: Option<(u32, u32)>,
    /// Start with the fixed demo scene instead of waiting for a graph.
    pub demo_scene: bool,
}

/// Builds the app without running it. The caller keeps the command queue and
/// telemetry handles to talk to the engine.
pub fn build_app(config: &EngineConfig) -> (App, CommandQueue, EngineTelemetry) {
    let mut window = Window {
        title: "grafix".into(),
        canvas: config.canvas.clone(),
        fit_canvas_to_parent: true,
        prevent_default_event_handling: true,
        ..default()
    };
    if let Some((w, h)) = config.window_size {
        window.resolution = WindowResolution::new(w, h);
    }

    let mut app = App::new();
    let queue = CommandQueue::default();
    let upload_dir = queue.uploads_dir();
    // Register before AssetPlugin: GLB bytes are injected by the browser and
    // never fetched by guessing a user filesystem path.
    app.register_asset_source(
        "uploads",
        AssetSourceBuilder::new(move || {
            Box::new(MemoryAssetReader {
                root: upload_dir.clone(),
            })
        }),
    );
    app.insert_resource(scene::DemoScene(config.demo_scene));
    app.insert_resource(ClearColor(Color::srgb(0.015, 0.017, 0.022)))
        .add_plugins(
            DefaultPlugins
                .set(WindowPlugin {
                    primary_window: Some(window),
                    ..default()
                })
                .set(AssetPlugin {
                    file_path: config.asset_root.clone(),
                    // The browser build has no .meta files; probing for them
                    // would put 404s in the console.
                    meta_check: AssetMetaCheck::Never,
                    ..default()
                }),
        );

    let telemetry = EngineTelemetry::default();
    app.add_plugins((
        graphics_gpu::GraphicsGpuPlugin,
        floor::GridFloorPlugin,
        commands::CommandsPlugin {
            queue: queue.clone(),
        },
        telemetry::TelemetryPlugin {
            telemetry: telemetry.clone(),
        },
        textures::TexturesPlugin,
        scene::ScenePlugin,
        orbit::OrbitCameraPlugin,
        handles::HandlesPlugin,
        instancing::InstancingPlugin,
        particles::ParticlesPlugin,
        render_step::RenderStepPlugin {
            steps: queue.render_steps().clone(),
        },
    ));
    (app, queue, telemetry)
}
