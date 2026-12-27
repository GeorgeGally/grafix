//! The scene the graph describes: procedural shapes and glTF models with
//! PBR materials and textures, sun, point and spot lights, fog and a sky
//! gradient, all diffed against what is already shown so entities and GPU
//! assets survive edits. Before a graph loads, the native host shows a
//! fixed demo (a glTF model, key and fill lights, the grid floor and the
//! compute field).

use std::collections::HashMap;

use bevy::{
    camera::Hdr,
    core_pipeline::tonemapping::Tonemapping,
    light::{CascadeShadowConfigBuilder, NotShadowCaster, NotShadowReceiver},
    math::Affine2,
    mesh::VertexAttributeValues,
    post_process::bloom::Bloom,
    prelude::*,
    render::render_resource::Face,
    window::PrimaryWindow,
};
use graph_core::{
    LightDesc, LightKind, MaterialDesc, PostDesc, SceneKind, ShapeDesc, SkyDesc, Spatial,
};
use graphics_gpu::{ComputeFieldImage, ComputeFieldParams, PostProcessSettings};

use crate::{
    commands::{
        CommandQueue, EngineParams, GraphEnvironment, GraphPost, GraphScene, PlaybackClock,
    },
    floor::{GridFloor, GridFloorMaterial},
    mesh::shape_mesh,
    orbit::OrbitCamera,
    textures::TextureRegistry,
};

pub const DEMO_MODEL: &str = "demo/BoomBox.glb";
const SKY_RADIUS: f32 = 400.0;

/// Root of the demo glTF model; spun by `spin_speed`.
#[derive(Component)]
pub struct ModelRoot;

/// Strong handle to the bundled model so telemetry can report its load
/// state. Loaded only when something uses it, so a project without the demo
/// model never fetches it.
#[derive(Resource)]
pub struct ModelHandle(pub Handle<WorldAsset>);

/// Whether the engine starts with the fixed demo scene (native host) or
/// empty, waiting for a graph (browser editor and exported players).
#[derive(Resource, Clone, Copy, Debug, Default)]
pub struct DemoScene(pub bool);

#[derive(Component)]
struct KeyLight;

#[derive(Component)]
struct DemoPointLight;

#[derive(Component)]
struct DemoFloor;

#[derive(Component)]
struct FieldPanel;

#[derive(Component)]
struct SkyDome;

/// Identity is graph-owned, never a transient Bevy Entity ID.
#[derive(Component)]
pub(crate) struct GraphObject {
    pub(crate) id: String,
    model: bool,
    shape: ShapeDesc,
    asset_path: Option<String>,
    material: MaterialDesc,
    texture_revisions: [u64; 2],
    spin_speed: f32,
    rotation: Quat,
    /// Bounding radius in local units, for picking and framing.
    pub(crate) radius: f32,
}

#[derive(Component)]
struct GraphLight {
    id: String,
    kind: LightKind,
}

pub(crate) struct ScenePlugin;

impl Plugin for ScenePlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(GlobalAmbientLight {
            color: Color::srgb(0.75, 0.82, 1.0),
            brightness: 120.0,
            ..default()
        })
        .add_systems(Startup, setup)
        .add_systems(
            Update,
            (
                spin_model,
                apply_params.run_if(resource_changed::<EngineParams>),
                apply_post,
                apply_demo_visibility.run_if(resource_changed::<GraphScene>),
                sync_environment,
                sync_graph_scene.run_if(
                    resource_changed::<GraphScene>.or_eager(resource_changed::<TextureRegistry>),
                ),
                spin_graph_models,
                follow_camera_with_sky,
                pick_graph_object,
            )
                .chain(),
        );
    }
}

