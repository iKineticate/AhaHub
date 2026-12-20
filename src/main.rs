// Release builds are a GUI app: no console window. Debug builds keep the
// console so logs stay visible while working on the overlay.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod hud;
mod i18n;
mod keycast;
mod launcher;
mod settings;
mod slint_window;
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
        .set_scheme(settings::config::get().hud.scheme);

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
            drop(measured_widths);
            model.set_vec(new_rows);
            glow_model.set_vec(masks);
            if let Some(ui) = weak.upgrade() {
                ui.set_widest_button(widest);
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

    // The settings window, while open. Held here so it stays alive after the
    // click handler returns; the flow timer also drives its theme accent.
    let settings_window: Rc<RefCell<Option<SettingsWindow>>> = Rc::new(RefCell::new(None));

    // Drive the flowing-gradient clock. The settings window can change both
    // the frame rate and the flow's speed; the timer picks both up live, and
    // restarts itself with a new period when the frame rate changes.
    let flow_timer = Rc::new(Timer::default());
    let flow_interval_ms = Rc::new(Cell::new(0u64));
    start_flow_timer(
        flow_timer.clone(),
        ui.as_weak(),
        Instant::now(),
        flow_interval_ms.clone(),
        settings_window.clone(),
    );

    ui.on_button_clicked({
        let weak = ui.as_weak();
        let settings_window = settings_window.clone();
        move |code| {
            let Some(ui) = weak.upgrade() else {
                return;
            };
            let Some(id) = hud::ButtonId::from_code(&code) else {
                return;
            };

            match id.run() {
                hud::Action::Quit => {
                    // Do not leave windows the user can never click again.
                    window::release_overlay();
                    let _ = slint::quit_event_loop();
                }
                hud::Action::NextScheme => {
                    let theme = ui.global::<Theme>();
                    let count = theme.get_scheme_count().max(1);
                    let next = (theme.get_scheme() + 1) % count;
                    theme.set_scheme(next);
                    settings::config::update(|config| config.hud.scheme = next);
                    // An open settings window previews the new scheme at once.
                    if let Some(settings) = settings_window.borrow().as_ref() {
                        settings.set_theme_scheme(next);
                    }
                    log::info!("gradient scheme -> {next}");
                }

                hud::Action::ToggleTopmost => {
                    match slint_window::to_hwnd(&ui)
                        .and_then(window::toggle_topmost_of_focused_window)
                    {
                        Ok((_, true)) => {
                            log::info!("focused window is now always-on-top, border added");
                        }
                        Ok((_, false)) => {
                            log::info!("focused window is no longer always-on-top, border removed");
                        }
                        Err(e) => log::warn!("cannot toggle topmost: {e}"),
                    }
                }
                hud::Action::ToggleMaximize => {
                    match slint_window::to_hwnd(&ui)
                        .and_then(window::toggle_maximize_of_focused_window)
                    {
                        Ok(window::MaximizeOutcome::SkippedFullscreen) => {
                            log::info!("focused window fills the screen; maximize skipped");
                        }
                        Ok(window::MaximizeOutcome::Maximized) => {
                            log::info!("focused window is now maximized");
                        }
                        Ok(window::MaximizeOutcome::RestoredToShrunkWindow) => {
                            let percent = settings::config::get().window.maximize_shrink;
                            log::info!("focused window restored to {percent}% and centered");
                        }
                        Err(e) => log::warn!("cannot maximize: {e}"),
                    }
                }
                hud::Action::CycleTransparency => {
                    match slint_window::to_hwnd(&ui)
                        .and_then(window::cycle_transparency_of_focused_window)
                    {
                        Ok(alpha) => {
                            log::info!(
                                "focused window opacity -> {}%",
                                (alpha as u32 * 100 + 127) / 255
                            );
                        }
                        Err(e) => log::warn!("cannot change transparency: {e}"),
                    }
                }
                hud::Action::ToggleOverlay => {
                    match slint_window::to_hwnd(&ui)
                        .and_then(window::toggle_overlay_of_focused_window)
                    {
                        Ok(window::OverlayOutcome::Entered) => {
                            log::info!("focused window is in overlay mode now");
                        }
                        Ok(window::OverlayOutcome::Left) => {
                            log::info!("overlay window restored");
                        }
                        Err(e) => log::warn!("cannot toggle overlay mode: {e}"),
                    }
                }
                hud::Action::LaunchAlacritty => match launcher::launch_alacritty() {
                    Ok(()) => log::info!("Alacritty launched"),
                    Err(e) => log::warn!("cannot launch Alacritty: {e}"),
                },
                hud::Action::LaunchTerminal => match launcher::launch_powershell() {
                    Ok(()) => log::info!("terminal launched"),
                    Err(e) => log::warn!("cannot launch the terminal: {e}"),
                },
                hud::Action::LaunchExplorer => match launcher::launch_explorer() {
                    Ok(()) => log::info!("File Explorer launched"),
                    Err(e) => log::warn!("cannot launch File Explorer: {e}"),
                },
                hud::Action::OpenSettings => {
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
                    let on_changed: Rc<dyn Fn()> = Rc::new(move || {
                        let Some(ui) = hud.upgrade() else {
                            return;
                        };
                        let config = settings::config::get();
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
                        ui.global::<Theme>().set_scheme(config.hud.scheme);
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
                hud::Action::Continue => {}
            }
        }
    });

    // The scale factor the glow masks were generated for; a change means the
    // window moved to a monitor with another DPI or the display scaling changed.
    let applied_scale = Rc::new(Cell::new(ui.window().scale_factor()));

    // The native window only exists after the event loop has started, so defer
    // the raw-handle work (restyle + dock) to a single-shot timer.
    let weak = ui.as_weak();
    let applied_scale_for_setup = applied_scale.clone();
    let setup = Timer::default();
    setup.start(
        TimerMode::SingleShot,
        Duration::from_millis(50),
        move || {
            if let Some(ui) = weak.upgrade() {
                applied_scale_for_setup.set(ui.window().scale_factor());
                match slint_window::to_hwnd(&ui) {
                    Ok(hud_window) => {
                        if let Err(e) = window::make_overlay(hud_window) {
                            log::error!("overlay initialize failed: {e}");
                        }
                        if let Err(e) =
                            hud::dock_right(hud_window, settings::config::get().hud.screen_margin)
                        {
                            log::error!("overlay dock failed: {e}");
                        }
                    }
                    Err(e) => log::error!("cannot resolve the HUD window handle: {e}"),
                }
                // The HUD was activated when it was shown; the no-activate style
                // is applied now, so hand the focus back to whatever had it.
                window::focus::restore_foreground(focus_before_hud);
            }
        },
    );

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
                    drop(widths);
                    glow_model_for_scale.set_vec(masks);
                    log::info!("glow masks rebuilt for scale factor {scale}");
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

    // After the sort has settled, reveal the buttons with a staggered,
    // game-HUD-style entrance animation.
    let weak = ui.as_weak();
    let reveal = Timer::default();
    reveal.start(
        TimerMode::SingleShot,
        Duration::from_millis(300),
        move || {
            if let Some(ui) = weak.upgrade() {
                ui.set_show_in(true);
            }
        },
    );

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

/// Starts (or restarts) the timer that drives the flowing gradient. It reads
/// the settings on every tick, so a changed flow speed applies at once; a
/// changed frame rate restarts the timer with the new period.
fn start_flow_timer(
    timer: Rc<Timer>,
    weak: slint::Weak<MainWindow>,
    start: Instant,
    interval_ms: Rc<Cell<u64>>,
    settings_window: Rc<RefCell<Option<SettingsWindow>>>,
) {
    let interval = Duration::from_millis(settings::config::get().hud.flow_interval());
    interval_ms.set(interval.as_millis() as u64);
    let timer_for_callback = timer.clone();
    timer.start(TimerMode::Repeated, interval, move || {
        let hud_settings = settings::config::get().hud;
        if hud_settings.flow_interval() != interval_ms.get() {
            start_flow_timer(
                timer_for_callback.clone(),
                weak.clone(),
                start,
                interval_ms.clone(),
                settings_window.clone(),
            );
        }
        let flow_time = start.elapsed().as_secs_f32() * hud_settings.flow_speed as f32;
        if let Some(ui) = weak.upgrade() {
            ui.set_flow_time(flow_time);
        }
        // Keep the settings window's theme accent flowing too, while it is open.
        if let Some(settings) = settings_window.borrow().as_ref() {
            settings.set_flow_time(flow_time);
        }
    });
}
