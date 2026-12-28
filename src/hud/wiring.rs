//! Glue between the Slint HUD window and the HUD's layout helpers.
//!
//! These functions connect Slint's measured row widths and layout properties to
//! the logical helpers in [`super::region`] and [`super::glow`]. They live here
//! rather than in `main.rs` so the startup code only composes callbacks and
//! timers; the pure layout logic stays testable without starting a window.

use std::collections::HashMap;

use slint::Image;

use super::region::{self, RowLayout};
use super::{ButtonDef, dpi_scale, make_glow_mask};
use crate::{MainWindow, slint_window};

/// Buttons ordered by their measured (logical) widths, widest first — the
/// order the HUD rows and their glow masks are shown in.
pub(crate) fn ordered_by_width<'a>(
    defs: &'a [ButtonDef],
    widths: &HashMap<String, f32>,
) -> Vec<&'a ButtonDef> {
    let mut ordered: Vec<&ButtonDef> = defs.iter().collect();
    ordered.sort_by(|a, b| {
        let width_a = widths.get(a.id.code()).copied().unwrap_or(0.0);
        let width_b = widths.get(b.id.code()).copied().unwrap_or(0.0);
        width_b
            .partial_cmp(&width_a)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    ordered
}

/// Glow masks for `ordered`, generated at the window's physical resolution
/// (`scale`) while the UI displays them at their logical size.
pub(crate) fn glow_masks(
    ordered: &[&ButtonDef],
    widths: &HashMap<String, f32>,
    scale: f32,
) -> Vec<Image> {
    ordered
        .iter()
        .map(|button| {
            make_glow_mask(
                widths.get(button.id.code()).copied().unwrap_or(120.0),
                scale,
            )
        })
        .collect()
}

/// Shapes the HUD window to the rows plus their glow halo: the buttons stay
/// interactive while clicks on the empty parts of the window reach the
/// windows below. `widths` are the measured logical row widths, widest first.
/// The hovered row (if any) widens the region so the hover animation is not
/// clipped; at rest the region is only the rows plus their glow halo.
pub(crate) fn apply_click_through_region(ui: &MainWindow, widths: &[f32]) {
    let Ok(hud_window) = slint_window::to_hwnd(ui) else {
        return;
    };
    let layout = region_layout(ui);
    let hover = usize::try_from(ui.get_hovered_index()).ok();
    if let Err(e) = region::apply(hud_window, widths, layout, dpi_scale(hud_window), hover) {
        log::error!("click-through region failed: {e}");
    }
}

/// The window region while a hover transition is playing: every row gets the
/// full slide range, so a row that is still at its old offset keeps its glow
/// halo inside the region. The exact shape is restored by the settle timer in
/// the hover callback.
pub(crate) fn apply_click_through_region_transition(ui: &MainWindow, widths: &[f32]) {
    let Ok(hud_window) = slint_window::to_hwnd(ui) else {
        return;
    };
    if let Err(e) =
        region::apply_transition(hud_window, widths, region_layout(ui), dpi_scale(hud_window))
    {
        log::error!("click-through region (transition) failed: {e}");
    }
}

/// The row layout the Slint window reports, in logical pixels.
pub(crate) fn region_layout(ui: &MainWindow) -> RowLayout {
    RowLayout {
        top: ui.get_row_top(),
        height: ui.get_row_height(),
        gap: ui.get_row_gap(),
        right_inset: ui.get_row_right_inset(),
        width_base: ui.get_row_width_base(),
    }
}

/// Sorted (widest-first) measured logical row widths, once every row reported.
pub(crate) fn measured_row_widths(
    defs: &[ButtonDef],
    widths: &HashMap<String, f32>,
) -> Option<Vec<f32>> {
    if widths.len() < defs.len() {
        return None;
    }
    let ordered = ordered_by_width(defs, widths);
    Some(
        ordered
            .iter()
            .filter_map(|button| widths.get(button.id.code()).copied())
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hud::ButtonId;

    #[test]
    fn buttons_are_ordered_by_measured_width() {
        let defs: Vec<ButtonDef> = ButtonId::all().map(|id| ButtonDef { id }).collect();
        let mut widths = HashMap::new();
        widths.insert(ButtonId::Terminal.code().to_string(), 80.0);
        widths.insert(ButtonId::Exit.code().to_string(), 150.0);

        let ordered = ordered_by_width(&defs, &widths);
        assert_eq!(ordered.len(), defs.len());
        assert_eq!(ordered[0].id, ButtonId::Exit);
        assert_eq!(ordered[1].id, ButtonId::Terminal);
        // Unmeasured buttons (width 0) sort after the measured ones.
        assert!(
            ordered[2..]
                .iter()
                .all(|button| !widths.contains_key(button.id.code()))
        );
    }
}
