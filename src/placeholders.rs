//! `%soulcrates_...%` for other plugins. Answers come from memory only: they are asked from any
//! thread.

use std::sync::Arc;

use soulshale_plugin::Uuid;
use soulshale_plugin::services::{self, ServicePriority};

use crate::logic::text;
use crate::state::{Core, Stats, id, lock};

/// `keys_<crate>`, `keys_total`, `opened_<crate>` and `opened_total`.
fn answer(stats: &Stats, params: &str) -> Option<String> {
    let (kind, rest) = params.split_once('_')?;
    let values = match kind {
        "keys" => &stats.keys,
        "opened" => &stats.opened,
        _ => return None,
    };
    let value = if rest.eq_ignore_ascii_case("total") {
        values.values().fold(0i64, |sum, v| sum.saturating_add(*v))
    } else {
        *values.get(&rest.to_ascii_lowercase())?
    };
    Some(value.to_string())
}

/// A text from the files as `player` sees it: placeholders of other plugins filled in, each
/// value as plain text.
#[must_use]
pub fn shown(player: Option<Uuid>, markup: String) -> String {
    if !markup.contains('%') {
        return markup;
    }
    // Without a provider plugin the text stays as written.
    text::foreign(&markup, |written| {
        services::resolve_placeholders(player, written).ok().filter(|value| value != written)
    })
}

/// Offers the values; without them the plugin works as well.
pub fn register(core: Arc<Core>) {
    let provided =
        services::register_placeholders("soulcrates", ServicePriority::Normal, move |player, params| {
            let stats = lock(&core.stats);
            answer(stats.get(&id(player?))?, params)
        });
    if let Err(e) = provided {
        soulshale_plugin::warn!("no placeholders: {e}");
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    #[test]
    fn answers_keys_and_openings() {
        let stats = Stats {
            keys: HashMap::from([("vote".to_owned(), 3), ("cosmic".to_owned(), 2)]),
            opened: HashMap::from([("vote".to_owned(), 7)]),
        };
        assert_eq!(answer(&stats, "keys_vote").as_deref(), Some("3"));
        assert_eq!(answer(&stats, "keys_total").as_deref(), Some("5"));
        assert_eq!(answer(&stats, "opened_total").as_deref(), Some("7"));
        assert_eq!(answer(&stats, "keys_none"), None);
        assert_eq!(answer(&stats, "wins_vote"), None);
        assert_eq!(answer(&stats, "keys"), None);
    }
}
