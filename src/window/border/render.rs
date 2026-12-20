//! The Direct2D renderer that draws one frame of a border.
//!
//! Each band draws into a 32-bit DIB and uploads it with `UpdateLayeredWindow`,
//! which is what gives a layered window real per-pixel alpha — an HWND render
//! target ignores its surface's alpha channel, so the ring's antialiased edges
//! would blend against black.

use windows::Win32::Foundation::{COLORREF, D2DERR_RECREATE_TARGET, HWND, POINT, RECT};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_FILL_MODE_ALTERNATE,
    D2D1_GRADIENT_STOP, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_EXTEND_MODE_CLAMP, D2D1_FACTORY_TYPE_MULTI_THREADED, D2D1_FEATURE_LEVEL_DEFAULT,
    D2D1_GAMMA_2_2, D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES, D2D1_RENDER_TARGET_PROPERTIES,
    D2D1_RENDER_TARGET_TYPE_DEFAULT, D2D1_RENDER_TARGET_USAGE_NONE, D2D1_ROUNDED_RECT,
    D2D1CreateFactory, ID2D1Brush, ID2D1DCRenderTarget, ID2D1Factory, ID2D1Geometry,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Dxgi::{DXGI_ERROR_DEVICE_REMOVED, DXGI_ERROR_DEVICE_RESET};
use windows::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION,
    CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, HBITMAP,
    HDC, HGDIOBJ, ReleaseDC, SelectObject,
};
use windows::Win32::UI::WindowsAndMessaging::{ULW_ALPHA, UpdateLayeredWindow};
use windows::core::Interface;
use windows_numerics::Vector2;

/// Creates the D2D factory shared by every border window on the thread.
pub fn create_factory() -> windows::core::Result<ID2D1Factory> {
    unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_MULTI_THREADED, None) }
}

/// One band's render target: a D2D DC render target over a top-down 32-bit DIB.
pub struct Renderer {
    target: ID2D1DCRenderTarget,
    factory: ID2D1Factory,
    memory_dc: HDC,
    bitmap: HBITMAP,
    previous_bitmap: HGDIOBJ,
    screen_dc: HDC,
    width: u32,
    height: u32,
}

impl Renderer {
    /// Creates the target and its DIB. 96 dpi keeps one unit equal to one
    /// physical pixel, which is what the geometry code works in.
    pub fn new(factory: &ID2D1Factory, width: u32, height: u32) -> windows::core::Result<Self> {
        let properties = D2D1_RENDER_TARGET_PROPERTIES {
            r#type: D2D1_RENDER_TARGET_TYPE_DEFAULT,
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
            usage: D2D1_RENDER_TARGET_USAGE_NONE,
            minLevel: D2D1_FEATURE_LEVEL_DEFAULT,
        };
        unsafe {
            let target = factory.CreateDCRenderTarget(&properties)?;
            let screen_dc = GetDC(None);
            let memory_dc = CreateCompatibleDC(Some(screen_dc));
            // Anything created below must be released again if a later step
            // fails; the renderer's Drop only runs once it is constructed.
            let setup = (|| -> windows::core::Result<(HBITMAP, HGDIOBJ)> {
                let bitmap = create_dib(memory_dc, width, height)?;
                let previous_bitmap = SelectObject(memory_dc, bitmap.into());
                let rect = RECT {
                    left: 0,
                    top: 0,
                    right: width as i32,
                    bottom: height as i32,
                };
                if let Err(error) = target.BindDC(memory_dc, &rect) {
                    SelectObject(memory_dc, previous_bitmap);
                    let _ = DeleteObject(bitmap.into());
                    return Err(error);
                }
                Ok((bitmap, previous_bitmap))
            })();
            match setup {
                Ok((bitmap, previous_bitmap)) => Ok(Self {
                    target,
                    factory: factory.clone(),
                    memory_dc,
                    bitmap,
                    previous_bitmap,
                    screen_dc,
                    width,
                    height,
                }),
                Err(error) => {
                    let _ = DeleteDC(memory_dc);
                    ReleaseDC(None, screen_dc);
                    Err(error)
                }
            }
        }
    }

