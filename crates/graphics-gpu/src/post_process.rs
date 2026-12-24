//! One fullscreen post-process pass after Bevy's tonemapping: kaleidoscope,
//! pixelate, chromatic aberration, feedback trails, colour grade, vignette
//! and film grain, in that order. Every effect is neutral at its default, so
//! an unconnected effect costs nothing visible.
//!
//! Feedback needs last frame's image: the pass writes a second colour target
//! into a per-view history texture and reads it back next frame (ping-pong).

use bevy::{
    core_pipeline::{Core3dSystems, FullscreenShader, schedule::Core3d, tonemapping::tonemapping},
    prelude::*,
    render::{
        Render, RenderApp, RenderStartup, RenderSystems,
        extract_component::{
            ComponentUniforms, DynamicUniformIndex, ExtractComponent, ExtractComponentPlugin,
            UniformComponentPlugin,
        },
        render_resource::{
            binding_types::{sampler, texture_2d, uniform_buffer},
            *,
        },
        renderer::{RenderContext, RenderDevice, ViewQuery},
        view::ViewTarget,
    },
};

use crate::GpuTelemetry;

/// Per-camera settings. Adding this component to a camera enables the pass.
/// The pass targets HDR cameras (`Rgba16Float` main texture).
#[derive(Component, Clone, Copy, Debug, PartialEq, ExtractComponent, ShaderType)]
#[extract_app(RenderApp)]
pub struct PostProcessSettings {
    /// Chromatic aberration, vignette, grain amount, grain size in pixels.
    pub lens: Vec4,
    /// Exposure in stops, contrast, saturation, hue shift in degrees.
    pub grade: Vec4,
    /// Linear tint multiplier (rgb) and time in seconds (w) for grain.
    pub tint: Vec4,
    /// Kaleidoscope segments (0 = off), rotation in degrees, zoom, and the
    /// pixelate cell size in pixels (0 = off).
    pub warp: Vec4,
    /// Feedback amount (0 = off), zoom per frame, rotation in degrees per
    /// frame, hue drift in degrees per frame.
    pub feedback: Vec4,
}

impl PostProcessSettings {
    /// Aberration and vignette only; every other effect neutral.
    pub fn lens(aberration: f32, vignette: f32) -> Self {
        Self {
            lens: Vec4::new(aberration, vignette, 0.0, 0.0),
            grade: Vec4::new(0.0, 1.0, 1.0, 0.0),
            tint: Vec4::new(1.0, 1.0, 1.0, 0.0),
            warp: Vec4::new(0.0, 0.0, 1.0, 0.0),
            feedback: Vec4::new(0.0, 1.0, 0.0, 0.0),
        }
    }
}

impl Default for PostProcessSettings {
    fn default() -> Self {
        Self::lens(0.006, 0.35)
    }
}

const TARGET_FORMAT: TextureFormat = TextureFormat::Rgba16Float;

pub struct PostProcessPlugin;

impl Plugin for PostProcessPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            ExtractComponentPlugin::<PostProcessSettings>::default(),
            UniformComponentPlugin::<PostProcessSettings>::default(),
        ));
        let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
            return;
        };
        render_app
            .add_systems(RenderStartup, (init_pipeline, drop_history))
            .add_systems(
                Render,
                (
                    prepare_history.in_set(RenderSystems::PrepareResources),
                    prepare_bind_groups.in_set(RenderSystems::PrepareBindGroups),
                    check_pipeline.in_set(RenderSystems::Prepare),
                ),
            )
            .add_systems(
                Core3d,
                post_process_pass
                    .after(tonemapping)
                    .in_set(Core3dSystems::PostProcess),
            );
    }
}

#[derive(Resource)]
struct PostProcessPipeline {
    layout: BindGroupLayoutDescriptor,
    sampler: Sampler,
    pipeline_id: CachedRenderPipelineId,
}

/// Last frame's output for feedback. `read` is sampled this frame; the
/// other texture is written.
#[derive(Component)]
struct FeedbackHistory {
    views: [TextureView; 2],
    size: Extent3d,
    read: usize,
}

#[derive(Component)]
struct PostProcessBindGroups {
    a: (TextureViewId, BindGroup),
    b: (TextureViewId, BindGroup),
}

fn init_pipeline(
    mut commands: Commands,
    render_device: Res<RenderDevice>,
    asset_server: Res<AssetServer>,
    fullscreen_shader: Res<FullscreenShader>,
    pipeline_cache: Res<PipelineCache>,
) {
    let layout = BindGroupLayoutDescriptor::new(
        "grafix_post_process_layout",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::FRAGMENT,
            (
                texture_2d(TextureSampleType::Float { filterable: true }),
                sampler(SamplerBindingType::Filtering),
                uniform_buffer::<PostProcessSettings>(true),
                texture_2d(TextureSampleType::Float { filterable: true }),
            ),
        ),
    );
    let sampler = render_device.create_sampler(&SamplerDescriptor {
        mag_filter: FilterMode::Linear,
        min_filter: FilterMode::Linear,
        ..default()
    });
    let shader = asset_server.load(graphics_shaders::POST_PROCESS);
    let target = Some(ColorTargetState {
        format: TARGET_FORMAT,
        blend: None,
        write_mask: ColorWrites::ALL,
    });
    let pipeline_id = pipeline_cache.queue_render_pipeline(RenderPipelineDescriptor {
        label: Some("grafix_post_process_pipeline".into()),
        layout: vec![layout.clone()],
        vertex: fullscreen_shader.to_vertex_state(),
        fragment: Some(FragmentState {
            shader,
            targets: vec![target.clone(), target],
            ..default()
        }),
        ..default()
    });
    commands.insert_resource(PostProcessPipeline {
        layout,
        sampler,
        pipeline_id,
    });
}

