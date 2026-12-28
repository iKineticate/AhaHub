//! Named gradient colour schemes.
//!
//! The Slint UI owns the [`ThemeScheme`] enum (see `ui/theme.slint`); this
//! module bridges it to the rest of the app: a stable id for the config file
//! (`scheme = "candy"`), a display name for the settings window and the index
//! the settings window's list uses.
//!
//! Every function matches on the enum without a catch-all arm, so adding a
//! variant is a compile error until its id, name and index are set.

use crate::ThemeScheme;

/// Every scheme, in the order the settings window lists them.
pub const ALL: [ThemeScheme; 5] = [
    ThemeScheme::Aurora,
    ThemeScheme::Candy,
    ThemeScheme::RosyCelestial,
    ThemeScheme::Prism,
    ThemeScheme::Pulse,
];

/// The scheme used when the config has no (valid) value.
pub const DEFAULT: ThemeScheme = ThemeScheme::Aurora;

/// The stable id stored in the config file. It survives reordering or renaming
/// the enum variants and display names.
pub fn id(scheme: ThemeScheme) -> &'static str {
    match scheme {
        ThemeScheme::Aurora => "aurora",
        ThemeScheme::Candy => "candy",
        ThemeScheme::RosyCelestial => "rosy-celestial",
        ThemeScheme::Prism => "prism",
        ThemeScheme::Pulse => "pulse",
    }
}

/// The scheme for a config id, if it is one we know.
pub fn from_id(value: &str) -> Option<ThemeScheme> {
    ALL.into_iter().find(|scheme| id(*scheme) == value)
}

/// The scheme for a config id, falling back to [`DEFAULT`].
pub fn resolve(value: &str) -> ThemeScheme {
    from_id(value).unwrap_or(DEFAULT)
}

/// Translation key of the display name shown in the settings window.
fn name_key(scheme: ThemeScheme) -> &'static str {
    match scheme {
        ThemeScheme::Aurora => "theme.scheme.aurora",
        ThemeScheme::Candy => "theme.scheme.candy",
        ThemeScheme::RosyCelestial => "theme.scheme.rosy-celestial",
        ThemeScheme::Prism => "theme.scheme.prism",
        ThemeScheme::Pulse => "theme.scheme.pulse",
    }
}

/// The name shown in the settings window, in the current language.
pub fn display_name(scheme: ThemeScheme) -> String {
    rust_i18n::t!(name_key(scheme)).to_string()
}

/// The scheme's position in [`ALL`]: what the settings window's list and the
/// legacy numeric config format use.
pub fn index(scheme: ThemeScheme) -> i32 {
    match scheme {
        ThemeScheme::Aurora => 0,
        ThemeScheme::Candy => 1,
        ThemeScheme::RosyCelestial => 2,
        ThemeScheme::Prism => 3,
        ThemeScheme::Pulse => 4,
    }
}

/// The scheme at `index` (`0..ALL.len()`), if there is one.
pub fn at_index(index: i32) -> Option<ThemeScheme> {
    ALL.get(usize::try_from(index).ok()?).copied()
}

/// The id of the scheme at `index`, or the default scheme's id.
pub fn id_at(index: i32) -> &'static str {
    at_index(index).map(id).unwrap_or(id(DEFAULT))
}

/// The display names of [`ALL`] (in the current language), in the same order.
pub fn names() -> impl Iterator<Item = String> {
    ALL.into_iter().map(display_name)
}

/// Noise styles offered in the settings, in display order. The list order must
/// match the `Theme.noise-style` integers in `ui/theme.slint`
/// (0 none, 1 liquid, 2 aurora, 3 grain, 4 marble, 5 wind).
pub const NOISE_STYLES: [&str; 6] = ["none", "liquid", "aurora", "grain", "marble", "wind"];

/// The noise style used when the config has no (valid) value.
pub const DEFAULT_NOISE_STYLE: &str = "liquid";

fn noise_name_key(id: &str) -> &'static str {
    match id {
        "none" => "noise.style.none",
        "liquid" => "noise.style.liquid",
        "aurora" => "noise.style.aurora",
        "grain" => "noise.style.grain",
        "marble" => "noise.style.marble",
        "wind" => "noise.style.wind",
        _ => "noise.style.liquid",
    }
}

/// Display names of [`NOISE_STYLES`] in the current language, in list order.
pub fn noise_style_names() -> impl Iterator<Item = String> {
    NOISE_STYLES
        .into_iter()
        .map(|id| rust_i18n::t!(noise_name_key(id)).to_string())
}

/// Whether `id` is a noise style the config may store.
pub fn is_known_noise_style(id: &str) -> bool {
    NOISE_STYLES.contains(&id)
}