fn setup(
    mut commands: Commands,
    demo: Res<DemoScene>,
    asset_server: Res<AssetServer>,
    params: Res<EngineParams>,
    field: Res<ComputeFieldImage>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut floor_materials: ResMut<Assets<GridFloorMaterial>>,
) {
    let orbit = OrbitCamera::default();
    commands.spawn((
        Camera3d::default(),
        Hdr,
        Tonemapping::TonyMcMapface,
        Bloom {
            intensity: params.bloom,
            ..Bloom::NATURAL
        },
        PostProcessSettings::lens(params.aberration, params.vignette),
        orbit.transform(),
        orbit,
    ));

    commands.spawn((
        KeyLight,
        DirectionalLight {
            illuminance: params.light_intensity,
            shadow_maps_enabled: true,
            ..default()
        },
        CascadeShadowConfigBuilder {
            num_cascades: 2,
            maximum_distance: 20.0,
            ..default()
        }
        .build(),
        Transform::from_xyz(4.0, 7.0, 3.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));
    for (position, color) in [
        (Vec3::new(-3.0, 2.5, 2.0), Color::srgb(1.0, 0.45, 0.25)),
        (Vec3::new(3.0, 1.5, -2.5), Color::srgb(0.25, 0.55, 1.0)),
    ] {
        commands.spawn((
            DemoPointLight,
            PointLight {
                color,
                intensity: 250_000.0,
                range: 12.0,
                ..default()
            },
            Transform::from_translation(position),
        ));
    }

    if demo.0 {
        let model = asset_server.load(GltfAssetLabel::Scene(0).from_asset(DEMO_MODEL));
        commands.insert_resource(ModelHandle(model.clone()));
        commands.spawn((
            ModelRoot,
            Visibility::Visible,
            WorldAssetRoot(model),
            // BoomBox is authored ~2 cm across.
            Transform::from_xyz(0.0, 1.0, 0.0).with_scale(Vec3::splat(100.0)),
        ));
    }

    commands.spawn((
        DemoFloor,
        Visibility::Visible,
        Mesh3d(meshes.add(Plane3d::default().mesh().size(40.0, 40.0))),
        MeshMaterial3d(floor_materials.add(GridFloorMaterial {
            base: StandardMaterial {
                base_color: Color::srgb(0.02, 0.022, 0.027),
                perceptual_roughness: 0.6,
                ..default()
            },
            extension: GridFloor::default(),
        })),
    ));

    // The compute shader's storage texture, shown as an emissive panel.
    commands.spawn((
        FieldPanel,
        Visibility::Visible,
        Mesh3d(meshes.add(Rectangle::new(4.0, 4.0))),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::BLACK,
            emissive: LinearRgba::rgb(2.5, 2.5, 2.5),
            emissive_texture: Some(field.0.clone()),
            perceptual_roughness: 0.6,
            ..default()
        })),
        Transform::from_xyz(0.0, 2.4, -4.0),
    ));

    commands.spawn((
        SkyDome,
        Visibility::Hidden,
        NotShadowCaster,
        NotShadowReceiver,
        Mesh3d(meshes.add(sky_mesh())),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::WHITE,
            unlit: true,
            fog_enabled: false,
            cull_mode: None,
            ..default()
        })),
        Transform::from_scale(Vec3::splat(SKY_RADIUS)),
    ));
}

fn spin_model(
    time: Res<Time>,
    params: Res<EngineParams>,
    mut roots: Query<&mut Transform, With<ModelRoot>>,
) {
    for mut transform in &mut roots {
        transform.rotate_y(params.spin_speed * time.delta_secs());
    }
}

fn apply_params(
    params: Res<EngineParams>,
    scene: Res<GraphScene>,
    mut lights: Query<&mut DirectionalLight, With<KeyLight>>,
    mut field: ResMut<ComputeFieldParams>,
) {
    for mut light in &mut lights {
        light.illuminance = if scene.active {
            0.0
        } else {
            params.light_intensity
        };
    }
    field.speed = params.field_speed;
    field.scale = params.field_scale;
}

fn linear(color: [f32; 3]) -> LinearRgba {
    LinearRgba::from(Color::srgb(color[0], color[1], color[2]))
}

