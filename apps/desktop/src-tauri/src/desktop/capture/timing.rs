use serde::Serialize;
use std::time::{Duration, Instant};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{
    CreateEventW, CreateWaitableTimerExW, SetEvent, SetWaitableTimer, WaitForMultipleObjects,
    CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, INFINITE, TIMER_ALL_ACCESS,
};

pub const LONGEST_WAIT: Duration = Duration::from_millis(50);

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct Stage {
    pub count: u64,
    pub mean_ms: f64,
    pub max_ms: f64,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Meter {
    count: u64,
    total: Duration,
    max: Duration,
}

impl Meter {
    pub fn record(&mut self, spent: Duration) {
        self.count += 1;
        self.total += spent;
        self.max = self.max.max(spent);
    }

    pub fn report(&self) -> Stage {
        let mean = if self.count == 0 {
            0.0
        } else {
            self.total.as_secs_f64() * 1000.0 / self.count as f64
        };
        Stage {
            count: self.count,
            mean_ms: mean,
            max_ms: self.max.as_secs_f64() * 1000.0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Meters {
    pub backend: &'static str,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub fresh: u64,
    pub repeated: u64,
    pub sent: u64,
    pub acquire: Meter,
    pub convert: Meter,
    pub send: Meter,
    pub interval: Meter,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct CaptureReport {
    pub backend: &'static str,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub elapsed_ms: u64,
    pub fresh: u64,
    pub repeated: u64,
    pub sent: u64,
    pub superseded: u64,
    pub sent_fps: f64,
    pub acquire: Stage,
    pub convert: Stage,
    pub send: Stage,
    pub interval: Stage,
}

impl Meters {
    pub fn report(&self, elapsed: Duration, superseded: u64) -> CaptureReport {
        let seconds = elapsed.as_secs_f64();
        CaptureReport {
            backend: self.backend,
            width: self.width,
            height: self.height,
            fps: self.fps,
            elapsed_ms: elapsed.as_millis() as u64,
            fresh: self.fresh,
            repeated: self.repeated,
            sent: self.sent,
            superseded,
            sent_fps: if seconds > 0.0 {
                self.sent as f64 / seconds
            } else {
                0.0
            },
            acquire: self.acquire.report(),
            convert: self.convert.report(),
            send: self.send.report(),
            interval: self.interval.report(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pacer {
    period: Duration,
    due: Option<Instant>,
}

impl Pacer {
    pub fn new(fps: u32) -> Pacer {
        Pacer {
            period: Self::period_of(fps),
            due: None,
        }
    }

    fn period_of(fps: u32) -> Duration {
        Duration::from_secs_f64(1.0 / f64::from(fps.max(1)))
    }

    pub fn retime(&mut self, fps: u32) {
        let period = Self::period_of(fps);
        if period != self.period {
            self.period = period;
            self.due = None;
        }
    }

    pub fn period(&self) -> Duration {
        self.period
    }

    fn slack(&self) -> Duration {
        self.period / 4
    }

    pub fn ready(&self, now: Instant) -> bool {
        self.due.is_none_or(|due| now + self.slack() >= due)
    }

    pub fn wait(&self, now: Instant) -> Duration {
        self.due.map_or(Duration::ZERO, |due| {
            due.checked_sub(self.slack())
                .map_or(Duration::ZERO, |start| start.saturating_duration_since(now))
        })
    }

    pub fn emitted(&mut self, now: Instant) {
        let next = self.due.unwrap_or(now) + self.period;
        self.due = Some(if next + self.slack() < now {
            now + self.period
        } else {
            next
        });
    }
}

pub struct Signal(HANDLE);

unsafe impl Send for Signal {}
unsafe impl Sync for Signal {}

impl Signal {
    pub fn new() -> Result<Signal, String> {
        unsafe { CreateEventW(None, false, false, PCWSTR::null()) }
            .map(Signal)
            .map_err(|error| error.to_string())
    }

    pub fn raise(&self) {
        unsafe {
            let _ = SetEvent(self.0);
        }
    }

    pub fn handle(&self) -> HANDLE {
        self.0
    }
}

impl Drop for Signal {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Woke {
    Signal,
    Timer,
}

pub struct Waiter(HANDLE);

impl Waiter {
    pub fn new() -> Result<Waiter, String> {
        let access = TIMER_ALL_ACCESS.0;
        unsafe {
            CreateWaitableTimerExW(
                None,
                PCWSTR::null(),
                CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                access,
            )
            .or_else(|_| CreateWaitableTimerExW(None, PCWSTR::null(), 0, access))
        }
        .map(Waiter)
        .map_err(|error| error.to_string())
    }

    pub fn wait(&self, duration: Duration, signal: Option<&Signal>) -> Woke {
        let wanted = duration.min(LONGEST_WAIT);
        let due = -((wanted.as_nanos() / 100).max(1) as i64);
        let armed = unsafe { SetWaitableTimer(self.0, &due, 0, None, None, false) }.is_ok();
        if !armed {
            std::thread::sleep(wanted);
            return Woke::Timer;
        }
        let handles: Vec<HANDLE> = signal
            .map(Signal::handle)
            .into_iter()
            .chain(std::iter::once(self.0))
            .collect();
        let woke = unsafe { WaitForMultipleObjects(&handles, false, INFINITE) };
        if signal.is_some() && woke == WAIT_OBJECT_0 {
            Woke::Signal
        } else {
            Woke::Timer
        }
    }
}

impl Drop for Waiter {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}
