//! GPU particle emitters. Each emitter is one mesh of camera-facing quads,
//! one per particle slot, and one draw. Every particle's position, size and
//! colour is a closed-form function of time evaluated in the vertex shader:
//! there is no simulation state, so the timeline can seek, pause and loop
//! an emitter exactly and no buffer is uploaded per frame.

use std::collections::{HashMap, HashSet};

use bevy::{
    asset::RenderAssetUsages,
    camera::visibility::NoFrustumCulling,
    light::{NotShadowCaster, NotShadowReceiver},
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
    render::render_resource::{AsBindGroup, ShaderType},
    shader::ShaderRef,
};
use graph_core::ParticleDesc;

use crate::{
    commands::{GraphParticles, PlaybackClock},
    instancing::playback_shader_time,
    scene::bevy_transform,
};

#[derive(ShaderType, Clone, Copy, Debug, Default, PartialEq)]
pub struct ParticleUniform {
    pub world_from_emitter: Mat4,
    /// Rate (per second), lifetime (s), shape, emitter size.
    pub emission: Vec4,
    /// Speed, spread (radians), gravity, drag.
    pub motion: Vec4,
    /// Turbulence strength, turbulence scale, seed, slot count.
    pub turbulence: Vec4,
    /// Start size, end size, brightness, 1 for additive blending.
    pub size: Vec4,
    pub color: Vec4,
    pub color_end: Vec4,
    /// Global-time coefficient and offset: timeline seconds in the shader.
    pub playback: Vec4,
}

#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
pub struct ParticleMaterial {
    #[uniform(0)]
    pub settings: ParticleUniform,
    pub alpha_mode: AlphaMode,
}

impl Material for ParticleMaterial {
    fn vertex_shader() -> ShaderRef {
        graphics_shaders::PARTICLES.into()
    }

    fn fragment_shader() -> ShaderRef {
        graphics_shaders::PARTICLES.into()
    }

    fn alpha_mode(&self) -> AlphaMode {
        self.alpha_mode
    }

    fn enable_prepass() -> bool {
        false
    }

    fn enable_shadows() -> bool {
        false
    }
}

#[derive(Component)]
pub(crate) struct ParticleEmitter {
    pub(crate) capacity: u32,
}

struct EmitterState {
    entity: Entity,
    mesh: Handle<Mesh>,
    material: Handle<ParticleMaterial>,
    capacity: u32,
    settings: ParticleUniform,
}

#[derive(Resource, Default)]
struct Emitters(HashMap<String, EmitterState>);

pub(crate) struct ParticlesPlugin;

impl Plugin for ParticlesPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(MaterialPlugin::<ParticleMaterial>::default())
            .init_resource::<Emitters>()
            .add_systems(Update, sync_emitters);
    }
}

