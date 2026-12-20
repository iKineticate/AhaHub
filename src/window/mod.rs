//! Window primitives shared by every window of the app.
//!
//! - `overlay`: what turns a window into a desktop overlay (no taskbar entry,
//!   no activation, always on top, capture-excluded in release builds);
//! - `target` / `size` / `topmost` / `focus`: the window the user is working in.
//!
//! Every function here takes an `HWND`; turning a Slint window into one is the
//! job of `crate::slint_window::to_hwnd`, so this module never depends on Slint.

pub mod border;
mod click_through;
pub mod focus;
mod layered;
mod maximize;
mod overlay_mode;
mod overlay_window;
mod size;
mod target;
mod topmost;
mod transparent;

pub use maximize::MaximizeOutcome;
pub use overlay_mode::OverlayOutcome;
pub use overlay_window::{keep_on_top, make_overlay};

use size::WindowSize;

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;

/// The process that owns `window`, or `None` when the window no longer exists.
///
/// Handles can be reused once a window is destroyed, so anything that keeps a
/// window handle for later (the border's target list, the overlay window) also
/// keeps this id and checks it again before touching the window.
pub(crate) fn process_id(window: HWND) -> Option<u32> {
    let mut pid = 0u32;
    let thread = unsafe { GetWindowThreadProcessId(window, Some(&mut pid)) };
    (thread != 0 && pid != 0).then_some(pid)
}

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
        // The overlay window is topmost because overlay mode needs it; letting
        // the Top row flip that would leave overlay mode and topmost state
        // disagreeing. Leave overlay mode first.
        if overlay_mode::is_active(focused_window) {
            return Err(
                "focused window is in overlay mode; leave overlay mode before toggling topmost"
                    .into(),
            );
        }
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

/// Maximises the focused window; a window that is already maximised is shrunk
/// to 80% of its size, centred on its monitor. A window that fills the screen
/// is left alone. Reports what was done.
pub fn toggle_maximize_of_focused_window(hud_window: HWND) -> Result<MaximizeOutcome, String> {
    apply_to_focused_window(hud_window, maximize::toggle)
}

/// Cycles the focused window's opacity (100% → 80% → 50% → 100%) and reports
/// the new alpha (`0..=255`).
pub fn cycle_transparency_of_focused_window(hud_window: HWND) -> Result<u8, String> {
    apply_to_focused_window(hud_window, transparent::cycle)
}

/// Toggles overlay mode — click-through, 80% opacity, topmost without a border.
///
/// If a window is already in overlay mode, the press leaves overlay mode and
/// restores that window, whatever has the focus (even the desktop), so the HUD
/// never has more than one click-through window. Otherwise it puts the focused
/// window into overlay mode.
pub fn toggle_overlay_of_focused_window(hud_window: HWND) -> Result<OverlayOutcome, String> {
    if overlay_mode::leave() {
        let _ = overlay_window::keep_on_top(hud_window);
        return Ok(OverlayOutcome::Left);
    }
    apply_to_focused_window(hud_window, |window| {
        overlay_mode::enter(window).map(|()| OverlayOutcome::Entered)
    })
}

/// Leaves overlay mode and restores the overlay window; called when the HUD
/// exits so no window is left unreachable by the mouse.
pub fn release_overlay() {
    overlay_mode::leave();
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
    let _ = overlay_window::keep_on_top(hud_window);
    focus::restore_foreground(focused_window);

    Ok(operation_result)
}
