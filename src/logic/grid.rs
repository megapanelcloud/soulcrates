//! Which slots of an open menu are a crafting grid.

use std::ops::Range;

/// The input slots: 3×3 at a crafting table, 2×2 in the player's own inventory, where the
/// slots after them are armor and storage.
#[must_use]
pub fn crafting(at_table: bool) -> Range<u32> {
    if at_table { 1..10 } else { 1..5 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_storage_slot_is_no_grid_in_the_inventory() {
        assert!(!crafting(false).contains(&9));
        assert!(!crafting(false).contains(&5));
        assert!(crafting(false).contains(&4));
        assert!(crafting(true).contains(&9) && !crafting(true).contains(&10));
    }
}
