//! Window properties shared by the two overlay windows (HUD and keycast).
//!
//! Both are "desktop overlays": no taskbar button, no Alt-Tab entry, never
//! activated by clicks, always on top, fixed size, and hidden from screen
//! capture in release builds. Where each window *goes* is up to the window
//! itself — the HUD docks to the right edge, the keycast window does not.

use std::sync::Mutex;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DWMNCRP_DISABLED, DWMWA_CLOAKED, DWMWA_NCRENDERING_POLICY, DwmGetWindowAttribute,
    DwmSetWindowAttribute,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
};
use windows::Win32::UI::Shell::{ITaskbarList, TaskbarList};
use windows::Win32::UI::WindowsAndMessaging::{
    CallWindowProcW, DefWindowProcW, GW_HWNDPREV, GWL_EXSTYLE, GWL_STYLE, GWLP_WNDPROC, GetWindow,
    GetWindowLongW, GetWindowRect, HWND_TOPMOST, IsIconic, IsWindowVisible, MA_NOACTIVATE,
    STYLESTRUCT, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SetWindowDisplayAffinity, SetWindowLongPtrW, SetWindowLongW, SetWindowPos,
    WDA_EXCLUDEFROMCAPTURE, WM_MOUSEACTIVATE, WM_NCACTIVATE, WM_NCDESTROY, WM_STYLECHANGING,
    WNDPROC, WS_BORDER, WS_CAPTION, WS_EX_APPWINDOW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_MAXIMIZEBOX, WS_THICKFRAME,
};

/// Native caption/frame style bits. winit always puts these on top-level
/// windows (even with decorations disabled) and `WindowFlags::apply_diff` can
/// write them back when any window flag changes. Strip them at startup and
/// again from every `WM_STYLECHANGING`.
const NATIVE_FRAME_STYLES: u32 =
    WS_CAPTION.0 as u32 | WS_BORDER.0 as u32 | WS_THICKFRAME.0 as u32 | WS_MAXIMIZEBOX.0 as u32;

/// Extended styles that keep the overlay out of Alt-Tab/taskbar and inactive.
const OVERLAY_EX_STYLES: u32 = WS_EX_TOOLWINDOW.0 as u32 | WS_EX_NOACTIVATE.0 as u32;

/// winit adds this to force a taskbar button; a tool window overrides it, but
/// leaving it on makes the taskbar button come back on some shell paths.
const APPWINDOW_EX_STYLE: u32 = WS_EX_APPWINDOW.0 as u32;

fn without_native_frame(style: u32) -> u32 {
    style & !NATIVE_FRAME_STYLES
}

fn with_overlay_ex_style(ex_style: u32) -> u32 {
    (ex_style & !APPWINDOW_EX_STYLE) | OVERLAY_EX_STYLES
}

