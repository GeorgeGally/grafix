//! Clone sets. Every Cloner connected to the Scene is drawn independently,
//! with one of three strategies so they can be compared under identical
//! layouts:
//!
//! - `builtin`: N ECS entities sharing one mesh + one material; Bevy batches
//!   and instances them automatically. Animation runs on the CPU.
//! - `unbatched`: N entities with a unique material each, which defeats
//!   batching. The baseline that shows what instancing saves.
//! - `custom`: one entity carrying an `InstanceSet` vertex buffer, drawn with
//!   a single instanced call. Animation and the noise effector run in the
//!   vertex shader.

use std::{
    collections::{HashMap, HashSet},
    f32::consts::{PI, TAU},
    sync::Arc,
};

use bevy::{prelude::*, render::view::NoIndirectDrawing};
use graph_core::{
    CloneDistribution, CloneSetDesc, MaterialDesc, NoiseEffectorDesc, RandomEffectorDesc, ShapeDesc,
};
use graphics_gpu::{InstanceData, InstanceSet};
use serde::Serialize;

use crate::{
    commands::{GraphClones, PlaybackClock},
    mesh::shape_mesh,
    noise::{self, noise_vector},
    scene::{spatial_rotation, standard_material},
    textures::TextureRegistry,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum InstancingMode {
    #[default]
    Off,
    Builtin,
    Unbatched,
    Custom,
}

impl InstancingMode {
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "off" => Some(Self::Off),
            "builtin" => Some(Self::Builtin),
            "unbatched" => Some(Self::Unbatched),
            "custom" => Some(Self::Custom),
            _ => None,
        }
    }

    /// The Cloner's `mode` option for this strategy; `None` for off.
    pub fn graph_name(self) -> Option<&'static str> {
        match self {
            Self::Off => None,
            Self::Builtin => Some("builtin"),
            Self::Unbatched => Some("unbatched"),
            Self::Custom => Some("custom"),
        }
    }

    /// Upper bound per mode. Unbatched issues one draw per clone, so it is
    /// capped well below the instanced modes.
    pub fn max_count(self) -> u32 {
        match self {
            Self::Off => 0,
            Self::Unbatched => 10_000,
            Self::Builtin | Self::Custom => 100_000,
        }
    }
}

/// The benchmark's request, and the telemetry summary of what is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct InstancingRequest {
    pub mode: InstancingMode,
    pub count: u32,
    pub animate: bool,
}

impl Default for InstancingRequest {
    fn default() -> Self {
        Self {
            mode: InstancingMode::Custom,
            count: 2_000,
            animate: true,
        }
    }
}

/// Marks every entity spawned for a clone set.
#[derive(Component)]
pub struct CloneEntity;

/// Per-clone state for the CPU-animated modes.
#[derive(Component)]
struct CloneSeed {
    base: Vec3,
    phase: f32,
    orientation: Quat,
    scale: Vec3,
    bob_axis: Vec3,
    animate: bool,
    noise: Option<NoiseEffectorDesc>,
}

struct CloneSetState {
    desc: CloneSetDesc,
    texture_revisions: [u64; 2],
    playback_revision: u64,
    mesh: Handle<Mesh>,
    materials: Vec<Handle<StandardMaterial>>,
    entities: Vec<Entity>,
}

#[derive(Resource, Default)]
struct CloneSets {
    sets: HashMap<String, CloneSetState>,
    generation: u64,
}

pub(crate) struct InstancingPlugin;

impl Plugin for InstancingPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CloneSets>()
            .add_systems(Update, (sync_clone_sets, animate_cpu_clones).chain());
    }
}

pub(crate) fn mode_of(desc: &CloneSetDesc) -> InstancingMode {
    match desc.mode.as_str() {
        "builtin" => InstancingMode::Builtin,
        "unbatched" => InstancingMode::Unbatched,
        _ => InstancingMode::Custom,
    }
}

/// Clones actually drawn for `desc`. A grid past the mode's limit drops
/// whole layers (or whole rows), so what is drawn stays complete.
pub(crate) fn drawn_count(desc: &CloneSetDesc) -> u32 {
    let limit = mode_of(desc).max_count();
    if desc.count <= limit || desc.distribution != CloneDistribution::Grid {
        return desc.count.min(limit);
    }
    let [columns, rows, _] = desc.grid.map(|n| n.max(1));
    let unit = if columns * rows <= limit {
        columns * rows
    } else {
        columns
    };
    limit - limit % unit
}