    /// Resizes the target to match the band window. A failed resize leaves the
    /// renderer at size 0, so the next draw rebuilds it at the right size.
    pub fn resize(&mut self, width: u32, height: u32) {
        if (width, height) == (self.width, self.height) {
            return;
        }
        self.release_bitmap();
        unsafe {
            let Ok(bitmap) = create_dib(self.memory_dc, width, height) else {
                self.width = 0;
                self.height = 0;
                return;
            };
            SelectObject(self.memory_dc, bitmap.into());
            let rect = RECT {
                left: 0,
                top: 0,
                right: width as i32,
                bottom: height as i32,
            };
            if self.target.BindDC(self.memory_dc, &rect).is_ok() {
                self.bitmap = bitmap;
                self.width = width;
                self.height = height;
            } else {
                // Put the old bitmap back before dropping the new one, and
                // mark the renderer invalid so the next draw recreates it.
                SelectObject(self.memory_dc, self.previous_bitmap);
                let _ = DeleteObject(bitmap.into());
                self.width = 0;
                self.height = 0;
            }
        }
    }

    /// The size of the bitmap the renderer currently holds.
    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    /// Rebuilds the render target and its bitmap at `width`×`height`. Used
    /// after a failed resize or a device-lost error (driver update,
    /// sleep/wake, GPU switch): the render target's device is gone and only a
    /// new one will work again.
    pub fn recreate(&mut self, width: u32, height: u32) -> windows::core::Result<()> {
        let factory = self.factory.clone();
        let renderer = Self::new(&factory, width.max(1), height.max(1))?;
        *self = renderer;
        Ok(())
    }

