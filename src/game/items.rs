//! Item stacks: from crate files, the key items and the marked items of menus.

use soulshale_plugin::prelude::*;
use soulshale_plugin::{ItemStack, Profile};

use soulshale_plugin::Uuid;

use crate::logic::spec::{CrateDef, ItemSpec};
use crate::logic::text;
use crate::placeholders;

/// The data key that names the crate of a key item. Renaming an item does not write it, but a
/// player in creative mode can give themselves any data: only the seal makes a key pay.
const KEY: &str = "key";
/// The data key of the crate's secret on a key item.
const SEAL: &str = "seal";
/// The data key on every item a menu shows.
const MENU: &str = "menu";

/// Lines of names and lore are upright unless they ask for italics.
#[must_use]
pub fn upright(markup: &str) -> Text {
    Text::mini(&format!("<!italic>{markup}"))
}

fn meta(spec: &ItemSpec) -> ItemMeta {
    let mut meta = ItemMeta::new();
    if let Some(name) = &spec.name {
        meta = meta.name(upright(name));
    }
    if !spec.lore.is_empty() {
        meta = meta.lore(spec.lore.iter().map(|l| upright(l)));
    }
    for (enchantment, level) in &spec.enchantments {
        meta = if spec.material == "minecraft:enchanted_book" {
            meta.store_enchant(enchantment, *level)
        } else {
            meta.enchant(enchantment, *level)
        };
    }
    if let Some(value) = spec.model_data {
        #[allow(clippy::cast_possible_truncation, reason = "model data is small")]
        let value = value as f32;
        meta = meta.custom_model_data(value);
    }
    if let Some(model) = &spec.model {
        meta = meta.model(model);
    }
    if spec.unbreakable {
        meta = meta.unbreakable();
    }
    if spec.glint {
        meta = meta.glint(true);
    }
    if let Some(texture) = &spec.texture {
        meta = meta.profile(&Profile::textures(texture.clone()));
    }
    for (name, snbt) in &spec.components {
        meta = meta.component(name, snbt.clone());
    }
    meta
}

/// One stack of a spec with `count` items.
fn stack(spec: &ItemSpec, count: u32) -> Result<ItemStack> {
    ItemStack::of(&spec.material, count)
        .and_then(|s| s.with(&meta(spec)))
        .map_err(|e| Error::msg(format!("item {}: {e}", spec.material)))
}

/// How many of this item one slot holds.
fn most_per_stack(one: &ItemStack) -> u32 {
    let set = one.component("minecraft:max_stack_size").ok();
    set.and_then(|s| s.trim().parse().ok()).unwrap_or(64).clamp(1, 99)
}

/// The key under which every client has the name of an item in its own language.
#[must_use]
pub fn translation_key(material: &str) -> Option<String> {
    let name = ItemStack::of(material, 1).ok()?.component("minecraft:item_name").ok()?;
    text::translate_key(&name).map(str::to_owned)
}

/// The stacks of a spec, split as they fit into slots.
pub fn stacks(spec: &ItemSpec) -> Result<Vec<ItemStack>> {
    let one = stack(spec, 1)?;
    let most = most_per_stack(&one);
    let mut left = spec.amount.max(1);
    let mut out = Vec::new();
    while left > 0 {
        let count = left.min(most);
        let part = one.try_clone()?;
        part.set_count(count)?;
        out.push(part);
        left -= count;
    }
    Ok(out)
}

/// Key items of a crate, carrying its secret.
pub fn keys(def: &CrateDef, amount: u32, seal: &str) -> Result<Vec<ItemStack>> {
    let mut spec = def.key.clone();
    spec.amount = amount;
    let out = stacks(&spec)?;
    for key in &out {
        key.put_data(KEY, def.id.clone())?;
        key.put_data(SEAL, seal.to_owned())?;
    }
    Ok(out)
}

/// The crate a stack says it is a key of. Enough to keep the item from being used up; whether
/// it pays is up to its seal.
#[must_use]
pub fn key_of(stack: &ItemStack) -> Option<String> {
    if stack.is_empty() {
        return None;
    }
    stack.get_data::<String>(KEY).ok().flatten()
}

/// The secret a key item carries.
#[must_use]
pub fn seal_of(stack: &ItemStack) -> String {
    stack.get_data::<String>(SEAL).ok().flatten().unwrap_or_default()
}

/// Puts a session's token on a menu item.
pub fn stamp(stack: &ItemStack, token: &str) -> Result<()> {
    stack.put_data(MENU, token.to_owned())
}

/// The token on a menu item.
#[must_use]
pub fn token(stack: &ItemStack) -> Option<String> {
    stack.get_data::<String>(MENU).ok().flatten()
}

/// Marks a stack as belonging to a menu: clicks on a menu with a marked first slot change
/// nothing.
pub fn marked(stack: ItemStack) -> Result<ItemStack> {
    stack.put_data(MENU, true)?;
    Ok(stack)
}

/// Whether a stack was put into a menu by this plugin.
#[must_use]
pub fn is_marked(stack: &ItemStack) -> bool {
    !stack.is_empty() && stack.has_data(MENU).unwrap_or(false)
}

/// A menu item: an icon with a name and lore. Falls back to paper when the icon cannot be
/// built, so a typo in a file never breaks a menu.
pub fn icon(viewer: Uuid, spec: &ItemSpec, name: &str, lore: &[String]) -> Result<ItemStack> {
    let text = |line: &str| placeholders::shown(Some(viewer), line.to_owned());
    let mut shown = spec.clone();
    shown.name = Some(text(name));
    shown.lore = lore.iter().map(|line| text(line)).collect();
    let count = spec.amount.clamp(1, 64);
    let built = stack(&shown, 1).or_else(|_| {
        shown = ItemSpec {
            name: shown.name.clone(),
            lore: shown.lore.clone(),
            ..ItemSpec::new("minecraft:paper")
        };
        stack(&shown, 1)
    })?;
    if count > 1 && most_per_stack(&built) >= count {
        built.set_count(count)?;
    }
    built.apply(&ItemMeta::new().hide("minecraft:attribute_modifiers"))?;
    marked(built)
}

/// A decoration pane without a tooltip.
pub fn pane(material: &str) -> Result<ItemStack> {
    let stack = ItemStack::of(material, 1)?.with(&ItemMeta::new().hide_tooltip())?;
    marked(stack)
}
