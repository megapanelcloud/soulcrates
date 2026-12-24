//! An item as a crate file writes it: a material name, or a map.

use yaml_rust2::Yaml;

use crate::logic::yaml;

/// The most items one entry gives.
const MOST: u32 = 64 * 36;

/// One item of a crate file.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ItemSpec {
    /// `minecraft:diamond`.
    pub material: String,
    /// How many.
    pub amount: u32,
    /// Its custom name as `MiniMessage`.
    pub name: Option<String>,
    /// Lore lines.
    pub lore: Vec<String>,
    /// Enchantments with their levels.
    pub enchantments: Vec<(String, u32)>,
    /// A custom model data number.
    pub model_data: Option<f64>,
    /// An item model of a resource pack.
    pub model: Option<String>,
    /// Never loses durability.
    pub unbreakable: bool,
    /// Shimmers without an enchantment.
    pub glint: bool,
    /// A player head's texture value.
    pub texture: Option<String>,
    /// Further components as `name` and SNBT.
    pub components: Vec<(String, String)>,
}

/// Adds the `minecraft:` namespace when there is none.
fn namespaced(name: &str) -> String {
    let name = name.trim().to_ascii_lowercase();
    if name.is_empty() || name.contains(':') { name } else { format!("minecraft:{name}") }
}

impl ItemSpec {
    /// One plain item.
    #[must_use]
    pub fn new(material: &str) -> ItemSpec {
        ItemSpec { material: material.to_owned(), amount: 1, ..ItemSpec::default() }
    }

    /// Reads an item; keys a map leaves out keep those of `base`.
    pub fn read(node: &Yaml, base: &ItemSpec) -> Result<ItemSpec, String> {
        let mut item = base.clone();
        if let Yaml::String(material) = node {
            item.material = namespaced(material);
        } else if node.as_hash().is_some() {
            if let Some(material) = yaml::text(&node["material"]) {
                item.material = namespaced(&material);
            }
            item.amount = yaml::count(&node["amount"], MOST).unwrap_or(item.amount).max(1);
            item.name = yaml::text(&node["name"]).or(item.name);
            if !node["lore"].is_badvalue() {
                item.lore = yaml::texts(&node["lore"]);
            }
            item.enchantments = yaml::entries(&node["enchantments"])
                .filter_map(|(k, v)| Some((namespaced(&k), yaml::count(v, 255)?)))
                .collect();
            item.model_data = yaml::float(&node["custom-model-data"]).filter(|v| *v >= 0.0);
            item.model = yaml::text(&node["item-model"]);
            item.unbreakable = yaml::flag(&node["unbreakable"]).unwrap_or(false);
            item.glint = yaml::flag(&node["glint"]).unwrap_or(item.glint);
            item.texture = yaml::text(&node["head-texture"]);
            item.components = yaml::entries(&node["components"])
                .filter_map(|(k, v)| Some((namespaced(&k), yaml::text(v)?)))
                .collect();
        } else {
            return Err("an item is a material name or a map".to_owned());
        }
        if item.material.is_empty() {
            return Err("an item needs a material".to_owned());
        }
        Ok(item)
    }

    /// The stacks its amount takes in an inventory at most (tools do not stack, so callers
    /// check the real stack size too).
    #[must_use]
    pub fn stacks(&self) -> usize {
        self.amount.div_ceil(64) as usize
    }
}
