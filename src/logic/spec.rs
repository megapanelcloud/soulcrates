//! Crate files (`crates/<id>.yml`) as typed values. A broken prize is noted and left out; a
//! crate without a usable prize is refused.

use yaml_rust2::Yaml;

use crate::logic::text::{is_id, title_case};
use crate::logic::yaml;

mod item;

pub use item::ItemSpec;

/// How a crate opens.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Animation {
    /// A strip rolling past a pointer.
    #[default]
    Csgo,
    /// One slot that flickers through prizes.
    Roulette,
    /// A light running around a ring.
    Wheel,
    /// A full menu that empties until the prize is left.
    Wonder,
    /// No menu: the prize at once, shown above the crate.
    Quick,
    /// Pick mystery boxes, then they are revealed.
    Cosmic,
}

impl Animation {
    /// The animation with a name.
    #[must_use]
    pub fn parse(name: &str) -> Option<Animation> {
        match name.to_ascii_lowercase().replace(['-', '_'], "").as_str() {
            "csgo" => Some(Animation::Csgo),
            "roulette" => Some(Animation::Roulette),
            "wheel" => Some(Animation::Wheel),
            "wonder" => Some(Animation::Wonder),
            "quick" | "quickcrate" => Some(Animation::Quick),
            "cosmic" => Some(Animation::Cosmic),
            _ => None,
        }
    }
}

/// One prize.
#[derive(Clone, Debug, PartialEq)]
pub struct Prize {
    /// Its key in the file.
    pub id: String,
    /// Its name as `MiniMessage`.
    pub name: String,
    /// What menus show.
    pub icon: ItemSpec,
    /// Its rarity's id.
    pub rarity: String,
    /// Its share of the draws.
    pub weight: f64,
    /// Items given.
    pub items: Vec<ItemSpec>,
    /// Console commands run.
    pub commands: Vec<String>,
    /// How often it can be won on the server; 0 for no limit.
    pub limit_server: u32,
    /// How often one player can win it; 0 for no limit.
    pub limit_player: u32,
    /// Players with this permission cannot win it.
    pub blocked_permission: Option<String>,
    /// Whether everybody hears about it; `None` follows the rarity.
    pub announce: Option<bool>,
}

/// One crate.
#[derive(Clone, Debug, PartialEq)]
pub struct CrateDef {
    /// The file name without `.yml`.
    pub id: String,
    /// Its name as `MiniMessage`.
    pub name: String,
    /// How it opens.
    pub animation: Animation,
    /// Its icon in the menu.
    pub icon: ItemSpec,
    /// Its slot in the menu, if fixed.
    pub slot: Option<u32>,
    /// Whether the menu lists it.
    pub listed: bool,
    /// Lines below its name.
    pub description: Vec<String>,
    /// Its key item.
    pub key: ItemSpec,
    /// Keys one opening costs.
    pub keys_per_open: u32,
    /// Lines of the hologram; empty for none.
    pub hologram: Vec<String>,
    /// Height of the hologram above the block.
    pub hologram_height: f64,
    /// Boxes a cosmic crate lets a player pick.
    pub picks: u32,
    /// Keys a sneaking player uses at once on a quick crate.
    pub mass_open: u32,
    /// The prizes in file order.
    pub prizes: Vec<Prize>,
}

impl CrateDef {
    /// Reads a parsed crate file. Problems that only drop a part are added to `notes`.
    pub fn from_yaml(id: &str, root: &Yaml, notes: &mut Vec<String>) -> Result<CrateDef, String> {
        if !is_id(id) {
            return Err("the file name may only hold a-z, 0-9, '-' and '_' (at most 40)".to_owned());
        }
        let animation = match yaml::text(&root["animation"]) {
            None => Animation::default(),
            Some(name) => Animation::parse(&name).ok_or_else(|| format!("unknown animation '{name}'"))?,
        };
        let mut prizes = Vec::new();
        for (prize_id, node) in yaml::entries(&root["prizes"]) {
            match prize(&prize_id, node) {
                Ok(prize) => prizes.push(prize),
                Err(e) => notes.push(format!("crate {id}, prize {prize_id}: {e}")),
            }
        }
        if prizes.is_empty() {
            return Err("it has no usable prize".to_owned());
        }
        if prizes.len() > 140 {
            return Err("it has more than 140 prizes".to_owned());
        }
        let name = yaml::text(&root["name"]).unwrap_or_else(|| title_case(id));
        let default_key = ItemSpec::new("minecraft:tripwire_hook");
        let key = match &root["key"] {
            Yaml::BadValue => {
                ItemSpec { name: Some(format!("{name} <gray>Key")), glint: true, ..default_key }
            }
            node => ItemSpec::read(node, &default_key).map_err(|e| format!("key: {e}"))?,
        };
        let icon = match &root["icon"] {
            Yaml::BadValue => ItemSpec::new("minecraft:chest"),
            node => {
                ItemSpec::read(node, &ItemSpec::new("minecraft:chest")).map_err(|e| format!("icon: {e}"))?
            }
        };
        Ok(CrateDef {
            id: id.to_owned(),
            name,
            animation,
            icon,
            slot: yaml::count(&root["slot"], 53),
            listed: yaml::flag(&root["listed"]).unwrap_or(true),
            description: yaml::texts(&root["description"]),
            key,
            keys_per_open: yaml::count(&root["keys-per-open"], 64).unwrap_or(1).max(1),
            hologram: yaml::texts(&root["hologram"]["lines"]),
            hologram_height: yaml::float(&root["hologram"]["height"])
                .filter(|h| (0.0..=16.0).contains(h))
                .unwrap_or(1.25),
            picks: yaml::count(&root["picks"], 9).unwrap_or(3).max(1),
            mass_open: yaml::count(&root["mass-open"], 64).unwrap_or(10).max(1),
            prizes,
        })
    }

