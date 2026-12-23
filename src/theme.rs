//! Named gradient colour schemes.
//!
//! The Slint UI owns the [`ThemeScheme`] enum (see `ui/theme.slint`); this
//! module bridges it to the rest of the app: a stable id for the config file
//! (`scheme = "candy"`), a display name for the settings window, the index the
//! settings window's list uses, and the cycling order of the Hub Theme button.
//!
//! Every function matches on the enum without a catch-all arm, so adding a
//! variant is a compile error until its id, name and cycle position are set.

use crate::ThemeScheme;

/// Every scheme, in the order the Hub Theme button cycles through them.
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

/// The scheme after `scheme` in the cycle.
pub fn next(scheme: ThemeScheme) -> ThemeScheme {
    match scheme {
        ThemeScheme::Aurora => ThemeScheme::Candy,
        ThemeScheme::Candy => ThemeScheme::RosyCelestial,
        ThemeScheme::RosyCelestial => ThemeScheme::Prism,
        ThemeScheme::Prism => ThemeScheme::Pulse,
        ThemeScheme::Pulse => ThemeScheme::Aurora,
    }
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
    fn next_cycles_through_every_scheme_in_order() {
        for (position, scheme) in ALL.iter().enumerate() {
            assert_eq!(next(*scheme), ALL[(position + 1) % ALL.len()]);
        }
    }

    #[test]
    fn name_keys_are_unique() {
        let mut keys: Vec<&str> = ALL.iter().map(|scheme| name_key(*scheme)).collect();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), ALL.len());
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
    fn unknown_ids_resolve_to_the_default() {
        assert_eq!(resolve("rainbow"), DEFAULT);
        assert_eq!(resolve(id(ThemeScheme::Prism)), ThemeScheme::Prism);
    }
}
