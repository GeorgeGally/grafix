//! Orbit camera: left-drag orbits, right/middle-drag pans, wheel dollies.
//! Input comes from Bevy's own canvas listeners, so it never competes with
//! the Svelte UI's pointer handling. The graph's camera node sets the
//! orbit, the lens and a seeded handheld shake.

use bevy::{
    input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll, MouseScrollUnit},
    prelude::*,
};
use serde::Serialize;

use crate::{
    commands::{FrameNodeRequest, GraphCamera, PlaybackClock, ResetCameraRequest},
    noise::noise_vector,
    scene::GraphObject,
};

const DEFAULT_FOV: f32 = 45.0;

#[derive(Component, Clone, Copy, Debug)]
pub struct OrbitCamera {
    pub focus: Vec3,
    pub radius: f32,
    pub yaw: f32,
    pub pitch: f32,
    /// Handheld shake: strength (0 = still) and speed.
    pub shake: f32,
    pub shake_speed: f32,
}

impl Default for OrbitCamera {
    fn default() -> Self {
        Self {
            focus: Vec3::new(0.0, 1.0, 0.0),
            radius: 12.0,
            yaw: 0.6,
            pitch: 0.28,
            shake: 0.0,
            shake_speed: 1.0,
        }
    }
}

/// The orbit in the camera node's units (metres and degrees), so the editor
/// can write the view it shows back into the graph's camera node.
#[derive(Serialize, Clone, Copy, Debug, PartialEq)]
pub struct OrbitView {
    pub target: [f32; 3],
    pub distance: f32,
    pub yaw: f32,
    pub pitch: f32,
}

impl OrbitCamera {
    /// The current view, yaw wrapped into the camera node's -180..180°.
    pub fn view(&self) -> OrbitView {
        let yaw = (self.yaw.to_degrees() + 180.0).rem_euclid(360.0) - 180.0;
        OrbitView {
            target: self.focus.to_array(),
            distance: self.radius,
            yaw,
            pitch: self.pitch.to_degrees(),
        }
    }

    pub fn transform(&self) -> Transform {
        let rotation = Quat::from_euler(EulerRot::YXZ, self.yaw, -self.pitch, 0.0);
        let position = self.focus + rotation * Vec3::new(0.0, 0.0, self.radius);
        Transform::from_translation(position).looking_at(self.focus, Vec3::Y)
    }

    /// The orbit with shake applied at `seconds`: a small drift of the eye
    /// and the aim point, scaled by distance so it reads the same anywhere.
    pub fn shaken(&self, seconds: f32) -> Transform {
        if self.shake <= 0.0 {
            return self.transform();
        }
        let t = Vec3::splat(seconds * self.shake_speed);
        let amount = self.shake * 0.02 * self.radius;
        let eye = noise_vector(t, 11) * amount;
        let aim = noise_vector(t + Vec3::splat(5.3), 12) * amount * 0.5;
        let base = self.transform();
        Transform::from_translation(base.translation + eye).looking_at(self.focus + aim, Vec3::Y)
    }
}

pub(crate) struct OrbitCameraPlugin;

impl Plugin for OrbitCameraPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, orbit_camera);
    }
}

