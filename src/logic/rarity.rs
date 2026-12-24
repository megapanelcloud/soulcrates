//! Rarities: how a prize looks and sounds, not how often it drops (that is its weight).

/// One rarity of `config.yml`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rarity {
    /// Its key.
    pub id: String,
    /// The shown name.
    pub name: String,
    /// A `MiniMessage` colour: a name or `#rrggbb`.
    pub color: String,
    /// The pane that marks it in menus.
    pub pane: String,
    /// The sound of winning it.
    pub sound: String,
    /// Whether everybody hears about a win.
    pub announce: bool,
}

impl Rarity {
    /// The built-in rarities, from the most common to the rarest.
    #[must_use]
    pub fn defaults() -> Vec<Rarity> {
        let make = |id: &str, name: &str, color: &str, pane: &str, sound: &str, announce| Rarity {
            id: id.to_owned(),
            name: name.to_owned(),
            color: color.to_owned(),
            pane: format!("minecraft:{pane}_stained_glass_pane"),
            sound: format!("minecraft:{sound}"),
            announce,
        };
        vec![
            make("common", "Common", "#c3cad5", "light_gray", "entity.experience_orb.pickup", false),
            make("uncommon", "Uncommon", "#6ee7a0", "lime", "entity.experience_orb.pickup", false),
            make("rare", "Rare", "#5ab8ff", "light_blue", "entity.player.levelup", false),
            make("epic", "Epic", "#c084fc", "purple", "entity.player.levelup", true),
            make("legendary", "Legendary", "#fbbf24", "orange", "ui.toast.challenge_complete", true),
        ]
    }
}

/// The rarity with an id, else the first one; `None` only for an empty list.
#[must_use]
pub fn find<'a>(all: &'a [Rarity], id: &str) -> Option<&'a Rarity> {
    all.iter().find(|r| r.id.eq_ignore_ascii_case(id)).or_else(|| all.first())
}

/// The position of a rarity, for sorting previews from common to rare.
#[must_use]
pub fn rank(all: &[Rarity], id: &str) -> usize {
    all.iter().position(|r| r.id.eq_ignore_ascii_case(id)).unwrap_or(0)
}