/// Turns the window into a desktop overlay: no taskbar button, no Alt-Tab
/// entry, never activated by clicks, always top-most, fixed size, and (release
/// builds only) hidden from screen capture.
///
/// Transparency is not handled here: the Slint window sets
/// `background: transparent`, which the winit backend turns into a transparent
/// (blur-behind) window.
pub fn make_overlay(window: HWND) -> Result<(), String> {
    unsafe {
        // Extended styles: tool window (keeps it out of Alt-Tab and the
        // taskbar) and no activation (clicks must not pull focus away from the
        // game/app). The windowing backend sets WS_EX_APPWINDOW to force a
        // taskbar button, so drop that flag — otherwise the tool-window style
        // is overridden.
        let ex_style = GetWindowLongW(window, GWL_EXSTYLE) as u32;
        SetWindowLongW(window, GWL_EXSTYLE, with_overlay_ex_style(ex_style) as i32);

        // Plain styles: no caption, no resize frame, no maximize box. winit's
        // frameless window still carries WS_CAPTION | WS_BORDER (the frame is
        // removed in WM_NCCALCSIZE), so any frame recalculation or activation
        // brings the standard caption back. Clear them here, before the
        // SWP_FRAMECHANGED below, and verify the style actually took.
        let style = GetWindowLongW(window, GWL_STYLE) as u32;
        SetWindowLongW(window, GWL_STYLE, without_native_frame(style) as i32);
        let actual_style = GetWindowLongW(window, GWL_STYLE) as u32;
        if actual_style & NATIVE_FRAME_STYLES != 0 {
            log::error!("native window frame styles did not clear (style {actual_style:#010X})");
        }

        // A click must not activate the window: see `prevent_click_activation`.
        if let Err(e) = prevent_click_activation(window) {
            log::warn!("cannot make the window click-inactive: {e}");
        }

        // winit keeps WS_CAPTION around for the system drop shadow; DWM can
        // therefore still retain or draw a non-client frame around activation.
        // Disable DWM's non-client rendering for this overlay entirely.
        let nc_policy = DWMNCRP_DISABLED;
        if let Err(e) = DwmSetWindowAttribute(
            window,
            DWMWA_NCRENDERING_POLICY,
            &nc_policy as *const _ as *const core::ffi::c_void,
            std::mem::size_of_val(&nc_policy) as u32,
        ) {
            log::warn!("cannot disable DWM non-client rendering: {e}");
        }

        // Flush the style changes, keep it top-most, don't activate it.
        SetWindowPos(
            window,
            Some(HWND_TOPMOST),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        )
        .map_err(|e| format!("SetWindowPos failed: {e}"))?;

        // WS_EX_TOOLWINDOW does not remove a taskbar button that the window
        // already created when it was shown, so delete the entry explicitly.
        if let Err(e) = remove_taskbar_button(window) {
            log::warn!("taskbar entry removal failed: {e}");
        }

        // Keep the overlay out of screenshots and screen recordings. Only in
        // release builds: a debug build stays capturable so the UI can be
        // inspected while iterating on it.
        if !cfg!(debug_assertions)
            && let Err(e) = SetWindowDisplayAffinity(window, WDA_EXCLUDEFROMCAPTURE)
        {
            log::warn!("content protection unavailable: {e}");
        }
    }

    log::info!("Overlay window properties applied (skip-taskbar, fixed size).");
    Ok(())
}

/// The window procedures that [`prevent_click_activation`] replaced, keyed by
/// window handle.
static PREVIOUS_WNDPROCS: Mutex<Vec<(isize, isize)>> = Mutex::new(Vec::new());

/// Installs the window-procedure guard that keeps the overlay captionless.
///
/// winit leaves `WM_MOUSEACTIVATE` to `DefWindowProc`, which activates the
/// window on a click even with `WS_EX_NOACTIVATE`: the click makes it the
/// thread's active window, and Windows then draws the window's caption (winit's
/// frameless window still carries the caption styles in `GWL_STYLE`). Answering
/// `MA_NOACTIVATE` keeps the mouse messages — the buttons still get their
/// clicks — and skips the activation.
///
/// Two later routes can bring the native frame back as well:
/// - `WM_NCACTIVATE`: activation paints non-client chrome through
///   `DefWindowProc`. Claim the message handled and fail to forward it.
/// - `WM_STYLECHANGING`: winit's `WindowFlags::apply_diff` rewrites the full
///   window style when any flag changes (position, visibility, DPI, etc.),
///   putting `WS_CAPTION | WS_BORDER` back and dropping our
///   `WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW`. Filter the proposed style before
///   it is committed.
pub fn prevent_click_activation(window: HWND) -> Result<(), String> {
    unsafe {
        let previous = SetWindowLongPtrW(
            window,
            GWLP_WNDPROC,
            window_proc as *const () as usize as isize,
        );
        if previous == 0 {
            return Err("SetWindowLongPtrW(GWLP_WNDPROC) failed".into());
        }
        PREVIOUS_WNDPROCS
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push((window.0 as isize, previous));
    }
    Ok(())
}

/// Forwards to the window's previous procedure, except for the caption and
/// click-activation messages handled in [`prevent_click_activation`].
unsafe extern "system" fn window_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_NCACTIVATE => return LRESULT(1),
        WM_STYLECHANGING => {
            if lparam.0 != 0 {
                let style_change = lparam.0 as *mut STYLESTRUCT;
                if !style_change.is_null() {
                    let style_change = unsafe { &mut *style_change };
                    let kind = wparam.0 as i32;
                    if kind == GWL_STYLE.0 {
                        style_change.styleNew = without_native_frame(style_change.styleNew);
                    } else if kind == GWL_EXSTYLE.0 {
                        style_change.styleNew = with_overlay_ex_style(style_change.styleNew);
                    }
                }
            }
            return LRESULT(0);
        }
        _ => {}
    }
    let previous = PREVIOUS_WNDPROCS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .find(|(handle, _)| *handle == window.0 as isize)
        .map(|(_, previous)| *previous);
    let result = match previous {
        Some(previous) => {
            // SAFETY: the stored value is the procedure that was installed on
            // this window before the subclass; it is called with the original
            // arguments and signature.
            let original: WNDPROC = unsafe { std::mem::transmute(previous) };
            unsafe { CallWindowProcW(original, window, message, wparam, lparam) }
        }
        None => unsafe { DefWindowProcW(window, message, wparam, lparam) },
    };
    if message == WM_NCDESTROY {
        // The window is gone: drop its record (and the previous procedure kept
        // with it) instead of keeping one entry per window ever subclassed.
        PREVIOUS_WNDPROCS
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|(handle, _)| *handle != window.0 as isize);
    }
    result
}

