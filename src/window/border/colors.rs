//! The border's flowing colours.
//!
//! A hue wheel in OKLCH with fixed lightness and chroma: unlike HSV it keeps
//! the perceptual brightness steady, and the gradient never passes through
//! grey — the same reason the HUD's text gradient is computed in OKLCH.

/// Corner colours (sRGB, straight alpha) in the order the four edges expect:
/// top-left, top-right, bottom-right, bottom-left.
///
/// `hue_speed` is in degrees per second; `lightness` and `chroma` are the
/// OKLCH coordinates of the wheel.
pub fn corners(elapsed_seconds: f32, lightness: f32, chroma: f32, hue_speed: f32) -> [[f32; 4]; 4] {
    let base_hue = (elapsed_seconds * hue_speed) % 360.0;
    let corner = |offset: f32| oklch_to_srgb(lightness, chroma, (base_hue + offset) % 360.0);
    [corner(0.0), corner(90.0), corner(180.0), corner(270.0)]
}

/// OKLCH → sRGB (straight alpha 1).
fn oklch_to_srgb(lightness: f32, chroma: f32, hue_degrees: f32) -> [f32; 4] {
    let hue = hue_degrees.to_radians();
    let a = chroma * hue.cos();
    let b = chroma * hue.sin();

    let l_ = lightness + 0.3963377774 * a + 0.2158037573 * b;
    let m_ = lightness - 0.1055613458 * a - 0.0638541728 * b;
    let s_ = lightness - 0.0894841775 * a - 1.2914855480 * b;

    let l = l_ * l_ * l_;
    let m = m_ * m_ * m_;
    let s = s_ * s_ * s_;

    let r = 4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s;
    let g = -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s;
    let blue = -0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s;

    [to_srgb(r), to_srgb(g), to_srgb(blue), 1.0]
}

fn to_srgb(linear: f32) -> f32 {
    let linear = linear.clamp(0.0, 1.0);
    if linear <= 0.0031308 {
        12.92 * linear
    } else {
        1.055 * linear.powf(1.0 / 2.4) - 0.055
    }
}
