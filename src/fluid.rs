//! Per-pixel "gilded jade fluid" texture (Settings: Hub → Noise style →
//! Gilded jade fluid).
//!
//! Slint gradients are one-dimensional along a straight line, so they cannot
//! show a real swirling fluid. This module renders a small RGBA image on the
//! CPU instead: a two-stage nested-domain-warp noise field in a jade → cream →
//! gold palette, with contour-line gold veins, masked by the union of the
//! rows' glow alphas. Slint stretches it behind the buttons; only the text is
//! still drawn with a gradient brush.

use slint::{Image, Rgba8Pixel, SharedPixelBuffer};

use crate::hud::glow;
use crate::hud::region::RowLayout;

/// Generated texture width = HUD logical width × this factor. One texel covers
/// one logical pixel: enough to keep the gold veins and cream strands crisp
/// after the HUD's DPI scaling, while the 10 Hz CPU cost stays close to the
/// cost of the gradient glows it replaces.
pub const PIXEL_SCALE: f32 = 1.0;

/// Clamp for very narrow/wide HUD layouts.
const MIN_IMAGE_WIDTH: u32 = 64;
const MAX_IMAGE_WIDTH: u32 = 256;

/// Below this alpha a pixel is written fully transparent, skipping the
/// relatively expensive field evaluation.
const MIN_VISIBLE_ALPHA: f32 = 0.004;

/// Softens the union of the row glows a little, matching the breathing glow's
/// usual brightness (`glow-gain` in `ui/button.slint`).
const ALPHA_GAIN: f32 = 0.95;

/// A row's glow in window logical coordinates, reduced to everything needed to
/// evaluate [`glow::alpha_at`] without re-deriving the layout for each pixel.
struct RowGlow {
    centre_x: f32,
    centre_y: f32,
    half_width: f32,
    half_height: f32,
    reach_x: f32,
    reach_y: f32,
}

/// Renders one frame of the gilded fluid behind the rows.
///
/// `widths` are the measured logical row widths in display order (widest
/// first), `layout` is the logical row layout read from the Slint window, and
/// `seconds` is the animation clock. Returns `None` until there is at least one
/// row to draw.
pub fn gilded_frame(
    widths: &[f32],
    layout: RowLayout,
    pixel_scale: f32,
    seconds: f64,
) -> Option<Image> {
    if widths.is_empty() {
        return None;
    }

    let (window_width, window_height) = window_size(widths, layout);
    if window_width <= 0.0 || window_height <= 0.0 {
        return None;
    }
    let (image_width, image_height) = frame_size(window_width, window_height, pixel_scale);

    // Evaluate the rows' centres/extents once, not once per pixel per row.
    let mut rows = Vec::with_capacity(widths.len());
    for (index, &row_width) in widths.iter().enumerate() {
        let row_width = row_width.max(0.0);
        let left = window_width - layout.right_inset - row_width;
        let top = layout.top + index as f32 * (layout.height + layout.gap);
        let half_width = row_width / 2.0;
        let half_height = layout.height / 2.0;
        rows.push(RowGlow {
            centre_x: left + half_width,
            centre_y: top + half_height,
            half_width,
            half_height,
            reach_x: half_width + glow::GLOW_MARGIN,
            reach_y: half_height + glow::GLOW_MARGIN,
        });
    }

    let aspect = window_width / window_height;
    let animation_time = (seconds as f32) * 0.65;
    let mut buffer = SharedPixelBuffer::<Rgba8Pixel>::new(image_width, image_height);
    let pixels = buffer.make_mut_slice();

    for pixel_y in 0..image_height {
        let logical_y = (pixel_y as f32 + 0.5) * window_height / image_height as f32;
        let v = logical_y / window_height;
        for pixel_x in 0..image_width {
            let index = (pixel_y * image_width + pixel_x) as usize;

            // Union of the rows' flat-interior backdrops: this is what lets
            // the image replace the per-row glow quads entirely. A flat body
            // (instead of the row mask's centre boost) merges neighbouring
            // rows into one continuous fluid silhouette, without horizontal
            // brightness bands across the painting.
            let logical_x = (pixel_x as f32 + 0.5) * window_width / image_width as f32;
            let mut alpha = 0.0_f32;
            for row in &rows {
                let dx = logical_x - row.centre_x;
                let dy = logical_y - row.centre_y;
                if dx.abs() > row.reach_x || dy.abs() > row.reach_y {
                    continue;
                }
                alpha = alpha.max(glow::backdrop_alpha_at(
                    dx,
                    dy,
                    row.half_width,
                    row.half_height,
                ));
            }
            let alpha = (alpha * ALPHA_GAIN).min(1.0);
            if alpha <= MIN_VISIBLE_ALPHA {
                pixels[index] = Rgba8Pixel {
                    r: 0,
                    g: 0,
                    b: 0,
                    a: 0,
                };
                continue;
            }

            let u = logical_x / window_width;
            let [r, g, b] = field_color(u, v, animation_time, aspect);
            pixels[index] = Rgba8Pixel {
                r: color_channel(r),
                g: color_channel(g),
                b: color_channel(b),
                a: (alpha * 255.0).round() as u8,
            };
        }
    }

    Some(Image::from_rgba8(buffer))
}

