//! Mouse click-through: `WS_EX_LAYERED | WS_EX_TRANSPARENT` on a window.

use windows::Win32::Foundation::{COLORREF, HWND};
use windows::Win32::UI::WindowsAndMessaging::{
    GWL_EXSTYLE, GetWindowLongPtrW, LWA_ALPHA, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOSIZE, SWP_NOZORDER, SetLayeredWindowAttributes, SetWindowLongPtrW, SetWindowPos,
    WS_EX_LAYERED, WS_EX_TRANSPARENT,
};

use super::layered;

/// Whether the window currently passes the mouse through: it has both
/// `WS_EX_LAYERED` and `WS_EX_TRANSPARENT`. Read from the style, so it is also
/// true for a window another tool made click-through.
pub fn is_click_through(window: HWND) -> bool {
    let style = ex_style(window);
    style & WS_EX_LAYERED.0 != 0 && style & WS_EX_TRANSPARENT.0 != 0
}

/// Whether the window's style has `WS_EX_TRANSPARENT`, whether the HUD added it
/// or someone else did. Read before adding it so only our own flag is removed
/// again.
pub fn has_transparent(window: HWND) -> bool {
    ex_style(window) & WS_EX_TRANSPARENT.0 != 0
}

/// Makes `window` pass the mouse through. Adds `WS_EX_LAYERED` when the window
/// lacks it; the alpha is left at 255 (opaque) unless the caller changes it
/// afterwards.
pub fn add(window: HWND) -> Result<(), String> {
    unsafe {
        let added_layered = layered::add_if_missing(window);
        SetWindowLongPtrW(
            window,
            GWL_EXSTYLE,
            (ex_style(window) | WS_EX_TRANSPARENT.0) as isize,
        );
        if added_layered {
            // A layered window needs its alpha set; 255 keeps it opaque.
            SetLayeredWindowAttributes(window, COLORREF(0), 255, LWA_ALPHA)
                .map_err(|error| format!("SetLayeredWindowAttributes failed: {error}"))?;
        }
        refresh_frame(window);
        if is_click_through(window) {
            Ok(())
        } else {
            Err("the window did not accept the click-through style".into())
        }
    }
}

/// Makes `window` receive the mouse again. `WS_EX_LAYERED` is released when it
/// was only needed for the click-through.
pub fn remove(window: HWND) {
    unsafe {
        SetWindowLongPtrW(
            window,
            GWL_EXSTYLE,
            (ex_style(window) & !WS_EX_TRANSPARENT.0) as isize,
        );
    }
    refresh_frame(window);
    layered::release_if_unused(window);
}

fn ex_style(window: HWND) -> u32 {
    unsafe { GetWindowLongPtrW(window, GWL_EXSTYLE) as u32 }
}

/// Style changes only take effect once the window manager redraws the frame.
fn refresh_frame(window: HWND) {
    unsafe {
        let _ = SetWindowPos(
            window,
            None,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
    }
}
