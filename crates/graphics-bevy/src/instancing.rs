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

use bevy::mesh::{Indices, VertexAttributeValues};
use bevy::{prelude::*, render::view::NoIndirectDrawing};
use graph_core::{
    CloneDistribution, CloneSetDesc, CloneSurface, MaterialDesc, NoiseEffectorDesc,
    RandomEffectorDesc, ShapeDesc, Spatial,
};
use graphics_gpu::{InstanceData, InstanceSet};
use serde::Serialize;

use crate::{
    commands::{GraphClones, PlaybackClock},
    mesh::shape_mesh,
    noise::{self, noise_vector},
    scene::{GraphObject, spatial_rotation, standard_material},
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
    /// A surface layout over a model whose meshes had not loaded yet.
    waiting_for_model: bool,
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

/// Copies of `desc`'s own layout drawn under `limit` copies in all. A grid
/// past it drops whole layers (or whole rows), so what is drawn stays
/// complete.
fn own_count(desc: &CloneSetDesc, limit: u32) -> u32 {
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

/// Copies `desc` draws under `limit` in all: its own copies each standing
/// for the whole nested set, fewer outer copies when the product would pass
/// the limit. `placements` lays out exactly this many.
fn set_count(desc: &CloneSetDesc, limit: u32) -> u32 {
    let inner = desc.nested.as_deref().map_or(1, |inner| {
        set_count(inner, limit.min(InstancingMode::Custom.max_count()))
    });
    own_count(desc, limit / inner.max(1)) * inner
}

/// Clones actually drawn for `desc`: never more than its mode allows.
pub(crate) fn drawn_count(desc: &CloneSetDesc) -> u32 {
    set_count(desc, mode_of(desc).max_count())
}

/// One copy, in the cloner's own space: where it sits, how it is turned,
/// its uniform size and its 0..1 animation phase.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Placement {
    pub(crate) position: Vec3,
    pub(crate) rotation: Quat,
    pub(crate) scale: f32,
    pub(crate) phase: f32,
}

/// A surface to scatter over, as world-space triangles.
pub(crate) type Triangles = [[Vec3; 3]];

/// Deterministic random 0..1 for copy `i` of a set seeded with `seed`.
fn random(i: u32, seed: u32, channel: u32) -> f32 {
    noise::unit(
        i.wrapping_mul(0x9e37_79b9)
            ^ seed.wrapping_mul(0x85eb_ca6b)
            ^ channel.wrapping_mul(0xc2b2_ae35),
    )
}

/// Points along a Catmull-Rom curve through `points`, evenly spaced by
/// length, from the first point to the last.
fn along_path(points: &[[f32; 3]], count: u32) -> Vec<Vec3> {
    let points: Vec<Vec3> = points.iter().map(|p| Vec3::from_array(*p)).collect();
    match points.len() {
        0 => return vec![Vec3::Y; count as usize],
        1 => return vec![points[0]; count as usize],
        _ => {}
    }
    const STEPS: usize = 32;
    let at = |i: isize| points[i.clamp(0, points.len() as isize - 1) as usize];
    let mut dense = Vec::with_capacity((points.len() - 1) * STEPS + 1);
    for segment in 0..points.len() - 1 {
        let i = segment as isize;
        let (p0, p1, p2, p3) = (at(i - 1), at(i), at(i + 1), at(i + 2));
        for step in 0..STEPS {
            let t = step as f32 / STEPS as f32;
            let (t2, t3) = (t * t, t * t * t);
            dense.push(
                0.5 * (2.0 * p1
                    + (p2 - p0) * t
                    + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * t2
                    + (3.0 * p1 - p0 - 3.0 * p2 + p3) * t3),
            );
        }
    }
    dense.push(*points.last().unwrap());
    let mut lengths = vec![0.0_f32];
    for pair in dense.windows(2) {
        lengths.push(lengths.last().unwrap() + pair[0].distance(pair[1]));
    }
    let total = *lengths.last().unwrap();
    (0..count)
        .map(|i| {
            let target = if count > 1 {
                total * i as f32 / (count - 1) as f32
            } else {
                0.0
            };
            let k = lengths
                .partition_point(|l| *l < target)
                .clamp(1, dense.len() - 1);
            let span = (lengths[k] - lengths[k - 1]).max(f32::EPSILON);
            dense[k - 1].lerp(dense[k], ((target - lengths[k - 1]) / span).clamp(0.0, 1.0))
        })
        .collect()
}

/// Area-weighted random points on `triangles`, or on a sphere of `radius`
/// around (0, 1, 0) when there is no surface.
fn on_surface(triangles: &Triangles, count: u32, seed: u32, radius: f32) -> Vec<Vec3> {
    let mut cumulative = Vec::with_capacity(triangles.len());
    let mut total = 0.0;
    for [a, b, c] in triangles {
        total += (*b - *a).cross(*c - *a).length() * 0.5;
        cumulative.push(total);
    }
    (0..count)
        .map(|i| {
            if total <= 0.0 {
                let y = 1.0 - 2.0 * random(i, seed, 0);
                let ring = (1.0 - y * y).max(0.0).sqrt();
                let theta = TAU * random(i, seed, 1);
                return Vec3::new(ring * theta.cos(), y, ring * theta.sin()) * radius + Vec3::Y;
            }
            let pick = random(i, seed, 0) * total;
            let [a, b, c] = triangles[cumulative
                .partition_point(|area| *area < pick)
                .min(triangles.len() - 1)];
            let (mut u, mut v) = (random(i, seed, 1), random(i, seed, 2));
            if u + v > 1.0 {
                (u, v) = (1.0 - u, 1.0 - v);
            }
            a + (b - a) * u + (c - a) * v
        })
        .collect()
}

/// Deterministic layout of `count` copies. With `auto_size`, copies shrink
/// as the count grows so dense sets stay readable; otherwise each keeps its
/// source's size. Step rotation and scale grow with each copy's index.
pub(crate) fn layout(desc: &CloneSetDesc, count: u32, surface: &Triangles) -> Vec<Placement> {
    let golden = PI * (3.0 - 5.0_f32.sqrt());
    let scale = if desc.auto_size {
        (0.11 * (1_000.0 / count.max(1) as f32).cbrt()).clamp(0.015, 0.11)
    } else {
        1.0
    };
    // Columns along x and layers back along z, centred on the cloner; rows
    // climb from the floor, the lowest half a spacing up, so no copy is
    // buried in it.
    let columns = desc.grid[0].max(1);
    let rows = desc.grid[1].max(1);
    let layers = count.div_ceil(columns * rows).max(1);
    let center = Vec3::new((columns - 1) as f32, -1.0, (layers - 1) as f32) * 0.5;
    let precomputed = match desc.distribution {
        CloneDistribution::Path => along_path(&desc.points, count),
        CloneDistribution::Surface => on_surface(surface, count, desc.seed, desc.radius),
        _ => Vec::new(),
    };
    let (radius, spacing, height, turns) = (desc.radius, desc.spacing, desc.height, desc.turns);
    (0..count)
        .map(|i| {
            let t = (i as f32 + 0.5) / count as f32;
            let h = (i.wrapping_mul(2_654_435_761) >> 8) as f32 / 16_777_216.0;
            let position = match desc.distribution {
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
                // End to end along x, lifted to the height the ring uses.
                CloneDistribution::Line => {
                    let f = if count > 1 {
                        i as f32 / (count - 1) as f32
                    } else {
                        0.5
                    };
                    Vec3::new((f - 0.5) * desc.length, 1.0, 0.0)
                }
                CloneDistribution::Path | CloneDistribution::Surface => precomputed[i as usize],
                // Anywhere in a box standing on the floor.
                CloneDistribution::Scatter => Vec3::new(
                    (random(i, desc.seed, 0) - 0.5) * desc.width,
                    random(i, desc.seed, 1) * height,
                    (random(i, desc.seed, 2) - 0.5) * desc.depth,
                ),
            };
            Placement {
                position,
                rotation: Quat::from_rotation_y((desc.step_rotation * i as f32).to_radians()),
                scale: scale * (1.0 + desc.step_scale * i as f32).clamp(0.05, 10.0),
                phase: h,
            }
        })
        .collect()
}

/// Every copy of `desc`, a nested set placed whole at each of its own
/// copies, in the cloner's own space. `surfaces` gives a surface layout's
/// triangles by cloner id.
pub(crate) fn placements(
    desc: &CloneSetDesc,
    limit: u32,
    surfaces: &dyn Fn(&CloneSetDesc) -> Vec<[Vec3; 3]>,
) -> Vec<Placement> {
    let inner = desc.nested.as_deref().map(|inner| {
        let group = inner.transform;
        let (offset, turn, size) = (
            Vec3::from_array(group.position),
            spatial_rotation(group),
            Vec3::from_array(group.scale),
        );
        placements(
            inner,
            limit.min(InstancingMode::Custom.max_count()),
            surfaces,
        )
        .into_iter()
        .map(|p| Placement {
            position: offset + turn * (p.position * size),
            rotation: turn * p.rotation,
            scale: p.scale * size.max_element(),
            phase: p.phase,
        })
        .collect::<Vec<_>>()
    });
    let each = inner.as_ref().map_or(1, |set| set.len().max(1)) as u32;
    let own = layout(desc, own_count(desc, limit / each), &surfaces(desc));
    match inner {
        None => own,
        Some(inner) => own
            .iter()
            .flat_map(|outer| {
                inner.iter().map(move |p| Placement {
                    position: outer.position + outer.rotation * (p.position * outer.scale),
                    rotation: outer.rotation * p.rotation,
                    scale: outer.scale * p.scale,
                    phase: p.phase,
                })
            })
            .collect(),
    }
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
    objects: Query<(Entity, &GraphObject)>,
    children: Query<&Children>,
    model_meshes: Query<(&Mesh3d, &GlobalTransform)>,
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
            // A model surface whose meshes have loaded since: lay out again.
            let model_loaded = set.waiting_for_model
                && !waits_for_model(desc, &|d: &CloneSetDesc| {
                    surface_triangles(d, &meshes, &objects, &children, &model_meshes)
                });
            if current && set.desc == *desc && !model_loaded {
                continue;
            }
            if current && !model_loaded && same_layout(&set.desc, desc) {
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
        let surfaces =
            |d: &CloneSetDesc| surface_triangles(d, &meshes, &objects, &children, &model_meshes);
        let waiting_for_model = waits_for_model(desc, &surfaces);
        let (entities, set_materials) = spawn_set(
            &mut commands,
            &mut materials,
            &registry,
            desc,
            mesh.clone(),
            playback_shader_time(*playback, time.elapsed_secs_wrapped()),
            *generation,
            &surfaces,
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
                waiting_for_model,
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

/// Whether `desc`, or a set nested in it, scatters over a model that has no
/// loaded meshes yet.
fn waits_for_model(
    desc: &CloneSetDesc,
    surfaces: &dyn Fn(&CloneSetDesc) -> Vec<[Vec3; 3]>,
) -> bool {
    let own = desc.distribution == CloneDistribution::Surface
        && matches!(desc.surface, Some(CloneSurface::Model(_)))
        && surfaces(desc).is_empty();
    own || desc
        .nested
        .as_deref()
        .is_some_and(|inner| waits_for_model(inner, surfaces))
}

/// The world-space triangles a surface layout scatters over: a shape's
/// mesh where its node places it, or every loaded mesh of a model.
fn surface_triangles(
    desc: &CloneSetDesc,
    meshes: &Assets<Mesh>,
    objects: &Query<(Entity, &GraphObject)>,
    children: &Query<&Children>,
    model_meshes: &Query<(&Mesh3d, &GlobalTransform)>,
) -> Vec<[Vec3; 3]> {
    if desc.distribution != CloneDistribution::Surface {
        return Vec::new();
    }
    match &desc.surface {
        None => Vec::new(),
        Some(CloneSurface::Shape { shape, transform }) => {
            mesh_triangles(&shape_mesh(shape).0, spatial_affine(*transform))
        }
        Some(CloneSurface::Model(id)) => {
            let Some(root) = objects.iter().find(|(_, o)| o.id == *id).map(|(e, _)| e) else {
                return Vec::new();
            };
            let mut found = Vec::new();
            let mut stack = vec![root];
            while let Some(entity) = stack.pop() {
                if let Ok((mesh, transform)) = model_meshes.get(entity)
                    && let Some(mesh) = meshes.get(&mesh.0)
                {
                    found.extend(mesh_triangles(mesh, transform.affine()));
                }
                if let Ok(kids) = children.get(entity) {
                    stack.extend(kids.iter());
                }
            }
            found
        }
    }
}

fn spatial_affine(spatial: Spatial) -> bevy::math::Affine3A {
    bevy::math::Affine3A::from_scale_rotation_translation(
        Vec3::from_array(spatial.scale),
        spatial_rotation(spatial),
        Vec3::from_array(spatial.position),
    )
}

/// A triangle-list mesh's triangles, moved by `transform`.
pub(crate) fn mesh_triangles(mesh: &Mesh, transform: bevy::math::Affine3A) -> Vec<[Vec3; 3]> {
    let Some(VertexAttributeValues::Float32x3(positions)) =
        mesh.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        return Vec::new();
    };
    let at = |i: usize| transform.transform_point3(Vec3::from_array(positions[i]));
    let indices: Vec<usize> = match mesh.indices() {
        Some(Indices::U16(list)) => list.iter().map(|&i| i as usize).collect(),
        Some(Indices::U32(list)) => list.iter().map(|&i| i as usize).collect(),
        None => (0..positions.len()).collect(),
    };
    indices
        .as_chunks::<3>()
        .0
        .iter()
        .filter(|t| t.iter().all(|&i| i < positions.len()))
        .map(|&[a, b, c]| [at(a), at(b), at(c)])
        .collect()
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
    surfaces: &dyn Fn(&CloneSetDesc) -> Vec<[Vec3; 3]>,
) -> (Vec<Entity>, Vec<Handle<StandardMaterial>>) {
    let mode = mode_of(desc);
    let group = desc.transform;
    let source = desc.source_transform;
    let group_rotation = spatial_rotation(group);
    let source_rotation = spatial_rotation(source);
    let group_scale = Vec3::from_array(group.scale);
    let shape_scale = group_scale * Vec3::from_array(source.scale);
    let group_position = Vec3::from_array(group.position);
    let source_offset = Vec3::from_array(source.position);
    let bob_axis = group_rotation * Vec3::Y * 0.25;
    let linked = desc.material.as_ref();

    // The source's transform is geometry-local; the cloner's transform
    // places the whole distribution.
    let prepared: Vec<(Vec3, f32, f32, Quat)> = placements(desc, mode.max_count(), surfaces)
        .into_iter()
        .enumerate()
        .map(|(index, placed)| {
            let (offset, size) = randomize_clone(index as u32, placed.scale, desc.random);
            let turn = group_rotation * placed.rotation;
            let center = group_position
                + group_rotation * ((placed.position + offset) * group_scale)
                + turn * (source_offset * group_scale * size);
            (center, size, placed.phase, turn * source_rotation)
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
            for (position, size, phase, orientation) in prepared {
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
                .map(|(position, scale, phase, orientation)| InstanceData {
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

    /// A set of `count` copies in layout `d`, with `tweak` applied.
    fn set(
        d: CloneDistribution,
        count: u32,
        tweak: impl FnOnce(&mut CloneSetDesc),
    ) -> CloneSetDesc {
        let mut desc = CloneSetDesc {
            id: "set".into(),
            distribution: d,
            count,
            ..CloneSetDesc::default()
        };
        tweak(&mut desc);
        desc
    }
    fn positions(desc: &CloneSetDesc) -> Vec<Vec3> {
        layout(desc, desc.count, &[])
            .iter()
            .map(|p| p.position)
            .collect()
    }

    #[test]
    fn each_distribution_is_finite_deterministic_and_distinct() {
        let points = |d| {
            layout(
                &set(d, 27, |s| {
                    s.grid = [3, 3, 3];
                    s.spacing = 1.25;
                    s.auto_size = true;
                }),
                27,
                &[],
            )
        };
        let all = [
            CloneDistribution::Grid,
            CloneDistribution::Radial,
            CloneDistribution::Fibonacci,
            CloneDistribution::Spiral,
            CloneDistribution::Line,
            CloneDistribution::Path,
            CloneDistribution::Surface,
            CloneDistribution::Scatter,
        ]
        .map(points);
        for (i, a) in all.iter().enumerate() {
            assert_eq!(a.len(), 27);
            assert!(
                a.iter()
                    .all(|p| p.position.is_finite() && p.scale.is_finite() && p.phase.is_finite())
            );
            for b in &all[i + 1..] {
                assert_ne!(a, b);
            }
        }
        assert_eq!(all[0], points(CloneDistribution::Grid));
        assert!(layout(&set(CloneDistribution::Grid, 0, |_| {}), 0, &[]).is_empty());
    }

    #[test]
    fn a_grid_is_complete_and_centred_on_every_axis() {
        // 4 columns x 3 rows x 2 layers, spacing 0.5.
        let points = positions(&set(CloneDistribution::Grid, 24, |s| {
            s.grid = [4, 3, 2];
            s.spacing = 0.5;
        }));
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
        let wall = positions(&set(CloneDistribution::Grid, 100, |_| {}));
        assert!(wall.iter().all(|p| p.z.abs() < 1e-5));
        let (low, high) = wall
            .iter()
            .fold((f32::MAX, f32::MIN), |(l, h), p| (l.min(p.y), h.max(p.y)));
        assert!((low - 0.35).abs() < 1e-4 && (high - 6.65).abs() < 1e-4);
    }

    #[test]
    fn a_grid_past_the_mode_limit_drops_whole_layers() {
        let desc = |grid: [u32; 3], mode: &str| {
            set(CloneDistribution::Grid, grid.iter().product(), |s| {
                s.grid = grid;
                s.mode = mode.into();
            })
        };
        // Unbatched draws at most 10,000: 30 x 30 x 20 keeps 11 whole layers.
        assert_eq!(drawn_count(&desc([30, 30, 20], "unbatched")), 9_900);
        // A single layer larger than the limit keeps whole rows.
        assert_eq!(drawn_count(&desc([100, 100, 2], "unbatched")), 10_000);
        assert_eq!(drawn_count(&desc([10, 10, 1], "custom")), 100);
    }

    #[test]
    fn a_spiral_climbs_its_height_on_its_radius() {
        let placed = layout(
            &set(CloneDistribution::Spiral, 400, |s| {
                s.radius = 2.0;
                s.height = 6.0;
                s.turns = 5.0;
            }),
            400,
            &[],
        );
        // Without auto size every copy keeps its source's size.
        assert!(placed.iter().all(|p| p.scale == 1.0));
        let points: Vec<Vec3> = placed.iter().map(|p| p.position).collect();
        let lowest = points.iter().map(|p| p.y).fold(f32::MAX, f32::min);
        let highest = points.iter().map(|p| p.y).fold(f32::MIN, f32::max);
        assert!((highest - lowest - 6.0).abs() < 0.05);
        assert!(points.windows(2).all(|w| w[1].y > w[0].y));
        assert!(
            points
                .iter()
                .all(|p| (Vec2::new(p.x, p.z).length() - 2.0).abs() < 1e-4)
        );
    }

    #[test]
    fn a_line_runs_its_length_evenly() {
        let points = positions(&set(CloneDistribution::Line, 5, |s| s.length = 8.0));
        let xs: Vec<f32> = points.iter().map(|p| p.x).collect();
        assert_eq!(xs, vec![-4.0, -2.0, 0.0, 2.0, 4.0]);
        assert!(points.iter().all(|p| p.y == 1.0 && p.z == 0.0));
    }

    #[test]
    fn a_path_passes_through_its_points_at_even_steps() {
        let desc = set(CloneDistribution::Path, 41, |s| {
            s.points = vec![[0.0, 1.0, 0.0], [4.0, 3.0, 0.0], [8.0, 1.0, 0.0]];
        });
        let points = positions(&desc);
        assert!(points[0].distance(Vec3::new(0.0, 1.0, 0.0)) < 1e-4);
        assert!(points[40].distance(Vec3::new(8.0, 1.0, 0.0)) < 1e-4);
        // Symmetric points, so the middle copy sits on the middle point.
        assert!(points[20].distance(Vec3::new(4.0, 3.0, 0.0)) < 0.05);
        let gaps: Vec<f32> = points.windows(2).map(|w| w[0].distance(w[1])).collect();
        let (short, long) = gaps
            .iter()
            .fold((f32::MAX, 0.0_f32), |(s, l), g| (s.min(*g), l.max(*g)));
        assert!(long / short < 1.1, "{short} .. {long}");
        // Fewer than two points still draws every copy somewhere.
        assert_eq!(
            positions(&set(CloneDistribution::Path, 3, |s| s.points.clear())).len(),
            3
        );
    }

    #[test]
    fn scatter_fills_a_box_on_the_floor_and_follows_its_seed() {
        let desc = set(CloneDistribution::Scatter, 2000, |s| {
            s.width = 6.0;
            s.height = 2.0;
            s.depth = 4.0;
        });
        let points = positions(&desc);
        assert!(
            points
                .iter()
                .all(|p| p.x.abs() <= 3.0 && (0.0..=2.0).contains(&p.y) && p.z.abs() <= 2.0)
        );
        // Spread through the whole box, not bunched in one corner.
        assert!(points.iter().any(|p| p.x < -2.5) && points.iter().any(|p| p.x > 2.5));
        assert!(points.iter().any(|p| p.y < 0.2) && points.iter().any(|p| p.y > 1.8));
        assert_eq!(points, positions(&desc));
        let reseeded = set(CloneDistribution::Scatter, 2000, |s| {
            s.seed = 2;
            s.width = 6.0;
            s.height = 2.0;
            s.depth = 4.0;
        });
        assert_ne!(points, positions(&reseeded));
    }

    #[test]
    fn surface_copies_lie_on_the_surface_weighted_by_area() {
        // A 4 x 4 floor tile at y = 2 made of two triangles, and a tiny one.
        let surface = [
            [
                Vec3::new(-2.0, 2.0, -2.0),
                Vec3::new(2.0, 2.0, -2.0),
                Vec3::new(2.0, 2.0, 2.0),
            ],
            [
                Vec3::new(-2.0, 2.0, -2.0),
                Vec3::new(2.0, 2.0, 2.0),
                Vec3::new(-2.0, 2.0, 2.0),
            ],
            [
                Vec3::new(9.0, 0.0, 0.0),
                Vec3::new(9.01, 0.0, 0.0),
                Vec3::new(9.0, 0.01, 0.0),
            ],
        ];
        let desc = set(CloneDistribution::Surface, 1000, |_| {});
        let points: Vec<Vec3> = layout(&desc, 1000, &surface)
            .iter()
            .map(|p| p.position)
            .collect();
        let on_tile = points
            .iter()
            .filter(|p| (p.y - 2.0).abs() < 1e-5 && p.x.abs() <= 2.0 && p.z.abs() <= 2.0)
            .count();
        assert!(on_tile >= 999, "{on_tile}");
        assert!(
            points.iter().any(|p| p.x < -1.5 && p.z < -1.5)
                && points.iter().any(|p| p.x > 1.5 && p.z > 1.5)
        );
        // With nothing to cover, copies spread over a sphere of the radius.
        let bare: Vec<Vec3> = layout(&desc, 200, &[]).iter().map(|p| p.position).collect();
        assert!(
            bare.iter()
                .all(|p| (p.distance(Vec3::Y) - 3.4).abs() < 1e-3)
        );
    }

    #[test]
    fn a_cube_mesh_gives_its_twelve_triangles_where_it_is_placed() {
        let (mesh, _) = shape_mesh(&ShapeDesc::cube());
        let moved = bevy::math::Affine3A::from_translation(Vec3::new(0.0, 5.0, 0.0));
        let triangles = mesh_triangles(&mesh, moved);
        assert_eq!(triangles.len(), 12);
        assert!(triangles.iter().flatten().all(|p| p.y > 4.0 && p.y < 6.0));
    }

    #[test]
    fn each_copy_turns_and_grows_one_step_more_than_the_last() {
        let placed = layout(
            &set(CloneDistribution::Line, 4, |s| {
                s.step_rotation = 30.0;
                s.step_scale = 0.1;
            }),
            4,
            &[],
        );
        for (i, p) in placed.iter().enumerate() {
            let angle = p.rotation.to_euler(EulerRot::YXZ).0.to_degrees();
            assert!((angle - 30.0 * i as f32).abs() < 1e-3, "{i}: {angle}");
            assert!((p.scale - (1.0 + 0.1 * i as f32)).abs() < 1e-5);
        }
        // Defaults step nothing, so existing projects look the same.
        let plain = layout(&set(CloneDistribution::Line, 4, |_| {}), 4, &[]);
        assert!(
            plain
                .iter()
                .all(|p| p.rotation == Quat::IDENTITY && p.scale == 1.0)
        );
    }

    #[test]
    fn a_cloner_of_a_cloner_places_the_whole_inner_set_at_every_copy() {
        let inner = set(CloneDistribution::Line, 3, |s| s.length = 2.0);
        let outer = set(CloneDistribution::Line, 2, |s| {
            s.length = 10.0;
            s.nested = Some(Box::new(inner.clone()));
        });
        let none = |_: &CloneSetDesc| Vec::new();
        let placed: Vec<Vec3> = placements(&outer, 100_000, &none)
            .iter()
            .map(|p| p.position)
            .collect();
        assert_eq!(drawn_count(&outer), 6);
        assert_eq!(placed.len(), 6);
        // Outer copies at x = -5 and 5 (y 1); each carries the inner line
        // (x -1, 0, 1 at y 1), so the y offsets add.
        let expected = [-6.0, -5.0, -4.0, 4.0, 5.0, 6.0];
        for (p, x) in placed.iter().zip(expected) {
            assert!((p.x - x).abs() < 1e-5 && (p.y - 2.0).abs() < 1e-5, "{p}");
        }
        // The product never passes the mode's limit: fewer outer copies.
        let big = set(CloneDistribution::Line, 1_000, |s| {
            s.nested = Some(Box::new(set(CloneDistribution::Line, 500, |_| {})));
        });
        assert_eq!(drawn_count(&big), 100_000);
        assert_eq!(
            placements(&big, InstancingMode::Custom.max_count(), &none).len(),
            100_000
        );
    }

    #[test]
    fn a_nest_in_a_low_limit_mode_is_cut_to_that_limit() {
        let outer = set(CloneDistribution::Line, 5, |s| {
            s.mode = "unbatched".to_owned();
            s.nested = Some(Box::new(set(CloneDistribution::Line, 20_000, |_| {})));
        });
        let none = |_: &CloneSetDesc| Vec::new();
        let drawn = placements(&outer, mode_of(&outer).max_count(), &none).len() as u32;
        assert_eq!(drawn_count(&outer), drawn);
        assert!(drawn > 0 && drawn <= 10_000, "{drawn}");
    }

    #[test]
    fn a_three_deep_nest_draws_exactly_what_drawn_count_says() {
        let line = |n| set(CloneDistribution::Line, n, |_| {});
        let nest = set(CloneDistribution::Line, 500, |s| {
            s.nested = Some(Box::new(set(CloneDistribution::Line, 500, |m| {
                m.nested = Some(Box::new(line(500)));
            })));
        });
        let none = |_: &CloneSetDesc| Vec::new();
        let drawn = placements(&nest, InstancingMode::Custom.max_count(), &none).len() as u32;
        assert_eq!(drawn_count(&nest), drawn);
        assert!(drawn > 0 && drawn <= 100_000);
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