/// The camera's effect stack: the graph's while one is active, otherwise
/// the demo's bloom, aberration and vignette.
pub(crate) fn post_settings(post: &PostDesc, seconds: f32) -> PostProcessSettings {
    let mut settings = PostProcessSettings::lens(post.aberration, post.vignette);
    if let Some((amount, size)) = post.grain {
        settings.lens.z = amount;
        settings.lens.w = size;
    }
    if let Some(grade) = post.grade {
        settings.grade = Vec4::new(
            grade.exposure,
            grade.contrast,
            grade.saturation,
            grade.hue_shift,
        );
        let tint = linear(grade.tint);
        settings.tint = Vec4::new(tint.red, tint.green, tint.blue, 0.0);
    }
    settings.tint.w = seconds;
    if let Some(kaleido) = post.kaleido {
        settings.warp.x = kaleido.segments;
        settings.warp.y = kaleido.rotation;
        settings.warp.z = kaleido.zoom;
    }
    if let Some(cell) = post.pixelate {
        settings.warp.w = cell;
    }
    if let Some(feedback) = post.feedback {
        settings.feedback = Vec4::new(
            feedback.amount,
            feedback.zoom,
            feedback.rotation,
            feedback.hue_drift,
        );
    }
    settings
}

fn apply_post(
    time: Res<Time>,
    params: Res<EngineParams>,
    scene: Res<GraphScene>,
    post: Res<GraphPost>,
    mut cameras: Query<(&mut Bloom, &mut PostProcessSettings)>,
) {
    let stack = if scene.active {
        post.0
    } else {
        PostDesc {
            bloom: params.bloom,
            aberration: params.aberration,
            vignette: params.vignette,
            ..PostDesc::default()
        }
    };
    let settings = post_settings(&stack, time.elapsed_secs_wrapped());
    for (mut bloom, mut current) in &mut cameras {
        if bloom.intensity != stack.bloom {
            bloom.intensity = stack.bloom;
        }
        *current = settings;
    }
}

fn visibility(visible: bool) -> Visibility {
    if visible {
        Visibility::Visible
    } else {
        Visibility::Hidden
    }
}

pub(crate) fn spatial_rotation(node: Spatial) -> Quat {
    Quat::from_euler(
        EulerRot::YXZ,
        node.rotation[1].to_radians(),
        node.rotation[0].to_radians(),
        node.rotation[2].to_radians(),
    )
}

/// Rotations are authored in degrees in the editor and use YXZ Euler order.
pub(crate) fn bevy_transform(source: Spatial) -> Transform {
    Transform {
        translation: Vec3::from_array(source.position),
        rotation: spatial_rotation(source),
        scale: Vec3::from_array(source.scale),
    }
}

/// Demo entities give way to the graph; the field panel follows the graph.
fn apply_demo_visibility(
    scene: Res<GraphScene>,
    mut objects: Query<
        (
            &mut Visibility,
            &mut Transform,
            Has<ModelRoot>,
            Has<FieldPanel>,
            Has<DemoFloor>,
        ),
        Or<(With<ModelRoot>, With<FieldPanel>, With<DemoFloor>)>,
    >,
    mut fills: Query<&mut PointLight, With<DemoPointLight>>,
    mut key: Query<&mut DirectionalLight, With<KeyLight>>,
    params: Res<EngineParams>,
) {
    for (mut shown, mut transform, model, field, floor) in &mut objects {
        let visible = if model {
            !scene.active
        } else if field {
            if scene.active {
                transform.set_if_neq(bevy_transform(scene.field_transform));
            }
            scene.field_visible
        } else if floor {
            !scene.active || scene.show_grid
        } else {
            false
        };
        shown.set_if_neq(visibility(visible));
    }
    // Demo lights must not contaminate a graph-authored lighting rig.
    for mut light in &mut fills {
        let intensity = if scene.active { 0.0 } else { 250_000.0 };
        if light.intensity != intensity {
            light.intensity = intensity;
        }
    }
    for mut light in &mut key {
        let intensity = if scene.active {
            0.0
        } else {
            params.light_intensity
        };
        if light.illuminance != intensity {
            light.illuminance = intensity;
        }
    }
}

/// A unit sphere whose vertex colours hold the sky gradient.
fn sky_mesh() -> Mesh {
    let mut mesh = Sphere::new(1.0).mesh().uv(48, 24);
    let count = mesh.count_vertices();
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, vec![[0.0_f32; 4]; count]);
    mesh
}

