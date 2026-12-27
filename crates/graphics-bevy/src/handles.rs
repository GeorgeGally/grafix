//! On-object handles for the node being edited: a ring outlining it and
//! three axis handles (arrows to move, rings to rotate, boxed ends to
//! scale). Dragging a handle reports transform changes to the host, which
//! edits the node's settings, so the document keeps one owner and every
//! drag is one undo step there. Orbiting ignores the left button while a
//! handle is held.

use bevy::{
    gizmos::config::{DefaultGizmoConfigGroup, GizmoConfigStore},
    prelude::*,
    window::PrimaryWindow,
};
use serde::{Deserialize, Serialize};

use crate::{commands::CommandQueue, orbit::OrbitCamera, scene::GraphObject};

/// What the handles change, named like the node settings they edit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HandleTool {
    #[default]
    Position,
    Rotation,
    Scale,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct HandleTarget {
    pub id: Option<String>,
    pub tool: HandleTool,
    /// Where the node says it is. Used for nodes the scene draws without an
    /// object of their own (cloners, lights, fields).
    pub at: Vec3,
}

impl HandleTarget {
    pub fn new(id: Option<String>, tool: HandleTool, at: [f32; 3]) -> Self {
        Self {
            id,
            tool,
            at: Vec3::from_array(at),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum HandlePhase {
    Begin,
    Update,
    End,
}

/// One step of a handle drag: world units for position, degrees for
/// rotation, scale factor change for scale.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct HandleEvent {
    pub phase: HandlePhase,
    pub axis: char,
    pub delta: f32,
}

const AXES: [(char, Vec3); 3] = [('x', Vec3::X), ('y', Vec3::Y), ('z', Vec3::Z)];
/// How close, in pixels, the pointer must be to grab a handle.
const GRAB_PIXELS: f32 = 10.0;
/// Handle length as a share of the camera distance, so it keeps its size on
/// screen however far the object is.
const HANDLE_SHARE: f32 = 0.16;

/// The handle under the pointer, and the one being dragged.
#[derive(Resource, Default)]
pub struct HandleDrag {
    hover: Option<usize>,
    active: Option<ActiveDrag>,
}

impl HandleDrag {
    pub fn dragging(&self) -> bool {
        self.active.is_some()
    }

    pub fn holds_pointer(&self) -> bool {
        self.hover.is_some() || self.active.is_some()
    }
}

struct ActiveDrag {
    axis: usize,
    tool: HandleTool,
    last: Vec2,
    /// Screen position of the object's centre and its axis handle's tip.
    center: Vec2,
    tip: Vec2,
    length: f32,
    /// Rotation is clockwise on screen when the axis points at the viewer.
    toward_viewer: bool,
}

pub struct HandlesPlugin;

impl Plugin for HandlesPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<HandleDrag>()
            .add_systems(Startup, handles_on_top)
            .add_systems(
                Update,
                (drag_handles, draw_handles)
                    .chain()
                    .before(crate::orbit::orbit_camera),
            );
    }
}

/// Handles draw over the scene, never hidden inside the object.
fn handles_on_top(mut store: ResMut<GizmoConfigStore>) {
    let (config, _) = store.config_mut::<DefaultGizmoConfigGroup>();
    config.depth_bias = -1.0;
    config.line.width = 2.5;
}

/// Shortest distance from `point` to the segment `a`–`b`, in pixels.
pub fn segment_distance(point: Vec2, a: Vec2, b: Vec2) -> f32 {
    let along = b - a;
    let length = along.length_squared();
    if length <= f32::EPSILON {
        return point.distance(a);
    }
    let t = ((point - a).dot(along) / length).clamp(0.0, 1.0);
    point.distance(a + along * t)
}