/// Deterministic layout as (position, uniform scale, 0..1 phase). With
/// `auto_size`, copies shrink as the count grows so dense sets stay
/// readable; otherwise each keeps its source's size.
pub(crate) fn layout(
    count: u32,
    distribution: CloneDistribution,
    radius: f32,
    spacing: f32,
    grid: [u32; 3],
    height: f32,
    turns: f32,
    auto_size: bool,
) -> impl Iterator<Item = (Vec3, f32, f32)> {
    let golden = PI * (3.0 - 5.0_f32.sqrt());
    let scale = if auto_size {
        (0.11 * (1_000.0 / count.max(1) as f32).cbrt()).clamp(0.015, 0.11)
    } else {
        1.0
    };
    // Columns along x and layers back along z, centred on the cloner; rows
    // climb from the floor, the lowest half a spacing up, so no copy is
    // buried in it.
    let columns = grid[0].max(1);
    let rows = grid[1].max(1);
    let layers = count.div_ceil(columns * rows).max(1);
    let center = Vec3::new((columns - 1) as f32, -1.0, (layers - 1) as f32) * 0.5;
    (0..count).map(move |i| {
        let t = (i as f32 + 0.5) / count as f32;
        let h = (i.wrapping_mul(2_654_435_761) >> 8) as f32 / 16_777_216.0;
        let position = match distribution {
            CloneDistribution::Fibonacci => {
                let y = 1.0 - 2.0 * t;
                let ring = (1.0 - y * y).max(0.0).sqrt();
                let theta = golden * i as f32;
                let distance = (2.4 + 2.0 * h) * (radius / 3.4);
                Vec3::new(ring * theta.cos(), y * 0.7, ring * theta.sin()) * distance
                    + Vec3::Y * 1.0
            }
            CloneDistribution::Grid => {
                let cell = Vec3::new(
                    (i % columns) as f32,
                    ((i / columns) % rows) as f32,
                    (i / (columns * rows)) as f32,
                );
                (cell - center) * spacing
            }
            CloneDistribution::Radial => {
                let angle = TAU * i as f32 / count as f32;
                Vec3::new(angle.cos() * radius, 1.0, angle.sin() * radius)
            }
            CloneDistribution::Spiral => {
                let angle = TAU * turns * t;
                Vec3::new(
                    angle.cos() * radius,
                    1.0 + (t - 0.5) * height,
                    angle.sin() * radius,
                )
            }
        };
        (position, scale, h)
    })
}

/// The GPU evolves time as a linear function of Bevy's global clock until
/// the next transport command, so there are no per-frame buffer uploads.
pub(crate) fn playback_shader_time(clock: PlaybackClock, global_time: f32) -> [f32; 2] {
    if clock.playing {
        [clock.rate, clock.seconds - global_time * clock.rate]
    } else {
        [0.0, clock.seconds]
    }
}

fn randomize_clone(
    index: u32,
    base_scale: f32,
    settings: Option<RandomEffectorDesc>,
) -> (Vec3, f32) {
    let Some(settings) = settings else {
        return (Vec3::ZERO, base_scale);
    };
    let signed = |value: u32| noise::unit(value) * 2.0 - 1.0;
    let base = index.wrapping_mul(0x9e37_79b9).wrapping_add(settings.seed);
    let offset = Vec3::new(
        signed(base),
        signed(base.wrapping_add(1)),
        signed(base.wrapping_add(2)),
    ) * settings.jitter;
    let scale = base_scale * (1.0 + signed(base.wrapping_add(3)) * settings.scale_variation);
    (offset, scale)
}

fn palette(phase: f32) -> [f32; 4] {
    let c = LinearRgba::from(Color::oklch(0.74, 0.11, 190.0 + phase * 70.0));
    [c.red, c.green, c.blue, phase]
}

fn linear(color: [f32; 3]) -> LinearRgba {
    LinearRgba::from(Color::srgb(color[0], color[1], color[2]))
}

fn default_clone_material() -> StandardMaterial {
    StandardMaterial {
        base_color: Color::srgb(0.62, 0.78, 0.95),
        perceptual_roughness: 0.35,
        metallic: 0.6,
        ..default()
    }
}

fn texture_revisions(material: Option<&MaterialDesc>, registry: &TextureRegistry) -> [u64; 2] {
    let revision = |id: &Option<String>| id.as_deref().map_or(0, |id| registry.revision(id));
    material.map_or([0; 2], |m| {
        [revision(&m.base_texture), revision(&m.emissive_texture)]
    })
}

