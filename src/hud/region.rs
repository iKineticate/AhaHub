//! The HUD window's click-through region.
//!
//! The window is as large as the column plus its padding, so by default every
//! pixel of it takes the mouse — including the pads and the empty left side of
//! short rows. Giving the window the shape of the rows (plus their glow halo)
//! keeps the buttons live while clicks on the empty parts reach the windows
//! below.
//!
//! The halo has to be part of the region: a window region also clips drawing,
//! so cutting at the row itself would slice the glow off at a hard edge. It
//! is widened by `HOVER_REACH` so it covers the hover animation too: the
//! hovered row grows and the other rows slide away (`button.slint`), and the
//! region does not have to follow the pointer.
//!
//! Each row box is a rounded rectangle whose corner radius is the glow's outer
//! corner (`CORNER_RADIUS + GLOW_MARGIN`), so the transparent corners of the
//! halo box do not take the mouse either. An empty row list gives the window
//! an empty region until the first widths are measured: before that there is no
//! shape to give it, and the whole window must not swallow clicks.

use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Gdi::{
    CombineRgn, CreateRectRgn, CreateRoundRectRgn, DeleteObject, RGN_ERROR, RGN_OR, SetWindowRgn,
};

use super::glow::{CORNER_RADIUS, GLOW_MARGIN};

/// Hover motion of the rows (`button.slint`): the hovered row grows, the others
/// slide away from it. The region is rebuilt for the hovered row so the rest
/// state stays tight (glow margin only) and the moving light stays unclipped.
const HOVER_SPREAD: f32 = 12.0;
/// `ease-out-back` carries a slide ~10 % past its target before settling.
const HOVER_OVERSHOOT: f32 = 2.0;
/// The hovered row grows this much, to the left (its right edge stays put).
const HOVER_GROW: f32 = 6.0;

/// The row layout the Slint window reports, in logical pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RowLayout {
    pub top: f32,
    pub height: f32,
    pub gap: f32,
    /// Distance from the window's right edge to the rows' right edge.
    pub right_inset: f32,
    /// Window width minus the widest row (`right-margin + gap + glow-room`).
    pub width_base: f32,
}

/// The region rectangles, in physical window-relative pixels: one per row,
/// the row plus `GLOW_MARGIN` on every side. `widths` are the measured logical
/// row widths, widest first — the order the rows are laid out in. `hover` is
/// the hovered row while the hover animation plays: the rows above it slide
/// up, the rows below slide down (plus the easing overshoot), and the hovered
/// row grows to the left and its enlarged hit area reaches up and down. The
/// resting box is always included, so the slide animation stays inside the
/// region from start to finish.
pub fn region_rects(
    widths: &[f32],
    layout: RowLayout,
    scale: f32,
    hover: Option<usize>,
) -> Vec<(i32, i32, i32, i32)> {
    if widths.is_empty() || scale <= 0.0 {
        return Vec::new();
    }
    let window_width = layout.width_base + widths[0];
    let halo = GLOW_MARGIN * scale;
    widths
        .iter()
        .enumerate()
        .map(|(index, width)| {
            let left = window_width - layout.right_inset - width;
            let top = layout.top + index as f32 * (layout.height + layout.gap);
            let mut x0 = left;
            let mut y0 = top;
            let mut y1 = top + layout.height;
            if let Some(hover) = hover {
                if index < hover {
                    y0 -= HOVER_SPREAD + HOVER_OVERSHOOT;
                } else if index > hover {
                    y1 += HOVER_SPREAD + HOVER_OVERSHOOT;
                } else {
                    // The row grows to the left and its hit area reaches
                    // `HOVER_SPREAD` beyond it up and down.
                    x0 -= HOVER_GROW;
                    let reach = HOVER_GROW / 2.0 + HOVER_SPREAD;
                    y0 -= reach;
                    y1 += reach;
                }
            }
            (
                ((x0 * scale) - halo).max(0.0).round() as i32,
                ((y0 * scale) - halo).max(0.0).round() as i32,
                (((left + width) * scale) + halo).round() as i32,
                ((y1 * scale) + halo).round() as i32,
            )
        })
        .collect()
}

/// Region rectangles while a hover transition is playing: the resting shape of
/// every row plus the full slide range of the hover animation in both
/// directions and the hover grow to the left. A row can still be at its *old*
/// offset while the region already follows the new hover state (or `-1`), so
/// the new-state boxes alone would cut the moving glow at a hard edge. The
/// 280 ms slide (`ease-out-back` overshoot included) stays inside these boxes;
/// the app restores the exact shape after a 320 ms settle timer.
pub fn transition_rects(
    widths: &[f32],
    layout: RowLayout,
    scale: f32,
) -> Vec<(i32, i32, i32, i32)> {
    let grow_left = (HOVER_GROW * scale).round() as i32;
    let slide = ((HOVER_SPREAD + HOVER_OVERSHOOT) * scale).round() as i32;
    region_rects(widths, layout, scale, None)
        .into_iter()
        .map(|(x0, y0, x1, y1)| (x0 - grow_left, y0 - slide, x1, y1 + slide))
        .collect()
}

/// Corner diameter of the rounded region row boxes, in physical pixels: the
/// glow's core radius plus its halo margin, doubled for `CreateRoundRectRgn`.
fn corner_diameter(scale: f32) -> i32 {
    ((CORNER_RADIUS + GLOW_MARGIN) * 2.0 * scale).round() as i32
}

