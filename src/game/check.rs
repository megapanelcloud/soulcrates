//! Tries every item of the crates once, so that a typo shows in the log and not at an opening.

use soulshale_plugin::prelude::*;

use crate::catalog::Catalog;
use crate::game::items;

/// One line per item that cannot be built.
pub fn items(catalog: &Catalog) -> Vec<String> {
    let mut problems = Vec::new();
    for def in &catalog.crates {
        let mut note = |what: String, result: Result<()>| {
            if let Err(e) = result {
                problems.push(format!("crate {}: {what}: {e}", def.id));
            }
        };
        note("key".to_owned(), items::keys(def, 1, "").map(drop));
        note("icon".to_owned(), items::stacks(&def.icon).map(drop));
        for prize in &def.prizes {
            let what = format!("prize {}", prize.id);
            note(format!("{what} icon"), items::stacks(&prize.icon).map(drop));
            for item in &prize.items {
                note(what.clone(), items::stacks(item).map(drop));
            }
        }
    }
    problems
}