/// Vertical gradient: bottom below the horizon, top above it.
pub(crate) fn sky_color(sky: &SkyDesc, height: f32) -> LinearRgba {
    let (from, to, t) = if height >= 0.0 {
        (sky.horizon, sky.top, height.min(1.0).powf(0.6))
    } else {
        (sky.horizon, sky.bottom, (-height).min(1.0).powf(0.5))
    };
    let (a, b) = (linear(from), linear(to));
    LinearRgba::rgb(
        a.red + (b.red - a.red) * t,
        a.green + (b.green - a.green) * t,
        a.blue + (b.blue - a.blue) * t,
    )
}

fn sync_environment(
    mut commands: Commands,
    scene: Res<GraphScene>,
    environment: Res<GraphEnvironment>,
    mut clear: ResMut<ClearColor>,
    mut ambient: ResMut<GlobalAmbientLight>,
    cameras: Query<Entity, With<OrbitCamera>>,
    mut sky: Query<(&Mesh3d, &mut Visibility), With<SkyDome>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut applied: Local<Option<(GraphEnvironment, [f32; 3], [f32; 3], u32)>>,
) {
    if !scene.active {
        return;
    }
    let key = (
        *environment,
        scene.background,
        scene.ambient_color,
        scene.ambient_brightness.to_bits(),
    );
    if *applied == Some(key) {
        return;
    }
    let previous_sky = applied.and_then(|(e, ..)| e.0.sky);
    *applied = Some(key);

    clear.0 = Color::srgb(
        scene.background[0],
        scene.background[1],
        scene.background[2],
    );
    ambient.color = Color::srgb(
        scene.ambient_color[0],
        scene.ambient_color[1],
        scene.ambient_color[2],
    );
    ambient.brightness = scene.ambient_brightness;

    for camera in &cameras {
        match environment.0.fog {
            Some(fog) => {
                let falloff = match fog.mode {
                    1 => FogFalloff::Linear {
                        start: fog.start,
                        end: fog.end,
                    },
                    3 => FogFalloff::ExponentialSquared {
                        density: fog.density,
                    },
                    _ => FogFalloff::Exponential {
                        density: fog.density,
                    },
                };
                commands.entity(camera).insert(DistanceFog {
                    color: Color::srgb(fog.color[0], fog.color[1], fog.color[2]),
                    // Light scattering towards the sun; alpha scales it.
                    directional_light_color: Color::LinearRgba(LinearRgba::new(
                        1.0,
                        0.82,
                        0.6,
                        fog.sun_glow,
                    )),
                    directional_light_exponent: 24.0,
                    falloff,
                });
            }
            None => {
                commands.entity(camera).remove::<DistanceFog>();
            }
        }
    }

    for (mesh, mut shown) in &mut sky {
        shown.set_if_neq(visibility(environment.0.sky.is_some()));
        let Some(desc) = environment.0.sky else {
            continue;
        };
        if previous_sky == Some(desc) {
            continue;
        }
        let Some(mut mesh) = meshes.get_mut(&mesh.0) else {
            continue;
        };
        let Some(VertexAttributeValues::Float32x3(positions)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            continue;
        };
        let colors: Vec<[f32; 4]> = positions
            .iter()
            .map(|p| {
                let c = sky_color(&desc, p[1]);
                [c.red, c.green, c.blue, 1.0]
            })
            .collect();
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    }
}

fn follow_camera_with_sky(
    cameras: Query<&Transform, (With<OrbitCamera>, Without<SkyDome>)>,
    mut sky: Query<&mut Transform, With<SkyDome>>,
) {
    let Ok(camera) = cameras.single() else {
        return;
    };
    for mut transform in &mut sky {
        if transform.translation != camera.translation {
            transform.translation = camera.translation;
        }
    }
}

fn texture_revisions(material: &MaterialDesc, textures: &TextureRegistry) -> [u64; 2] {
    let revision = |id: &Option<String>| id.as_deref().map_or(0, |id| textures.revision(id));
    [
        revision(&material.base_texture),
        revision(&material.emissive_texture),
    ]
}

