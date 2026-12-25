//! Which language a player reads.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

/// The language a client of `locale` reads, as an index into `codes`: that language, else one
/// of the same family (`de_at` reads `de_de`), else the first one.
#[must_use]
pub fn pick<S: AsRef<str>>(codes: &[S], locale: Option<&str>) -> usize {
    let Some(locale) = locale.map(str::to_ascii_lowercase) else {
        return 0;
    };
    let exact = codes.iter().position(|c| c.as_ref() == locale);
    let wanted = family(&locale);
    // `de_de` before `de_at`: the language's own country speaks for it.
    let own = format!("{wanted}_{wanted}");
    exact
        .or_else(|| codes.iter().position(|c| c.as_ref() == own))
        .or_else(|| codes.iter().position(|c| family(c.as_ref()) == wanted))
        .unwrap_or(0)
}

/// `de` of `de_at`.
#[must_use]
pub fn family(code: &str) -> &str {
    code.split_once('_').map_or(code, |(family, _)| family)
}

/// The client language of the players online.
#[derive(Debug, Default)]
pub struct Readers(Mutex<HashMap<u128, Box<str>>>);

impl Readers {
    fn lock(&self) -> MutexGuard<'_, HashMap<u128, Box<str>>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Keeps a player's language; `true` if the player had another one before.
    pub fn set(&self, player: u128, locale: &str) -> bool {
        // A client names it; more than a language tag is none.
        if locale.len() > 16 {
            return false;
        }
        let before = self.lock().insert(player, locale.into());
        before.is_some_and(|before| !before.eq_ignore_ascii_case(locale))
    }

    /// The language a player's client reported.
    #[must_use]
    pub fn get(&self, player: u128) -> Option<Box<str>> {
        self.lock().get(&player).cloned()
    }

    /// Drops a player who left.
    pub fn forget(&self, player: u128) {
        self.lock().remove(&player);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_locale_reads_its_language_its_family_or_the_first() {
        let codes = ["en_us", "de_at", "de_de"];
        assert_eq!(pick(&codes, Some("de_DE")), 2);
        assert_eq!(pick(&codes, Some("de_at")), 1);
        assert_eq!(pick(&codes, Some("de_ch")), 2);
        assert_eq!(pick(&codes, Some("en_gb")), 0);
        assert_eq!(pick(&codes, Some("fr_fr")), 0);
        assert_eq!(pick(&codes, None), 0);
    }

    #[test]
    fn readers_are_known_until_they_leave() {
        let readers = Readers::default();
        assert!(!readers.set(1, "de_de"), "the first report is no change");
        assert!(!readers.set(1, "de_DE"));
        assert!(readers.set(1, "en_us"));
        assert!(!readers.set(2, &"x".repeat(40)));
        assert_eq!((readers.get(1).as_deref(), readers.get(2)), (Some("en_us"), None));
        readers.forget(1);
        assert_eq!(readers.get(1), None);
    }
}
