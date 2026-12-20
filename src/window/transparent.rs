//! Cycling the focused window's opacity.

use windows::Win32::Foundation::{COLORREF, HWND};
use windows::Win32::UI::WindowsAndMessaging::{
    GetLayeredWindowAttributes, LAYERED_WINDOW_ATTRIBUTES_FLAGS, LWA_ALPHA,
    SetLayeredWindowAttributes,
};

use super::layered;

/// Fully opaque, in the alpha units layered windows use.
const OPAQUE: u8 = 255;

/// Whether `SetLayeredWindowAttributes` is safe for the window as it is.
///
/// A window that already has `WS_EX_LAYERED` but fails
/// `GetLayeredWindowAttributes` was set up with `UpdateLayeredWindow`
/// (per-pixel alpha). Calling `SetLayeredWindowAttributes` on it would make
/// its own `UpdateLayeredWindow` calls fail until the style is cleared and set
/// again — so such windows keep their opacity untouched.
pub(super) fn can_set_alpha(window: HWND) -> bool {
    if !layered::has(window) {
        // This module adds WS_EX_LAYERED itself and owns it.
        return true;
    }
    let mut color_key = COLORREF(0);
    let mut alpha = OPAQUE;
    let mut flags = LAYERED_WINDOW_ATTRIBUTES_FLAGS(0);
    unsafe {
        GetLayeredWindowAttributes(
            window,
            Some(&mut color_key),
            Some(&mut alpha),
            Some(&mut flags),
        )
        .is_ok()
    }
}

/// Advances `window`'s opacity one step: 100% → the configured first step →
/// the configured second step → 100%, and returns the new alpha.
///
/// The current step is read back from the window (`GetLayeredWindowAttributes`),
/// so a window another tool made translucent — or one an earlier click faded —
/// continues the cycle instead of restarting it.
pub fn cycle(window: HWND) -> Result<u8, String> {
    if !can_set_alpha(window) {
        return Err(
            "the window uses per-pixel layered rendering; its opacity is left unchanged".into(),
        );
    }
    let current = alpha_of(window);
    let next = next_opacity(current);
    set_alpha(window, next)?;
    Ok(next)
}

/// The cycle thresholds come from the settings: anything above the first step
/// goes to the first step, anything above the second goes to the second, and
/// the rest goes back to fully opaque.
fn next_opacity(current: u8) -> u8 {
    let settings = crate::settings::config::get().window;
    let high = crate::settings::config::alpha_from_percent(settings.transparency_high);
    let low = crate::settings::config::alpha_from_percent(settings.transparency_low);
    if current > high {
        high
    } else if current > low {
        low
    } else {
        OPAQUE
    }
}

/// The window's alpha. A window that is not layered, or only uses a colour key,
/// is opaque.
pub(super) fn alpha_of(window: HWND) -> u8 {
    if !layered::has(window) {
        return OPAQUE;
    }
    let mut color_key = COLORREF(0);
    let mut alpha = OPAQUE;
    let mut flags = LAYERED_WINDOW_ATTRIBUTES_FLAGS(0);
    let has_alpha = unsafe {
        GetLayeredWindowAttributes(
            window,
            Some(&mut color_key),
            Some(&mut alpha),
            Some(&mut flags),
        )
        .is_ok()
            && flags.0 & LWA_ALPHA.0 != 0
    };
    if has_alpha { alpha } else { OPAQUE }
}

pub(super) fn set_alpha(window: HWND, alpha: u8) -> Result<(), String> {
    if !can_set_alpha(window) {
        return Err(
            "the window uses per-pixel layered rendering; its opacity is left unchanged".into(),
        );
    }
    if alpha == OPAQUE {
        if !layered::has(window) {
            return Ok(());
        }
        // Reset the alpha first so the window never shows through with a stale
        // translucency while its style is being removed.
        let (color_key, flags) = layered_attributes(window);
        unsafe { SetLayeredWindowAttributes(window, color_key, OPAQUE, flags_with_alpha(flags)) }
            .map_err(|error| format!("SetLayeredWindowAttributes failed: {error}"))?;
        layered::release_if_unused(window);
        return Ok(());
    }

    let added_layered = layered::add_if_missing(window);
    // Keep a colour key the window already used; only the alpha is ours.
    let (color_key, flags) = layered_attributes(window);
    match unsafe { SetLayeredWindowAttributes(window, color_key, alpha, flags_with_alpha(flags)) } {
        Ok(()) => Ok(()),
        Err(error) => {
            if added_layered {
                // The style was ours: do not leave it behind when the window
                // refused the alpha.
                layered::release_if_unused(window);
            }
            Err(format!("SetLayeredWindowAttributes failed: {error}"))
        }
    }
}

/// The colour key and flags a layered window already has.
fn layered_attributes(window: HWND) -> (COLORREF, LAYERED_WINDOW_ATTRIBUTES_FLAGS) {
    let mut color_key = COLORREF(0);
    let mut alpha = OPAQUE;
    let mut flags = LAYERED_WINDOW_ATTRIBUTES_FLAGS(0);
    if unsafe {
        GetLayeredWindowAttributes(
            window,
            Some(&mut color_key),
            Some(&mut alpha),
            Some(&mut flags),
        )
    }
    .is_ok()
    {
        (color_key, flags)
    } else {
        (COLORREF(0), LAYERED_WINDOW_ATTRIBUTES_FLAGS(0))
    }
}

fn flags_with_alpha(flags: LAYERED_WINDOW_ATTRIBUTES_FLAGS) -> LAYERED_WINDOW_ATTRIBUTES_FLAGS {
    LAYERED_WINDOW_ATTRIBUTES_FLAGS(flags.0 | LWA_ALPHA.0)
}