fn apply_material(
    target: &mut StandardMaterial,
    source: &MaterialDesc,
    textures: &TextureRegistry,
) {
    let opacity = source.opacity.clamp(0.0, 1.0);
    target.base_color = Color::srgba(
        source.base_color[0],
        source.base_color[1],
        source.base_color[2],
        opacity,
    );
    target.alpha_mode = if opacity < 1.0 {
        AlphaMode::Blend
    } else {
        AlphaMode::Opaque
    };
    target.metallic = source.metallic;
    target.perceptual_roughness = source.roughness;
    let emissive = linear(source.emissive_color);
    let strength = source.emissive_strength;
    target.emissive = LinearRgba::rgb(
        emissive.red * strength,
        emissive.green * strength,
        emissive.blue * strength,
    );
    target.clearcoat = source.clearcoat;
    target.unlit = source.unlit;
    target.double_sided = source.double_sided;
    target.cull_mode = if source.double_sided {
        None
    } else {
        Some(Face::Back)
    };
    let image = |id: &Option<String>| id.as_deref().and_then(|id| textures.image(id));
    target.base_color_texture = image(&source.base_texture);
    target.emissive_texture = image(&source.emissive_texture);
    target.uv_transform = Affine2::from_scale(Vec2::splat(source.texture_scale.max(0.001)));
}

pub(crate) fn standard_material(
    source: &MaterialDesc,
    textures: &TextureRegistry,
) -> StandardMaterial {
    let mut material = StandardMaterial::default();
    apply_material(&mut material, source, textures);
    material
}

fn spawn_light(commands: &mut Commands, light: &LightDesc) {
    let color = Color::srgb(light.color[0], light.color[1], light.color[2]);
    let mut entity = commands.spawn((
        GraphLight {
            id: light.id.clone(),
            kind: light.kind,
        },
        bevy_transform(light.transform),
        visibility(light.enabled),
    ));
    match light.kind {
        LightKind::Directional => {
            entity.insert((
                DirectionalLight {
                    illuminance: light.intensity,
                    color,
                    shadow_maps_enabled: light.shadows,
                    ..default()
                },
                CascadeShadowConfigBuilder {
                    num_cascades: 2,
                    maximum_distance: 20.0,
                    ..default()
                }
                .build(),
            ));
        }
        LightKind::Point => {
            entity.insert(PointLight {
                intensity: light.intensity,
                color,
                range: light.range,
                radius: light.radius,
                shadow_maps_enabled: light.shadows,
                ..default()
            });
        }
        LightKind::Spot => {
            entity.insert(SpotLight {
                intensity: light.intensity,
                color,
                range: light.range,
                radius: light.radius,
                shadow_maps_enabled: light.shadows,
                inner_angle: light.inner_angle.min(light.outer_angle).to_radians(),
                outer_angle: light.outer_angle.to_radians(),
                ..default()
            });
        }
    }
}

