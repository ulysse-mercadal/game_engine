use std::time::Duration;

/// Time given to systems.
#[derive(Clone, Copy, Debug, Default)]
pub struct Time {
    /// Time to simulate: the frame's duration, or the step in the fixed phase.
    pub delta: Duration,
    /// Total time since the start of the game. The fixed phase has its own count,
    /// which only depends on how many steps it ran.
    pub elapsed: Duration,
    /// How far this frame is between two fixed steps, from 0 to 1. Rendering
    /// uses it to smooth out positions computed by fixed systems. Always 0 in the
    /// fixed phase.
    pub interpolation: f32,
}

impl Time {
    /// Time to simulate, in seconds, see [`Time::delta`].
    pub fn delta_seconds(&self) -> f32 {
        self.delta.as_secs_f32()
    }
}

/// Splits irregular frames into steps of equal length.
#[derive(Clone, Copy, Debug)]
pub struct FixedStep {
    step: Duration,
    max_steps: u32,
    remaining: Duration,
}

impl Default for FixedStep {
    fn default() -> Self {
        Self::new(Duration::from_nanos(1_000_000_000 / 60), 8)
    }
}

impl FixedStep {
    /// Past `max_steps` in one frame, late time is dropped and the simulation
    /// slows down, instead of falling further and further behind.
    ///
    /// # Arguments
    ///
    /// * `step` - Length of a step.
    /// * `max_steps` - Most steps in one frame.
    ///
    /// # Panics
    ///
    /// Panics if `step` or `max_steps` is zero.
    pub fn new(step: Duration, max_steps: u32) -> Self {
        assert!(!step.is_zero(), "the fixed step cannot be zero");
        assert!(max_steps > 0, "at least one step per frame is needed");
        Self {
            step,
            max_steps,
            remaining: Duration::ZERO,
        }
    }

    /// Length of a step.
    pub fn step(&self) -> Duration {
        self.step
    }

    /// Returns how many steps to run for a frame of this length.
    ///
    /// # Arguments
    ///
    /// * `delta` - Length of the frame.
    pub fn advance(&mut self, delta: Duration) -> u32 {
        self.remaining = self.remaining.saturating_add(delta);
        let due = self.remaining.as_nanos() / self.step.as_nanos();
        let steps = due.min(u128::from(self.max_steps)) as u32;
        if u128::from(steps) < due {
            self.remaining = Duration::ZERO;
        } else {
            self.remaining -= self.step * steps;
        }
        steps
    }

    /// Forgets the time that waits for the next step.
    pub fn restart(&mut self) {
        self.remaining = Duration::ZERO;
    }

    /// How far the frame is between the last step and the next one, from 0 to 1.
    pub fn interpolation(&self) -> f32 {
        self.remaining.as_secs_f32() / self.step.as_secs_f32()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STEP: Duration = Duration::from_millis(10);

    #[test]
    fn leftover_time_carries_over() {
        let mut fixed = FixedStep::new(STEP, 8);
        assert_eq!(fixed.advance(Duration::from_millis(6)), 0);
        assert_eq!(fixed.advance(Duration::from_millis(6)), 1);
        assert!((fixed.interpolation() - 0.2).abs() < 1e-5);
        assert_eq!(fixed.advance(Duration::from_millis(28)), 3);
    }

    #[test]
    fn a_long_freeze_is_not_caught_up() {
        let mut fixed = FixedStep::new(STEP, 4);
        assert_eq!(fixed.advance(Duration::from_secs(5)), 4);
        assert_eq!(fixed.advance(Duration::ZERO), 0);
    }
}
