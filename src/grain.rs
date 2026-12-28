//! The tiled fine-grain texture used by the "Fine grain" gradient noise style.
//!
//! A small black/white speckle image, generated once at startup. The UI tiles
//! it over each HUD row at low opacity; the flowing gradient itself stays the
//! original smooth three-stop one.

use slint::{Image, Rgba8Pixel, SharedPixelBuffer};

/// Tile size in logical pixels.
const SIZE: u32 = 96;

/// Builds the grain tile. Deterministic (xorshift) so every run looks the same.
pub fn make_image() -> Image {
    let mut buffer = SharedPixelBuffer::<Rgba8Pixel>::new(SIZE, SIZE);
    let mut state: u32 = 0x9E37_79B9;
    for pixel in buffer.make_mut_bytes().chunks_exact_mut(4) {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        let white = state & 1 == 0;
        pixel[0] = if white { 255 } else { 0 };
        pixel[1] = pixel[0];
        pixel[2] = pixel[0];
        pixel[3] = ((state >> 8) & 0xFF) as u8;
    }
    Image::from_rgba8(buffer)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grain_tile_has_the_expected_size() {
        let image = make_image();
        assert_eq!(image.size().width, SIZE);
        assert_eq!(image.size().height, SIZE);
    }
}
