//! Overlay mode: one window at most, click-through, translucent, topmost.

use std::sync::Mutex;

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::IsWindow;

use super::{click_through, topmost, transparent};

/// The opacity an overlay window gets, from the settings.
fn overlay_alpha() -> u8 {
    let settings = crate::settings::config::get().window;
    crate::settings::config::alpha_from_percent(settings.overlay_opacity)
}

/// What [`enter`] and [`leave`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverlayOutcome {
    /// The window became the overlay window.
    Entered,
    /// The overlay window left overlay mode.
    Left,
}

/// The overlay window and what entering overlay mode changed on it, so leaving
/// can put it back the way it was.
struct Overlay {
    window: isize,
    /// The process that owns the window. A handle value can be reused by a new
    /// window once this one is destroyed, so restoring checks it again.
    process_id: Option<u32>,
    previous_alpha: u8,
    /// The opacity overlay mode applied, so leaving knows what to undo even if
    /// the setting changed while the window was in overlay mode. `None` when
    /// the window uses per-pixel layered rendering: its opacity was left alone.
    applied_alpha: Option<u8>,
    /// Whether *we* added `WS_EX_TRANSPARENT`. A window another tool made
    /// click-through keeps that style after leaving overlay mode.
    transparent_added: bool,
    /// Whether *we* made the window topmost. A window that was already topmost
    /// (e.g. pinned with the Top row) keeps that state and its border.
    topmost_added: bool,
}

/// The one window in overlay mode, if any.
static ACTIVE: Mutex<Option<Overlay>> = Mutex::new(None);

/// Puts `window` into overlay mode. There is at most one overlay window: a
/// second window cannot become click-through while another still is.
pub fn enter(window: HWND) -> Result<(), String> {
    let mut active = ACTIVE.lock().map_err(|_| "overlay state is poisoned")?;
    if let Some(previous) = active.as_ref() {
        return Err(format!(
            "another window is already in overlay mode (0x{:X})",
            previous.window
        ));
    }

    let previous_alpha = transparent::alpha_of(window);
    let topmost_added = !topmost::is_topmost(window);
    let applied_alpha = if transparent::can_set_alpha(window) {
        Some(overlay_alpha())
    } else {
        // A per-pixel layered window: changing its opacity with
        // SetLayeredWindowAttributes would break its own rendering, so leave
        // the opacity alone and keep only the click-through and topmost parts.
        log::warn!(
            "overlay mode: the window uses per-pixel layered rendering; its opacity is left unchanged"
        );
        None
    };
    let transparent_added = !click_through::has_transparent(window);
    let overlay = Overlay {
        window: window.0 as isize,
        process_id: super::process_id(window),
        previous_alpha,
        applied_alpha,
        transparent_added,
        topmost_added,
    };
    if let Err(error) = apply(window, topmost_added, applied_alpha) {
        // Undo the part that did apply. A half-entered window must not stay
        // click-through untracked, or the next press would create a second
        // click-through window.
        restore(&overlay);
        return Err(error);
    }
    *active = Some(overlay);
    Ok(())
}

/// Leaves overlay mode whatever has the focus, restoring the overlay window.
/// Returns whether a window was in overlay mode.
pub fn leave() -> bool {
    let previous = ACTIVE.lock().ok().and_then(|mut active| active.take());
    match previous {
        Some(overlay) => {
            restore(&overlay);
            true
        }
        None => false,
    }
}

/// Whether `window` is the window currently in overlay mode.
pub fn is_active(window: HWND) -> bool {
    ACTIVE
        .lock()
        .map(|active| {
            active
                .as_ref()
                .is_some_and(|overlay| overlay.window == window.0 as isize)
        })
        .unwrap_or(false)
}

fn apply(window: HWND, make_topmost: bool, alpha: Option<u8>) -> Result<(), String> {
    // Click-through first: it adds WS_EX_LAYERED when needed, and the opacity
    // below then sets the alpha on the layered window.
    click_through::add(window)?;
    if let Some(alpha) = alpha {
        transparent::set_alpha(window, alpha)?;
    }
    if make_topmost {
        // The topmost border is only attached by the Top row; overlay mode
        // stays topmost without one.
        topmost::make_topmost(window)?;
    }
    Ok(())
}

fn restore(overlay: &Overlay) {
    let window = HWND(overlay.window as *mut core::ffi::c_void);
    if !unsafe { IsWindow(Some(window)).as_bool() }
        || super::process_id(window) != overlay.process_id
    {
        return;
    }
    if overlay.transparent_added {
        click_through::remove(window);
    }
    // Only undo the opacity overlay mode set. A Transparent press while in
    // overlay mode changed it on purpose and keeps its own value.
    if let Some(applied_alpha) = overlay.applied_alpha {
        if transparent::alpha_of(window) == applied_alpha {
            let _ = transparent::set_alpha(window, overlay.previous_alpha);
        }
    }
    if overlay.topmost_added {
        let _ = topmost::remove_topmost(window);
    }
}
