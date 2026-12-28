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

/// Corner radius of the glow's core (logical px). Larger = rounder, less "rectangle".
/// Shared with the window region, which rounds its corners by
/// `CORNER_RADIUS + GLOW_MARGIN` so it matches the glow's outline.
pub const CORNER_RADIUS: f32 = 14.0;
/// Distance over which the core brightens from the edge toward the centre
/// (logical px).
const INNER_RAMP: f32 = 24.0;
/// Alpha at the button's outline. Below 1 so the interior never reads as a
/// flat, solid body; the mask is 0 at `GLOW_MARGIN` outside it.
const EDGE_ALPHA: f32 = 0.38;
/// Alpha added at the centre (peak = `EDGE_ALPHA + CORE_BOOST`).
const CORE_BOOST: f32 = 0.44;
/// Exponent of the outer tail. Lower = longer and softer.
const OUTER_FALLOFF: f32 = 1.3;
/// Body alpha of the continuous gilded-fluid backdrop. Chosen near the peak of
/// the per-row glow so the texture keeps the same overall presence; the row
/// bodies merge into one soft silhouette instead of showing thirteen bright
/// bands across the painting.
const FLUID_BODY_ALPHA: f32 = 0.80;

/// Builds the glow mask for a row that is `button_width` logical px wide.
///
/// The mask is generated at the window's **physical** resolution
/// (`logical size * scale`), so HiDPI screens show it at native sharpness;
/// the UI still displays it at its logical size (see `ui/button.slint`).
/// The shape is the same as at 1×, only the pixel grid is finer.
pub fn make_glow_mask(button_width: f32, scale: f32) -> Image {
    let scale = scale.clamp(1.0, 4.0);
    let button_width = button_width.max(8.0);
    let margin = GLOW_MARGIN * scale;
    let mask_width = (button_width * scale + 2.0 * margin).ceil() as u32;
    let mask_height = (BUTTON_HEIGHT * scale + 2.0 * margin).ceil() as u32;
    let mut buffer = SharedPixelBuffer::<Rgba8Pixel>::new(mask_width, mask_height);

    let centre_x = mask_width as f32 / 2.0;
    let centre_y = mask_height as f32 / 2.0;
    let half_width = button_width * scale / 2.0;
    let half_height = BUTTON_HEIGHT * scale / 2.0;
    let corner_radius = CORNER_RADIUS * scale;
    let inner_ramp = INNER_RAMP * scale;

    let pixels = buffer.make_mut_slice();
    for pixel_y in 0..mask_height {
        for pixel_x in 0..mask_width {
            let x_from_centre = pixel_x as f32 + 0.5 - centre_x;
            let y_from_centre = pixel_y as f32 + 0.5 - centre_y;
            let distance = rounded_rect_distance(
                x_from_centre,
                y_from_centre,
                half_width,
                half_height,
                corner_radius,
            );

            let alpha = if distance <= 0.0 {
                EDGE_ALPHA + CORE_BOOST * (-distance / inner_ramp).min(1.0)
            } else {
                let outward = (distance / margin).min(1.0);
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

/// Alpha for the CPU-rendered gilded fluid. Same rounded-rectangle silhouette
/// and outer falloff as [`make_glow_mask`], but intentionally **flat** inside
/// the row: taking the union of the masks above would put a bright peak in
/// every row, which reads as horizontal stripes across a continuous 2-D fluid.
pub fn backdrop_alpha_at(
    x_from_centre: f32,
    y_from_centre: f32,
    half_width: f32,
    half_height: f32,
) -> f32 {
    let distance = rounded_rect_distance(
        x_from_centre,
        y_from_centre,
        half_width,
        half_height,
        CORNER_RADIUS,
    );
    if distance <= 0.0 {
        FLUID_BODY_ALPHA
    } else {
        let outward = (distance / GLOW_MARGIN).min(1.0);
        FLUID_BODY_ALPHA * (1.0 - outward).max(0.0).powf(OUTER_FALLOFF)
    }
}

/// Signed distance from a point to the rounded rectangle `±(half_width,
/// half_height)` with corner radius `corner_radius` (negative inside).
fn rounded_rect_distance(
    x_from_centre: f32,
    y_from_centre: f32,
    half_width: f32,
    half_height: f32,
    corner_radius: f32,
) -> f32 {
    let dx = x_from_centre.abs() - (half_width - corner_radius).max(0.0);
    let dy = y_from_centre.abs() - (half_height - corner_radius).max(0.0);
    let outside = (dx.max(0.0) * dx.max(0.0) + dy.max(0.0) * dy.max(0.0)).sqrt();
    outside + dx.max(dy).min(0.0) - corner_radius
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mask_is_generated_at_the_window_scale() {
        let at_one = make_glow_mask(100.0, 1.0);
        assert_eq!(at_one.size().width, 164); // 100 + 2 * 32
        assert_eq!(at_one.size().height, 104); // 40 + 2 * 32

        let at_150 = make_glow_mask(100.0, 1.5);
        assert_eq!(at_150.size().width, 246); // (100 + 64) * 1.5
        assert_eq!(at_150.size().height, 156); // (40 + 64) * 1.5
    }

    #[test]
    fn scale_is_clamped() {
        let below = make_glow_mask(100.0, 0.5);
        assert_eq!(below.size().width, 164);

        let above = make_glow_mask(100.0, 10.0);
        assert_eq!(above.size().width, 656); // (100 + 64) * 4
        assert_eq!(above.size().height, 416); // (40 + 64) * 4
    }
}