fn sync_graph_scene(
    mut commands: Commands,
    desired: Res<GraphScene>,
    textures: Res<TextureRegistry>,
    model_asset: Option<Res<ModelHandle>>,
    asset_server: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut objects: Query<
        (
            Entity,
            &mut GraphObject,
            &mut Transform,
            &mut Visibility,
            Option<&MeshMaterial3d<StandardMaterial>>,
            Option<&Mesh3d>,
        ),
        Without<GraphLight>,
    >,
    mut lights: Query<
        (
            Entity,
            &GraphLight,
            &mut Transform,
            &mut Visibility,
            Option<&mut DirectionalLight>,
            Option<&mut PointLight>,
            Option<&mut SpotLight>,
        ),
        Without<GraphObject>,
    >,
) {
    if !desired.active {
        return;
    }
    let mut demo_model = model_asset.map(|handle| handle.0.clone());
    let mut existing: HashMap<
        String,
        (
            Entity,
            Option<Handle<StandardMaterial>>,
            Option<Handle<Mesh>>,
        ),
    > = objects
        .iter()
        .map(|(entity, object, _, _, material, mesh)| {
            (
                object.id.clone(),
                (
                    entity,
                    material.map(|m| m.0.clone()),
                    mesh.map(|m| m.0.clone()),
                ),
            )
        })
        .collect();
    let release = |entry: (
        Entity,
        Option<Handle<StandardMaterial>>,
        Option<Handle<Mesh>>,
    ),
                   commands: &mut Commands,
                   meshes: &mut Assets<Mesh>,
                   materials: &mut Assets<StandardMaterial>| {
        let (entity, material, mesh) = entry;
        if let Some(mesh) = mesh {
            meshes.remove(&mesh);
        }
        if let Some(material) = material {
            materials.remove(&material);
        }
        commands.entity(entity).despawn();
    };

    for item in &desired.items {
        let model = item.shape.kind == SceneKind::Model;
        let revisions = texture_revisions(&item.material, &textures);
        if let Some(entry) = existing.remove(&item.id) {
            let entity = entry.0;
            if let Ok((_, mut object, mut transform, mut shown, material, mesh)) =
                objects.get_mut(entity)
                && object.model == model
                && (!model || object.asset_path == item.asset_path)
            {
                let target = bevy_transform(item.transform);
                object.rotation = target.rotation;
                object.spin_speed = item.spin_speed;
                if model {
                    // Spin owns the rotation of models.
                    transform.translation = target.translation;
                    transform.scale = target.scale;
                } else {
                    transform.set_if_neq(target);
                }
                shown.set_if_neq(visibility(item.visible));
                if !model && object.shape != item.shape {
                    if let Some(mesh) = mesh {
                        let (built, radius) = shape_mesh(&item.shape);
                        let _ = meshes.insert(&mesh.0, built);
                        object.radius = radius;
                    }
                    object.shape = item.shape.clone();
                }
                if (object.material != item.material || object.texture_revisions != revisions)
                    && let Some(material) = material
                    && let Some(mut asset) = materials.get_mut(&material.0)
                {
                    apply_material(&mut asset, &item.material, &textures);
                    object.material = item.material.clone();
                    object.texture_revisions = revisions;
                }
                continue;
            }
            release(entry, &mut commands, &mut meshes, &mut materials);
        }
        let transform = bevy_transform(item.transform);
        let mut identity = GraphObject {
            id: item.id.clone(),
            model,
            shape: item.shape.clone(),
            asset_path: item.asset_path.clone(),
            material: item.material.clone(),
            texture_revisions: revisions,
            spin_speed: item.spin_speed,
            rotation: transform.rotation,
            radius: 1.0,
        };
        if model {
            let handle = match &item.asset_path {
                Some(path) => {
                    asset_server.load(GltfAssetLabel::Scene(0).from_asset(path.to_owned()))
                }
                None => demo_model
                    .get_or_insert_with(|| {
                        let handle =
                            asset_server.load(GltfAssetLabel::Scene(0).from_asset(DEMO_MODEL));
                        commands.insert_resource(ModelHandle(handle.clone()));
                        handle
                    })
                    .clone(),
            };
            commands.spawn((
                identity,
                WorldAssetRoot(handle),
                transform,
                visibility(item.visible),
            ));
        } else {
            let (mesh, radius) = shape_mesh(&item.shape);
            identity.radius = radius;
            commands.spawn((
                identity,
                Mesh3d(meshes.add(mesh)),
                MeshMaterial3d(materials.add(standard_material(&item.material, &textures))),
                transform,
                visibility(item.visible),
            ));
        }
    }
    for (_, entry) in existing {
        release(entry, &mut commands, &mut meshes, &mut materials);
    }

    let mut existing_lights: HashMap<String, Entity> = lights
        .iter()
        .map(|(entity, light, ..)| (light.id.clone(), entity))
        .collect();
    for desc in &desired.lights {
        let color = Color::srgb(desc.color[0], desc.color[1], desc.color[2]);
        if let Some(entity) = existing_lights.remove(&desc.id) {
            if let Ok((_, light, mut transform, mut shown, sun, point, spot)) =
                lights.get_mut(entity)
                && light.kind == desc.kind
            {
                transform.set_if_neq(bevy_transform(desc.transform));
                shown.set_if_neq(visibility(desc.enabled));
                if let Some(mut sun) = sun {
                    sun.illuminance = desc.intensity;
                    sun.color = color;
                    sun.shadow_maps_enabled = desc.shadows;
                }
                if let Some(mut point) = point {
                    point.intensity = desc.intensity;
                    point.color = color;
                    point.range = desc.range;
                    point.radius = desc.radius;
                    point.shadow_maps_enabled = desc.shadows;
                }
                if let Some(mut spot) = spot {
                    spot.intensity = desc.intensity;
                    spot.color = color;
                    spot.range = desc.range;
                    spot.radius = desc.radius;
                    spot.shadow_maps_enabled = desc.shadows;
                    spot.inner_angle = desc.inner_angle.min(desc.outer_angle).to_radians();
                    spot.outer_angle = desc.outer_angle.to_radians();
                }
                continue;
            }
            commands.entity(entity).despawn();
        }
        spawn_light(&mut commands, desc);
    }
    for (_, entity) in existing_lights {
        commands.entity(entity).despawn();
    }
}

