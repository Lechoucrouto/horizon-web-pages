//! Seed Cracker's markers: the client isn't told where structures are, so
//! they're recognised from their blocks in loaded chunks and outlined on the
//! HUD, which puts the outline through walls.
use crate::game::{Game, Screen};
use horizon_client::{
    hud::{HudBatch, rgba},
    text::Text,
};
use horizon_world::registry::BlockStateId;
use std::collections::{HashMap, HashSet};

/// Chunks searched per frame, and frames until all are searched again.
const PER_FRAME: usize = 4;
const RESCAN: u32 = 600;

#[derive(Default)]
pub(in crate::game) struct StructureMarks {
    /// By start chunk: `(salt, height of the recognised block)`.
    found: HashMap<(i32, i32), (i32, i32)>,
    scanned: HashSet<(i32, i32)>,
    frames: u32,
    world: i64,
}

impl Game<'_> {
    /// The salt of a structure recognised in `chunk`.
    pub(in crate::game) fn structure_in(&self, chunk: (i32, i32)) -> Option<i32> {
        self.tweaks.marks.found.get(&chunk).map(|f| f.0)
    }

    /// Searches a few more loaded chunks. Each of these structures' signature
    /// blocks lies in the chunk the structure started in.
    fn scan_structures(&mut self) {
        let world = self.remote.as_ref().map_or(0, |r| r.hashed_seed);
        let marks = &mut self.tweaks.marks;
        if marks.world != world {
            *marks = StructureMarks {
                world,
                ..Default::default()
            };
        }
        marks.frames += 1;
        if marks.frames >= RESCAN {
            marks.frames = 0;
            marks.scanned.clear();
        }
        let next: Vec<(i32, i32)> = self
            .world
            .chunks
            .keys()
            .filter(|k| !marks.scanned.contains(k))
            .take(PER_FRAME)
            .copied()
            .collect();
        let registry = &self.pack.assets.registry;
        let is = |id: BlockStateId, name: &str| registry.state(id).is_some_and(|s| s.name == name);
        let mut found = Vec::new();
        for &key in &next {
            let Some(chunk) = self.world.chunks.get(&key) else {
                continue;
            };
            let at = |x: i32, y: i32, z: i32, name: &str| {
                (x >> 4, z >> 4) == key && is(chunk.block(x, y, z), name)
            };
            let hits = chunk.blocks_where(|id| {
                registry.state(id).is_some_and(|s| {
                    matches!(
                        s.name.as_str(),
                        "minecraft:blue_terracotta"
                            | "minecraft:potted_red_mushroom"
                            | "minecraft:lever"
                    )
                })
            });
            for p in hits {
                let (x, y, z) = (p.x, p.y, p.z);
                let id = chunk.block(x, y, z);
                let beside = [(1, 0), (-1, 0), (0, 1), (0, -1)];
                // The salts are `seed_cracker`'s.
                let salt = if is(id, "minecraft:blue_terracotta") {
                    // The centre of a pyramid's floor pattern.
                    beside
                        .iter()
                        .all(|&(dx, dz)| {
                            at(x + 2 * dx, y, z + 2 * dz, "minecraft:orange_terracotta")
                        })
                        .then_some(14357617)
                } else if is(id, "minecraft:lever") {
                    // Three levers in a row, and the piston they work.
                    let row = [(1, 0), (0, 1)].iter().any(|&(dx, dz)| {
                        at(x - dx, y, z - dz, "minecraft:lever")
                            && at(x + dx, y, z + dz, "minecraft:lever")
                    });
                    let piston = row
                        && (-5..=5).any(|dx| {
                            (-1..=1).any(|dy| {
                                (-5..=5)
                                    .any(|dz| at(x + dx, y + dy, z + dz, "minecraft:sticky_piston"))
                            })
                        });
                    piston.then_some(14357619)
                } else {
                    // A hut's flower pot, a block above its crafting table.
                    (-4..=4)
                        .any(|dx| {
                            (-4..=4).any(|dz| at(x + dx, y - 1, z + dz, "minecraft:crafting_table"))
                        })
                        .then_some(14357620)
                };
                if let Some(salt) = salt {
                    found.push((key, (salt, y)));
                }
            }
        }
        self.tweaks.marks.scanned.extend(next);
        self.tweaks.marks.found.extend(found);
    }

    /// Outlines each recognised structure's start chunk, with a beam at its
    /// north-west corner. Standing anywhere inside the outline counts.
    pub(in crate::game) fn draw_structure_marks(&mut self, batch: &mut HudBatch) {
        let extras = &self.settings.extras;
        if !extras.seed_cracker || !extras.seed_cracker_boxes || self.screen != Screen::Playing {
            return;
        }
        self.scan_structures();
        let Some(player) = self.player.as_ref().map(|p| p.position) else {
            return;
        };
        for (&chunk, &(salt, y)) in &self.tweaks.marks.found {
            let color = if self.seed_cracker_has(chunk, salt) {
                rgba(85, 255, 85, 255)
            } else {
                rgba(85, 255, 255, 255)
            };
            let (x, z) = (f64::from(chunk.0 * 16), f64::from(chunk.1 * 16));
            // The outline follows the player's height, so it can be walked to.
            let floor = player.y.floor() + 0.1;
            let corners = [[x, z], [x + 16.0, z], [x + 16.0, z + 16.0], [x, z + 16.0]];
            let beam = ([x, f64::from(y) - 4.0, z], [x, f64::from(y) + 24.0, z]);
            let edges = (0..4)
                .map(|i| {
                    let (a, b) = (corners[i], corners[(i + 1) % 4]);
                    ([a[0], floor, a[1]], [b[0], floor, b[1]])
                })
                .chain([beam]);
            // Dots along each edge: any behind the camera drop out.
            for (a, b) in edges {
                for step in 0..=48 {
                    let t = f64::from(step) / 48.0;
                    let at = std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t);
                    if let Some([sx, sy]) = self.native_project(at) {
                        batch.fill(&self.gui.atlas, sx - 1.0, sy - 1.0, 2.0, 2.0, color);
                    }
                }
            }
            let (dx, dz) = (x + 8.0 - player.x, z + 8.0 - player.z);
            if let Some([sx, sy]) = self.native_project([x + 8.0, f64::from(y) + 6.0, z + 8.0]) {
                let name = match salt {
                    14357617 => "Pyramid",
                    14357619 => "Temple",
                    _ => "Witch hut",
                };
                let label = Text::literal(format!("{name} {}m", dx.hypot(dz).round()));
                let width = self.gui.atlas.font.width_text(&label);
                batch.text_styled(&self.gui.atlas, &label, sx - width / 2.0, sy, color, true);
            }
        }
    }
}
