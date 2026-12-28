#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod grain;
mod hud;
mod i18n;
mod keycast;
mod launcher;
mod settings;
mod slint_window;
mod theme;
mod window;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

use anyhow::Result;
use slint::{ComponentHandle, Image, Timer, TimerMode, VecModel};

slint::include_modules!();

rust_i18n::i18n!("locales", fallback = "en");

pub const APP_NAME: &str = env!("CARGO_PKG_NAME");

fn main() -> Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    let _single_instance = app::claim_single_instance()?;

    i18n::set_language(&settings::config::get().language);

    // Showing the HUD activates it once (its no-activate style is applied a
    // moment later), so remember what had the focus and give it back.
    let focus_before_hud = window::focus::foreground_window();

    let ui = MainWindow::new()?;
    ui.global::<Theme>()
        .set_scheme(theme::resolve(&settings::config::get().hud.scheme));
    ui.global::<Theme>()
        .set_noise_style(theme::noise_style_index(
            &settings::config::get().hud.noise_style,
        ));
    ui.set_grain_image(grain::make_image());
    ui.set_ripple_enabled(settings::config::get().hud.ripple);

    // Build the button model. The initial order is a rough guess; the real
    // order is computed from measured pixel widths further down.
    let defs = hud::sorted_buttons();
    let rows: Vec<ButtonData> = defs.iter().map(|button| hud::to_row(button)).collect();
    let model = Rc::new(VecModel::from(rows));
    ui.set_buttons(model.clone().into());

    // Glow masks, one per row in the same order as `buttons` (empty at first,
    // filled once the real widths are known).
    let glow_model = Rc::new(VecModel::from(Vec::<Image>::new()));
    ui.set_glow_masks(glow_model.clone().into());

    // Width-based sorting: once every row has reported its real (label + badge)
    // width, reorder the model so the widest row is at the top, and build the
    // per-row glow masks from the measured widths.
    let measured_by_code: Rc<RefCell<HashMap<String, f32>>> = Rc::new(RefCell::new(HashMap::new()));
    let width_sort_done = Rc::new(Cell::new(false));
    let defs_rc = Rc::new(defs);
    // Clones kept for the scale-change watchdog (the click handler below moves
    // the originals into its closure).
    let defs_for_scale = defs_rc.clone();
    let measured_for_scale = measured_by_code.clone();
    ui.on_button_measured({
        let weak = ui.as_weak();
        let model = model.clone();
        let glow_model = glow_model.clone();
        let measured_by_code = measured_by_code.clone();
        let width_sort_done = width_sort_done.clone();
        let defs = defs_rc.clone();
        move |code, width| {
            if width_sort_done.get() {
                return;
            }
            measured_by_code
                .borrow_mut()
                .insert(code.to_string(), width);
            if measured_by_code.borrow().len() < defs.len() {
                return;
            }
            width_sort_done.set(true);

            let scale = weak
                .upgrade()
                .map(|ui| ui.window().scale_factor())
                .unwrap_or(1.0);
            let measured_widths = measured_by_code.borrow();
            let ordered = ordered_by_width(&defs, &measured_widths);
            let new_rows: Vec<ButtonData> =
                ordered.iter().map(|button| hud::to_row(button)).collect();
            let masks = glow_masks(&ordered, &measured_widths, scale);
            let widest = ordered
                .first()
                .and_then(|button| measured_widths.get(button.id.code()).copied())
                .unwrap_or(200.0);
            let sorted_widths: Vec<f32> = ordered
                .iter()
                .filter_map(|button| measured_widths.get(button.id.code()).copied())
                .collect();
            drop(measured_widths);
            model.set_vec(new_rows);
            glow_model.set_vec(masks);
            if let Some(ui) = weak.upgrade() {
                ui.set_widest_button(widest);
                apply_click_through_region(&ui, &sorted_widths);
                // The window just changed width: re-dock on the next frame
                // instead of waiting for the 250 ms watchdog, so the column
                // does not sit shifted while the entrance animation starts.
                let weak_dock = ui.as_weak();
                Timer::single_shot(Duration::from_millis(16), move || {
                    if let Some(ui) = weak_dock.upgrade() {
                        if let Ok(hwnd) = slint_window::to_hwnd(&ui) {
                            if let Err(e) =
                                hud::ensure_docked(hwnd, settings::config::get().hud.screen_margin)
                            {
                                log::error!("overlay re-dock failed: {e}");
                            }
                        }
                    }
                });
            }
        }
    });

    // Hovering a row grows it and slides the other rows away (280 ms). While
    // that animation plays the region has to cover where the rows are coming
    // from as well as where they are going: rebuilding it for the new hover
    // state alone clipped the moving rows' glow halo at a hard edge. Give
    // every row the full slide range during the transition, then restore the
    // exact shape once the animation has settled. `-1` (pointer left) plays
    // the same slide back, so it uses the same path.
    const REGION_SETTLE: Duration = Duration::from_millis(320);
    let region_settle = Rc::new(Timer::default());
    ui.on_hover_index_changed({
        let weak = ui.as_weak();
        let defs = defs_rc.clone();
        let measured_by_code = measured_by_code.clone();
        let settle = region_settle.clone();
        move |_index| {
            let Some(ui) = weak.upgrade() else {
                return;
            };
            let widths = {
                let measured = measured_by_code.borrow();
                measured_row_widths(&defs, &measured)
            };
            let Some(widths) = widths else {
                return;
            };
            apply_click_through_region_transition(&ui, &widths);
            // Restart on every change: a quick row-to-row move keeps the
            // generous shape until the last slide has finished.
            let weak = ui.as_weak();
            let defs = defs.clone();
            let measured_by_code = measured_by_code.clone();
            settle.start(TimerMode::SingleShot, REGION_SETTLE, move || {
                let Some(ui) = weak.upgrade() else {
                    return;
                };
                let widths = {
                    let measured = measured_by_code.borrow();
                    measured_row_widths(&defs, &measured)
                };
                if let Some(widths) = widths {
                    apply_click_through_region(&ui, &widths);
                }
            });
        }
    });

    // The settings window, while open. Held here so it stays alive after the
    // click handler returns; the flow timer also drives its theme accent.
    let settings_window: Rc<RefCell<Option<SettingsWindow>>> = Rc::new(RefCell::new(None));

    // The flow timer runs at 24-120 Hz and only needs the HUD settings. Cache
    // them here instead of cloning the whole Config (strings included) every
    // tick; the settings window's change callback refreshes the cache.
    let flow_settings: Rc<RefCell<settings::config::HudSettings>> =
        Rc::new(RefCell::new(settings::config::get().hud));

    // Drive the flowing-gradient clock. The settings window can change both
    // the frame rate and the flow's speed; the timer picks both up live, and
    // the interval is updated in place when the frame rate changes.
    let flow_timer = Rc::new(Timer::default());
    let flow_interval = Rc::new(Cell::new(Duration::ZERO));
    start_flow_timer(
        flow_timer.clone(),
        ui.as_weak(),
        flow_interval.clone(),
        settings_window.clone(),
        flow_settings.clone(),
    );

    ui.on_button_clicked({
        let weak = ui.as_weak();
        let settings_window = settings_window.clone();
        let flow_settings = flow_settings.clone();
        move |code| {
            let Some(ui) = weak.upgrade() else {
                return;
            };
            let Some(id) = hud::ButtonId::from_code(&code) else {
                return;
            };

            match hud::actions::run(id, &ui) {
                hud::actions::Outcome::OpenSettings => {
                    // One settings window at a time: a second press replaces
                    // the open one, which also refreshes its values.
                    let mut slot = settings_window.borrow_mut();
                    if let Some(previous) = slot.take() {
                        let _ = previous.hide();
                    }
                    let hud = ui.as_weak();
                    let applied_language = Rc::new(RefCell::new(settings::config::get().language));
                    let model_for_language = model.clone();
                    let defs_for_language = defs_rc.clone();
                    let measured_for_language = measured_by_code.clone();
                    let sort_done_for_language = width_sort_done.clone();
                    let flow_settings_for_changed = flow_settings.clone();
                    let on_changed: Rc<dyn Fn()> = Rc::new(move || {
                        let Some(ui) = hud.upgrade() else {
                            return;
                        };
                        let config = settings::config::get();
                        *flow_settings_for_changed.borrow_mut() = config.hud.clone();
                        // A new language: rebuild the rows with the new labels and
                        // re-measure them, so the width sort and glow masks follow
                        // the (differently wide) translated text.
                        if *applied_language.borrow() != config.language {
                            *applied_language.borrow_mut() = config.language.clone();
                            sort_done_for_language.set(false);
                            measured_for_language.borrow_mut().clear();
                            let rows: Vec<ButtonData> =
                                defs_for_language.iter().map(hud::to_row).collect();
                            model_for_language.set_vec(rows);
                            // Ask the rebuilt rows to report their widths. The
                            // tick has to change after the new delegates exist,
                            // otherwise they see it only as their initial value.
                            let weak_for_tick = ui.as_weak();
                            Timer::single_shot(Duration::from_millis(80), move || {
                                if let Some(ui) = weak_for_tick.upgrade() {
                                    ui.set_measure_tick(ui.get_measure_tick() + 1);
                                }
                            });
                        }
                        ui.global::<Theme>()
                            .set_scheme(theme::resolve(&config.hud.scheme));
                        ui.global::<Theme>()
                            .set_noise_style(theme::noise_style_index(&config.hud.noise_style));
                        ui.set_ripple_enabled(config.hud.ripple);
                        if let Ok(hud_window) = slint_window::to_hwnd(&ui) {
                            if let Err(e) = hud::ensure_docked(hud_window, config.hud.screen_margin)
                            {
                                log::error!("overlay re-dock failed: {e}");
                            }
                        }
                    });
                    // Closing the settings window drops its instance (and with
                    // it the native window and its GPU resources). The drop has
                    // to wait until the close callback has returned — the
                    // window is still running its own event handler there.
                    let release = {
                        let slot = settings_window.clone();
                        Rc::new(move || {
                            let slot = slot.clone();
                            Timer::single_shot(Duration::from_millis(1), move || {
                                *slot.borrow_mut() = None;
                            });
                        }) as Rc<dyn Fn()>
                    };
                    match settings::open(on_changed, release) {
                        Ok(window) => *slot = Some(window),
                        Err(e) => log::warn!("cannot open settings: {e}"),
                    }
                }
                hud::actions::Outcome::Handled => {}
            }
        }
    });

    // The scale factor the glow masks were generated for; a change means the
    // window moved to a monitor with another DPI or the display scaling changed.
    let applied_scale = Rc::new(Cell::new(ui.window().scale_factor()));

    // The native window only exists after the event loop has started. Resolve
    // the handle as early as possible and retry briefly (Slint can need a frame
    // or two before the handle exists): until the caption is cleared and clicks
    // are made non-activating the HUD can show its native frame or take the
    // focus. Then dock it.
    let weak = ui.as_weak();
    let applied_scale_for_setup = applied_scale.clone();
    let attempts = Rc::new(Cell::new(0u32));
    let reveal = Rc::new(Timer::default());
    let reveal_for_setup = reveal.clone();
    let setup = Rc::new(Timer::default());
    let setup_for_callback = setup.clone();
    setup.start(TimerMode::Repeated, Duration::from_millis(8), move || {
        let Some(ui) = weak.upgrade() else {
            return;
        };
        let Ok(hud_window) = slint_window::to_hwnd(&ui) else {
            // The handle is not ready yet; try again on the next tick for a
            // short while instead of giving up after one fixed delay.
            let tried = attempts.get() + 1;
            attempts.set(tried);
            if tried >= 60 {
                log::error!("cannot resolve the HUD window handle after {tried} attempts");
                setup_for_callback.stop();
            }
            return;
        };
        setup_for_callback.stop();
        applied_scale_for_setup.set(ui.window().scale_factor());
        if let Err(e) = window::make_overlay(hud_window) {
            log::error!("overlay initialize failed: {e}");
        }
        // Until the buttons report their widths there is no shape to give the
        // window: an empty region makes the HUD click-through (and blank)
        // instead of letting the full rectangle swallow clicks.
        apply_click_through_region(&ui, &[]);
        if let Err(e) = hud::dock_right(hud_window, settings::config::get().hud.screen_margin) {
            log::error!("overlay dock failed: {e}");
        }
        // The HUD was activated when it was shown; the no-activate style is
        // applied now, so hand the focus back to whatever had it.
        window::focus::restore_foreground(focus_before_hud);
        // Reveal the buttons with a staggered entrance once the HUD is really
        // on screen (starting the timer before the window exists could let the
        // entrance finish before the first frame is shown).
        let weak_for_reveal = ui.as_weak();
        reveal_for_setup.start(
            TimerMode::SingleShot,
            Duration::from_millis(300),
            move || {
                if let Some(ui) = weak_for_reveal.upgrade() {
                    ui.set_show_in(true);
                }
            },
        );
    });

    // Bump `measure-tick` once the window is laid out so the rows report their
    // widths — that drives the sort above.
    let weak = ui.as_weak();
    let measure = Timer::default();
    measure.start(
        TimerMode::SingleShot,
        Duration::from_millis(150),
        move || {
            if let Some(ui) = weak.upgrade() {
                ui.set_measure_tick(1);
            }
        },
    );

    // The measured width changes the window's size a few frames after startup,
    // which moves its right edge. Re-check the docking position periodically;
    // `ensure_docked` does nothing when the window is already in place.
    let weak = ui.as_weak();
    let settings_window_for_poll = settings_window.clone();
    let glow_model_for_scale = glow_model.clone();
    let applied_scale_for_poll = applied_scale.clone();
    let redock = Timer::default();
    redock.start(TimerMode::Repeated, Duration::from_millis(250), move || {
        // Slint only hides a window closed through its title bar without
        // telling the app about it, so release the settings window once it is
        // no longer visible.
        let settings_hidden = settings_window_for_poll
            .borrow()
            .as_ref()
            .is_some_and(|window| !window.window().is_visible());
        if settings_hidden {
            *settings_window_for_poll.borrow_mut() = None;
            log::info!("settings window closed; released");
        }
        if let Some(ui) = weak.upgrade() {
            // The window can move to a monitor with another scale factor, or
            // the display scaling can change: rebuild the glow masks at the
            // new physical resolution. The logical widths stay the same.
            let scale = ui.window().scale_factor();
            if (scale - applied_scale_for_poll.get()).abs() > 0.01 {
                applied_scale_for_poll.set(scale);
                let widths = measured_for_scale.borrow();
                if widths.len() >= defs_for_scale.len() {
                    let ordered = ordered_by_width(&defs_for_scale, &widths);
                    let masks = glow_masks(&ordered, &widths, scale);
                    let sorted_widths: Vec<f32> = ordered
                        .iter()
                        .filter_map(|button| widths.get(button.id.code()).copied())
                        .collect();
                    drop(widths);
                    glow_model_for_scale.set_vec(masks);
                    log::info!("glow masks rebuilt for scale factor {scale}");
                    apply_click_through_region(&ui, &sorted_widths);
                }
            }
            let Ok(hud_window) = slint_window::to_hwnd(&ui) else {
                return;
            };
            if let Err(e) =
                hud::ensure_docked(hud_window, settings::config::get().hud.screen_margin)
            {
                log::error!("overlay re-dock failed: {e}");
            }
            // Another window can be raised above the HUD between clicks (a game
            // going fullscreen, a window that was just pinned); keep it visible.
            if let Err(e) = window::keep_on_top(hud_window) {
                log::error!("overlay keep-on-top failed: {e}");
            }
        }
    });

    // A close request (WM_CLOSE from another process, Alt+F4 when it could be
    // activated) must not leave a target window click-through: hiding the main
    // window does not always end the event loop (e.g. while the settings window
    // is open), so release the overlay here and ask the loop to quit. Returning
    // `HideWindow` keeps Slint's default close behaviour.
    ui.window().on_close_requested(|| {
        window::release_overlay();
        let _ = slint::quit_event_loop();
        slint::CloseRequestResponse::HideWindow
    });

    // Position the window before it is shown. The native window is only created
    // after this point, and it is created at the position set here, so it never
    // appears at the system's default position for a moment first. The layout
    // size is logical pixels; the target position is physical pixels (screen
    // metrics and the window's monitor scale, both usually the primary's). The
    // single-shot timer below still docks the window once the native handle
    // exists, as a fallback.
    let (screen_width, screen_height) = hud::primary_screen_size();
    let scale = hud::system_dpi_scale();
    let margin = settings::config::get().hud.screen_margin as f32;
    let x = screen_width as f32 - ui.get_startup_width() * scale - margin * scale;
    let y = (screen_height as f32 - ui.get_startup_height() * scale) / 2.0;
    ui.window().set_position(slint::PhysicalPosition::new(
        x.round() as i32,
        y.round() as i32,
    ));

    ui.run()?;
    // The event loop can also end without the Exit button (e.g. another process
    // closes the HUD window): never leave a window click-through and unreachable.
    window::release_overlay();
    Ok(())
}

