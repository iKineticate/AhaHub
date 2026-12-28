//! The border window itself: a layered, click-through popup that never takes
//! focus and never appears in the taskbar.

use windows::Win32::Foundation::{
    ERROR_CLASS_ALREADY_EXISTS, GetLastError, HWND, LPARAM, LRESULT, WPARAM,
};
use windows::Win32::Graphics::Gdi::{
    CombineRgn, CreateRectRgn, CreateRoundRectRgn, DeleteObject, OffsetRgn, RGN_AND, RGN_DIFF,
    RGN_ERROR, SetWindowRgn, ValidateRect,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, HTTRANSPARENT, RegisterClassW, SW_SHOWNOACTIVATE, ShowWindow,
    WM_ERASEBKGND, WM_NCHITTEST, WM_PAINT, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT, WS_POPUP,
};
use windows::core::{Error, PCWSTR, Result, w};

const CLASS_NAME: PCWSTR = w!("AhahubBorderWindow");

/// Registers the border window class. Call once per border thread.
pub fn register_class() -> Result<()> {
    unsafe {
        let class = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: GetModuleHandleW(None)?.into(),
            lpszClassName: CLASS_NAME,
            ..Default::default()
        };
        if RegisterClassW(&class) == 0 {
            // Window classes are process-global and are never unregistered
            // here: when the border thread exits (idle, or after an early
            // failure) and a later attach restarts it, the class already
            // exists. That is success, not an error.
            if GetLastError() != ERROR_CLASS_ALREADY_EXISTS {
                return Err(Error::from_thread());
            }
        }
    }
    Ok(())
}

/// Creates the (initially hidden) border window. It is layered but has no
/// content yet: `render::Renderer::present` uploads the per-pixel alpha bitmap.
pub fn create() -> Result<HWND> {
    let window = unsafe {
        CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            CLASS_NAME,
            w!(""),
            WS_POPUP,
            0,
            0,
            1,
            1,
            None,
            None,
            Some(GetModuleHandleW(None)?.into()),
            None,
        )?
    };
    Ok(window)
}

/// Shows the border without activating it.
pub fn show(window: HWND) {
    unsafe {
        let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
    }
}

/// Clips one band window to the part of the rounded ring inside its rectangle.
/// The region has to match the painted shape exactly: any wider leaves unpainted
/// pixels that show the render target's black, any narrower cuts the ring's
/// antialiased outer edge. `band` and the ring size are in full-ring coordinates;
/// the region is translated to the band's own window coordinates. `radius` is
/// the effective (already clamped) corner radius the ring is drawn with.
pub fn apply_band_region(
    window: HWND,
    band: super::BandRect,
    ring_width: i32,
    ring_height: i32,
    hole_inset: i32,
    radius: i32,
) -> Result<()> {
    if ring_width <= 0 || ring_height <= 0 || band.width <= 0 || band.height <= 0 {
        return Ok(());
    }
    unsafe {
        // One pixel of slack outside the ring keeps its antialiased edge.
        let outer_radius = radius + 1;
        let outer = CreateRoundRectRgn(
            -1,
            -1,
            ring_width + 1,
            ring_height + 1,
            outer_radius * 2,
            outer_radius * 2,
        );
        if outer.is_invalid() {
            return Err(Error::from_thread());
        }
        let hole_radius = (radius - hole_inset).max(0) * 2;
        let inner = CreateRoundRectRgn(
            hole_inset,
            hole_inset,
            ring_width - hole_inset + 1,
            ring_height - hole_inset + 1,
            hole_radius,
            hole_radius,
        );
        if inner.is_invalid() {
            let error = Error::from_thread();
            let _ = DeleteObject(outer.into());
            return Err(error);
        }
        let ring = CreateRectRgn(0, 0, 1, 1);
        if ring.is_invalid() {
            let error = Error::from_thread();
            let _ = DeleteObject(outer.into());
            let _ = DeleteObject(inner.into());
            return Err(error);
        }
        if CombineRgn(Some(ring), Some(outer), Some(inner), RGN_DIFF) == RGN_ERROR {
            let error = Error::from_thread();
            let _ = DeleteObject(outer.into());
            let _ = DeleteObject(inner.into());
            let _ = DeleteObject(ring.into());
            return Err(error);
        }
        let clip = CreateRectRgn(
            band.x,
            band.y,
            band.x + band.width + 1,
            band.y + band.height + 1,
        );
        if clip.is_invalid() {
            let error = Error::from_thread();
            let _ = DeleteObject(outer.into());
            let _ = DeleteObject(inner.into());
            let _ = DeleteObject(ring.into());
            return Err(error);
        }
        if CombineRgn(Some(ring), Some(ring), Some(clip), RGN_AND) == RGN_ERROR {
            let error = Error::from_thread();
            let _ = DeleteObject(outer.into());
            let _ = DeleteObject(inner.into());
            let _ = DeleteObject(clip.into());
            let _ = DeleteObject(ring.into());
            return Err(error);
        }
        let _ = OffsetRgn(ring, -band.x, -band.y);
        let _ = DeleteObject(outer.into());
        let _ = DeleteObject(inner.into());
        let _ = DeleteObject(clip.into());
        // The system takes ownership of the region once it is set; if it
        // refuses the region, it is still ours to delete.
        if SetWindowRgn(window, Some(ring), true) == 0 {
            let error = Error::from_thread();
            let _ = DeleteObject(ring.into());
            return Err(error);
        }
    }
    Ok(())
}
unsafe extern "system" fn window_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            let _ = unsafe { ValidateRect(Some(window), None) };
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
}
