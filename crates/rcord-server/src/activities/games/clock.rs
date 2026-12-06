use serde::Serialize;
use std::time::{Duration, Instant};

pub fn millis(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Clock {
    remaining: [Duration; 2],
    increment: Duration,
    running: Option<(usize, Instant)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct ClockView {
    pub remaining_ms: [u64; 2],
    pub increment_ms: u64,
    pub running: Option<usize>,
}

impl Clock {
    pub fn new(base: Duration, increment: Duration) -> Self {
        Self {
            remaining: [base, base],
            increment,
            running: None,
        }
    }

    pub fn left(&self, side: usize, now: Instant) -> Duration {
        let stored = self.remaining[side];
        match self.running {
            Some((running, since)) if running == side => {
                stored.saturating_sub(now.saturating_duration_since(since))
            }
            _ => stored,
        }
    }

    pub fn running(&self) -> Option<usize> {
        self.running.map(|(side, _)| side)
    }

    pub fn start(&mut self, side: usize, now: Instant) {
        self.stop(now);
        self.running = Some((side, now));
    }

    pub fn stop(&mut self, now: Instant) {
        if let Some((side, _)) = self.running {
            self.remaining[side] = self.left(side, now);
            self.running = None;
        }
    }

    pub fn press(&mut self, side: usize, now: Instant, cost: Duration) -> bool {
        let was_running = self.running() == Some(side);
        let left = self.left(side, now);
        if was_running && left <= cost {
            self.remaining[side] = Duration::ZERO;
            self.running = None;
            return false;
        }
        self.remaining[side] = if was_running {
            left - cost + self.increment
        } else {
            left
        };
        self.running = Some((1 - side, now));
        true
    }

    pub fn flagged(&self, now: Instant) -> Option<usize> {
        let (side, _) = self.running?;
        self.left(side, now).is_zero().then_some(side)
    }

    pub fn flag(&mut self, side: usize) {
        self.remaining[side] = Duration::ZERO;
        self.running = None;
    }

    pub fn set_running(&mut self, side: Option<usize>, now: Instant) {
        self.stop(now);
        if let Some(side) = side {
            self.running = Some((side, now));
        }
    }

    pub fn view(&self, now: Instant) -> ClockView {
        ClockView {
            remaining_ms: [millis(self.left(0, now)), millis(self.left(1, now))],
            increment_ms: millis(self.increment),
            running: self.running(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Countdown {
    deadline: Option<Instant>,
}

impl Countdown {
    pub const fn idle() -> Self {
        Self { deadline: None }
    }

    pub fn arm(limit: Option<Duration>, now: Instant) -> Self {
        Self {
            deadline: limit.map(|limit| now + limit),
        }
    }

    pub fn expired(&self, now: Instant) -> bool {
        self.deadline.is_some_and(|deadline| now >= deadline)
    }

    pub fn left_ms(&self, now: Instant) -> Option<u64> {
        self.deadline
            .map(|deadline| millis(deadline.saturating_duration_since(now)))
    }

    pub fn disarm(&mut self) {
        self.deadline = None;
    }

    pub fn armed(&self) -> bool {
        self.deadline.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECOND: Duration = Duration::from_secs(1);

    #[test]
    fn a_fischer_clock_runs_one_side_adds_the_increment_and_flags() {
        let start = Instant::now();
        let mut clock = Clock::new(SECOND * 60, SECOND * 2);
        assert_eq!(clock.view(start).running, None);
        assert!(
            clock.press(0, start, Duration::ZERO),
            "an unstarted side keeps its time"
        );
        assert_eq!(clock.left(0, start), SECOND * 60);
        assert_eq!(clock.running(), Some(1));
        let later = start + SECOND * 10;
        assert_eq!(clock.left(1, later), SECOND * 50);
        assert!(clock.press(1, later, Duration::ZERO));
        assert_eq!(clock.left(1, later), SECOND * 52);
        assert_eq!(clock.running(), Some(0));
        let premove = later + SECOND * 3;
        assert!(clock.press(0, premove, Duration::from_millis(100)));
        assert_eq!(clock.left(0, premove), Duration::from_millis(58_900));
        assert_eq!(clock.flagged(premove + SECOND * 51), None);
        assert_eq!(clock.flagged(premove + SECOND * 52), Some(1));
        assert!(!clock.press(1, premove + SECOND * 53, Duration::ZERO));
        assert_eq!(clock.left(1, premove + SECOND * 53), Duration::ZERO);
        assert_eq!(clock.running(), None);
        let view = clock.view(premove + SECOND * 60);
        assert_eq!(view.remaining_ms, [58_900, 0]);
        assert_eq!(view.increment_ms, 2_000);
    }

    #[test]
    fn a_premove_needs_more_than_its_cost_on_the_clock() {
        let start = Instant::now();
        let mut clock = Clock::new(Duration::from_millis(100), Duration::ZERO);
        clock.start(0, start);
        assert!(!clock.press(0, start, Duration::from_millis(100)));
        let mut stopped = Clock::new(SECOND, Duration::ZERO);
        stopped.start(1, start);
        stopped.stop(start + Duration::from_millis(400));
        assert_eq!(
            stopped.left(1, start + SECOND * 9),
            Duration::from_millis(600)
        );
        stopped.set_running(Some(0), start + SECOND);
        assert_eq!(stopped.running(), Some(0));
        stopped.flag(0);
        assert_eq!(stopped.left(0, start + SECOND), Duration::ZERO);
    }

    #[test]
    fn a_countdown_expires_once_armed() {
        let start = Instant::now();
        let mut timer = Countdown::arm(Some(SECOND * 15), start);
        assert!(timer.armed());
        assert_eq!(timer.left_ms(start + SECOND * 5), Some(10_000));
        assert!(!timer.expired(start + SECOND * 14));
        assert!(timer.expired(start + SECOND * 15));
        timer.disarm();
        assert!(!timer.expired(start + SECOND * 99));
        assert!(!Countdown::arm(None, start).expired(start + SECOND * 999));
        assert_eq!(Countdown::idle().left_ms(start), None);
    }
}