/// Everything but the source geometry: if only that changed, the mesh is
/// swapped and the instances stay.
fn same_layout(a: &CloneSetDesc, b: &CloneSetDesc) -> bool {
    let strip = |d: &CloneSetDesc| CloneSetDesc {
        shape: ShapeDesc::cube(),
        ..d.clone()
    };
    strip(a) == strip(b)
}

fn sync_clone_sets(
    mut commands: Commands,
    desired: Res<GraphClones>,
    playback: Res<PlaybackClock>,
    time: Res<Time>,
    registry: Res<TextureRegistry>,
    mut state: ResMut<CloneSets>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    cameras: Query<(Entity, Has<NoIndirectDrawing>), With<Camera3d>>,
) {
    let wanted: HashSet<&str> = desired.0.iter().map(|d| d.id.as_str()).collect();
    let CloneSets { sets, generation } = &mut *state;
    sets.retain(|id, set| {
        let keep = wanted.contains(id.as_str());
        if !keep {
            release(set, &mut commands, &mut materials);
            meshes.remove(&set.mesh);
        }
        keep
    });

    for desc in &desired.0 {
        let revisions = texture_revisions(desc.material.as_ref(), &registry);
        let timed = mode_of(desc) == InstancingMode::Custom;
        if let Some(set) = sets.get_mut(&desc.id) {
            let current = set.texture_revisions == revisions
                && (!timed || set.playback_revision == playback.revision);
            if current && set.desc == *desc {
                continue;
            }
            if current && same_layout(&set.desc, desc) {
                // A flowing deformer: new vertices, same instances.
                let _ = meshes.insert(&set.mesh, shape_mesh(&desc.shape).0);
                set.desc.shape = desc.shape.clone();
                continue;
            }
            release(set, &mut commands, &mut materials);
            if set.desc.shape != desc.shape {
                let _ = meshes.insert(&set.mesh, shape_mesh(&desc.shape).0);
            }
        }
        let mesh = match sets.get(&desc.id) {
            Some(set) => set.mesh.clone(),
            None => meshes.add(shape_mesh(&desc.shape).0),
        };
        *generation += 1;
        let (entities, set_materials) = spawn_set(
            &mut commands,
            &mut materials,
            &registry,
            desc,
            mesh.clone(),
            playback_shader_time(*playback, time.elapsed_secs_wrapped()),
            *generation,
        );
        sets.insert(
            desc.id.clone(),
            CloneSetState {
                desc: desc.clone(),
                texture_revisions: revisions,
                playback_revision: playback.revision,
                mesh,
                materials: set_materials,
                entities,
            },
        );
    }

    // The custom draw issues direct draws, so the camera opts out of Bevy's
    // GPU-driven indirect path only while a custom set is drawn.
    let custom = desired
        .0
        .iter()
        .any(|d| mode_of(d) == InstancingMode::Custom && drawn_count(d) > 0);
    for (camera, indirect_off) in &cameras {
        if custom && !indirect_off {
            commands.entity(camera).insert(NoIndirectDrawing);
        } else if !custom && indirect_off {
            commands.entity(camera).remove::<NoIndirectDrawing>();
        }
    }
}

fn release(
    set: &mut CloneSetState,
    commands: &mut Commands,
    materials: &mut Assets<StandardMaterial>,
) {
    for entity in set.entities.drain(..) {
        commands.entity(entity).despawn();
    }
    for material in set.materials.drain(..) {
        materials.remove(&material);
    }
}