/// Signed angle in degrees swept around `center` going from `from` to `to`
/// on screen (screen y points down, so positive is clockwise).
pub fn swept_degrees(center: Vec2, from: Vec2, to: Vec2) -> f32 {
    let (a, b) = (from - center, to - center);
    if a.length_squared() < 1.0 || b.length_squared() < 1.0 {
        return 0.0;
    }
    a.perp_dot(b).atan2(a.dot(b)).to_degrees()
}

/// The change a pointer step makes along a handle from `center` to `tip`
/// whose world length is `length`: world units for position, scale factor
/// for scale (dragging the whole handle length adds one).
pub fn along_handle(tool: HandleTool, step: Vec2, center: Vec2, tip: Vec2, length: f32) -> f32 {
    let on_screen = tip - center;
    let pixels = on_screen.length();
    if pixels < 4.0 || length <= 0.0 {
        return 0.0;
    }
    let moved = step.dot(on_screen / pixels);
    match tool {
        HandleTool::Scale => moved / pixels,
        _ => moved / pixels * length,
    }
}

struct Placed {
    center_world: Vec3,
    radius: f32,
    length: f32,
    camera_position: Vec3,
}

fn place(
    target: &HandleTarget,
    objects: &Query<(&GraphObject, &GlobalTransform, &Visibility)>,
    camera_transform: &GlobalTransform,
) -> Option<Placed> {
    let id = target.id.as_deref()?;
    let object = objects.iter().find(|(object, _, _)| object.id == id);
    if object.is_some_and(|(_, _, visible)| *visible == Visibility::Hidden) {
        return None;
    }
    let (center_world, radius) = match object {
        Some((object, transform, _)) => {
            let (scale, _, center) = transform.to_scale_rotation_translation();
            (center, Some(object.radius * scale.abs().max_element()))
        }
        None if target.at.is_finite() => (target.at, None),
        None => return None,
    };
    let camera_position = camera_transform.translation();
    let length = center_world.distance(camera_position).max(0.5) * HANDLE_SHARE;
    Some(Placed {
        center_world,
        // Without an object to outline, the ring sits just inside the handles.
        radius: radius.unwrap_or(length * 0.45).max(0.05),
        length,
        camera_position,
    })
}

/// Screen points along each handle, for grabbing: the arrow or boxed-end
/// shaft, or the rotation ring.
fn handle_paths(
    camera: &Camera,
    camera_transform: &GlobalTransform,
    tool: HandleTool,
    placed: &Placed,
) -> [Vec<Vec2>; 3] {
    AXES.map(|(_, axis)| {
        let world: Vec<Vec3> = match tool {
            HandleTool::Rotation => {
                let rotation = Quat::from_rotation_arc(Vec3::Z, axis);
                (0..=32)
                    .map(|i| {
                        let angle = i as f32 / 32.0 * std::f32::consts::TAU;
                        placed.center_world
                            + rotation
                                * Vec3::new(angle.cos(), angle.sin(), 0.0)
                                * placed.length
                                * 0.9
                    })
                    .collect()
            }
            _ => vec![
                placed.center_world + axis * placed.length * 0.25,
                placed.center_world + axis * placed.length,
            ],
        };
        world
            .iter()
            .filter_map(|point| camera.world_to_viewport(camera_transform, *point).ok())
            .collect()
    })
}