/// Logical HUD window size derived from the same row layout `ui/main.slint`
/// uses: `width_base + widest row` wide, both pads plus all rows high.
fn window_size(widths: &[f32], layout: RowLayout) -> (f32, f32) {
    let widest = widths.iter().copied().fold(0.0_f32, f32::max).max(0.0);
    let window_height = layout.top * 2.0
        + widths.len() as f32 * layout.height
        + widths.len().saturating_sub(1) as f32 * layout.gap;
    (layout.width_base + widest, window_height)
}

/// Texture size in texels for a given logical window size.
fn frame_size(window_width: f32, window_height: f32, pixel_scale: f32) -> (u32, u32) {
    let width = (window_width * pixel_scale)
        .round()
        .clamp(MIN_IMAGE_WIDTH as f32, MAX_IMAGE_WIDTH as f32) as u32;
    let height = (width as f32 * window_height / window_width)
        .round()
        .max(1.0) as u32;
    (width, height)
}

fn color_channel(value: f32) -> u8 {
    (value.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// Integer lattice hash → `[0, 1)`.
fn hash2(ix: i32, iy: i32) -> f32 {
    let mut h = (ix as u32).wrapping_mul(0x27d4_eb2d) ^ (iy as u32).wrapping_mul(0x1656_67b1);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2c1b_3c6d);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297a_2d39);
    h ^= h >> 15;
    (h & 0x00ff_ffff) as f32 / 16_777_216.0
}

/// Quintic-interpolated value noise.
fn value_noise(x: f32, y: f32) -> f32 {
    let x0 = x.floor();
    let y0 = y.floor();
    let ix = x0 as i32;
    let iy = y0 as i32;
    let fx = x - x0;
    let fy = y - y0;
    let sx = fx * fx * fx * (fx * (fx * 6.0 - 15.0) + 10.0);
    let sy = fy * fy * fy * (fy * (fy * 6.0 - 15.0) + 10.0);

    let top_left = hash2(ix, iy);
    let top_right = hash2(ix + 1, iy);
    let bottom_left = hash2(ix, iy + 1);
    let bottom_right = hash2(ix + 1, iy + 1);
    let top = top_left + (top_right - top_left) * sx;
    let bottom = bottom_left + (bottom_right - bottom_left) * sx;
    top + (bottom - top) * sy
}

