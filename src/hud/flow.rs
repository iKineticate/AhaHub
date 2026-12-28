//! Animation clocks and timers for the HUD background.
//!
//! The gradient clock drives Slint's `flow-time` property (and the settings
//! window's accent). The Gilded fluid has its own slower, configurable timer:
//! it regenerates the CPU texture independently of the gradient's frame rate.
//! Keeping both here leaves `main.rs` as the composition root.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

use slint::{Timer, TimerMode};

use super::ButtonDef;
use super::wiring;
use crate::settings::config::HudSettings;
use crate::{MainWindow, SettingsWindow, fluid};

/// The animation clock: accumulated animation seconds. The flow speed only
/// scales time from that tick onwards, so changing it never jumps the phase
/// (the old formula re-timed the whole past: `elapsed * speed`).
///
/// The clock wraps at `FLOW_WRAP` so the value handed to Slint (an `f32`)
/// stays small and precise no matter how long the HUD runs. 2340 s is a common
/// multiple of every flow-time period: the gradient (18 s), the board pulse
/// (6.5 s) and the glow breathing (360 / 38 s). The click ripple measures its
/// age across the wrap (`flow-wrap` in `ui/button.slint`).
const FLOW_WRAP: f64 = 2340.0;

struct FlowClock {
    last: Option<Instant>,
    elapsed: f64,
}

impl FlowClock {
    fn new() -> Self {
        Self {
            last: None,
            elapsed: 0.0,
        }
    }

    /// Advances to `now` at `speed` and returns the wrapped animation time.
    fn advance(&mut self, now: Instant, speed: f64) -> f64 {
        if let Some(last) = self.last.replace(now) {
            let dt = now.saturating_duration_since(last).as_secs_f64();
            self.elapsed = (self.elapsed + dt * speed) % FLOW_WRAP;
        }
        self.elapsed
    }
}

/// Starts the timer that drives the flowing gradient. It reads the settings on
/// every tick; a changed frame rate updates the timer's interval in place, and
/// a changed flow speed only changes the clock's rate from then on.
pub(crate) fn start_flow_timer(
    timer: Rc<Timer>,
    weak: slint::Weak<MainWindow>,
    interval: Rc<Cell<Duration>>,
    settings_window: Rc<RefCell<Option<SettingsWindow>>>,
    flow_settings: Rc<RefCell<HudSettings>>,
) {
    let current = flow_settings.borrow().flow_interval();
    interval.set(current);
    let mut clock = FlowClock::new();
    let timer_for_callback = timer.clone();
    timer.start(TimerMode::Repeated, current, move || {
        let (wanted, speed) = {
            let hud_settings = flow_settings.borrow();
            (hud_settings.flow_interval(), hud_settings.flow_speed)
        };
        if wanted != interval.get() {
            interval.set(wanted);
            timer_for_callback.set_interval(wanted);
        }
        let flow_time = clock.advance(Instant::now(), speed) as f32;
        if let Some(ui) = weak.upgrade() {
            ui.set_flow_time(flow_time);
        }
        // Keep the settings window's theme accent flowing too, while it is open.
        if let Some(settings) = settings_window.borrow().as_ref() {
            settings.set_flow_time(flow_time);
        }
    });
}

/// Starts the timer that regenerates the Gilded fluid texture.
///
/// The interval is `hud.fluid_fps` (default 10, range 1–30), separate from
/// `hud.flow_fps`. The callback only does the relatively expensive per-pixel
/// work while the Gilded material is selected; the gradient materials keep the
/// old glow at zero extra cost. Phase accumulates only while Gilded is shown,
/// at the shared `flow_speed`, so switching materials never jumps the fluid.
pub(crate) fn start_fluid_timer(
    timer: Rc<Timer>,
    weak: slint::Weak<MainWindow>,
    defs: Rc<Vec<ButtonDef>>,
    measured_by_code: Rc<RefCell<HashMap<String, f32>>>,
    flow_settings: Rc<RefCell<HudSettings>>,
) {
    let mut fluid_last = Instant::now();
    let mut fluid_elapsed = 0.0_f64;
    let mut fluid_interval = flow_settings.borrow().fluid_interval();
    let timer_for_callback = timer.clone();
    timer.start(TimerMode::Repeated, fluid_interval, move || {
        let Some(ui) = weak.upgrade() else {
            return;
        };
        let (gilded, speed, wanted_interval) = {
            let settings = flow_settings.borrow();
            (
                settings.material == "gilded",
                settings.flow_speed,
                settings.fluid_interval(),
            )
        };
        if wanted_interval != fluid_interval {
            fluid_interval = wanted_interval;
            timer_for_callback.set_interval(wanted_interval);
        }
        let now = Instant::now();
        let delta = now.saturating_duration_since(fluid_last).as_secs_f64();
        fluid_last = now;
        if !gilded {
            return;
        }
        fluid_elapsed += delta * speed;
        let widths = {
            let measured = measured_by_code.borrow();
            wiring::measured_row_widths(&defs, &measured)
        };
        let Some(widths) = widths else {
            return;
        };
        if let Some(image) = fluid::gilded_frame(
            &widths,
            wiring::region_layout(&ui),
            fluid::PIXEL_SCALE,
            fluid_elapsed,
        ) {
            ui.set_fluid_image(image);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flow_clock_keeps_its_phase_when_the_speed_changes() {
        let mut clock = FlowClock::new();
        let t0 = Instant::now();
        assert_eq!(clock.advance(t0, 1.0), 0.0);
        let t1 = t0 + Duration::from_secs(10);
        assert!((clock.advance(t1, 1.0) - 10.0).abs() < 1e-9);
        // 5x from now on: the 10 s already elapsed stay 10 s, the next second
        // adds 5 s of animation time.
        let t2 = t1 + Duration::from_secs(1);
        assert!((clock.advance(t2, 5.0) - 15.0).abs() < 1e-9);
        // Changing the speed again only affects what comes after.
        let t3 = t2 + Duration::from_secs(1);
        assert!((clock.advance(t3, 0.5) - 15.5).abs() < 1e-9);
    }

    #[test]
    fn flow_clock_wraps_at_the_common_period() {
        let t0 = Instant::now();
        let mut clock = FlowClock {
            last: Some(t0),
            elapsed: FLOW_WRAP - 0.1,
        };
        let t1 = t0 + Duration::from_millis(200);
        assert!((clock.advance(t1, 1.0) - 0.1).abs() < 1e-9);
        // The wrap keeps the clock continuous: the short step across the seam
        // lands exactly at the start of the new cycle.
        let t2 = t1 + Duration::from_millis(100);
        assert!((clock.advance(t2, 1.0) - 0.2).abs() < 1e-9);
    }
}
