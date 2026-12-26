//! The Tool Swap tweak: a spare takes the hand when a tool breaks (or just
//! before), and a fresh stack when the last block is placed.
use crate::game::{Game, Screen};
use horizon_client::menu::Input;

/// Durability left at which "swap before breaking" moves a tool away. Two, as
/// some tools lose two points at once.
const LOW: u32 = 2;

/// `(material rank, kind)` of a tiered tool: rank by mining level, then speed.
fn tier(item: &str) -> Option<(u8, &str)> {
    let name = item.strip_prefix("minecraft:")?;
    let (material, kind) = name.split_once('_')?;
    if !["pickaxe", "axe", "shovel", "hoe", "sword", "spear"].contains(&kind) {
        return None;
    }
    let rank = [
        "wooden",
        "golden",
        "stone",
        "copper",
        "iron",
        "diamond",
        "netherite",
    ]
    .iter()
    .position(|m| *m == material)?;
    Some((rank as u8, kind))
}

impl Game<'_> {
    /// Runs each tick: compares the hand with what it held the tick before.
    pub(in crate::game) fn tick_tool_swap(&mut self) {
        let before = self.tweaks.held.take();
        let extras = &self.settings.extras;
        if !extras.tool_swap
            || self.screen != Screen::Playing
            || self.creative
            || self.carried.is_some()
            || self
                .player
                .as_ref()
                .is_none_or(|p| p.health.dead_or_dying())
        {
            return;
        }
        let (blocks, early) = (extras.tool_swap_blocks, extras.tool_swap_early);
        let selected = self.selected;
        let now = self.inventory[selected].clone();
        match (&now, &before) {
            // Nearly broken: move it out while a spare can take its place.
            (Some(tool), _) if early && self.durability_left(tool).is_some_and(|d| d <= LOW) => {
                self.swap_in_tool(&tool.item, LOW);
            }
            // The hand emptied without the player changing slots.
            (None, Some((slot, old))) if *slot == selected => {
                if self.durability_left(old).is_some_and(|d| d <= LOW) {
                    self.swap_in_tool(&old.item, if early { LOW } else { 0 });
                } else if blocks
                    && old.count == 1
                    && self.pack.assets.registry.default_state(&old.item).is_some()
                    // Not the F key, which moves it to the other hand.
                    && self.offhand.as_ref().is_none_or(|o| o.item != old.item)
                {
                    let spare = (9..36).chain(0..9).find(|&i| {
                        self.inventory[i]
                            .as_ref()
                            .is_some_and(|s| s.item == old.item)
                    });
                    if let Some(spare) = spare {
                        self.tweak_click(spare, selected as i32, Input::Swap);
                    }
                }
            }
            _ => {}
        }
        self.tweaks.held = self.inventory[selected].clone().map(|s| (selected, s));
    }

    /// Durability left, for a stack that can wear out.
    fn durability_left(&self, stack: &horizon_client::items::ItemStack) -> Option<u32> {
        let max = self.items().stack_max_damage(stack) as u32;
        (max > 0).then(|| max.saturating_sub(stack.damage as u32))
    }

    /// Swaps the best spare for `item` into the selected hotbar slot: one with
    /// more than `floor` durability left.
    fn swap_in_tool(&mut self, item: &str, floor: u32) {
        let extras = &self.settings.extras;
        let wanted = tier(item);
        // In the inventory screen's reading order: main rows, then hotbar.
        let spares = (9..36).chain(0..9).enumerate().filter_map(|(order, slot)| {
            let stack = self.inventory[slot].as_ref()?;
            let found = tier(&stack.item);
            let same_kind = match (wanted, found) {
                (Some((rank, kind)), Some((r, k))) => {
                    kind == k && (rank == r || extras.tool_swap_any_material)
                }
                _ => &*stack.item == item,
            };
            let left = self.durability_left(stack)?;
            (slot != self.selected && same_kind && left > floor)
                .then(|| ((found.map_or(0, |f| f.0), left, order), slot))
        });
        // Best first is the exact reverse of worst first.
        let pick = if extras.tool_swap_best_first {
            spares.max()
        } else {
            spares.min()
        };
        if let Some((_, slot)) = pick {
            self.tweak_click(slot, self.selected as i32, Input::Swap);
        }
    }
}