/// Buttons ordered by their measured (logical) widths, widest first — the
/// order the HUD rows and their glow masks are shown in.
fn ordered_by_width<'a>(
    defs: &'a [hud::ButtonDef],
    widths: &HashMap<String, f32>,
) -> Vec<&'a hud::ButtonDef> {
    let mut ordered: Vec<&hud::ButtonDef> = defs.iter().collect();
    ordered.sort_by(|a, b| {
        let width_a = widths.get(a.id.code()).copied().unwrap_or(0.0);
        let width_b = widths.get(b.id.code()).copied().unwrap_or(0.0);
        width_b
            .partial_cmp(&width_a)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    ordered
}

/// Glow masks for `ordered`, generated at the window's physical resolution
/// (`scale`) while the UI displays them at their logical size.
fn glow_masks(
    ordered: &[&hud::ButtonDef],
    widths: &HashMap<String, f32>,
    scale: f32,
) -> Vec<Image> {
    ordered
        .iter()
        .map(|button| {
            hud::make_glow_mask(
                widths.get(button.id.code()).copied().unwrap_or(120.0),
                scale,
            )
        })
        .collect()
}

/// Shapes the HUD window to the rows plus their glow halo: the buttons stay
/// interactive while clicks on the empty parts of the window reach the
/// windows below. `widths` are the measured logical row widths, widest first.
/// The hovered row (if any) widens the region so the hover animation is not
/// clipped; at rest the region is only the rows plus their glow halo.
fn apply_click_through_region(ui: &MainWindow, widths: &[f32]) {
    let Ok(hud_window) = slint_window::to_hwnd(ui) else {
        return;
    };
    let layout = region_layout(ui);
    let hover = usize::try_from(ui.get_hovered_index()).ok();
    if let Err(e) = hud::region::apply(
        hud_window,
        widths,
        layout,
        hud::dpi_scale(hud_window),
        hover,
    ) {
        log::error!("click-through region failed: {e}");
    }
}

/// The window region while a hover transition is playing: every row gets the
/// full slide range, so a row that is still at its old offset keeps its glow
/// halo inside the region. The exact shape is restored by the settle timer in
/// the hover callback.
fn apply_click_through_region_transition(ui: &MainWindow, widths: &[f32]) {
    let Ok(hud_window) = slint_window::to_hwnd(ui) else {
        return;
    };
    if let Err(e) = hud::region::apply_transition(
        hud_window,
        widths,
        region_layout(ui),
        hud::dpi_scale(hud_window),
    ) {
        log::error!("click-through region (transition) failed: {e}");
    }
}

/// The row layout the Slint window reports, in logical pixels.
fn region_layout(ui: &MainWindow) -> hud::region::RowLayout {
    hud::region::RowLayout {
        top: ui.get_row_top(),
        height: ui.get_row_height(),
        gap: ui.get_row_gap(),
        right_inset: ui.get_row_right_inset(),
        width_base: ui.get_row_width_base(),
    }
}

/// Sorted (widest-first) measured logical row widths, once every row reported.
fn measured_row_widths(defs: &[hud::ButtonDef], widths: &HashMap<String, f32>) -> Option<Vec<f32>> {
    if widths.len() < defs.len() {
        return None;
    }
    let ordered = ordered_by_width(defs, widths);
    Some(
        ordered
            .iter()
            .filter_map(|button| widths.get(button.id.code()).copied())
            .collect(),
    )
}

/// The animation clock: accumulated animation seconds. The flow speed only
/// scales time from that tick onwards, so changing it never jumps the phase
/// (the old formula re-timed the whole past: `elapsed * speed`).
///
/// The clock wraps at `FLOW_WRAP` so the value handed to Slint (an `f32`)
/// stays small and precise no matter how long the HUD runs. 2340 s is a common
/// multiple of every flow-time period: the gradient (18 s), the board pulse
/// (6.5 s), the glow breathing (360 / 38 s), the ripple source (9 s) and a
/// ripple ring's life (4.5 s). The click ripple measures its age across the
/// wrap (`flow-wrap` in `ui/button.slint`).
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
fn start_flow_timer(
    timer: Rc<Timer>,
    weak: slint::Weak<MainWindow>,
    interval: Rc<Cell<Duration>>,
    settings_window: Rc<RefCell<Option<SettingsWindow>>>,
    flow_settings: Rc<RefCell<settings::config::HudSettings>>,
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

    #[test]
    fn buttons_are_ordered_by_measured_width() {
        let defs: Vec<hud::ButtonDef> = hud::ButtonId::all()
            .map(|id| hud::ButtonDef { id })
            .collect();
        let mut widths = HashMap::new();
        widths.insert(hud::ButtonId::Terminal.code().to_string(), 80.0);
        widths.insert(hud::ButtonId::Exit.code().to_string(), 150.0);

        let ordered = ordered_by_width(&defs, &widths);
        assert_eq!(ordered.len(), defs.len());
        assert_eq!(ordered[0].id, hud::ButtonId::Exit);
        assert_eq!(ordered[1].id, hud::ButtonId::Terminal);
        // Unmeasured buttons (width 0) sort after the measured ones.
        assert!(
            ordered[2..]
                .iter()
                .all(|button| !widths.contains_key(button.id.code()))
        );
    }
}