    /// The prize with an id.
    #[must_use]
    pub fn prize(&self, id: &str) -> Option<&Prize> {
        self.prizes.iter().find(|p| p.id == id)
    }

    /// The most stacks one opening can give.
    #[must_use]
    pub fn most_stacks(&self) -> usize {
        let mut stacks: Vec<usize> =
            self.prizes.iter().map(|p| p.items.iter().map(ItemSpec::stacks).sum()).collect();
        stacks.sort_unstable_by(|a, b| b.cmp(a));
        let draws = if self.animation == Animation::Cosmic { self.picks } else { 1 };
        // A cosmic opening may draw the largest prize every time.
        stacks.first().copied().unwrap_or(0) * draws as usize
    }
}

fn prize(id: &str, node: &Yaml) -> Result<Prize, String> {
    if !is_id(id) {
        return Err("its key may only hold a-z, 0-9, '-' and '_'".to_owned());
    }
    let weight = yaml::float(&node["weight"]).filter(|w| w.is_finite() && *w > 0.0);
    let weight = weight.ok_or("it needs a weight above 0")?;
    let mut items = Vec::new();
    for entry in node["items"].as_vec().into_iter().flatten() {
        items.push(ItemSpec::read(entry, &ItemSpec::new(""))?);
    }
    let commands: Vec<String> = yaml::texts(&node["commands"])
        .into_iter()
        .map(|c| c.trim().trim_start_matches('/').to_owned())
        .filter(|c| !c.is_empty())
        .collect();
    if items.is_empty() && commands.is_empty() {
        return Err("it gives neither items nor commands".to_owned());
    }
    let icon = match &node["icon"] {
        Yaml::BadValue => items.first().cloned().unwrap_or_else(|| ItemSpec::new("minecraft:paper")),
        icon => ItemSpec::read(icon, &ItemSpec::new("minecraft:paper")).map_err(|e| format!("icon: {e}"))?,
    };
    let name =
        yaml::text(&node["name"]).or_else(|| icon.name.clone()).unwrap_or_else(|| title_case(&icon.material));
    Ok(Prize {
        id: id.to_owned(),
        name,
        icon,
        rarity: yaml::text(&node["rarity"]).unwrap_or_else(|| "common".to_owned()),
        weight,
        items,
        commands,
        limit_server: yaml::count(&node["limit-server"], u32::MAX).unwrap_or(0),
        limit_player: yaml::count(&node["limit-player"], u32::MAX).unwrap_or(0),
        blocked_permission: yaml::text(&node["blocked-permission"]).filter(|p| !p.is_empty()),
        announce: yaml::flag(&node["announce"]),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(id: &str, text: &str, notes: &mut Vec<String>) -> Result<CrateDef, String> {
        CrateDef::from_yaml(id, &yaml::parse(text)?, notes)
    }

    const FILE: &str = r#"
name: "<gold>Vote"
animation: wheel
keys-per-open: 2
hologram: {lines: ["a", "b"], height: 2}
prizes:
  gems:
    weight: 5
    rarity: rare
    items:
      - {material: diamond, amount: 70}
      - emerald
  money:
    weight: 1.5
    commands: "/give %player% apple"
  broken:
    weight: 0
    items: [stone]
  empty:
    weight: 1
"#;

    #[test]
    fn a_crate_file_is_read() {
        let mut notes = Vec::new();
        let def = read("vote", FILE, &mut notes).unwrap();
        assert_eq!(def.animation, Animation::Wheel);
        assert_eq!((def.keys_per_open, def.hologram.len(), def.hologram_height), (2, 2, 2.0));
        assert_eq!(def.prizes.len(), 2);
        assert_eq!(notes.len(), 2, "{notes:?}");
        assert_eq!(def.prizes[0].name, "Diamond");
        assert_eq!(def.prizes[1].commands, ["give %player% apple"]);
        assert_eq!(def.key.material, "minecraft:tripwire_hook");
        assert_eq!(def.most_stacks(), 3, "70 diamonds are two stacks, plus the emerald");
    }

    #[test]
    fn broken_crates_are_refused() {
        let mut notes = Vec::new();
        assert!(read("Vote!", FILE, &mut notes).is_err());
        assert!(read("a", "animation: quad\n", &mut notes).is_err());
        assert!(read("a", "name: x\n", &mut notes).is_err());
        assert!(read("a", ": : :", &mut notes).is_err());
    }
}
