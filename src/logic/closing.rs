//! What a closed menu means for the player's session.

/// What to do when a menu of a player with a session closes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Closed {
    /// The plugin is opening its next menu over the old one; the session is the new one's.
    Keep,
    /// The session is over.
    End,
    /// The session is over and the prize its animation showed is handed out now.
    EndAndDeliver,
}

/// `replaced`: another menu takes its place. `opening`: the plugin itself is opening that
/// menu. `spinning`: an animation runs. `gone`: the player left or cannot receive anything.
#[must_use]
pub fn closed(replaced: bool, opening: bool, spinning: bool, gone: bool) -> Closed {
    if replaced && opening {
        Closed::Keep
    } else if spinning && !gone {
        Closed::EndAndDeliver
    } else {
        Closed::End
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn somebody_elses_menu_ends_the_animation_and_hands_out_the_prize() {
        // A chest, a crafting table or another plugin's menu over a running animation.
        assert_eq!(closed(true, false, true, false), Closed::EndAndDeliver);
        assert_eq!(closed(true, false, false, false), Closed::End);
        // The plugin's own next menu.
        assert_eq!(closed(true, true, true, false), Closed::Keep);
        // Closed by the player, or by leaving.
        assert_eq!(closed(false, false, true, false), Closed::EndAndDeliver);
        assert_eq!(closed(false, false, true, true), Closed::End);
    }
}
