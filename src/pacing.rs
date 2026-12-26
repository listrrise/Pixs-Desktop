//! Frame timestamps are in GDK's monotonic microseconds. Preserve fractional
//! periods so an 8.333 ms interval never rounds to a permanent 8 or 9 ms.
use std::time::Instant;

pub(super) struct Pacer {
    fps: i64,
    deadline: Option<i64>,
    last_frame: Option<i64>,
    report: bool,
    start: Option<Instant>,
    draws: u32,
}

impl Pacer {
    pub fn from_env() -> Self {
        let fps = if std::env::var("PIXS_FPS").as_deref() == Ok("native") { 0 } else { 120 };
        Self {
            fps, deadline: None, last_frame: None,
            report: std::env::var("PIXS_SHOW_FPS").as_deref() == Ok("1"),
            start: None, draws: 0,
        }
    }

    pub fn advance(&mut self, us: i64) -> Option<f64> {
        if self.fps != 0 {
            let time = us * self.fps;
            let next = self.deadline.unwrap_or(time);
            // Allow timestamp jitter, without drifting relative to the output.
            if time + 400 * self.fps < next { return None; }
            self.deadline = Some(if time - next >= 1_000_000 {
                time + 1_000_000
            } else {
                next + 1_000_000
            });
        }
        let prev = self.last_frame.replace(us).unwrap_or(us - 8333);
        Some((us - prev).clamp(0, 25_000) as f64 / 1e6)
    }

    pub fn suspend(&mut self) {
        self.deadline = None;
        self.last_frame = None;
        self.start = None;
    }

    // Count actual GTK draw callbacks, never watchdog ticks or input windows.
    pub fn painted(&mut self, now: Instant, animating: bool) {
        if !self.report { return; }
        if !animating { self.start = None; return; }
        if let Some(first) = self.start {
            self.draws += 1;
            let seconds = now.duration_since(first).as_secs_f64();
            if seconds < 1.0 { return; }
            eprintln!("Pixs GTK: {:.1} draws/s", self.draws as f64 / seconds);
        }
        self.start = Some(now);
        self.draws = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rates_and_long_pause() {
        for hz in [60_i64, 90, 120, 144, 165, 240] {
            let mut c = Pacer::from_env();
            c.fps = 120;
            let frames = (0..hz * 10)
                .filter(|&i| c.advance(i * 1_000_000 / hz).is_some()).count();
            assert_eq!(frames, (hz.min(120) * 10) as usize);
            assert_eq!(c.advance(20_000_000), Some(0.025));
            assert!(c.advance(20_000_100).is_none());
            c.suspend();
            assert!(c.advance(21_000_000).is_some());
        }
    }
    #[test]
    fn native_follows_output() {
        let mut c = Pacer::from_env();
        c.fps = 0;
        for i in 0..144 { assert!(c.advance(i * 1_000_000 / 144).is_some()); }
    }
}
