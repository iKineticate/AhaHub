//! The HUD: a column of buttons docked to the right edge of the screen.
//!
//! `buttons` / `glow` / `rows` describe what the column contains; the functions
//! below place its window. The window *properties* it shares with the keycast
//! window (tool window, never activated, always on top) live in
//! [`crate::window::overlay`].

mod buttons;
mod glow;
mod rows;

pub use buttons::{Action, ButtonDef, ButtonId, sorted_buttons};
pub use glow::make_glow_mask;
pub use rows::to_row;

use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::UI::WindowsAndMessaging::{
    GetSystemMetrics, GetWindowRect, HWND_TOPMOST, SM_CXSCREEN, SM_CYSCREEN, SWP_NOACTIVATE,
    SWP_NOSIZE, SetWindowPos,
};

/// Docks the window to the right edge of the primary screen, vertically centred.
/// Coordinates are physical pixels, like `SetWindowPos` expects.
pub fn dock_right(hud_window: HWND, margin: i32) -> Result<(), String> {
    if place_right(hud_window, margin)? {
        log::info!("Overlay docked to the right edge of the screen.");
    }
    Ok(())
}

/// Idempotent variant for the periodic watchdog: the window is moved back into
/// place after a size change.
pub fn ensure_docked(hud_window: HWND, margin: i32) -> Result<(), String> {
    if place_right(hud_window, margin)? {
        log::debug!("Overlay re-docked after a size change.");
    }
    Ok(())
}

/// Moves the window to its docked position. Returns whether it actually moved
/// (false when it is already in place).
fn place_right(hud_window: HWND, margin: i32) -> Result<bool, String> {
    unsafe {
        let mut window_rect = RECT::default();
        GetWindowRect(hud_window, &mut window_rect)
            .map_err(|e| format!("GetWindowRect failed: {e}"))?;
        let window_width = window_rect.right - window_rect.left;
        let window_height = window_rect.bottom - window_rect.top;

        let screen_width = GetSystemMetrics(SM_CXSCREEN);
        let screen_height = GetSystemMetrics(SM_CYSCREEN);

        let target_x = screen_width - window_width - margin;
        let target_y = (screen_height - window_height) / 2;

        // Already in place (e.g. a periodic re-dock check): nothing to do.
        if window_rect.left == target_x && window_rect.top == target_y {
            return Ok(false);
        }

        SetWindowPos(
            hud_window,
            Some(HWND_TOPMOST),
            target_x,
            target_y,
            0,
            0,
            SWP_NOSIZE | SWP_NOACTIVATE,
        )
        .map_err(|e| format!("SetWindowPos failed: {e}"))?;
    }

    Ok(true)
}
