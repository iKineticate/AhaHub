//! Window properties shared by the two overlay windows (HUD and keycast).
//!
//! Both are "desktop overlays": no taskbar button, no Alt-Tab entry, never
//! activated by clicks, always on top, fixed size, and hidden from screen
//! capture in release builds. Where each window *goes* is up to the window
//! itself — the HUD docks to the right edge, the keycast window does not.

use std::sync::Mutex;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
};
use windows::Win32::UI::Shell::{ITaskbarList, TaskbarList};
use windows::Win32::UI::WindowsAndMessaging::{
    CallWindowProcW, DefWindowProcW, GW_HWNDPREV, GWL_EXSTYLE, GWL_STYLE, GWLP_WNDPROC, GetWindow,
    GetWindowLongW, GetWindowRect, HWND_TOPMOST, IsIconic, IsWindowVisible, MA_NOACTIVATE,
    SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetWindowDisplayAffinity,
    SetWindowLongPtrW, SetWindowLongW, SetWindowPos, WDA_EXCLUDEFROMCAPTURE, WM_MOUSEACTIVATE,
    WM_NCDESTROY, WNDPROC, WS_BORDER, WS_CAPTION, WS_EX_APPWINDOW, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_MAXIMIZEBOX, WS_THICKFRAME,
};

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
        let ex_style = GetWindowLongW(window, GWL_EXSTYLE);
        SetWindowLongW(
            window,
            GWL_EXSTYLE,
            (ex_style & !(WS_EX_APPWINDOW.0 as i32))
                | WS_EX_TOOLWINDOW.0 as i32
                | WS_EX_NOACTIVATE.0 as i32,
        );

        // Plain styles: no caption, no resize frame, no maximize box. winit's
        // frameless window still carries WS_CAPTION | WS_BORDER (the frame is
        // removed in WM_NCCALCSIZE), so any frame recalculation or activation
        // brings the standard caption back. Clear them here, before the
        // SWP_FRAMECHANGED below, and verify the style actually took.
        let frame_mask = WS_CAPTION.0 as i32
            | WS_BORDER.0 as i32
            | WS_THICKFRAME.0 as i32
            | WS_MAXIMIZEBOX.0 as i32;
        let style = GetWindowLongW(window, GWL_STYLE);
        SetWindowLongW(window, GWL_STYLE, style & !frame_mask);
        let actual_style = GetWindowLongW(window, GWL_STYLE);
        if actual_style & frame_mask != 0 {
            log::error!("native window frame styles did not clear (style {actual_style:#010X})");
        }

        // A click must not activate the window: see `prevent_click_activation`.
        if let Err(e) = prevent_click_activation(window) {
            log::warn!("cannot make the window click-inactive: {e}");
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

/// Keeps a click on the window from activating it.
///
/// winit leaves `WM_MOUSEACTIVATE` to `DefWindowProc`, which activates the
/// window on a click even with `WS_EX_NOACTIVATE`: the click makes it the
/// thread's active window, and Windows then draws the window's caption (winit's
/// frameless window still carries the caption styles in `GWL_STYLE`). Answering
/// `MA_NOACTIVATE` keeps the mouse messages — the buttons still get their
/// clicks — and skips the activation, so no caption appears.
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

/// Forwards to the window's previous procedure, except for `WM_MOUSEACTIVATE`.
unsafe extern "system" fn window_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if message == WM_MOUSEACTIVATE {
        return LRESULT(MA_NOACTIVATE as isize);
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