fn spin_graph_models(
    playback: Res<PlaybackClock>,
    mut objects: Query<(&GraphObject, &mut Transform)>,
) {
    for (object, mut transform) in &mut objects {
        if object.model {
            let rotation =
                object.rotation * Quat::from_rotation_y(object.spin_speed * playback.seconds);
            if transform.rotation != rotation {
                transform.rotation = rotation;
            }
        }
    }
}

/// Real camera rays select graph-owned objects, never demo entities, using
/// bounding spheres.
fn sphere_hit(origin: Vec3, direction: Vec3, center: Vec3, radius: f32) -> Option<f32> {
    if radius <= 0.0 || !radius.is_finite() {
        return None;
    }
    let offset = origin - center;
    let b = offset.dot(direction);
    let c = offset.length_squared() - radius * radius;
    let d = b * b - c;
    if d < 0.0 {
        return None;
    }
    let root = d.sqrt();
    let near = -b - root;
    let far = -b + root;
    if near >= 0.0 {
        Some(near)
    } else if far >= 0.0 {
        Some(far)
    } else {
        None
    }
}

/// Two presses this close in time and place are a double click.
const DOUBLE_CLICK_SECONDS: f64 = 0.4;
const DOUBLE_CLICK_PIXELS: f32 = 6.0;

/// Whether a press at `now`, `cursor` completes a double click begun by the
/// `previous` press.
fn completes_double_click(previous: Option<(f64, Vec2)>, now: f64, cursor: Vec2) -> bool {
    previous.is_some_and(|(at, place)| {
        now - at <= DOUBLE_CLICK_SECONDS && place.distance(cursor) <= DOUBLE_CLICK_PIXELS
    })
}