/// Four value-noise octaves with a 36.87° rotation between octaves, matching
/// `fbm4Rot` in the reference fluid shader. The rotation removes the
/// axis-aligned lattice look of plain fbm.
fn fbm4(mut x: f32, mut y: f32) -> f32 {
    let mut sum = 0.0_f32;
    let mut amplitude = 0.5_f32;
    for _ in 0..4 {
        sum += amplitude * value_noise(x, y);
        let next_x = (0.8 * x - 0.6 * y) * 2.02 + 11.3;
        let next_y = (0.6 * x + 0.8 * y) * 2.02 + 7.1;
        x = next_x;
        y = next_y;
        amplitude *= 0.5;
    }
    sum / 0.9375
}

/// Six-octave detail field (same rotation) for the final body and gold veins.
fn fbm6(mut x: f32, mut y: f32) -> f32 {
    let mut sum = 0.0_f32;
    let mut amplitude = 0.5_f32;
    for _ in 0..6 {
        sum += amplitude * value_noise(x, y);
        let next_x = (0.8 * x - 0.6 * y) * 2.03 + 13.7;
        let next_y = (0.6 * x + 0.8 * y) * 2.03 + 9.2;
        x = next_x;
        y = next_y;
        amplitude *= 0.5;
    }
    sum / 0.984375
}