/// Position of a noise style id in [`NOISE_STYLES`]: what the settings list
/// sends back. Unknown ids map to the default style.
pub fn noise_style_index(id: &str) -> i32 {
    NOISE_STYLES
        .iter()
        .position(|candidate| *candidate == id)
        .unwrap_or_else(|| {
            NOISE_STYLES
                .iter()
                .position(|candidate| *candidate == DEFAULT_NOISE_STYLE)
                .unwrap_or(0)
        }) as i32
}

/// The noise style id at `index`, or the default style's id.
pub fn noise_style_id_at(index: i32) -> &'static str {
    usize::try_from(index)
        .ok()
        .and_then(|index| NOISE_STYLES.get(index).copied())
        .unwrap_or(DEFAULT_NOISE_STYLE)
}

/// Background materials offered in the settings, in display order. `gradient`
/// is the flowing Slint gradient with its noise style; `gilded` is the
/// CPU-rendered fluid material with its own built-in gradient. The list order
/// must match the `hud.material` ChoiceItem in `ui/settings.slint`.
pub const MATERIALS: [&str; 2] = ["gradient", "gilded"];

/// The material used when the config has no (valid) value.
pub const DEFAULT_MATERIAL: &str = "gradient";

fn material_name_key(id: &str) -> &'static str {
    match id {
        "gradient" => "material.gradient",
        "gilded" => "material.gilded",
        _ => "material.gradient",
    }
}

/// Display names of [`MATERIALS`] in the current language, in list order.
pub fn material_names() -> impl Iterator<Item = String> {
    MATERIALS
        .into_iter()
        .map(|id| rust_i18n::t!(material_name_key(id)).to_string())
}

/// Whether `id` is a background material the config may store.
pub fn is_known_material(id: &str) -> bool {
    MATERIALS.contains(&id)
}

/// Position of a material id in [`MATERIALS`]: what the settings list sends
/// back. Unknown ids map to the default material.
pub fn material_index(id: &str) -> i32 {
    MATERIALS
        .iter()
        .position(|candidate| *candidate == id)
        .unwrap_or_else(|| {
            MATERIALS
                .iter()
                .position(|candidate| *candidate == DEFAULT_MATERIAL)
                .unwrap_or(0)
        }) as i32
}

/// The material id at `index`, or the default material's id.
pub fn material_id_at(index: i32) -> &'static str {
    usize::try_from(index)
        .ok()
        .and_then(|index| MATERIALS.get(index).copied())
        .unwrap_or(DEFAULT_MATERIAL)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_and_indices_round_trip() {
        for scheme in ALL {
            assert_eq!(from_id(id(scheme)), Some(scheme));
            assert_eq!(at_index(index(scheme)), Some(scheme));
        }
        assert_eq!(from_id("nope"), None);
        assert_eq!(at_index(-1), None);
        assert_eq!(at_index(ALL.len() as i32), None);
    }

    #[test]
    fn every_scheme_has_a_distinct_name_in_every_language() {
        for (locale, _) in crate::i18n::LANGUAGES {
            let mut names: Vec<String> = ALL
                .iter()
                .map(|scheme| rust_i18n::t!(name_key(*scheme), locale = locale).to_string())
                .collect();
            assert!(
                names.iter().all(|name| !name.is_empty()),
                "{locale} has an empty scheme name"
            );
            names.sort_unstable();
            names.dedup();
            assert_eq!(
                names.len(),
                ALL.len(),
                "{locale} has duplicate scheme names"
            );
        }
    }

    #[test]
    fn noise_style_ids_round_trip() {
        for (index, id) in NOISE_STYLES.iter().enumerate() {
            assert!(is_known_noise_style(id));
            assert_eq!(noise_style_index(id), index as i32);
            assert_eq!(noise_style_id_at(index as i32), *id);
        }
        assert!(!is_known_noise_style("nope"));
        assert!(!is_known_noise_style("gilded"));
        assert_eq!(
            noise_style_index("nope"),
            noise_style_index(DEFAULT_NOISE_STYLE)
        );
        assert_eq!(noise_style_id_at(-1), DEFAULT_NOISE_STYLE);
    }

    #[test]
    fn gilded_is_a_material_not_a_noise_style() {
        for (index, id) in MATERIALS.iter().enumerate() {
            assert!(is_known_material(id));
            assert_eq!(material_index(id), index as i32);
            assert_eq!(material_id_at(index as i32), *id);
        }
        assert_eq!(DEFAULT_MATERIAL, "gradient");
        assert_eq!(material_id_at(-1), DEFAULT_MATERIAL);
        assert_eq!(material_index("nope"), 0);
        assert!(!is_known_material("nope"));
        assert!(is_known_material("gilded"));
    }

    #[test]
    fn unknown_ids_resolve_to_the_default() {
        assert_eq!(resolve("rainbow"), DEFAULT);
        assert_eq!(resolve(id(ThemeScheme::Prism)), ThemeScheme::Prism);
    }
}
