//! `/crates` (also `/crate`) and `/keys`.

use soulshale_plugin::prelude::*;
use soulshale_plugin::{
    ArgType, Command, Concurrent, Invocation, PermissionDefault, Player, Sender, SuggestRequest, Uuid,
};

use crate::SoulCrates;
use crate::catalog::{Catalog, Edition};
use crate::logic::text::strip;
use crate::placeholders::shown;
use crate::state::Core;

mod admin;
mod keys;
mod player;
mod spots;

pub type Node = Command<SoulCrates, Concurrent>;

/// Permission nodes and who has them without a permission plugin.
const PERMISSIONS: [(&str, PermissionDefault); 14] = [
    ("soulcrates.gui", PermissionDefault::True),
    ("soulcrates.open", PermissionDefault::True),
    ("soulcrates.preview", PermissionDefault::True),
    ("soulcrates.keys", PermissionDefault::True),
    ("soulcrates.transfer", PermissionDefault::True),
    ("soulcrates.keys.others", PermissionDefault::Op),
    ("soulcrates.command.open", PermissionDefault::Op),
    ("soulcrates.give", PermissionDefault::Op),
    ("soulcrates.take", PermissionDefault::Op),
    ("soulcrates.forceopen", PermissionDefault::Op),
    ("soulcrates.set", PermissionDefault::Op),
    ("soulcrates.list", PermissionDefault::Op),
    ("soulcrates.reload", PermissionDefault::Op),
    ("soulcrates.exclude.giveall", PermissionDefault::False),
];

/// Who a command answers. Kept for answers that come later.
#[derive(Clone, Copy, Debug)]
pub struct Replier(Option<Uuid>);

impl Replier {
    /// The sender of a command.
    #[must_use]
    pub fn of(inv: &Invocation<'_>) -> Replier {
        Replier(match inv.sender() {
            Sender::Player(player) => Some(player),
            _ => None,
        })
    }

    /// The texts as whoever asked reads them.
    #[must_use]
    pub fn edition<'a>(self, core: &Core, catalog: &'a Catalog) -> &'a Edition {
        self.0.map_or_else(|| catalog.default_edition(), |player| core.edition(catalog, player))
    }

    /// Sends a markup line, without its tags to the console.
    pub fn line(self, markup: &str) -> Result<()> {
        match self.0 {
            Some(player) => Player::new(player).send(Text::mini(&shown(Some(player), markup.to_owned()))),
            None => {
                soulshale_plugin::info!("{}", strip(&shown(None, markup.to_owned())));
                Ok(())
            }
        }
    }

    /// Sends a message of `lang/` with the prefix.
    pub fn say(self, core: &Core, key: &str, values: &[(&str, &str)]) -> Result<()> {
        let catalog = core.catalog();
        let lang = &self.edition(core, &catalog).lang;
        self.line(&format!("{}{}", lang.raw("prefix", &[]), lang.raw(key, values)))
    }
}

pub fn literal(name: &str) -> Node {
    Node::literal(name)
}

pub fn word(name: &str) -> Node {
    Node::argument(name, ArgType::Word)
}

pub fn amount(name: &str) -> Node {
    Node::argument(name, ArgType::Integer { min: Some(1), max: Some(10_000) })
}

/// A crate id with suggestions.
pub fn crate_arg() -> Node {
    word("crate").suggests(|this: &SoulCrates, _: &Ctx<'_>, _: &SuggestRequest<'_>| {
        Ok(this.core.catalog().crates.iter().map(|c| c.id.clone()).collect())
    })
}

/// A player name with the online players suggested.
pub fn name_arg() -> Node {
    word("player").suggests(|_: &SoulCrates, _: &Ctx<'_>, _: &SuggestRequest<'_>| {
        Player::online()?.iter().map(Player::name).collect()
    })
}

fn tree(name: &str) -> Node {
    let root = literal(name).executes(player::menu);
    let root = player::add(root);
    let root = keys::add(root);
    spots::add(admin::add(root))
}

/// Registers the permissions and commands.
pub fn register(load: &mut Load<SoulCrates, Concurrent>) -> Result<()> {
    for (node, default) in PERMISSIONS {
        load.permission(node, default)?;
    }
    load.command(tree("crates"))?;
    load.command(tree("crate"))?;
    load.command(player::keys_alias(literal("keys")))
}
