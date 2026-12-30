//! Offline rendering: the host freezes time and then asks for one frame at a
//! time, each advancing exactly the step it names. Every frame of a render
//! is then the same picture however long the host takes to read it back,
//! and particles, spin and smoothing move exactly as they would live.

use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use bevy::{
    prelude::*,
    time::{TimeSystems, TimeUpdateStrategy},
};

/// Shared between the host bridge and the engine.
#[derive(Clone, Debug, Default)]
pub struct RenderSteps(Arc<Mutex<StepState>>);

#[derive(Clone, Copy, Debug, Default)]
struct StepState {
    /// Time is driven by steps instead of the clock.
    active: bool,
    /// The step asked for and not yet run, in seconds.
    pending: Option<f32>,
    /// The step running in this frame, if any.
    running: bool,
    /// Frames finished on request since the render began.
    done: u32,
}

impl RenderSteps {
    fn with<R>(&self, f: impl FnOnce(&mut StepState) -> R) -> R {
        f(&mut self.0.lock().unwrap_or_else(|e| e.into_inner()))
    }

    /// Freezes time if it is not yet, then asks for one frame that advances
    /// it by `seconds` (0 draws the current moment again).
    pub fn step(&self, seconds: f32) {
        let seconds = if seconds.is_finite() {
            seconds.clamp(0.0, 1.0)
        } else {
            0.0
        };
        self.with(|s| {
            if !s.active {
                s.active = true;
                s.done = 0;
            }
            s.pending = Some(seconds);
        });
    }

    /// Back to the real clock.
    pub fn end(&self) {
        self.with(|s| *s = StepState::default());
    }

    /// Frames finished on request since the render began.
    pub fn done(&self) -> u32 {
        self.with(|s| s.done)
    }
}

pub(crate) struct RenderStepPlugin {
    pub steps: RenderSteps,
}

#[derive(Resource, Clone)]
struct Steps(RenderSteps);

impl Plugin for RenderStepPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Steps(self.steps.clone()))
            .add_systems(First, choose_time_step.before(TimeSystems))
            .add_systems(Last, finish_step);
    }
}

fn choose_time_step(steps: Res<Steps>, mut strategy: ResMut<TimeUpdateStrategy>) {
    let next = steps.0.with(|s| {
        if !s.active {
            return None;
        }
        let seconds = s.pending.take();
        s.running = seconds.is_some();
        Some(Duration::from_secs_f32(seconds.unwrap_or(0.0)))
    });
    match next {
        Some(step) => {
            if !matches!(*strategy, TimeUpdateStrategy::ManualDuration(d) if d == step) {
                *strategy = TimeUpdateStrategy::ManualDuration(step);
            }
        }
        None => {
            if !matches!(*strategy, TimeUpdateStrategy::Automatic) {
                *strategy = TimeUpdateStrategy::Automatic;
            }
        }
    }
}

fn finish_step(steps: Res<Steps>) {
    steps.0.with(|s| {
        if s.running {
            s.running = false;
            s.done += 1;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> (App, RenderSteps) {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        let steps = RenderSteps::default();
        app.add_plugins(RenderStepPlugin {
            steps: steps.clone(),
        });
        app.update();
        (app, steps)
    }

    fn elapsed(app: &App) -> f32 {
        app.world().resource::<Time>().elapsed_secs()
    }

    #[test]
    fn each_step_advances_time_by_exactly_its_length_and_time_stays_frozen_between() {
        let (mut app, steps) = app();
        steps.step(0.0);
        app.update();
        let start = elapsed(&app);
        assert_eq!(steps.done(), 1);
        for _ in 0..3 {
            app.update();
        }
        assert_eq!(elapsed(&app), start, "time is frozen between steps");
        assert_eq!(steps.done(), 1, "idle frames are not steps");
        for frame in 1..=6 {
            steps.step(1.0 / 30.0);
            app.update();
            app.update();
            assert_eq!(steps.done(), frame + 1);
            assert!((elapsed(&app) - start - frame as f32 / 30.0).abs() < 1e-4);
        }
    }

    #[test]
    fn ending_a_render_returns_to_the_real_clock() {
        let (mut app, steps) = app();
        steps.step(0.5);
        app.update();
        steps.end();
        app.update();
        assert!(matches!(
            *app.world().resource::<TimeUpdateStrategy>(),
            TimeUpdateStrategy::Automatic
        ));
        assert_eq!(steps.done(), 0);
    }
}