/// Keeps `window` on top: raises it back to the top of the topmost band when
/// something covers it.
///
/// Another window can be raised above an overlay at any time (a game going
/// fullscreen, a window that was just pinned), which would make it unusable.
/// Probing first matters: SetWindowPos costs ~250 us because it re-orders the
/// window, while the probe is ~3 us.
pub fn keep_on_top(window: HWND) -> Result<(), String> {
    if is_covered(window)? {
        super::topmost::make_topmost(window)?;
    }
    Ok(())
}

/// Whether any window sits above `window` at its own centre.
///
/// Walks the z-order instead of using `WindowFromPoint`: `WindowFromPoint`
/// skips `WS_EX_TRANSPARENT` windows, so a click-through overlay window placed
/// above the HUD would be invisible to it and the HUD would stay covered.
fn is_covered(window: HWND) -> Result<bool, String> {
    let mut rect = RECT::default();
    unsafe { GetWindowRect(window, &mut rect) }
        .map_err(|e| format!("GetWindowRect failed: {e}"))?;

    let centre = POINT {
        x: rect.left + (rect.right - rect.left) / 2,
        y: rect.top + (rect.bottom - rect.top) / 2,
    };

    let mut above = unsafe { GetWindow(window, GW_HWNDPREV) };
    while let Ok(candidate) = above {
        if shows_over(candidate, centre) {
            return Ok(true);
        }
        above = unsafe { GetWindow(candidate, GW_HWNDPREV) };
    }
    Ok(false)
}

/// Whether `candidate` is on screen (visible, not minimised, not cloaked) and
/// its rectangle contains `point`.
fn shows_over(candidate: HWND, point: POINT) -> bool {
    if !unsafe { IsWindowVisible(candidate) }.as_bool() || unsafe { IsIconic(candidate) }.as_bool()
    {
        return false;
    }
    let mut cloaked: u32 = 0;
    if unsafe {
        DwmGetWindowAttribute(
            candidate,
            DWMWA_CLOAKED,
            &mut cloaked as *mut u32 as *mut _,
            std::mem::size_of::<u32>() as u32,
        )
    }
    .is_ok()
        && cloaked != 0
    {
        return false;
    }

    let mut rect = RECT::default();
    if unsafe { GetWindowRect(candidate, &mut rect) }.is_err() {
        return false;
    }
    point.x >= rect.left && point.x < rect.right && point.y >= rect.top && point.y < rect.bottom
}

/// Removes the window's taskbar button via `ITaskbarList::DeleteTab`.
fn remove_taskbar_button(window: HWND) -> windows::core::Result<()> {
    unsafe {
        // The windowing backend usually initialises COM already; S_FALSE and
        // RPC_E_CHANGED_MODE are both harmless for a TaskbarList instance.
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);

        let taskbar: ITaskbarList = CoCreateInstance(&TaskbarList, None, CLSCTX_ALL)?;
        taskbar.HrInit()?;
        taskbar.DeleteTab(window)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlay_style_guards_strip_native_chrome_and_restore_overlay_bits() {
        let style = NATIVE_FRAME_STYLES | 0x1000_0000 | 0x0000_0008;
        let guarded = without_native_frame(style);
        assert_eq!(guarded & NATIVE_FRAME_STYLES, 0);
        assert_eq!(guarded & (0x1000_0000 | 0x0000_0008), 0x1000_0008);

        let ex_style = APPWINDOW_EX_STYLE | 0x0000_0100;
        let guarded = with_overlay_ex_style(ex_style);
        assert_eq!(guarded & APPWINDOW_EX_STYLE, 0);
        assert_eq!(guarded & OVERLAY_EX_STYLES, OVERLAY_EX_STYLES);
        assert_eq!(guarded & 0x0000_0100, 0x0000_0100);
    }
}