    /// Draws the ring into this band's DIB — the rounded outer rectangle minus a
    /// rounded inner hole, filled with a diagonal gradient. The hole's edge sits
    /// on the tracked window's visible frame, so the ring's cross-section is
    /// exactly its visible thickness and nothing reaches inside the window.
    ///
    /// `offset_x`/`offset_y` is the band's position inside the full ring, so the
    /// shape and gradient line up across the four bands.
    pub fn draw(
        &self,
        ring: &RingShape,
        offset_x: f32,
        offset_y: f32,
        corners: [[f32; 4]; 4],
    ) -> windows::core::Result<()> {
        let target = &self.target;

        let stops: Vec<D2D1_GRADIENT_STOP> = (0..4)
            .map(|index| D2D1_GRADIENT_STOP {
                position: index as f32 / 3.0,
                color: color(corners[index]),
            })
            .collect();

        let outer_rectangle = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: -offset_x,
                top: -offset_y,
                right: ring.width - offset_x,
                bottom: ring.height - offset_y,
            },
            radiusX: ring.radius,
            radiusY: ring.radius,
        };
        let inset = ring.hole_inset;
        let hole_radius = (ring.radius - inset).max(0.0);
        let hole = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: inset - offset_x,
                top: inset - offset_y,
                right: ring.width - inset - offset_x,
                bottom: ring.height - inset - offset_y,
            },
            radiusX: hole_radius,
            radiusY: hole_radius,
        };

        unsafe {
            let outer_rounded = self
                .factory
                .CreateRoundedRectangleGeometry(&outer_rectangle)?;
            let hole_rounded = self.factory.CreateRoundedRectangleGeometry(&hole)?;
            let outer = outer_rounded.cast::<ID2D1Geometry>()?;
            let hole = hole_rounded.cast::<ID2D1Geometry>()?;
            let geometries = [Some(outer), Some(hole)];
            let group = self
                .factory
                .CreateGeometryGroup(D2D1_FILL_MODE_ALTERNATE, &geometries)?;
            let group = group.cast::<ID2D1Geometry>()?;

            target.BeginDraw();
            let drawn = (|| -> windows::core::Result<()> {
                target.Clear(Some(&D2D1_COLOR_F {
                    r: 0.0,
                    g: 0.0,
                    b: 0.0,
                    a: 0.0,
                }));
                let collection = target.CreateGradientStopCollection(
                    &stops,
                    D2D1_GAMMA_2_2,
                    D2D1_EXTEND_MODE_CLAMP,
                )?;
                let properties = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                    startPoint: Vector2 {
                        x: -offset_x,
                        y: -offset_y,
                    },
                    endPoint: Vector2 {
                        x: ring.width - offset_x,
                        y: ring.height - offset_y,
                    },
                };
                let brush = target.CreateLinearGradientBrush(&properties, None, &collection)?;
                // FillGeometry has no error return; EndDraw below reports
                // device-lost failures for the whole frame.
                target.FillGeometry(&group, &brush, None::<&ID2D1Brush>);
                Ok(())
            })();
            // EndDraw reports the device-lost errors (D2DERR_RECREATE_TARGET),
            // so it must always be called after BeginDraw and its result kept.
            // If the drawing closure already failed with something else, a
            // device-lost error from EndDraw must still win: otherwise the
            // caller would keep using a dead render target.
            match (drawn, target.EndDraw(None, None)) {
                (Ok(()), Ok(())) => Ok(()),
                (_, Err(ended_error)) if is_device_lost(&ended_error) => Err(ended_error),
                (Err(drawn_error), _) => Err(drawn_error),
                (Ok(()), Err(ended_error)) => Err(ended_error),
            }
        }
    }

    /// Uploads the DIB to the layered `window`, keeping its current position and
    /// size. This is where the DIB's alpha channel becomes real per-pixel
    /// transparency, so the ring's antialiased edges blend with the desktop.
    pub fn present(&self, window: HWND, left: i32, top: i32) -> windows::core::Result<()> {
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let source = POINT { x: 0, y: 0 };
        let destination = POINT { x: left, y: top };
        let size = windows::Win32::Foundation::SIZE {
            cx: self.width as i32,
            cy: self.height as i32,
        };
        unsafe {
            UpdateLayeredWindow(
                window,
                Some(self.screen_dc),
                Some(&destination),
                Some(&size),
                Some(self.memory_dc),
                Some(&source),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            )
        }
    }

    fn release_bitmap(&mut self) {
        unsafe {
            SelectObject(self.memory_dc, self.previous_bitmap);
            let _ = DeleteObject(self.bitmap.into());
        }
        self.bitmap = HBITMAP::default();
    }
}

impl Drop for Renderer {
    fn drop(&mut self) {
        self.release_bitmap();
        unsafe {
            let _ = DeleteDC(self.memory_dc);
            ReleaseDC(None, self.screen_dc);
        }
    }
}

/// Whether `error` means the Direct2D/DXGI device was lost and the render
/// target has to be recreated (driver update, sleep/wake, GPU switch, ...).
pub fn is_device_lost(error: &windows::core::Error) -> bool {
    let code = error.code();
    code == D2DERR_RECREATE_TARGET
        || code == DXGI_ERROR_DEVICE_REMOVED
        || code == DXGI_ERROR_DEVICE_RESET
}

/// Creates a top-down 32-bit DIB and selects it into `memory_dc`.
fn create_dib(memory_dc: HDC, width: u32, height: u32) -> windows::core::Result<HBITMAP> {
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width as i32,
            biHeight: -(height as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    unsafe {
        CreateDIBSection(
            Some(memory_dc),
            &info,
            DIB_RGB_COLORS,
            std::ptr::null_mut(),
            None,
            0,
        )
    }
}

/// The ring's geometry in full (un-offset) coordinates.
#[derive(Clone, Copy)]
pub struct RingShape {
    pub width: f32,
    pub height: f32,
    /// Corner radius of the ring's outer edge.
    pub radius: f32,
    /// How far the rounded inner hole is inset from the ring's outer edge. It
    /// equals the visible thickness, so the ring stays outside the window.
    pub hole_inset: f32,
}

fn color(rgba: [f32; 4]) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: rgba[0],
        g: rgba[1],
        b: rgba[2],
        a: rgba[3],
    }
}