pub(crate) fn orbit_camera(
    buttons: Res<ButtonInput<MouseButton>>,
    handles: Res<crate::handles::HandleDrag>,
    motion: Res<AccumulatedMouseMotion>,
    scroll: Res<AccumulatedMouseScroll>,
    playback: Res<PlaybackClock>,
    mut reset: MessageReader<ResetCameraRequest>,
    mut frame_node: MessageReader<FrameNodeRequest>,
    graph_camera: Res<GraphCamera>,
    objects: Query<(&GraphObject, &GlobalTransform)>,
    mut previous: Local<Option<graph_core::CameraDesc>>,
    mut cameras: Query<(&mut OrbitCamera, &mut Transform, &mut Projection)>,
) {
    let reset_requested = reset.read().count() > 0;
    let frame_target = frame_node.read().last().and_then(|request| {
        objects
            .iter()
            .find(|(object, _)| object.id == request.0)
            .map(|(object, transform)| {
                let (scale, _, position) = transform.to_scale_rotation_translation();
                (position, object.radius * scale.abs().max_element())
            })
    });
    let graph_changed = *previous != graph_camera.0;
    if graph_changed {
        *previous = graph_camera.0;
    }
    for (mut orbit, mut transform, mut projection) in &mut cameras {
        if graph_changed {
            let fov = match graph_camera.0 {
                Some(settings) => {
                    orbit.focus = Vec3::from_array(settings.orbit.target);
                    orbit.radius = settings.orbit.distance;
                    orbit.yaw = settings.orbit.yaw.to_radians();
                    orbit.pitch = settings.orbit.pitch.to_radians();
                    orbit.shake = settings.shake;
                    orbit.shake_speed = settings.shake_speed;
                    settings.fov
                }
                None => {
                    orbit.shake = 0.0;
                    DEFAULT_FOV
                }
            };
            if let Projection::Perspective(perspective) = &mut *projection {
                let fov = fov.clamp(5.0, 150.0).to_radians();
                if perspective.fov != fov {
                    perspective.fov = fov;
                }
            }
        }
        if reset_requested {
            *orbit = OrbitCamera {
                shake: orbit.shake,
                shake_speed: orbit.shake_speed,
                ..OrbitCamera::default()
            };
        }
        if let Some((position, radius)) = frame_target {
            orbit.focus = position;
            orbit.radius = (radius * 2.8).clamp(1.5, 60.0);
        }
        let delta = motion.delta;
        // A held handle owns the left button: it moves the object, not the view.
        if buttons.pressed(MouseButton::Left) && !handles.dragging() && delta != Vec2::ZERO {
            orbit.yaw -= delta.x * 0.005;
            orbit.pitch = (orbit.pitch + delta.y * 0.005).clamp(-1.45, 1.45);
        }
        if (buttons.pressed(MouseButton::Right) || buttons.pressed(MouseButton::Middle))
            && delta != Vec2::ZERO
        {
            let right = transform.right();
            let up = transform.up();
            let scale = orbit.radius * 0.0015;
            orbit.focus += (-delta.x * *right + delta.y * *up) * scale;
        }
        let lines = match scroll.unit {
            MouseScrollUnit::Line => scroll.delta.y,
            MouseScrollUnit::Pixel => scroll.delta.y / 40.0,
        };
        if lines != 0.0 {
            orbit.radius = (orbit.radius * (1.0 - lines * 0.08)).clamp(1.5, 200.0);
        }
        let next = orbit.shaken(playback.seconds);
        if *transform != next {
            *transform = next;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn view_reads_back_as_the_same_shot() {
        // The camera node's default settings, as orbit_camera applies them.
        let settings = graph_core::OrbitSettings::default();
        let orbit = OrbitCamera {
            focus: Vec3::from_array(settings.target),
            radius: settings.distance,
            yaw: settings.yaw.to_radians(),
            pitch: settings.pitch.to_radians(),
            ..OrbitCamera::default()
        };
        let view = orbit.view();
        assert_eq!(view.target, settings.target);
        assert_eq!(view.distance, settings.distance);
        assert!((view.yaw - settings.yaw).abs() < 1e-3);
        assert!((view.pitch - settings.pitch).abs() < 1e-3);

        // Dragged past a half turn, yaw wraps into range and still frames the
        // same shot when written back.
        let spun = OrbitCamera {
            yaw: 200_f32.to_radians(),
            ..orbit
        };
        let wrapped = spun.view();
        assert!((wrapped.yaw - -160.0).abs() < 1e-3);
        let rebuilt = OrbitCamera {
            yaw: wrapped.yaw.to_radians(),
            ..spun
        };
        assert!(
            rebuilt
                .transform()
                .translation
                .distance(spun.transform().translation)
                < 1e-4
        );
    }

    #[test]
    fn shake_is_seeded_small_and_off_by_default() {
        let still = OrbitCamera::default();
        assert_eq!(still.shaken(3.0), still.transform());
        let shaky = OrbitCamera {
            shake: 1.0,
            ..still
        };
        let a = shaky.shaken(3.0);
        assert_eq!(a, shaky.shaken(3.0));
        assert_ne!(a.translation, still.transform().translation);
        // At most 2% of the distance per unit of shake.
        let drift = (a.translation - still.transform().translation).length();
        assert!(drift <= 0.02 * still.radius * 3_f32.sqrt() + 1e-4);
    }
}