/// `RenderStartup` runs again after device-loss recovery; textures from the
/// lost device must not survive into the new one.
fn drop_history(mut commands: Commands, views: Query<Entity, With<FeedbackHistory>>) {
    for entity in &views {
        commands
            .entity(entity)
            .remove::<(FeedbackHistory, PostProcessBindGroups)>();
    }
}

/// Surfaces shader/pipeline failures instead of leaving a silent black frame.
fn check_pipeline(
    pipeline: Option<Res<PostProcessPipeline>>,
    pipeline_cache: Res<PipelineCache>,
    telemetry: Res<GpuTelemetry>,
) {
    let Some(pipeline) = pipeline else { return };
    if let CachedPipelineState::Err(err) =
        pipeline_cache.get_render_pipeline_state(pipeline.pipeline_id)
        && !matches!(err, bevy::shader::ShaderCacheError::ShaderNotLoaded(_))
    {
        telemetry.report_error(format!("ShaderError post_process: {err}"));
    }
}

fn history_view(device: &RenderDevice, size: Extent3d) -> TextureView {
    device
        .create_texture(&TextureDescriptor {
            label: Some("grafix_feedback_history"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: TARGET_FORMAT,
            usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        })
        .create_view(&TextureViewDescriptor::default())
}

/// Swaps the history pair each frame; recreates it (cleared) on resize.
fn prepare_history(
    mut commands: Commands,
    mut views: Query<
        (Entity, &ViewTarget, Option<&mut FeedbackHistory>),
        With<PostProcessSettings>,
    >,
    render_device: Res<RenderDevice>,
) {
    for (entity, target, history) in &mut views {
        let size = target.main_texture().size();
        match history {
            Some(mut history) if history.size == size => history.read = 1 - history.read,
            _ => {
                commands.entity(entity).insert(FeedbackHistory {
                    views: [
                        history_view(&render_device, size),
                        history_view(&render_device, size),
                    ],
                    size,
                    read: 0,
                });
            }
        }
    }
}

fn prepare_bind_groups(
    mut commands: Commands,
    views: Query<(Entity, &ViewTarget, &FeedbackHistory)>,
    pipeline: Option<Res<PostProcessPipeline>>,
    pipeline_cache: Res<PipelineCache>,
    settings_uniforms: Res<ComponentUniforms<PostProcessSettings>>,
    render_device: Res<RenderDevice>,
) {
    let Some(pipeline) = pipeline else { return };
    let Some(settings_binding) = settings_uniforms.uniforms().binding() else {
        return;
    };
    for (entity, view_target, history) in &views {
        // The history pair flips every frame, so both source variants are
        // rebuilt; two small bind groups per view per frame.
        let previous = &history.views[history.read];
        let create = |texture: &TextureView| {
            (
                texture.id(),
                render_device.create_bind_group(
                    "grafix_post_process_bind_group",
                    &pipeline_cache.get_bind_group_layout(&pipeline.layout),
                    &BindGroupEntries::sequential((
                        texture,
                        &pipeline.sampler,
                        settings_binding.clone(),
                        previous,
                    )),
                ),
            )
        };
        commands.entity(entity).insert(PostProcessBindGroups {
            a: create(view_target.main_texture_view()),
            b: create(view_target.main_texture_other_view()),
        });
    }
}

fn attachment(view: &TextureView) -> Option<RenderPassColorAttachment<'_>> {
    Some(RenderPassColorAttachment {
        view,
        depth_slice: None,
        resolve_target: None,
        ops: Operations::default(),
    })
}

fn post_process_pass(
    view: ViewQuery<(
        &ViewTarget,
        &DynamicUniformIndex<PostProcessSettings>,
        &PostProcessBindGroups,
        &FeedbackHistory,
    )>,
    pipeline: Option<Res<PostProcessPipeline>>,
    pipeline_cache: Res<PipelineCache>,
    mut ctx: RenderContext,
) {
    let Some(pipeline) = pipeline else { return };
    let (view_target, settings_index, bind_groups, history) = view.into_inner();
    if view_target.main_texture_format() != TARGET_FORMAT {
        return;
    }
    let Some(render_pipeline) = pipeline_cache.get_render_pipeline(pipeline.pipeline_id) else {
        return;
    };
    let post_process = view_target.post_process_write();
    let (_, bind_group) = if bind_groups.a.0 == post_process.source.id() {
        &bind_groups.a
    } else {
        &bind_groups.b
    };
    let mut pass = ctx
        .command_encoder()
        .begin_render_pass(&RenderPassDescriptor {
            label: Some("grafix_post_process_pass"),
            color_attachments: &[
                attachment(post_process.destination),
                attachment(&history.views[1 - history.read]),
            ],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
    pass.set_pipeline(render_pipeline);
    pass.set_bind_group(0, bind_group, &[settings_index.index()]);
    pass.draw(0..3, 0..1);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_match_the_shader_uniform_layout() {
        // Five vec4s, no padding: the WGSL struct declares the same.
        assert_eq!(
            <PostProcessSettings as ShaderType>::min_size().get(),
            5 * 16
        );
    }
}