/// The jade/cream/gold fluid field. `u`/`v` are window-normalized coordinates
/// (0..1), `t` is the (pre-scaled) animation time in seconds, and `aspect` is
/// window width / height so features stay roughly isotropic on screen.
fn field_color(u: f32, v: f32, t: f32, aspect: f32) -> [f32; 3] {
    // Cover the window with a span that gives the narrow HUD enough pattern
    // without turning into tiny noise.
    let span = 1.65;
    let px = (u - 0.5) * 2.0 * aspect * span;
    let py = (v - 0.5) * 2.0 * span;
    let warp = 0.92_f32;

    // Stage 1: two independent fbm4 fields drifting in different directions,
    // then warp the sampling domain by their difference from the midpoint.
    let qx = fbm4(px + t * 0.18, py + t * 0.12);
    let qy = fbm4(px + 5.2 - t * 0.14, py + 1.3 - t * 0.19);
    let q_dx = warp * 3.2 * (qx - 0.5);
    let q_dy = warp * 3.2 * (qy - 0.5);

    // Stage 2: another pair of fbm4 fields sampled in the warped domain; their
    // result warps the domain again before the final height/detail field.
    let rx = fbm4(px + q_dx + 1.7 + t * 0.24, py + q_dy + 9.2 - t * 0.14);
    let ry = fbm4(px + q_dx + 8.3 - t * 0.18, py + q_dy + 2.8 + t * 0.22);
    let gx = px + warp * 3.1 * (rx - 0.5);
    let gy = py + warp * 3.1 * (ry - 0.5);
    let f = fbm6(gx, gy);

    // Jade base: deep → mid → light. The palette is kept brighter than the
    // shader's raw values because the gradient/texture path has no relief
    // lighting to lift a dark body.
    let void = [10.0 / 255.0, 66.0 / 255.0, 54.0 / 255.0];
    let deep = [20.0 / 255.0, 120.0 / 255.0, 96.0 / 255.0];
    let mid = [40.0 / 255.0, 190.0 / 255.0, 146.0 / 255.0];
    let light = [130.0 / 255.0, 236.0 / 255.0, 192.0 / 255.0];
    let cream = [228.0 / 255.0, 246.0 / 255.0, 226.0 / 255.0];
    let gold = [255.0 / 255.0, 196.0 / 255.0, 72.0 / 255.0];
    let gold_spec = [255.0 / 255.0, 240.0 / 255.0, 172.0 / 255.0];

    let col0 = void;
    let col1 = mix3(col0, deep, smoothstep(0.06, 0.48, f));
    let col2 = mix3(col1, mid, smoothstep(0.24, 0.68, f * 0.70 + qx * 0.50));
    let silk = smoothstep(0.38, 0.80, rx) * smoothstep(0.20, 0.70, f);
    let col3 = mix3(col2, light, silk * 0.90);
    // The gradient path has no relief lighting; a soft height-based darkening
    // gives the jade body depth (deep greens darker, raised silk brighter)
    // without the cost of a finite-difference normal.
    let relief = 0.84 + 0.26 * smoothstep(0.18, 0.78, f);
    let col3_shaded = [col3[0] * relief, col3[1] * relief, col3[2] * relief];
    let cream_mask = smoothstep(0.52, 0.84, rx * 0.50 + f * 0.55 + qy * 0.22) * 0.46;
    let col4 = mix3(col3_shaded, cream, cream_mask);

    // Gold leaf veins: contour lines of the second warp field, a sharper main
    // vein plus a finer secondary one, only on the raised/creased parts.
    let contour_a = (frac(ry * 2.15 + f * 1.35 + 0.12) - 0.5).abs();
    let contour_b = (frac(rx * 1.65 - qy * 1.20 + 0.35) - 0.5).abs();
    let vein_main = (-contour_a * 28.0).exp() * smoothstep(0.15, 0.60, f);
    let vein_fine = (-contour_b * 46.0).exp() * smoothstep(0.40, 0.80, rx) * 0.60;
    let gold_veins = ((vein_main + vein_fine) * 3.0).min(1.0);

    // Gold-leaf flakes catch the light at a higher noise frequency; broad
    // gilded patches keep the gold readable after the texture is stretched
    // over the HUD's tall window.
    let flake = 0.82 + 0.36 * value_noise(gx * 14.0, gy * 14.0);
    let sheen = 0.4 + 0.6 * smoothstep(0.35, 0.80, f);
    let gild = smoothstep(0.56, 0.80, ry * 0.55 + rx * 0.35 + f * 0.25) * 0.46;
    let gold_amount = (gold_veins * sheen * flake).max(gild).min(1.0);

    let col5 = mix3(col4, gold, gold_amount);
    let col6 = mix3(col5, gold_spec, gold_veins * gold_veins * 0.40 * sheen);
    col6
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn frac(x: f32) -> f32 {
    x - x.floor()
}

fn mix3(a: [f32; 3], b: [f32; 3], amount: f32) -> [f32; 3] {
    let amount = amount.clamp(0.0, 1.0);
    [
        a[0] + (b[0] - a[0]) * amount,
        a[1] + (b[1] - a[1]) * amount,
        a[2] + (b[2] - a[2]) * amount,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_size_follows_the_window_aspect_and_scale() {
        let layout = RowLayout {
            top: 44.0,
            height: 40.0,
            gap: 0.0,
            right_inset: 36.0,
            width_base: 54.0,
        };
        let widths = [200.0, 100.0];
        let (window_width, window_height) = window_size(&widths, layout);
        assert_eq!((window_width, window_height), (254.0, 168.0));
        assert_eq!(frame_size(window_width, window_height, 0.55), (140, 93));

        // Even a tiny scale still produces a usable image, and the aspect is
        // preserved when the width is clamped.
        let (small_width, small_height) = frame_size(window_width, window_height, 0.01);
        assert_eq!(small_width, MIN_IMAGE_WIDTH);
        assert!(small_height >= 1);
        let (wide_width, _) = frame_size(window_width, window_height, 99.0);
        assert_eq!(wide_width, MAX_IMAGE_WIDTH);

        // The field itself must always produce valid colour channels, even at
        // extreme timestamps (the shader-style contour wraps and noise octaves
        // are the parts most likely to misbehave).
        for time in [0.0, 12.5, 12345.0] {
            for (u, v) in [(0.0, 0.0), (0.5, 0.5), (1.0, 1.0), (0.3, 0.8)] {
                let color = field_color(u, v, time, 0.41);
                assert!(color.iter().all(|c| c.is_finite()));
                assert!(color.iter().all(|c| (0.0..=1.0).contains(c)));
            }
        }
    }
}