/// `capacity` quads; each vertex carries its corner in xy and its slot in z.
pub(crate) fn quad_mesh(capacity: u32) -> Mesh {
    let mut positions = Vec::with_capacity(capacity as usize * 4);
    let mut indices = Vec::with_capacity(capacity as usize * 6);
    for slot in 0..capacity {
        let z = slot as f32;
        positions.extend([
            [-1.0, -1.0, z],
            [1.0, -1.0, z],
            [1.0, 1.0, z],
            [-1.0, 1.0, z],
        ]);
        let base = slot * 4;
        indices.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_indices(Indices::U32(indices))
}

fn linear(color: [f32; 3]) -> Vec4 {
    let c = LinearRgba::from(Color::srgb(color[0], color[1], color[2]));
    Vec4::new(c.red, c.green, c.blue, 1.0)
}

pub(crate) fn uniform(desc: &ParticleDesc, shader_time: [f32; 2]) -> ParticleUniform {
    ParticleUniform {
        world_from_emitter: bevy_transform(desc.transform).to_matrix(),
        emission: Vec4::new(
            desc.rate.max(0.001),
            desc.lifetime.max(0.01),
            desc.shape as f32,
            desc.emitter_size,
        ),
        motion: Vec4::new(
            desc.speed,
            desc.spread.clamp(0.0, 180.0).to_radians(),
            desc.gravity,
            desc.drag.max(0.0),
        ),
        turbulence: Vec4::new(
            desc.turbulence,
            desc.turbulence_scale,
            desc.seed as f32,
            desc.capacity() as f32,
        ),
        size: Vec4::new(
            desc.size,
            desc.size_end,
            desc.brightness,
            if desc.additive { 1.0 } else { 0.0 },
        ),
        color: linear(desc.color),
        color_end: linear(desc.color_end),
        playback: Vec4::new(shader_time[0], shader_time[1], 0.0, 0.0),
    }
}

fn sync_emitters(
    mut commands: Commands,
    desired: Res<GraphParticles>,
    playback: Res<PlaybackClock>,
    time: Res<Time>,
    mut emitters: ResMut<Emitters>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ParticleMaterial>>,
    mut shown: Query<&mut Visibility, With<ParticleEmitter>>,
) {
    if !desired.is_changed() && !playback.is_changed() {
        return;
    }
    let shader_time = playback_shader_time(*playback, time.elapsed_secs_wrapped());
    let wanted: HashSet<&str> = desired.0.iter().map(|d| d.id.as_str()).collect();
    emitters.0.retain(|id, state| {
        let keep = wanted.contains(id.as_str());
        if !keep {
            commands.entity(state.entity).despawn();
            meshes.remove(&state.mesh);
            materials.remove(&state.material);
        }
        keep
    });
    for desc in &desired.0 {
        let settings = uniform(desc, shader_time);
        let capacity = desc.capacity();
        let alpha_mode = if desc.additive {
            AlphaMode::Add
        } else {
            AlphaMode::Blend
        };
        match emitters.0.get_mut(&desc.id) {
            Some(state) => {
                if state.capacity != capacity {
                    let _ = meshes.insert(&state.mesh, quad_mesh(capacity));
                    state.capacity = capacity;
                    commands
                        .entity(state.entity)
                        .insert(ParticleEmitter { capacity });
                }
                if state.settings != settings
                    && let Some(mut material) = materials.get_mut(&state.material)
                {
                    material.settings = settings;
                    material.alpha_mode = alpha_mode;
                    state.settings = settings;
                }
                if let Ok(mut visibility) = shown.get_mut(state.entity) {
                    visibility.set_if_neq(if desc.visible {
                        Visibility::Visible
                    } else {
                        Visibility::Hidden
                    });
                }
            }
            None => {
                let mesh = meshes.add(quad_mesh(capacity));
                let material = materials.add(ParticleMaterial {
                    settings,
                    alpha_mode,
                });
                let entity = commands
                    .spawn((
                        ParticleEmitter { capacity },
                        Mesh3d(mesh.clone()),
                        MeshMaterial3d(material.clone()),
                        // Positions are computed in world space on the GPU.
                        Transform::IDENTITY,
                        if desc.visible {
                            Visibility::Visible
                        } else {
                            Visibility::Hidden
                        },
                        NoFrustumCulling,
                        NotShadowCaster,
                        NotShadowReceiver,
                    ))
                    .id();
                emitters.0.insert(
                    desc.id.clone(),
                    EmitterState {
                        entity,
                        mesh,
                        material,
                        capacity,
                        settings,
                    },
                );
            }
        }
    }
}

/// Particles alive at `seconds` with the shader's emission rule: slot `i`
/// is first born at `i / rate` and reborn every lifetime after.
pub(crate) fn alive(desc: &ParticleDesc, seconds: f32) -> u32 {
    let capacity = desc.capacity();
    let born = (seconds * desc.rate.max(0.001)).floor() as i64 + 1;
    born.clamp(0, capacity as i64) as u32
}

#[cfg(test)]
mod tests {
    use super::*;
    use graph_core::Spatial;

    fn desc() -> ParticleDesc {
        ParticleDesc {
            id: "sparks".into(),
            rate: 100.0,
            lifetime: 2.0,
            shape: 1,
            emitter_size: 0.5,
            speed: 2.0,
            spread: 30.0,
            gravity: -1.0,
            drag: 0.2,
            turbulence: 0.5,
            turbulence_scale: 1.0,
            size: 0.05,
            size_end: 0.0,
            color: [1.0, 0.5, 0.2],
            color_end: [0.2, 0.2, 1.0],
            brightness: 3.0,
            additive: true,
            seed: 4,
            transform: Spatial::default(),
            visible: true,
        }
    }

    #[test]
    fn one_quad_per_slot_with_the_slot_in_z() {
        let mesh = quad_mesh(3);
        assert_eq!(mesh.count_vertices(), 12);
        assert_eq!(mesh.indices().map(|i| i.len()), Some(18));
        let Some(bevy::mesh::VertexAttributeValues::Float32x3(p)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("positions")
        };
        assert_eq!(p[0][2], 0.0);
        assert_eq!(p[11][2], 2.0);
    }

    #[test]
    fn the_emitter_fills_its_slots_over_one_lifetime_then_recycles() {
        let d = desc();
        // 100 per second for 2 s: 200 slots.
        assert_eq!(d.capacity(), 200);
        assert_eq!(alive(&d, 0.0), 1);
        assert_eq!(alive(&d, 0.5), 51);
        assert_eq!(alive(&d, 2.0), 200);
        assert_eq!(alive(&d, 30.0), 200);
    }

    #[test]
    fn uniforms_carry_time_blend_and_lifetime() {
        let d = desc();
        let u = uniform(&d, [1.0, -3.0]);
        assert_eq!(u.emission, Vec4::new(100.0, 2.0, 1.0, 0.5));
        assert!((u.motion.y - 30_f32.to_radians()).abs() < 1e-6);
        assert_eq!(u.turbulence.w, 200.0);
        assert_eq!(u.size.w, 1.0);
        assert_eq!(u.playback.xy(), Vec2::new(1.0, -3.0));
        let alpha = uniform(
            &ParticleDesc {
                additive: false,
                ..d
            },
            [0.0, 0.0],
        );
        assert_eq!(alpha.size.w, 0.0);
    }
}
