//! What a HUD row does when it is clicked.
//!
//! The button → [`Action`] mapping lives with the buttons (`hud::buttons`);
//! this module performs the action. The settings window is the exception: its
//! lifecycle is owned by `main` (it shares state with the HUD's measurement and
//! the flow timer), so here `OpenSettings` is only reported back to the caller.

use super::{Action, ButtonId};
use crate::MainWindow;
use crate::settings::config;

/// What the caller still has to do after [`run`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// The action was performed.
    Handled,
    /// The caller has to open (or replace) the settings window.
    OpenSettings,
}

/// Runs the action behind `id`.
pub fn run(id: ButtonId, ui: &MainWindow) -> Outcome {
    match id.run() {
        Action::Quit => {
            // Do not leave windows the user can never click again.
            crate::window::release_overlay();
            let _ = slint::quit_event_loop();
        }
        Action::ToggleTopmost => {
            match crate::slint_window::to_hwnd(ui)
                .and_then(crate::window::toggle_topmost_of_focused_window)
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
        Action::ToggleMaximize => {
            match crate::slint_window::to_hwnd(ui)
                .and_then(crate::window::toggle_maximize_of_focused_window)
            {
                Ok(crate::window::MaximizeOutcome::SkippedFullscreen) => {
                    log::info!("focused window fills the screen; maximize skipped");
                }
                Ok(crate::window::MaximizeOutcome::Maximized) => {
                    log::info!("focused window is now maximized");
                }
                Ok(crate::window::MaximizeOutcome::RestoredToShrunkWindow) => {
                    let percent = config::get().window.maximize_shrink;
                    log::info!("focused window restored to {percent}% and centered");
                }
                Err(e) => log::warn!("cannot maximize: {e}"),
            }
        }
        Action::CycleTransparency => {
            match crate::slint_window::to_hwnd(ui)
                .and_then(crate::window::cycle_transparency_of_focused_window)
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
        Action::ToggleOverlay => {
            match crate::slint_window::to_hwnd(ui)
                .and_then(crate::window::toggle_overlay_of_focused_window)
            {
                Ok(crate::window::OverlayOutcome::Entered) => {
                    log::info!("focused window is in overlay mode now");
                }
                Ok(crate::window::OverlayOutcome::Left) => {
                    log::info!("overlay window restored");
                }
                Err(e) => log::warn!("cannot toggle overlay mode: {e}"),
            }
        }
        Action::LaunchTerminal => {
            let selected = config::get().hud.terminal;
            match crate::launcher::launch_terminal(&selected) {
                Ok(()) => log::info!("terminal launched ({selected})"),
                Err(e) => log::warn!("cannot launch the terminal: {e}"),
            }
        }
        Action::LaunchExplorer => match crate::launcher::launch_explorer() {
            Ok(()) => log::info!("File Explorer launched"),
            Err(e) => log::warn!("cannot launch File Explorer: {e}"),
        },
        Action::LaunchTaskManager => match crate::launcher::launch_task_manager() {
            Ok(()) => log::info!("Task Manager launched"),
            Err(e) => log::warn!("cannot launch Task Manager: {e}"),
        },
        Action::LaunchRemoteDesktop => {
            let auto_connect = config::get().hud.remote_auto_connect;
            match crate::launcher::launch_remote_desktop(auto_connect) {
                Ok(()) => log::info!("Remote Desktop launched (auto-connect: {auto_connect})"),
                Err(e) => log::warn!("cannot launch Remote Desktop: {e}"),
            }
        }
        Action::OpenSettings => return Outcome::OpenSettings,
        Action::Continue => {}
    }
    Outcome::Handled
}