/// Nearest handle within grabbing distance of `cursor`.
pub fn nearest_handle(cursor: Vec2, paths: &[Vec<Vec2>]) -> Option<usize> {
    paths
        .iter()
        .enumerate()
        .filter_map(|(i, path)| {
            let distance = path
                .windows(2)
                .map(|pair| segment_distance(cursor, pair[0], pair[1]))
                .fold(f32::INFINITY, f32::min);
            (distance <= GRAB_PIXELS).then_some((i, distance))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
}

#[allow(clippy::too_many_arguments)]
fn drag_handles(
    buttons: Res<ButtonInput<MouseButton>>,
    window: Query<&Window, With<PrimaryWindow>>,
    camera: Query<(&Camera, &GlobalTransform), With<OrbitCamera>>,
    objects: Query<(&GraphObject, &GlobalTransform, &Visibility)>,
    queue: Res<CommandQueue>,
    mut drag: ResMut<HandleDrag>,
) {
    let target = queue.handles();
    let cursor = window.single().ok().and_then(Window::cursor_position);
    let Ok((camera, camera_transform)) = camera.single() else {
        return;
    };
    // Letting go (or losing the target) ends a drag.
    if drag.active.is_some() && (!buttons.pressed(MouseButton::Left) || target.id.is_none()) {
        let axis = drag.active.take().map_or(0, |active| active.axis);
        queue.report_handle(HandleEvent {
            phase: HandlePhase::End,
            axis: AXES[axis].0,
            delta: 0.0,
        });
    }
    let Some(placed) = place(&target, &objects, camera_transform) else {
        drag.hover = None;
        return;
    };
    let Some(cursor) = cursor else {
        drag.hover = None;
        return;
    };
    if let Some(active) = drag.active.as_mut() {
        let step = cursor - active.last;
        active.last = cursor;
        if step == Vec2::ZERO {
            return;
        }
        let delta = match active.tool {
            HandleTool::Rotation => {
                let swept = swept_degrees(active.center, cursor - step, cursor);
                if active.toward_viewer { -swept } else { swept }
            }
            tool => along_handle(tool, step, active.center, active.tip, active.length),
        };
        if delta != 0.0 && delta.is_finite() {
            let axis = AXES[active.axis].0;
            queue.report_handle(HandleEvent {
                phase: HandlePhase::Update,
                axis,
                delta,
            });
        }
        return;
    }
    let paths = handle_paths(camera, camera_transform, target.tool, &placed);
    drag.hover = nearest_handle(cursor, &paths);
    if let (true, Some(axis)) = (buttons.just_pressed(MouseButton::Left), drag.hover) {
        let project = |point: Vec3| camera.world_to_viewport(camera_transform, point).ok();
        let (Some(center), Some(tip)) = (
            project(placed.center_world),
            project(placed.center_world + AXES[axis].1 * placed.length),
        ) else {
            return;
        };
        let toward_viewer = AXES[axis]
            .1
            .dot(placed.camera_position - placed.center_world)
            > 0.0;
        drag.active = Some(ActiveDrag {
            axis,
            tool: target.tool,
            last: cursor,
            center,
            tip,
            length: placed.length,
            toward_viewer,
        });
        queue.report_handle(HandleEvent {
            phase: HandlePhase::Begin,
            axis: AXES[axis].0,
            delta: 0.0,
        });
    }
}

const OUTLINE: Color = Color::srgba(0.36, 0.62, 1.0, 0.9);
const HOT: Color = Color::srgb(0.95, 0.78, 0.47);
const AXIS_COLORS: [Color; 3] = [
    Color::srgb(0.95, 0.42, 0.38),
    Color::srgb(0.44, 0.82, 0.55),
    Color::srgb(0.40, 0.62, 1.0),
];

fn draw_handles(
    queue: Res<CommandQueue>,
    drag: Res<HandleDrag>,
    camera: Query<&GlobalTransform, With<OrbitCamera>>,
    objects: Query<(&GraphObject, &GlobalTransform, &Visibility)>,
    mut gizmos: Gizmos,
) {
    let target = queue.handles();
    let Ok(camera_transform) = camera.single() else {
        return;
    };
    let Some(placed) = place(&target, &objects, camera_transform) else {
        return;
    };
    // A ring facing the viewer outlines what is being edited.
    let facing = (placed.camera_position - placed.center_world).normalize_or_zero();
    if facing != Vec3::ZERO {
        let ring = Isometry3d::new(
            placed.center_world,
            Quat::from_rotation_arc(Vec3::Z, facing),
        );
        gizmos
            .circle(ring, placed.radius * 1.08, OUTLINE)
            .resolution(64);
    }
    let held = drag.active.as_ref().map(|active| active.axis);
    for (i, (_, axis)) in AXES.iter().enumerate() {
        let lit = held == Some(i) || (held.is_none() && drag.hover == Some(i));
        let color = if lit { HOT } else { AXIS_COLORS[i] };
        let tip = placed.center_world + *axis * placed.length;
        match target.tool {
            HandleTool::Position => {
                gizmos
                    .arrow(placed.center_world, tip, color)
                    .with_tip_length(placed.length * 0.18);
            }
            HandleTool::Rotation => {
                let ring =
                    Isometry3d::new(placed.center_world, Quat::from_rotation_arc(Vec3::Z, *axis));
                gizmos
                    .circle(ring, placed.length * 0.9, color)
                    .resolution(64);
            }
            HandleTool::Scale => {
                gizmos.line(placed.center_world, tip, color);
                gizmos.cube(
                    Transform::from_translation(tip).with_scale(Vec3::splat(placed.length * 0.09)),
                    color,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_handle_is_grabbed_only_near_its_shaft_and_the_nearest_wins() {
        // Three horizontal-ish handles 30 px apart.
        let paths = vec![
            vec![Vec2::new(100.0, 100.0), Vec2::new(200.0, 100.0)],
            vec![Vec2::new(100.0, 130.0), Vec2::new(200.0, 130.0)],
            vec![Vec2::new(100.0, 160.0), Vec2::new(200.0, 160.0)],
        ];
        assert_eq!(nearest_handle(Vec2::new(150.0, 104.0), &paths), Some(0));
        assert_eq!(nearest_handle(Vec2::new(150.0, 127.0), &paths), Some(1));
        // Off the end of every shaft, or between two beyond reach: nothing.
        assert_eq!(nearest_handle(Vec2::new(260.0, 130.0), &paths), None);
        assert_eq!(nearest_handle(Vec2::new(150.0, 115.0), &paths), None);
    }

    #[test]
    fn dragging_along_a_handle_moves_by_its_world_length() {
        let (center, tip) = (Vec2::new(0.0, 0.0), Vec2::new(100.0, 0.0));
        // The whole 100 px handle stands for 2 world units.
        let moved = along_handle(HandleTool::Position, Vec2::new(50.0, 0.0), center, tip, 2.0);
        assert!((moved - 1.0).abs() < 1e-5);
        // Motion across the handle does nothing; backwards is negative.
        assert_eq!(
            along_handle(HandleTool::Position, Vec2::new(0.0, 40.0), center, tip, 2.0),
            0.0
        );
        assert!(
            along_handle(
                HandleTool::Position,
                Vec2::new(-10.0, 0.0),
                center,
                tip,
                2.0
            ) < 0.0
        );
        // Scale: the full handle length adds a factor of one.
        let grown = along_handle(HandleTool::Scale, Vec2::new(100.0, 0.0), center, tip, 2.0);
        assert!((grown - 1.0).abs() < 1e-5);
        // A handle seen end-on cannot be dragged.
        assert_eq!(
            along_handle(
                HandleTool::Position,
                Vec2::new(5.0, 0.0),
                center,
                Vec2::new(1.0, 0.0),
                2.0
            ),
            0.0
        );
    }

    #[test]
    fn turning_around_the_centre_sweeps_its_angle() {
        let center = Vec2::new(100.0, 100.0);
        // A quarter turn from right to below is +90 degrees (y points down).
        let turned = swept_degrees(center, Vec2::new(150.0, 100.0), Vec2::new(100.0, 150.0));
        assert!((turned - 90.0).abs() < 1e-3);
        let back = swept_degrees(center, Vec2::new(100.0, 150.0), Vec2::new(150.0, 100.0));
        assert!((back + 90.0).abs() < 1e-3);
        // At the centre there is no angle to read.
        assert_eq!(swept_degrees(center, center, Vec2::new(150.0, 100.0)), 0.0);
    }
}