fn spawn_set(
    commands: &mut Commands,
    materials: &mut Assets<StandardMaterial>,
    registry: &TextureRegistry,
    desc: &CloneSetDesc,
    mesh: Handle<Mesh>,
    shader_time: [f32; 2],
    generation: u64,
) -> (Vec<Entity>, Vec<Handle<StandardMaterial>>) {
    let mode = mode_of(desc);
    let count = drawn_count(desc);
    let group = desc.transform;
    let source = desc.source_transform;
    let group_rotation = spatial_rotation(group);
    let orientation = group_rotation * spatial_rotation(source);
    let group_scale = Vec3::from_array(group.scale);
    let shape_scale = group_scale * Vec3::from_array(source.scale);
    let group_position = Vec3::from_array(group.position);
    let source_offset = Vec3::from_array(source.position);
    let bob_axis = group_rotation * Vec3::Y * 0.25;
    let linked = desc.material.as_ref();

    // The source's transform is geometry-local; the cloner's transform
    // places the whole distribution.
    let prepared: Vec<(Vec3, f32, f32)> = layout(
        count,
        desc.distribution,
        desc.radius,
        desc.spacing,
        desc.grid,
        desc.height,
        desc.turns,
        desc.auto_size,
    )
    .enumerate()
    .map(|(index, (point, size, phase))| {
        let (offset, size) = randomize_clone(index as u32, size, desc.random);
        let center = group_position
            + group_rotation * ((point + offset) * group_scale)
            + group_rotation * (source_offset * group_scale * size);
        (center, size, phase)
    })
    .collect();

    let material_for = |phase: f32, materials: &mut Assets<StandardMaterial>| {
        materials.add(match linked {
            Some(source) => standard_material(source, registry),
            None if mode == InstancingMode::Unbatched => {
                let [r, g, b, _] = palette(phase);
                StandardMaterial {
                    base_color: Color::linear_rgb(r, g, b),
                    ..default_clone_material()
                }
            }
            None => default_clone_material(),
        })
    };

    match mode {
        InstancingMode::Off => (Vec::new(), Vec::new()),
        InstancingMode::Builtin | InstancingMode::Unbatched => {
            let shared = (mode == InstancingMode::Builtin).then(|| material_for(0.0, materials));
            let mut owned: Vec<Handle<StandardMaterial>> = shared.iter().cloned().collect();
            let mut entities = Vec::with_capacity(prepared.len());
            for (position, size, phase) in prepared {
                let material = match &shared {
                    Some(material) => material.clone(),
                    None => {
                        let material = material_for(phase, materials);
                        owned.push(material.clone());
                        material
                    }
                };
                entities.push(
                    commands
                        .spawn((
                            CloneEntity,
                            CloneSeed {
                                base: position,
                                phase,
                                orientation,
                                scale: shape_scale * size,
                                bob_axis,
                                animate: desc.animate,
                                noise: desc.noise,
                            },
                            Mesh3d(mesh.clone()),
                            MeshMaterial3d(material),
                            Transform::from_translation(position)
                                .with_rotation(orientation)
                                .with_scale(shape_scale * size),
                        ))
                        .id(),
                );
            }
            (entities, owned)
        }
        InstancingMode::Custom => {
            let surface = [
                linked.map_or(0.6, |m| m.metallic),
                linked.map_or(0.35, |m| m.roughness),
                0.0,
                0.0,
            ];
            let emissive = linked.map_or([0.0; 4], |m| {
                let c = linear(m.emissive_color);
                let s = m.emissive_strength;
                [c.red * s, c.green * s, c.blue * s, 0.0]
            });
            let effector = desc.noise.map_or([0.0; 4], |n| {
                [n.amplitude, n.scale, n.speed, n.scale_amount]
            });
            let data: Vec<InstanceData> = prepared
                .into_iter()
                .map(|(position, scale, phase)| InstanceData {
                    position,
                    scale,
                    color: match linked {
                        Some(m) => {
                            let c = linear(m.base_color);
                            [c.red, c.green, c.blue, phase]
                        }
                        None => palette(phase),
                    },
                    orientation: orientation.to_array(),
                    shape_scale: [
                        shape_scale.x,
                        shape_scale.y,
                        shape_scale.z,
                        if desc.animate { 1.0 } else { 0.0 },
                    ],
                    surface,
                    emissive,
                    playback: [shader_time[0], shader_time[1], 0.0, 0.0],
                    effector,
                })
                .collect();
            let entity = commands
                .spawn((
                    CloneEntity,
                    Mesh3d(mesh),
                    InstanceSet {
                        data: Arc::new(data),
                        generation,
                    },
                    Transform::IDENTITY,
                    Visibility::default(),
                ))
                .id();
            (vec![entity], Vec::new())
        }
    }
}

/// Noise effector displacement and scale, shared by the CPU modes.
fn noise_offset(base: Vec3, noise: NoiseEffectorDesc, seconds: f32) -> (Vec3, f32) {
    let field = noise_vector(base * noise.scale + Vec3::splat(seconds * noise.speed), 0);
    (
        field * noise.amplitude,
        (1.0 + field.x * noise.scale_amount).max(0.0),
    )
}

