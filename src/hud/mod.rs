//! The HUD: a column of buttons docked to the right edge of the screen.
//!
//! `buttons` / `glow` / `rows` / `region` / `wiring` describe what the column
//! contains and how Slint's layout maps to it; `flow` drives the background
//! animation clocks, and `actions` performs what a clicked row does. The
//! functions below place its window. The window *properties* it shares with
//! the keycast window (tool window, never activated, always on top) live in
//! [`crate::window::overlay_window`].

pub mod actions;
mod buttons;
pub(crate) mod flow;
pub(crate) mod glow;
pub mod region;
mod rows;
pub(crate) mod wiring;

pub use buttons::{Action, ButtonDef, ButtonId, sorted_buttons};
pub use glow::make_glow_mask;
pub use rows::to_row;

use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_UNAWARE, GetAwarenessFromDpiAwarenessContext, GetDpiForSystem, GetDpiForWindow,
    GetThreadDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetSystemMetrics, GetWindowRect, HWND_TOPMOST, SM_CXSCREEN, SM_CYSCREEN, SWP_NOACTIVATE,
    SWP_NOSIZE, SetWindowPos,
};

/// Docks the window to the right edge of the primary screen, vertically centred.
/// `margin` is in logical pixels and is scaled by the window's DPI here; the
/// Win32 coordinates below are physical pixels, like `SetWindowPos` expects.
pub fn dock_right(hud_window: HWND, margin: i32) -> Result<(), String> {
    if place_right(hud_window, margin)? {
        log::info!("Overlay docked to the right edge of the screen.");
    }
    Ok(())
}

/// Idempotent variant for the periodic watchdog: the window is moved back into
/// place after a size change. `margin` is in logical pixels, like [`dock_right`].
pub fn ensure_docked(hud_window: HWND, margin: i32) -> Result<(), String> {
    if place_right(hud_window, margin)? {
        log::debug!("Overlay re-docked after a size change.");
    }
    Ok(())
}

/// The DPI scale factor (1.0 at 96 DPI) of the window's monitor.
pub fn dpi_scale(window: HWND) -> f32 {
    unsafe { GetDpiForWindow(window) as f32 / 96.0 }
}

/// The system DPI scale factor (1.0 at 96 DPI): the scale of the primary
/// monitor, which is where the HUD window is created.
pub fn system_dpi_scale() -> f32 {
    unsafe { GetDpiForSystem() as f32 / 96.0 }
}

/// The primary screen size in physical pixels. `GetSystemMetrics` reports
/// logical pixels while the calling thread is not DPI aware, so those are
/// scaled by the system DPI; an aware thread already gets physical pixels.
pub fn primary_screen_size() -> (i32, i32) {
    unsafe {
        let scale = system_dpi_scale();
        let awareness = GetAwarenessFromDpiAwarenessContext(GetThreadDpiAwarenessContext());
        let to_physical = if awareness == DPI_AWARENESS_UNAWARE {
            scale
        } else {
            1.0
        };
        (
            (GetSystemMetrics(SM_CXSCREEN) as f32 * to_physical).round() as i32,
            (GetSystemMetrics(SM_CYSCREEN) as f32 * to_physical).round() as i32,
        )
    }
}

/// The docked top-left corner (physical pixels) of a window on the primary
/// screen: right-aligned with a margin of `margin_logical` logical pixels
/// (scaled by `scale`), vertically centred.
pub fn docked_position(
    window_width: i32,
    window_height: i32,
    margin_logical: i32,
    scale: f32,
) -> (i32, i32) {
    unsafe {
        let margin = (margin_logical as f32 * scale).round() as i32;
        let screen_width = GetSystemMetrics(SM_CXSCREEN);
        let screen_height = GetSystemMetrics(SM_CYSCREEN);
        (
            screen_width - window_width - margin,
            (screen_height - window_height) / 2,
        )
    }
}

/// Moves the window to its docked position. Returns whether it actually moved
/// (false when it is already in place).
fn place_right(hud_window: HWND, margin_logical: i32) -> Result<bool, String> {
    unsafe {
        let mut window_rect = RECT::default();
        GetWindowRect(hud_window, &mut window_rect)
            .map_err(|e| format!("GetWindowRect failed: {e}"))?;
        let window_width = window_rect.right - window_rect.left;
        let window_height = window_rect.bottom - window_rect.top;

        let (target_x, target_y) = docked_position(
            window_width,
            window_height,
            margin_logical,
            dpi_scale(hud_window),
        );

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
