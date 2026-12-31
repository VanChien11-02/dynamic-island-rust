use std::time::{Duration, Instant};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Focus,
    Break,
}
pub struct Timer {
    pub phase: Phase,
    focus: Duration,
    rest: Duration,
    remaining: Duration,
    deadline: Option<Instant>,
}
impl Timer {
    pub fn new(focus_minutes: u32, break_minutes: u32) -> Self {
        let focus = Duration::from_secs(focus_minutes as u64 * 60);
        Self {
            phase: Phase::Focus,
            focus,
            rest: Duration::from_secs(break_minutes as u64 * 60),
            remaining: focus,
            deadline: None,
        }
    }
    fn length(&self) -> Duration {
        match self.phase {
            Phase::Focus => self.focus,
            Phase::Break => self.rest,
        }
    }
    pub fn minutes(&self, phase: Phase) -> u32 {
        (match phase {
            Phase::Focus => self.focus,
            Phase::Break => self.rest,
        })
        .as_secs() as u32
            / 60
    }
    pub fn adjusted_minutes(&self, phase: Phase, delta: i32) -> u32 {
        (self.minutes(phase) as i32 + delta).clamp(1, if phase == Phase::Focus { 120 } else { 60 })
            as u32
    }
    pub fn set_minutes(&mut self, phase: Phase, minutes: u32) -> bool {
        if self.running() || minutes < 1 || minutes > if phase == Phase::Focus { 120 } else { 60 } {
            return false;
        }
        if self.minutes(phase) == minutes {
            return true;
        }
        let d = Duration::from_secs(minutes as u64 * 60);
        match phase {
            Phase::Focus => self.focus = d,
            Phase::Break => self.rest = d,
        }
        // Changing the other phase leaves the paused countdown intact.
        if self.phase == phase {
            self.reset();
        }
        true
    }
    pub fn running(&self) -> bool {
        self.deadline.is_some()
    }
    pub fn seconds(&self, now: Instant) -> u64 {
        let d = self
            .deadline
            .map(|end| end.saturating_duration_since(now))
            .unwrap_or(self.remaining);
        d.as_secs() + u64::from(d.subsec_nanos() != 0)
    }
    pub fn toggle(&mut self, now: Instant) {
        if let Some(end) = self.deadline.take() {
            self.remaining = end.saturating_duration_since(now)
        } else {
            if self.remaining.is_zero() {
                self.remaining = self.length()
            }
            self.deadline = Some(now + self.remaining)
        }
    }
    pub fn reset(&mut self) {
        self.deadline = None;
        self.remaining = self.length()
    }
    pub fn complete(&mut self, now: Instant) -> bool {
        if self.deadline.is_some_and(|end| now >= end) {
            self.phase = match self.phase {
                Phase::Focus => Phase::Break,
                Phase::Break => Phase::Focus,
            };
            self.reset();
            true
        } else {
            false
        }
    }
    pub fn progress(&self, now: Instant) -> f32 {
        (1.0 - self.seconds(now) as f32 / self.length().as_secs_f32()).clamp(0.0, 1.0)
    }
    pub fn label(&self, now: Instant) -> String {
        let sec = self.seconds(now);
        format!("{:02}:{:02}", sec / 60, sec % 60)
    }
    pub fn phase_label(&self) -> &'static str {
        match self.phase {
            Phase::Focus => "FOCUS",
            Phase::Break => "BREAK",
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn adjusts_both_durations_without_interrupting_running_timer() {
        let now = Instant::now();
        let mut t = Timer::new(25, 5);
        assert_eq!(t.adjusted_minutes(Phase::Focus, 1000), 120);
        assert_eq!(t.adjusted_minutes(Phase::Break, -100), 1);
        assert!(t.set_minutes(Phase::Focus, 45));
        assert_eq!(t.seconds(now), 2700);
        t.toggle(now);
        assert!(!t.set_minutes(Phase::Focus, 20));
        t.toggle(now + Duration::from_secs(30));
        assert!(t.set_minutes(Phase::Break, 10));
        assert_eq!(t.seconds(now), 2670);
        assert!(t.set_minutes(Phase::Focus, 30));
        assert_eq!(t.seconds(now), 1800);
        t.toggle(now);
        assert!(t.complete(now + Duration::from_secs(1800)));
        assert_eq!(t.seconds(now), 600);
    }
    #[test]
    fn timer_pause_reset_and_completion() {
        let now = Instant::now();
        let mut t = Timer::new(1, 1);
        t.toggle(now);
        assert_eq!(t.seconds(now + Duration::from_secs(10)), 50);
        assert!((t.progress(now + Duration::from_secs(10)) - 1.0 / 6.0).abs() < 0.001);
        t.toggle(now + Duration::from_secs(10));
        assert_eq!(t.seconds(now + Duration::from_secs(20)), 50);
        t.toggle(now + Duration::from_secs(20));
        assert!(t.complete(now + Duration::from_secs(70)));
        assert_eq!(t.phase, Phase::Break);
        assert!(!t.running());
        assert_eq!(t.seconds(now + Duration::from_secs(70)), 60);
    }
}
