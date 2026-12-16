// Release builds are a GUI app: no console window. Debug builds keep the
// console so logs stay visible while working on the overlay.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod hud;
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

pub const APP_NAME: &str = env!("CARGO_PKG_NAME");

// Distance from the right screen edge, in physical pixels.
const SCREEN_MARGIN: i32 = 16;

fn main() -> Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    let _single_instance = app::claim_single_instance()?;

    // Showing the HUD activates it once (its no-activate style is applied a
    // moment later), so remember what had the focus and give it back.
    let focus_before_hud = window::focus::foreground_window();

    let ui = MainWindow::new()?;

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

            let mut ordered: Vec<&hud::ButtonDef> = defs.iter().collect();
            let measured_widths = measured_by_code.borrow();
            ordered.sort_by(|a, b| {
                let width_a = measured_widths.get(a.id.code()).copied().unwrap_or(0.0);
                let width_b = measured_widths.get(b.id.code()).copied().unwrap_or(0.0);
                width_b
                    .partial_cmp(&width_a)
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
            let new_rows: Vec<ButtonData> =
                ordered.iter().map(|button| hud::to_row(button)).collect();
            let masks: Vec<Image> = ordered
                .iter()
                .map(|button| {
                    hud::make_glow_mask(
                        measured_widths
                            .get(button.id.code())
                            .copied()
                            .unwrap_or(120.0),
                    )
                })
                .collect();
            let widest = ordered
                .first()
                .and_then(|button| measured_widths.get(button.id.code()).copied())
                .unwrap_or(200.0);
            drop(measured_widths);
            model.set_vec(new_rows);
            glow_model.set_vec(masks);
            if let Some(ui) = weak.upgrade() {
                ui.set_widest_button(widest);
            }
        }
    });

    // Drive the flowing-gradient clock. 30 fps is plenty for such a slow,
    // smooth flow and roughly halves the per-frame GPU work versus 60 fps.
    let weak = ui.as_weak();
    let start = Instant::now();
    let timer = Timer::default();
    timer.start(TimerMode::Repeated, Duration::from_millis(33), move || {
        if let Some(ui) = weak.upgrade() {
            ui.set_flow_time(start.elapsed().as_secs_f32());
        }
    });

    ui.on_button_clicked({
        let weak = ui.as_weak();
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
                            log::info!("focused window restored to 80% and centered");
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
                hud::Action::Continue => {}
            }
        }
    });

    // The native window only exists after the event loop has started, so defer
    // the raw-handle work (restyle + dock) to a single-shot timer.
    let weak = ui.as_weak();
    let setup = Timer::default();
    setup.start(
        TimerMode::SingleShot,
        Duration::from_millis(50),
        move || {
            if let Some(ui) = weak.upgrade() {
                match slint_window::to_hwnd(&ui) {
                    Ok(hud_window) => {
                        if let Err(e) = window::make_overlay(hud_window) {
                            log::error!("overlay initialize failed: {e}");
                        }
                        if let Err(e) = hud::dock_right(hud_window, SCREEN_MARGIN) {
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
    let redock = Timer::default();
    redock.start(TimerMode::Repeated, Duration::from_millis(250), move || {
        if let Some(ui) = weak.upgrade() {
            let Ok(hud_window) = slint_window::to_hwnd(&ui) else {
                return;
            };
            if let Err(e) = hud::ensure_docked(hud_window, SCREEN_MARGIN) {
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

    ui.run()?;
    Ok(())
}
