//! Language selection on top of `rust-i18n`.
//!
//! The translation tables live in `locales/<locale>.yml` (`en.yml` is the
//! source language and the fallback). The `i18n!` invocation in `main.rs`
//! embeds them at compile time, so the binary needs no translation files at
//! runtime.

/// Languages the settings window offers, as (locale id, native name). Locale
/// ids match the file names in `locales/`.
pub const LANGUAGES: [(&str, &str); 2] = [("en", "English"), ("zh-CN", "简体中文")];

/// The fallback locale: English.
pub const DEFAULT_LANGUAGE: &str = "en";

/// Switches the language used by `t!()`. Unknown ids fall back to English.
pub fn set_language(locale: &str) -> &'static str {
    let resolved = LANGUAGES
        .iter()
        .find(|(id, _)| *id == locale)
        .map(|(id, _)| *id)
        .unwrap_or(DEFAULT_LANGUAGE);
    rust_i18n::set_locale(resolved);
    resolved
}

/// The index of `locale` in [`LANGUAGES`], or 0 (= English) when unknown.
pub fn language_index(locale: &str) -> i32 {
    LANGUAGES
        .iter()
        .position(|(id, _)| *id == locale)
        .unwrap_or(0) as i32
}

/// The locale id at `index`, or English when out of range.
pub fn locale_at(index: i32) -> &'static str {
    LANGUAGES
        .get(index.max(0) as usize)
        .map(|(id, _)| *id)
        .unwrap_or(DEFAULT_LANGUAGE)
}

/// Whether `locale` is one of the offered languages.
pub fn is_supported(locale: &str) -> bool {
    LANGUAGES.iter().any(|(id, _)| *id == locale)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_table_round_trips() {
        for (index, (id, _)) in LANGUAGES.iter().enumerate() {
            assert_eq!(language_index(id), index as i32);
            assert_eq!(locale_at(index as i32), *id);
            assert!(is_supported(id));
        }
    }

    #[test]
    fn unknown_languages_fall_back_to_english() {
        assert!(!is_supported("xx"));
        assert_eq!(language_index("xx"), 0);
        assert_eq!(locale_at(99), DEFAULT_LANGUAGE);
        assert_eq!(locale_at(-1), DEFAULT_LANGUAGE);
    }

    #[test]
    fn set_language_resolves_unknown_to_the_default() {
        assert_eq!(set_language("xx"), DEFAULT_LANGUAGE);
        assert_eq!(set_language("zh-CN"), "zh-CN");
        // Leave the process in the default locale for other tests.
        set_language(DEFAULT_LANGUAGE);
    }
}