/// Selecting an object from the viewport takes a double click. A single
/// click or an orbit drag leaves the node being edited selected.
fn pick_graph_object(
    clicks: Res<ButtonInput<MouseButton>>,
    handles: Res<crate::handles::HandleDrag>,
    time: Res<Time<Real>>,
    mut previous: Local<Option<(f64, Vec2)>>,
    window: Query<&Window, With<PrimaryWindow>>,
    camera: Query<(&Camera, &GlobalTransform), With<OrbitCamera>>,
    graph: Query<(&GraphObject, &GlobalTransform, &Visibility)>,
    queue: Res<CommandQueue>,
) {
    if !clicks.just_pressed(MouseButton::Left) || handles.holds_pointer() {
        return;
    }
    let (Ok(window), Ok((camera, camera_transform))) = (window.single(), camera.single()) else {
        return;
    };
    let Some(cursor) = window.cursor_position() else {
        return;
    };
    let now = time.elapsed_secs_f64();
    if !completes_double_click(*previous, now, cursor) {
        *previous = Some((now, cursor));
        return;
    }
    *previous = None;
    let Ok(ray) = camera.viewport_to_world(camera_transform, cursor) else {
        return;
    };
    let mut nearest: Option<(&str, f32)> = None;
    for (object, transform, visible) in &graph {
        if *visible == Visibility::Hidden {
            continue;
        }
        let (scale, _, position) = transform.to_scale_rotation_translation();
        let radius = object.radius * scale.abs().max_element();
        if let Some(distance) = sphere_hit(ray.origin, *ray.direction, position, radius)
            && nearest.is_none_or(|(_, closest)| distance < closest)
        {
            nearest = Some((&object.id, distance));
        }
    }
    if let Some((id, _)) = nearest {
        queue.report_selection(id.to_owned());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use graph_core::{FeedbackDesc, GradeDesc, KaleidoDesc};

    #[test]
    fn only_a_quick_second_press_in_place_is_a_double_click() {
        let first = Some((10.0, Vec2::new(200.0, 150.0)));
        assert!(completes_double_click(first, 10.3, Vec2::new(203.0, 152.0)));
        // A single click, a slow second click, or a press elsewhere (the end
        // of an orbit drag starting a new press) does not select.
        assert!(!completes_double_click(None, 10.3, Vec2::new(200.0, 150.0)));
        assert!(!completes_double_click(
            first,
            10.6,
            Vec2::new(200.0, 150.0)
        ));
        assert!(!completes_double_click(
            first,
            10.2,
            Vec2::new(240.0, 150.0)
        ));
    }

    #[test]
    fn picking_rejects_misses_and_objects_behind_the_camera() {
        let origin = Vec3::ZERO;
        let direction = Vec3::NEG_Z;
        assert_eq!(
            sphere_hit(origin, direction, Vec3::new(0.0, 0.0, -5.0), 1.0),
            Some(4.0)
        );
        assert!(sphere_hit(origin, direction, Vec3::new(5.0, 0.0, -5.0), 1.0).is_none());
        assert!(sphere_hit(origin, direction, Vec3::new(0.0, 0.0, 5.0), 1.0).is_none());
    }

    #[test]
    fn the_sky_runs_from_bottom_through_horizon_to_top() {
        let sky = SkyDesc {
            top: [0.0, 0.0, 1.0],
            horizon: [1.0, 0.0, 0.0],
            bottom: [0.0, 1.0, 0.0],
        };
        assert_eq!(sky_color(&sky, 1.0), linear([0.0, 0.0, 1.0]));
        assert_eq!(sky_color(&sky, 0.0), linear([1.0, 0.0, 0.0]));
        assert_eq!(sky_color(&sky, -1.0), linear([0.0, 1.0, 0.0]));
        let above = sky_color(&sky, 0.3);
        assert!(above.red > 0.0 && above.blue > 0.0 && above.green == 0.0);
    }

    #[test]
    fn effects_reach_the_shader_only_when_connected() {
        let none = post_settings(&PostDesc::default(), 2.0);
        assert_eq!(none.lens, Vec4::ZERO);
        // Neutral grade, no warp, no feedback: the pass changes nothing.
        assert_eq!(none.grade, Vec4::new(0.0, 1.0, 1.0, 0.0));
        assert_eq!(none.warp, Vec4::new(0.0, 0.0, 1.0, 0.0));
        assert_eq!(none.feedback.x, 0.0);
        assert_eq!(none.tint.w, 2.0);

        let stack = PostDesc {
            bloom: 0.2,
            aberration: 0.01,
            vignette: 0.4,
            grade: Some(GradeDesc {
                exposure: 0.5,
                contrast: 1.2,
                saturation: 0.8,
                hue_shift: 30.0,
                tint: [1.0, 1.0, 1.0],
            }),
            grain: Some((0.1, 2.0)),
            kaleido: Some(KaleidoDesc {
                segments: 6.0,
                rotation: 15.0,
                zoom: 1.5,
            }),
            pixelate: Some(8.0),
            feedback: Some(FeedbackDesc {
                amount: 0.9,
                zoom: 1.02,
                rotation: 0.5,
                hue_drift: 3.0,
            }),
        };
        let all = post_settings(&stack, 0.0);
        assert_eq!(all.lens, Vec4::new(0.01, 0.4, 0.1, 2.0));
        assert_eq!(all.grade, Vec4::new(0.5, 1.2, 0.8, 30.0));
        assert_eq!(all.warp, Vec4::new(6.0, 15.0, 1.5, 8.0));
        assert_eq!(all.feedback, Vec4::new(0.9, 1.02, 0.5, 3.0));
        assert!((all.tint.x - 1.0).abs() < 1e-6);
    }

    /// Bevy validates query access when a system is initialised and panics
    /// on overlapping mutable queries (B0001). In the browser that panic
    /// stops the engine before the first frame.
    #[test]
    fn scene_systems_have_disjoint_query_access() {
        let mut world = World::new();
        let mut schedule = Schedule::default();
        schedule.add_systems((
            spin_model,
            apply_params,
            apply_post,
            apply_demo_visibility,
            sync_environment,
            sync_graph_scene,
            spin_graph_models,
            follow_camera_with_sky,
            pick_graph_object,
        ));
        schedule
            .initialize(&mut world)
            .expect("scene systems initialise");
    }
}
