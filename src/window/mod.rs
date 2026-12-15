//! Window primitives shared by every window of the app.
//!
//! - `overlay`: what turns a window into a desktop overlay (no taskbar entry,
//!   no activation, always on top, capture-excluded in release builds);
//! - `target` / `size` / `topmost` / `focus`: the window the user is working in.
//!
//! Every function here takes an `HWND`; turning a Slint window into one is the
//! job of `crate::slint_window::to_hwnd`, so this module never depends on Slint.

pub mod border;
pub mod focus;
mod overlay;
mod size;
mod target;
mod topmost;

pub use overlay::{keep_on_top, make_overlay};

use size::WindowSize;

use windows::Win32::Foundation::HWND;

/// Toggles always-on-top on the focused window and reports the new state
/// (`true` = now topmost). The focus is restored afterwards, so clicking a HUD
/// row never leaves the desktop in a different state.
///
/// The border follows the same toggle: it is attached when the window becomes
/// topmost and detached *before* the window stops being topmost. The band
/// windows are topmost too (they sit directly below the target), so if they were
/// still visible after the window dropped out of the topmost band they would
/// paint over the window until the border thread destroyed them.
pub fn toggle_topmost_of_focused_window(hud_window: HWND) -> Result<(HWND, bool), String> {
    apply_to_focused_window(hud_window, |focused_window| {
        // The guard only protects the "pin" direction: a window that fills the
        // screen has nothing left to be raised above. Un-pinning is always
        // allowed — otherwise a window pinned while normal could never be
        // released after it became maximised or fullscreen.
        if !topmost::is_topmost(focused_window) {
            let window_size = WindowSize::from_window(focused_window);
            if window_size.fills_screen() {
                return Err(format!(
                    "focused window is {window_size:?} and fills the screen"
                ));
            }
        } else {
            border::detach(focused_window);
        }
        let becomes_topmost = topmost::toggle_topmost(focused_window)?;
        if becomes_topmost {
            border::attach(focused_window);
        }
        Ok((focused_window, becomes_topmost))
    })
}

/// Runs `operation` on the window that currently has the focus, then puts the
/// HUD back on top and restores the focus to that window.
fn apply_to_focused_window<T>(
    hud_window: HWND,
    operation: impl FnOnce(HWND) -> Result<T, String>,
) -> Result<T, String> {
    let focused_window = target::focused_window(hud_window).ok_or("no focused window")?;
    let operation_result = operation(focused_window)?;

    // The operation may have raised another window above the HUD; the 250 ms
    // watchdog would fix that too, but it should never disappear from sight.
    let _ = overlay::keep_on_top(hud_window);
    focus::restore_foreground(focused_window);

    Ok(operation_result)
}
