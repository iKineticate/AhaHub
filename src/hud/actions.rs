//! What a HUD row does when it is clicked.
//!
//! The button → [`Action`] mapping lives with the buttons (`hud::buttons`);
//! this module performs the action. The settings window is the exception: its
//! lifecycle is owned by `main` (it shares state with the HUD's measurement and
//! the flow timer), so here `OpenSettings` is only reported back to the caller.

use std::cell::RefCell;
use std::rc::Rc;

use slint::ComponentHandle;

use super::{Action, ButtonId};
use crate::settings::config;
use crate::{MainWindow, SettingsWindow, Theme};

/// What the caller still has to do after [`run`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// The action was performed.
    Handled,
    /// The caller has to open (or replace) the settings window.
    OpenSettings,
}

/// Runs the action behind `id`. `settings_window` is read to preview the
/// gradient scheme on an open settings window.
pub fn run(
    id: ButtonId,
    ui: &MainWindow,
    settings_window: &Rc<RefCell<Option<SettingsWindow>>>,
) -> Outcome {
    match id.run() {
        Action::Quit => {
            // Do not leave windows the user can never click again.
            crate::window::release_overlay();
            let _ = slint::quit_event_loop();
        }
        Action::NextScheme => {
            let global = ui.global::<Theme>();
            let next = crate::theme::next(global.get_scheme());
            global.set_scheme(next);
            config::update(|config| config.hud.scheme = crate::theme::id(next).into());
            // The settings window has its own `Theme` global (Slint globals
            // are per window): give it the new scheme too, and move its list
            // marker.
            if let Some(settings) = settings_window.borrow().as_ref() {
                settings.global::<Theme>().set_scheme(next);
                settings.set_scheme_index(crate::theme::index(next));
            }
            log::info!("gradient scheme -> {}", crate::theme::display_name(next));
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
        Action::LaunchAlacritty => match crate::launcher::launch_alacritty() {
            Ok(()) => log::info!("Alacritty launched"),
            Err(e) => log::warn!("cannot launch Alacritty: {e}"),
        },
        Action::LaunchTerminal => match crate::launcher::launch_powershell() {
            Ok(()) => log::info!("terminal launched"),
            Err(e) => log::warn!("cannot launch the terminal: {e}"),
        },
        Action::LaunchExplorer => match crate::launcher::launch_explorer() {
            Ok(()) => log::info!("File Explorer launched"),
            Err(e) => log::warn!("cannot launch File Explorer: {e}"),
        },
        Action::OpenSettings => return Outcome::OpenSettings,
        Action::Continue => {}
    }
    Outcome::Handled
}
