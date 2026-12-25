//! What the user reads, in the language they chose.
//!
//! The code only has English. [`tr`] looks for the other languages in the files of
//! `texts`, where each crate that shows something has one for each language. A text that is
//! missing there stays in English.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fmt::Display;
use std::sync::{LazyLock, PoisonError, RwLock, RwLockReadGuard};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Language {
    #[default]
    English,
    French,
}

impl Language {
    pub const ALL: [Self; 2] = [Self::English, Self::French];

    /// As those who speak it write it.
    pub fn name(self) -> &'static str {
        match self {
            Self::English => "English",
            Self::French => "Français",
        }
    }

    /// The two letters that every system uses.
    pub fn code(self) -> &'static str {
        match self {
            Self::English => "en",
            Self::French => "fr",
        }
    }

    /// The language of a locale. English for those that are not there.
    ///
    /// # Arguments
    ///
    /// * `locale` - The locale of the system, such as `fr_CA.UTF-8`.
    pub fn of_locale(locale: &str) -> Self {
        let code = locale.split(['-', '_', '.']).next().unwrap_or_default();
        let mut all = Self::ALL.into_iter();
        let known = all.find(|language| code.eq_ignore_ascii_case(language.code()));
        known.unwrap_or_default()
    }
}

/// Every plugin shares it.
static TEXTS: LazyLock<RwLock<Texts>> = LazyLock::new(|| {
    let mut texts = Texts::default();
    texts.add(Language::French, include_str!("../texts/fr.json"));
    RwLock::new(texts)
});

#[derive(Default)]
struct Texts {
    language: Language,
    /// From English. They stay for ever, as the code that shows them does.
    known: HashMap<Language, HashMap<String, &'static str>>,
}

impl Texts {
    /// Adds texts to a language. A text that is already there with the same translation is
    /// left alone, since a plugin that is reloaded gives it again. Another translation
    /// replaces the old one.
    ///
    /// # Arguments
    ///
    /// * `language` - The language of the texts.
    /// * `file` - A JSON object from English to the language.
    ///
    /// # Panics
    ///
    /// Panics if the file is not valid.
    fn add(&mut self, language: Language, file: &str) {
        let texts: HashMap<String, String> =
            serde_json::from_str(file).expect("the file of texts is valid");
        let known = self.known.entry(language).or_default();
        for (english, text) in texts {
            if known.get(&english).is_none_or(|old| *old != text) {
                known.insert(english, text.leak());
            }
        }
    }

    /// The text in the language of the user, if there is one.
    ///
    /// # Arguments
    ///
    /// * `english` - The text in English.
    fn find(&self, english: &str) -> Option<&'static str> {
        self.known.get(&self.language)?.get(english).copied()
    }
}

fn texts() -> RwLockReadGuard<'static, Texts> {
    TEXTS.read().unwrap_or_else(PoisonError::into_inner)
}

/// The language of the user.
pub fn language() -> Language {
    texts().language
}

/// Changes the language of the user.
///
/// # Arguments
///
/// * `language` - The new one.
pub fn set_language(language: Language) {
    let mut texts = TEXTS.write().unwrap_or_else(PoisonError::into_inner);
    texts.language = language;
}

/// Adds the texts of a plugin, or of the editor.
///
/// # Arguments
///
/// * `language` - The language of the texts.
/// * `file` - A JSON object from English to the language.
///
/// # Panics
///
/// Panics if the file is not valid, because it is a part of the program.
pub fn add_texts(language: Language, file: &str) {
    let mut texts = TEXTS.write().unwrap_or_else(PoisonError::into_inner);
    texts.add(language, file);
}

/// Translates a text. What users wrote must not go through it.
///
/// # Arguments
///
/// * `english` - The text in English.
pub fn tr(english: &str) -> &str {
    texts().find(english).unwrap_or(english)
}

/// Translates a text that has values, whose names are between braces.
///
/// ```
/// let text = ui_kit::tr_with("{count} files", &[("count", &3)]);
/// assert_eq!(text, "3 files");
/// ```
///
/// The names are only looked for once, because a value may have braces.
///
/// # Arguments
///
/// * `english` - The text in English.
/// * `values` - The names in the text, each with its value.
pub fn tr_with(english: &str, values: &[(&str, &dyn Display)]) -> String {
    let mut rest = tr(english);
    let mut text = String::new();
    while let Some((before, after)) = rest.split_once('{') {
        text.push_str(before);
        let (name, after) = after.split_once('}').unwrap_or((after, ""));
        match values.iter().find(|(known, _)| *known == name) {
            Some((_, value)) => text.push_str(&value.to_string()),
            None => debug_assert!(false, "`{english}` has no value for `{name}`"),
        }
        rest = after;
    }
    text + rest
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_locale_gives_a_language() {
        for locale in ["fr", "fr_FR.UTF-8", "fr-CA", "FR"] {
            assert_eq!(Language::of_locale(locale), Language::French);
        }
        for locale in ["en_US", "de_DE", "C", ""] {
            assert_eq!(Language::of_locale(locale), Language::English);
        }
    }

    #[test]
    fn a_missing_text_stays_in_english() {
        let mut texts = Texts::default();
        texts.add(Language::French, r#"{ "Save": "Enregistrer" }"#);
        assert_eq!(texts.find("Save"), None);
        texts.language = Language::French;
        assert_eq!(texts.find("Save"), Some("Enregistrer"));
        assert_eq!(texts.find("Open"), None);
    }

    #[test]
    fn values_are_put_where_the_text_wants_them() {
        let values: [(&str, &dyn Display); 2] = [("name", &"{count}"), ("count", &2)];
        let text = tr_with("{count} times {name}.", &values);
        assert_eq!(text, "2 times {count}.");
    }
}
