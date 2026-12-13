//! Per-row glow masks.
//!
//! Each button's halo is a smooth rounded-rectangle alpha mask, generated once
//! per row width. The UI colorizes it with the flowing gradient (`Image`'s
//! `colorize` treats the image as an alpha mask), so the glow costs one
//! textured quad per row: no blur passes, no banding, no solid body.

use slint::{Image, Rgba8Pixel, SharedPixelBuffer};

/// Glow margin around the button (logical px). Must match `glow-margin` in
/// `ui/button.slint`, because the UI stretches the mask to `button + 2 * margin`.
pub const GLOW_MARGIN: f32 = 32.0;

/// Button height (logical px). Must match `button-height` in `ui/main.slint`.
pub const BUTTON_HEIGHT: f32 = 40.0;

/// Corner radius of the glow's core. Larger = rounder, less "rectangle".
const CORNER_RADIUS: f32 = 14.0;
/// Distance over which the core brightens from the edge toward the centre.
const INNER_RAMP: f32 = 24.0;
/// Alpha at the button's outline. Below 1 so the interior never reads as a
/// flat, solid body; the mask is 0 at `GLOW_MARGIN` outside it.
const EDGE_ALPHA: f32 = 0.38;
/// Alpha added at the centre (peak = `EDGE_ALPHA + CORE_BOOST`).
const CORE_BOOST: f32 = 0.44;
/// Exponent of the outer tail. Lower = longer and softer.
const OUTER_FALLOFF: f32 = 1.3;

/// Builds the glow mask for a row that is `button_width` logical px wide.
pub fn make_glow_mask(button_width: f32) -> Image {
    let button_width = button_width.max(8.0);
    let mask_width = (button_width + 2.0 * GLOW_MARGIN).ceil() as u32;
    let mask_height = (BUTTON_HEIGHT + 2.0 * GLOW_MARGIN).ceil() as u32;
    let mut buffer = SharedPixelBuffer::<Rgba8Pixel>::new(mask_width, mask_height);

    let centre_x = mask_width as f32 / 2.0;
    let centre_y = mask_height as f32 / 2.0;
    let half_width = button_width / 2.0;
    let half_height = BUTTON_HEIGHT / 2.0;

    let pixels = buffer.make_mut_slice();
    for pixel_y in 0..mask_height {
        for pixel_x in 0..mask_width {
            let x_from_centre = pixel_x as f32 + 0.5 - centre_x;
            let y_from_centre = pixel_y as f32 + 0.5 - centre_y;
            let distance =
                rounded_rect_distance(x_from_centre, y_from_centre, half_width, half_height);

            let alpha = if distance <= 0.0 {
                EDGE_ALPHA + CORE_BOOST * (-distance / INNER_RAMP).min(1.0)
            } else {
                let outward = (distance / GLOW_MARGIN).min(1.0);
                EDGE_ALPHA * (1.0 - outward).max(0.0).powf(OUTER_FALLOFF)
            };
            let alpha_u8 = (alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
            pixels[(pixel_y * mask_width + pixel_x) as usize] = Rgba8Pixel {
                r: 255,
                g: 255,
                b: 255,
                a: alpha_u8,
            };
        }
    }

    Image::from_rgba8(buffer)
}

/// Signed distance from a point to the rounded rectangle `±(half_width,
/// half_height)` with corner radius `CORNER_RADIUS` (negative inside).
fn rounded_rect_distance(
    x_from_centre: f32,
    y_from_centre: f32,
    half_width: f32,
    half_height: f32,
) -> f32 {
    let dx = x_from_centre.abs() - (half_width - CORNER_RADIUS).max(0.0);
    let dy = y_from_centre.abs() - (half_height - CORNER_RADIUS).max(0.0);
    let outside = (dx.max(0.0) * dx.max(0.0) + dy.max(0.0) * dy.max(0.0)).sqrt();
    outside + dx.max(dy).min(0.0) - CORNER_RADIUS
}
