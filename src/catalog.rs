//! Everything read from the files, once for every language. Replaced as a whole on reload.

use std::sync::Arc;

use yaml_rust2::Yaml;

use crate::config::Settings;
use crate::lang::{BUILT_IN, Lang};
use crate::logic::language;
use crate::logic::localize::{borrow, localize};
use crate::logic::rarity::Rarity;
use crate::logic::spec::CrateDef;
use crate::logic::yaml;
use crate::storage::{self, Storage};

/// The files as readers of one language see them.
pub struct Edition {
    /// The language, such as `de_de`.
    pub code: String,
    /// The texts of `lang/`.
    pub lang: Lang,
    /// The rarities with their names.
    pub rarities: Vec<Rarity>,
    /// The crates with their texts.
    pub crates: Vec<Arc<CrateDef>>,
}

impl Edition {
    /// The crate with an id.
    #[must_use]
    pub fn find(&self, id: &str) -> Option<&Arc<CrateDef>> {
        self.crates.iter().find(|c| c.id.eq_ignore_ascii_case(id))
    }

    /// This language's copy of a crate, for showing it.
    #[must_use]
    pub fn crate_of<'a>(&'a self, def: &'a Arc<CrateDef>) -> &'a Arc<CrateDef> {
        self.find(&def.id).unwrap_or(def)
    }
}

/// What the plugin was told by its files.
pub struct Catalog {
    /// `config.yml`.
    pub settings: Settings,
    /// The crates by id with their default texts: what keys, prizes and the console use.
    pub crates: Vec<Arc<CrateDef>>,
    /// The default language first.
    editions: Vec<Edition>,
}

/// The files of the crates and the settings, parsed once.
struct Sources {
    config: Yaml,
    crates: Vec<(String, Yaml)>,
}

impl Sources {
    fn read(storage: &Storage, problems: &mut Vec<String>) -> Sources {
        let parse = |name: &str, text: &str, problems: &mut Vec<String>| {
            yaml::parse(text).map_err(|e| problems.push(format!("{name}: {e}"))).ok()
        };
        let shipped = |text: Option<&str>| text.and_then(|t| yaml::parse(t).ok());
        let config = storage.config().unwrap_or_else(|e| {
            problems.push(format!("config.yml: {e}"));
            String::new()
        });
        let mut config = parse("config.yml", &config, problems).unwrap_or(Yaml::Null);
        if let Some(shipped) = shipped(Some(storage::CONFIG)) {
            borrow(&mut config, &shipped);
        }
        let mut crates = Vec::new();
        for (id, text) in storage.crates(problems) {
            if let Some(mut doc) = parse(&format!("crate {id}"), &text, problems) {
                if let Some(shipped) = shipped(storage::shipped_crate(&id)) {
                    borrow(&mut doc, &shipped);
                }
                crates.push((id, doc));
            }
        }
        Sources { config, crates }
    }

    fn settings(&self, code: &str) -> Settings {
        Settings::from_yaml(&localize(&self.config, code))
    }

    fn crates(&self, code: &str, problems: &mut Vec<String>) -> Vec<Arc<CrateDef>> {
        let mut crates = Vec::new();
        for (id, doc) in &self.crates {
            match CrateDef::from_yaml(id, &localize(doc, code), problems) {
                Ok(def) => crates.push(Arc::new(def)),
                Err(e) => problems.push(format!("crate {id}: {e}")),
            }
        }
        crates
    }
}

/// The languages there are texts for, the default one first. A fixed `language` is the only one.
fn codes(fixed: Option<&str>, files: Vec<String>) -> Vec<String> {
    if let Some(fixed) = fixed {
        return vec![fixed.to_owned()];
    }
    let mut codes: Vec<String> = Vec::new();
    for code in BUILT_IN.iter().map(|(code, _)| (*code).to_owned()).chain(files) {
        if !codes.contains(&code) {
            codes.push(code);
        }
    }
    codes
}

impl Catalog {
    /// Reads all files. Broken parts are left out and listed.
    pub fn read(storage: &Storage, problems: &mut Vec<String>) -> Catalog {
        let sources = Sources::read(storage, problems);
        let fixed = Settings::from_yaml(&sources.config).language;
        let codes = codes(fixed.as_deref(), storage.languages());
        let mut editions = Vec::new();
        for (index, code) in codes.into_iter().enumerate() {
            let file = storage.language(&code).unwrap_or_else(|e| {
                problems.push(e);
                None
            });
            let lang = Lang::load(&code, file.as_deref(), problems);
            // What is wrong with a crate is said once, not once per language.
            let mut repeated = Vec::new();
            let crates = sources.crates(&code, if index == 0 { &mut *problems } else { &mut repeated });
            let rarities = sources.settings(&code).rarities;
            editions.push(Edition { code, lang, rarities, crates });
        }
        let first = editions.first();
        let code = first.map_or("en_us", |e| &e.code);
        let settings = sources.settings(code);
        let crates = first.map(|e| e.crates.clone()).unwrap_or_default();
        Catalog { settings, crates, editions }
    }

    /// The crate with an id.
    #[must_use]
    pub fn find(&self, id: &str) -> Option<&Arc<CrateDef>> {
        self.crates.iter().find(|c| c.id.eq_ignore_ascii_case(id))
    }

    /// Which edition a client of `locale` reads.
    #[must_use]
    pub fn edition_for(&self, locale: Option<&str>) -> usize {
        let codes: Vec<&str> = self.editions.iter().map(|e| e.code.as_str()).collect();
        language::pick(&codes, locale)
    }

    /// The edition with an index; the default one for an index there is not.
    #[must_use]
    pub fn edition(&self, index: usize) -> &Edition {
        // There is always at least one language.
        &self.editions[if index < self.editions.len() { index } else { 0 }]
    }

    /// The edition of the console and of what is stored.
    #[must_use]
    pub fn default_edition(&self) -> &Edition {
        self.edition(0)
    }

    /// The number of languages.
    #[must_use]
    pub fn editions(&self) -> usize {
        self.editions.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fixed_language_is_the_only_one() {
        assert_eq!(codes(Some("de_de"), vec!["fr_fr".to_owned()]), ["de_de"]);
        let files = ["de_de", "en_us", "fr_fr"].map(str::to_owned).to_vec();
        assert_eq!(codes(None, files), ["en_us", "de_de", "fr_fr"]);
    }

    #[test]
    fn every_shipped_crate_has_german_texts() {
        for (id, text) in storage::CRATES {
            let doc = yaml::parse(text).unwrap();
            let mut notes = Vec::new();
            let [english, german] = ["en_us", "de_de"]
                .map(|code| CrateDef::from_yaml(id, &localize(&doc, code), &mut notes).unwrap());
            assert!(notes.is_empty(), "{id}: {notes:?}");
            assert_ne!(english.name, german.name, "{id}");
            assert_ne!(english.key.lore, german.key.lore, "{id}");
            assert_eq!(english.prizes.len(), german.prizes.len(), "{id}");
        }
    }
}