/// Shapes the HUD window to the rows (rounded by the glow's outer corner) plus
/// their glow halo. An empty `widths` gives the window an empty region, so
/// nothing draws and no clicks are taken until the first widths are measured.
/// `hover` as for [`region_rects`].
pub fn apply(
    hud_window: HWND,
    widths: &[f32],
    layout: RowLayout,
    scale: f32,
    hover: Option<usize>,
) -> Result<(), String> {
    apply_rects(
        hud_window,
        &region_rects(widths, layout, scale, hover),
        scale,
    )
}

/// Shapes the window for the duration of a hover transition: the rows plus the
/// full slide range and hover grow (see [`transition_rects`]). Restoring the
/// exact shape after the animation is the caller's job (`apply`).
pub fn apply_transition(
    hud_window: HWND,
    widths: &[f32],
    layout: RowLayout,
    scale: f32,
) -> Result<(), String> {
    apply_rects(hud_window, &transition_rects(widths, layout, scale), scale)
}

fn apply_rects(hud_window: HWND, rects: &[(i32, i32, i32, i32)], scale: f32) -> Result<(), String> {
    let corner = corner_diameter(scale);
    unsafe {
        let region = if let Some((x0, y0, x1, y1)) = rects.first() {
            CreateRoundRectRgn(*x0, *y0, *x1, *y1, corner, corner)
        } else {
            // Nothing measured yet: an empty region keeps the window from
            // taking clicks (and from drawing) until the real shape is known.
            CreateRectRgn(0, 0, 0, 0)
        };
        if region.is_invalid() {
            return Err("cannot create the window region".into());
        }
        for (x0, y0, x1, y1) in rects.iter().skip(1) {
            let part = CreateRoundRectRgn(*x0, *y0, *x1, *y1, corner, corner);
            if part.is_invalid() {
                let _ = DeleteObject(region.into());
                return Err("cannot create a row region".into());
            }
            if CombineRgn(Some(region), Some(region), Some(part), RGN_OR) == RGN_ERROR {
                let _ = DeleteObject(part.into());
                let _ = DeleteObject(region.into());
                return Err("cannot combine the window region".into());
            }
            let _ = DeleteObject(part.into());
        }
        // The system takes ownership of the region once it is set.
        if SetWindowRgn(hud_window, Some(region), true) == 0 {
            let _ = DeleteObject(region.into());
            return Err("SetWindowRgn failed".into());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout() -> RowLayout {
        RowLayout {
            top: 44.0,
            height: 40.0,
            gap: 0.0,
            right_inset: 36.0,
            width_base: 68.0,
        }
    }

    #[test]
    fn rows_plus_glow_are_the_region() {
        // At rest the region is the row plus the 32px glow halo only.
        // Window width = 68 + 181 = 249; the widest row starts at 32.
        let rects = region_rects(&[181.0, 60.0], layout(), 1.0, None);
        assert_eq!(rects.len(), 2);
        assert_eq!(rects[0], (0, 12, 245, 116));
        // Second row: right-aligned (starts at 153), 60 wide.
        assert_eq!(rects[1], (121, 52, 245, 156));
    }

    #[test]
    fn scale_applies_to_every_coordinate() {
        let rects = region_rects(&[181.0], layout(), 1.5, None);
        assert_eq!(rects[0], (0, 18, 368, 174));
    }

    #[test]
    fn hover_extends_the_region_in_the_moving_directions() {
        // Hovering the second row: the first slides up (12 + 2 overshoot), the
        // hovered row grows 6 to the left and its hit area reaches 12 up/down.
        let rects = region_rects(&[181.0, 60.0], layout(), 1.0, Some(1));
        assert_eq!(rects[0], (0, 0, 245, 116));
        assert_eq!(rects[1], (115, 37, 245, 171));
        // Hovering the top row: it grows and reaches down, the second slides
        // down by 12 + 2. The right edge is glow only.
        let rects = region_rects(&[181.0, 60.0], layout(), 1.0, Some(0));
        assert_eq!(rects[0], (0, 0, 245, 131));
        assert_eq!(rects[1], (121, 52, 245, 170));
        assert_eq!(rects[1].2, 245);
    }

    #[test]
    fn transition_covers_both_slide_directions() {
        // During a hover change the region is built from the resting shape
        // with the full slide range (12 + 2 overshoot) up and down and the
        // 6 px hover grow to the left added to every row.
        let rest = region_rects(&[181.0, 60.0], layout(), 1.0, None);
        let transition = transition_rects(&[181.0, 60.0], layout(), 1.0);
        assert_eq!(transition.len(), rest.len());
        for (rest, transition) in rest.iter().zip(transition.iter()) {
            assert_eq!(transition.0, rest.0 - 6);
            assert_eq!(transition.1, rest.1 - 14);
            assert_eq!(transition.2, rest.2);
            assert_eq!(transition.3, rest.3 + 14);
        }
        // A row still 14 px above or below its resting place keeps its glow
        // halo inside the transition boxes (the boxes are the rest boxes
        // expanded by exactly that slide plus the hover grow).
        for (rest, transition) in rest.iter().zip(transition.iter()) {
            assert!(transition.0 <= rest.0 - 6);
            assert!(transition.1 <= rest.1 - 14);
            assert!(transition.2 >= rest.2);
            assert!(transition.3 >= rest.3 + 14);
        }
    }

    #[test]
    fn empty_input_or_scale_produces_no_region() {
        assert!(region_rects(&[], layout(), 1.0, None).is_empty());
        assert!(region_rects(&[100.0], layout(), 0.0, None).is_empty());
    }

    #[test]
    fn region_corners_follow_the_glow_outline() {
        // Outer corner radius = CORNER_RADIUS + GLOW_MARGIN = 46 logical px;
        // CreateRoundRectRgn takes the corner diameter, scaled by the DPI.
        assert_eq!(corner_diameter(1.0), 92);
        assert_eq!(corner_diameter(1.5), 138);
    }
}
