//! Maximising the focused window, and shrinking a maximised one back.

use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowRect, IsZoomed, SW_MAXIMIZE, SW_RESTORE, SWP_NOACTIVATE, SWP_NOZORDER, SetWindowPos,
    ShowWindow,
};

use super::size::{WindowSize, work_area_rect};

/// A maximised window shrinks to this fraction of its maximised size and is
/// centred on the work area.
const SHRUNK_SIZE: f32 = 0.8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MaximizeOutcome {
    SkippedFullscreen,
    Maximized,
    RestoredToShrunkWindow,
}

/// Maximises `window`, or shrinks it to 80% (centred) when it is maximised.
///
/// A window that fills the screen is left alone: there is nothing to maximise.
pub fn toggle(window: HWND) -> Result<MaximizeOutcome, String> {
    match WindowSize::from_window(window) {
        WindowSize::Fullscreen => Ok(MaximizeOutcome::SkippedFullscreen),
        WindowSize::Normal => {
            // SW_MAXIMIZE also restores a minimised window, and fills only the
            // monitor's work area (the taskbar stays visible).
            let _ = unsafe { ShowWindow(window, SW_MAXIMIZE) };
            // `IsZoomed` rather than the geometry classification: on a monitor
            // whose work area is the whole monitor the maximised window would
            // classify as fullscreen.
            if unsafe { IsZoomed(window) }.as_bool() {
                Ok(MaximizeOutcome::Maximized)
            } else {
                Err("the window cannot be maximised".into())
            }
        }
        WindowSize::Maximized => {
            shrink_to_eighty_percent(window)?;
            Ok(MaximizeOutcome::RestoredToShrunkWindow)
        }
    }
}

/// Restores `window` from maximised and puts it at 80% of its maximised size,
/// centred on the monitor's work area.
fn shrink_to_eighty_percent(window: HWND) -> Result<(), String> {
    let mut maximized_rect = RECT::default();
    unsafe { GetWindowRect(window, &mut maximized_rect) }
        .map_err(|error| format!("GetWindowRect failed: {error}"))?;
    let work_area = work_area_rect(window).ok_or("cannot find the window's monitor")?;

    let width = ((maximized_rect.right - maximized_rect.left) as f32 * SHRUNK_SIZE).round() as i32;
    let height = ((maximized_rect.bottom - maximized_rect.top) as f32 * SHRUNK_SIZE).round() as i32;
    let left = work_area.left + (work_area.right - work_area.left - width) / 2;
    let top = work_area.top + (work_area.bottom - work_area.top - height) / 2;

    // A maximised window cannot be resized; restore it first, then place it.
    let _ = unsafe { ShowWindow(window, SW_RESTORE) };
    unsafe {
        SetWindowPos(
            window,
            None,
            left,
            top,
            width,
            height,
            SWP_NOZORDER | SWP_NOACTIVATE,
        )
    }
    .map_err(|error| format!("SetWindowPos failed: {error}"))
}
