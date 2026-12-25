//! Texts in the files that come in more than one language: `name` next to `name_de`.

use yaml_rust2::Yaml;
use yaml_rust2::yaml::Hash;

use crate::logic::language::family;

/// Keys whose value a player reads; each may also come as `<key>_<language>`.
const TEXT_KEYS: [&str; 4] = ["name", "description", "lore", "lines"];

fn key(name: &str) -> Yaml {
    Yaml::String(name.to_owned())
}

/// The document as a reader of `code` sees it: a text with a variant for that language, such
/// as `name_de_at` or `name_de`, is replaced by it.
#[must_use]
pub fn localize(node: &Yaml, code: &str) -> Yaml {
    match node {
        Yaml::Hash(map) => {
            let mut out: Hash = map.iter().map(|(k, v)| (k.clone(), localize(v, code))).collect();
            for text in TEXT_KEYS {
                let variant = [code, family(code)]
                    .iter()
                    .find_map(|language| map.get(&key(&format!("{text}_{language}"))));
                if let Some(value) = variant {
                    out.insert(key(text), value.clone());
                }
            }
            Yaml::Hash(out)
        }
        Yaml::Array(items) => Yaml::Array(items.iter().map(|item| localize(item, code)).collect()),
        other => other.clone(),
    }
}

/// Gives a file the variants of the shipped one for every text still as it was shipped, so
/// that files written by an earlier version follow the players' languages too.
pub fn borrow(own: &mut Yaml, shipped: &Yaml) {
    let (Yaml::Hash(own), Yaml::Hash(shipped)) = (own, shipped) else {
        return;
    };
    for text in TEXT_KEYS {
        let unchanged = own.get(&key(text)).is_some_and(|v| shipped.get(&key(text)) == Some(v));
        if !unchanged {
            continue;
        }
        let prefix = format!("{text}_");
        for (name, value) in shipped {
            if name.as_str().is_some_and(|n| n.starts_with(&prefix)) && !own.contains_key(name) {
                own.insert(name.clone(), value.clone());
            }
        }
    }
    for (name, value) in shipped {
        if let Some(mine) = own.get_mut(name) {
            borrow(mine, value);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::yaml::{self, text};

    fn doc(source: &str) -> Yaml {
        yaml::parse(source).unwrap()
    }

    #[test]
    fn a_reader_gets_the_variant_of_the_language() {
        let file =
            doc("name: Box\nname_de: Kiste\nkey: {name: Key, name_de_at: Schlüssel}\nb: {name_de: Nur}\n");
        let german = localize(&file, "de_de");
        assert_eq!(text(&german["name"]).as_deref(), Some("Kiste"));
        assert_eq!(text(&german["key"]["name"]).as_deref(), Some("Key"));
        assert_eq!(text(&german["b"]["name"]).as_deref(), Some("Nur"));
        assert_eq!(text(&localize(&file, "de_at")["key"]["name"]).as_deref(), Some("Schlüssel"));
        assert_eq!(text(&localize(&file, "en_us")["name"]).as_deref(), Some("Box"));
    }

    #[test]
    fn only_texts_left_as_shipped_take_the_shipped_variant() {
        let shipped = doc("name: Box\nname_de: Kiste\nkey: {name: Key, name_de: Schlüssel}\n");
        let mut own = doc("name: My Box\nkey: {name: Key}\n");
        borrow(&mut own, &shipped);
        let german = localize(&own, "de_de");
        assert_eq!(text(&german["name"]).as_deref(), Some("My Box"));
        assert_eq!(text(&german["key"]["name"]).as_deref(), Some("Schlüssel"));
        let mut own = doc("name: Box\nname_de: Eigene\n");
        borrow(&mut own, &shipped);
        assert_eq!(text(&localize(&own, "de_de")["name"]).as_deref(), Some("Eigene"));
    }
}
