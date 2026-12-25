//! `config.yml` as typed settings.

use yaml_rust2::Yaml;

use crate::logic::rarity::Rarity;
use crate::logic::yaml;

/// The settings of the plugin.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    /// The file in `lang/` everybody reads; `None` follows each player's client.
    pub language: Option<String>,
    /// Sounds while crates open.
    pub sounds: bool,
    /// Particles on a win.
    pub particles: bool,
    /// Floating text above crate blocks.
    pub holograms: bool,
    /// Whether rare wins are told to everybody.
    pub announce: bool,
    /// From common to rare.
    pub rarities: Vec<Rarity>,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            language: None,
            sounds: true,
            particles: true,
            holograms: true,
            announce: true,
            rarities: Rarity::defaults(),
        }
    }
}

/// Adds the `minecraft:` namespace when there is none.
fn namespaced(name: &str) -> String {
    if name.contains(':') { name.to_owned() } else { format!("minecraft:{name}") }
}

fn rarity(id: &str, node: &Yaml) -> Rarity {
    let base = Rarity::defaults().into_iter().find(|r| r.id == id);
    let base = base.unwrap_or_else(|| Rarity {
        id: id.to_owned(),
        name: crate::logic::text::title_case(id),
        color: "white".to_owned(),
        pane: "minecraft:white_stained_glass_pane".to_owned(),
        sound: "minecraft:entity.experience_orb.pickup".to_owned(),
        announce: false,
    });
    // The colour becomes a tag, so it must not be able to close one.
    let color = yaml::text(&node["color"])
        .filter(|c| c.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'#' || b == b'_'));
    Rarity {
        id: base.id,
        name: yaml::text(&node["name"]).unwrap_or(base.name),
        color: color.unwrap_or(base.color),
        pane: yaml::text(&node["pane"]).map_or(base.pane, |p| namespaced(&p)),
        sound: yaml::text(&node["sound"]).map_or(base.sound, |s| namespaced(&s)),
        announce: yaml::flag(&node["announce"]).unwrap_or(base.announce),
    }
}

impl Settings {
    /// Reads the file; what it leaves out keeps its default.
    #[must_use]
    pub fn from_yaml(root: &Yaml) -> Settings {
        let base = Settings::default();
        let flag = |key: &str, default| yaml::flag(&root[key]).unwrap_or(default);
        let language = yaml::text(&root["language"])
            .filter(|l| l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-'))
            .filter(|l| !l.eq_ignore_ascii_case("auto"));
        // Up to 0.1.4 the shipped file said `en_us` when the admin had chosen nothing.
        let old = yaml::count(&root["config-version"], u32::MAX).unwrap_or(1) < 2;
        let language = language.filter(|l| !(old && l == "en_us"));
        let rarities: Vec<Rarity> =
            yaml::entries(&root["rarities"]).map(|(id, node)| rarity(&id, node)).collect();
        Settings {
            language,
            sounds: flag("sounds", base.sounds),
            particles: flag("particles", base.particles),
            holograms: flag("holograms", base.holograms),
            announce: flag("announce-wins", base.announce),
            rarities: if rarities.is_empty() { base.rarities } else { rarities },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> Settings {
        Settings::from_yaml(&yaml::parse(text).unwrap())
    }

    #[test]
    fn the_shipped_config_is_the_default() {
        assert_eq!(read(include_str!("../defaults/config.yml")), Settings::default());
    }

    #[test]
    fn a_language_is_fixed_only_when_chosen() {
        let language = |text: &str| read(text).language;
        assert_eq!(language("config-version: 1\nlanguage: en_us"), None);
        assert_eq!(language("config-version: 2\nlanguage: en_us").as_deref(), Some("en_us"));
        assert_eq!(language("language: de_de").as_deref(), Some("de_de"));
        assert_eq!(language("config-version: 2\nlanguage: AUTO"), None);
    }

    #[test]
    fn own_rarities_and_bad_values() {
        let read =
            read("language: ../x\nrarities:\n  mythic: {color: 'red>', pane: red_stained_glass_pane}\n");
        assert_eq!(read.language, None);
        assert_eq!(read.rarities.len(), 1);
        assert_eq!((read.rarities[0].name.as_str(), read.rarities[0].color.as_str()), ("Mythic", "white"));
        assert_eq!(read.rarities[0].pane, "minecraft:red_stained_glass_pane");
    }
}