/// CPU animation for the ECS modes: the same spin + bob and noise the
/// custom shader computes on the GPU, so both paths do equivalent work.
fn animate_cpu_clones(
    playback: Res<PlaybackClock>,
    mut clones: Query<(&CloneSeed, &mut Transform)>,
) {
    let t = playback.seconds;
    clones.par_iter_mut().for_each(|(seed, mut transform)| {
        if !seed.animate && seed.noise.is_none() {
            return;
        }
        let (offset, grow) = seed
            .noise
            .map_or((Vec3::ZERO, 1.0), |n| noise_offset(seed.base, n, t));
        let phase = seed.phase * TAU;
        let (spin, bob) = if seed.animate {
            (
                Quat::from_rotation_y(t * 0.8 + phase),
                seed.bob_axis * (t * 1.3 + phase).sin(),
            )
        } else {
            (Quat::IDENTITY, Vec3::ZERO)
        };
        transform.rotation = seed.orientation * spin;
        transform.translation = seed.base + offset + bob;
        transform.scale = seed.scale * grow;
    });
}

/// Total clones drawn, and a summary in the shape the benchmark reads.
pub(crate) fn summary(sets: &[CloneSetDesc]) -> (u32, Option<InstancingRequest>) {
    let total = sets.iter().map(drawn_count).sum();
    let first = sets.first().map(|set| InstancingRequest {
        mode: mode_of(set),
        count: total,
        animate: set.animate,
    });
    (total, first)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gpu_transport_pauses_seeks_and_changes_rate_without_frame_uploads() {
        let paused = PlaybackClock {
            seconds: 3.25,
            playing: false,
            ..Default::default()
        };
        assert_eq!(playback_shader_time(paused, 100.0), [0.0, 3.25]);
        let resumed = PlaybackClock {
            seconds: 3.25,
            playing: true,
            rate: 2.0,
            ..Default::default()
        };
        let [a, b] = playback_shader_time(resumed, 100.0);
        assert!((a * 100.0 + b - 3.25).abs() < 1e-4);
        assert!((a * 101.0 + b - 5.25).abs() < 1e-4);
    }

    #[test]
    fn seeded_random_effector_is_deterministic_and_unpluggable() {
        let settings = RandomEffectorDesc {
            seed: 42,
            jitter: 1.4,
            scale_variation: 0.5,
        };
        let a = randomize_clone(42, 0.2, Some(settings));
        assert_eq!(a, randomize_clone(42, 0.2, Some(settings)));
        let other = RandomEffectorDesc {
            seed: 43,
            ..settings
        };
        assert_ne!(a.0, randomize_clone(42, 0.2, Some(other)).0);
        assert_eq!(randomize_clone(42, 0.2, None), (Vec3::ZERO, 0.2));
        assert!(a.1.is_finite() && a.1 > 0.0);
    }

    #[test]
    fn each_distribution_is_finite_deterministic_and_distinct() {
        let points = |d| layout(27, d, 3.4, 1.25, [3, 3, 3], 4.0, 3.0, true).collect::<Vec<_>>();
        let grid = points(CloneDistribution::Grid);
        let radial = points(CloneDistribution::Radial);
        let sphere = points(CloneDistribution::Fibonacci);
        let spiral = points(CloneDistribution::Spiral);
        assert_eq!(grid.len(), 27);
        assert_eq!(grid, points(CloneDistribution::Grid));
        assert_ne!(grid[0].0, radial[0].0);
        assert_ne!(radial[0].0, sphere[0].0);
        assert_ne!(spiral[0].0, radial[0].0);
        assert!(
            [&grid, &radial, &sphere, &spiral]
                .iter()
                .flat_map(|set| set.iter())
                .all(|(p, s, h)| p.is_finite() && s.is_finite() && h.is_finite())
        );
        assert_eq!(
            layout(
                0,
                CloneDistribution::Grid,
                3.4,
                1.25,
                [3, 3, 3],
                4.0,
                3.0,
                true
            )
            .count(),
            0
        );
    }

    #[test]
    fn a_grid_is_complete_and_centred_on_every_axis() {
        // 4 columns x 3 rows x 2 layers, spacing 0.5.
        let points: Vec<Vec3> = layout(
            24,
            CloneDistribution::Grid,
            3.4,
            0.5,
            [4, 3, 2],
            4.0,
            3.0,
            false,
        )
        .map(|(p, _, _)| p)
        .collect();
        let axis = |f: fn(&Vec3) -> f32| {
            let mut values: Vec<f32> = points.iter().map(f).collect();
            values.sort_by(f32::total_cmp);
            values.dedup_by(|a, b| (*a - *b).abs() < 1e-5);
            values
        };
        assert_eq!(axis(|p| p.x), vec![-0.75, -0.25, 0.25, 0.75]);
        assert_eq!(axis(|p| p.y), vec![0.25, 0.75, 1.25]);
        assert_eq!(axis(|p| p.z), vec![-0.25, 0.25]);
        // Every cell is filled exactly once.
        for (i, a) in points.iter().enumerate() {
            assert!(points[i + 1..].iter().all(|b| a.distance(*b) > 1e-4));
        }
        // The default grid is one flat 10 x 10 wall facing the camera (no depth),
        // standing on the floor.
        let wall: Vec<Vec3> = layout(
            100,
            CloneDistribution::Grid,
            3.4,
            0.7,
            [10, 10, 1],
            4.0,
            3.0,
            false,
        )
        .map(|(p, _, _)| p)
        .collect();
        assert!(wall.iter().all(|p| p.z.abs() < 1e-5));
        let (low, high) = wall
            .iter()
            .fold((f32::MAX, f32::MIN), |(l, h), p| (l.min(p.y), h.max(p.y)));
        assert!((low - 0.35).abs() < 1e-4 && (high - 6.65).abs() < 1e-4);
    }

    #[test]
    fn a_grid_past_the_mode_limit_drops_whole_layers() {
        let desc = |grid: [u32; 3], mode: &str| CloneSetDesc {
            distribution: CloneDistribution::Grid,
            count: grid.iter().product(),
            grid,
            mode: mode.into(),
            id: "grid".into(),
            animate: false,
            auto_size: false,
            radius: 3.4,
            spacing: 0.7,
            height: 4.0,
            turns: 4.0,
            transform: graph_core::Spatial::default(),
            source_transform: graph_core::Spatial::default(),
            shape: ShapeDesc::cube(),
            material: None,
            random: None,
            noise: None,
        };
        // Unbatched draws at most 10,000: 30 x 30 x 20 keeps 11 whole layers.
        assert_eq!(drawn_count(&desc([30, 30, 20], "unbatched")), 9_900);
        // A single layer larger than the limit keeps whole rows.
        assert_eq!(drawn_count(&desc([100, 100, 2], "unbatched")), 10_000);
        assert_eq!(drawn_count(&desc([10, 10, 1], "custom")), 100);
    }

    #[test]
    fn a_spiral_climbs_its_height_on_its_radius() {
        let points: Vec<_> = layout(
            400,
            CloneDistribution::Spiral,
            2.0,
            0.7,
            [10, 10, 1],
            6.0,
            5.0,
            false,
        )
        .collect();
        // Without auto size every copy keeps its source's size.
        assert!(points.iter().all(|(_, size, _)| *size == 1.0));
        let lowest = points.iter().map(|p| p.0.y).fold(f32::MAX, f32::min);
        let highest = points.iter().map(|p| p.0.y).fold(f32::MIN, f32::max);
        assert!((highest - lowest - 6.0).abs() < 0.05);
        assert!(points.windows(2).all(|w| w[1].0.y > w[0].0.y));
        assert!(
            points
                .iter()
                .all(|(p, _, _)| (Vec2::new(p.x, p.z).length() - 2.0).abs() < 1e-4)
        );
    }

    #[test]
    fn the_noise_effector_moves_and_scales_clones_smoothly() {
        let noise = NoiseEffectorDesc {
            amplitude: 0.5,
            scale: 0.8,
            speed: 1.0,
            scale_amount: 0.5,
        };
        let base = Vec3::new(1.0, 2.0, 3.0);
        let (offset, grow) = noise_offset(base, noise, 0.0);
        assert!(offset.length() > 0.0 && offset.abs().max_element() <= 0.5);
        assert!((0.5..=1.5).contains(&grow));
        // Flowing: a small time step moves it a little, not a jump.
        let (later, _) = noise_offset(base, noise, 0.01);
        assert!((later - offset).length() < 0.05);
        let still = NoiseEffectorDesc {
            amplitude: 0.0,
            scale_amount: 0.0,
            ..noise
        };
        assert_eq!(noise_offset(base, still, 2.0), (Vec3::ZERO, 1.0));
    }
}
