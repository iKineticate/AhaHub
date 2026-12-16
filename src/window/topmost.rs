//! Always-on-top (`WS_EX_TOPMOST`) state of a window.

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{
    GWL_EXSTYLE, GetWindowLongW, HWND_NOTOPMOST, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOSIZE, SetWindowPos, WS_EX_TOPMOST,
};

/// Whether `window` is currently always-on-top.
pub fn is_topmost(window: HWND) -> bool {
    let extended_style = unsafe { GetWindowLongW(window, GWL_EXSTYLE) };
    (extended_style & WS_EX_TOPMOST.0 as i32) != 0
}

/// Makes `window` always-on-top and puts it at the top of the topmost band.
///
/// A window that is already topmost is simply moved back to the top of that
/// band, which is how the HUD climbs back above a window that covered it.
/// Nothing is moved, resized or focused.
pub fn make_topmost(window: HWND) -> Result<(), String> {
    apply_topmost(window, true)
}

/// Sends `window` back into the normal window order (no longer always-on-top).
/// Nothing is moved, resized or focused.
pub fn remove_topmost(window: HWND) -> Result<(), String> {
    apply_topmost(window, false)
}

/// Flips the always-on-top state and returns the new one (`true` = now
/// topmost, so calling it twice leaves the window as it was).
pub fn toggle_topmost(window: HWND) -> Result<bool, String> {
    let becomes_topmost = !is_topmost(window);
    apply_topmost(window, becomes_topmost)?;
    Ok(becomes_topmost)
}

/// The one `SetWindowPos` call both directions share: `enabled` picks between
/// "above all other windows" and "back into the normal window order".
fn apply_topmost(window: HWND, enabled: bool) -> Result<(), String> {
    let z_order_position = if enabled {
        HWND_TOPMOST
    } else {
        HWND_NOTOPMOST
    };

    unsafe {
        SetWindowPos(
            window,
            Some(z_order_position),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        )
    }
    .map_err(|e| format!("SetWindowPos failed: {e}"))
}
