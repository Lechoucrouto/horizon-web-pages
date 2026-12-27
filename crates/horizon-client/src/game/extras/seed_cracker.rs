//! The Seed Cracker tweak: the player marks structure corners with a key, and
//! `horizon_core::seed_crack` recovers the world seed from them.
use crate::game::Game;
use horizon_client::{clipboard::Clipboard as _, text::Text};
use horizon_core::seed_crack::{NEEDED, Outcome, Sighting, crack};
use std::sync::mpsc::{Receiver, TryRecvError, channel};

#[derive(Default)]
pub(in crate::game) struct SeedCracker {
    seen: Vec<Sighting>,
    /// The hashed seed `seen` belongs to: another world starts over.
    world: i64,
    running: Option<Receiver<Outcome>>,
}

impl Game<'_> {
    /// Whether this structure is already marked.
    pub(in crate::game) fn seed_cracker_has(&self, chunk: (i32, i32), salt: i32) -> bool {
        self.tweaks.cracker.seen.contains(&Sighting { chunk, salt })
    }

    /// The tweak's key was pressed: mark the structure the player stands on.
    pub(in crate::game) fn seed_cracker_mark(&mut self) {
        let Some(hashed) = self.remote.as_ref().map(|r| r.hashed_seed) else {
            return;
        };
        let Some(at) = self.player.as_ref().map(|p| p.position) else {
            return;
        };
        let cracker = &mut self.tweaks.cracker;
        if cracker.world != hashed {
            *cracker = SeedCracker {
                world: hashed,
                ..Default::default()
            };
        }
        if cracker.running.is_some() {
            self.send_overlay_message(Text::literal("Still cracking..."));
            return;
        }
        let chunk = (
            (at.x.floor() as i32).div_euclid(16),
            (at.z.floor() as i32).div_euclid(16),
        );
        // The structure recognised here, or else the biome's.
        let salt = self
            .structure_in(chunk)
            .or_else(|| match self.biome_at([at.x, at.y, at.z]) {
                "minecraft:desert" => Some(14357617),
                "minecraft:jungle" | "minecraft:bamboo_jungle" => Some(14357619),
                "minecraft:swamp" => Some(14357620),
                _ => None,
            });
        let have = self.tweaks.cracker.seen.len();
        let Some(salt) = salt else {
            self.send_overlay_message(Text::literal(format!(
                "Find a desert pyramid, jungle temple or witch hut ({have}/{NEEDED})"
            )));
            return;
        };
        let mark = Sighting { chunk, salt };
        if !Sighting::possible(chunk) {
            self.send_overlay_message(Text::literal(
                "Not a structure corner: use the north-west one",
            ));
            return;
        }
        if self.tweaks.cracker.seen.contains(&mark) {
            self.send_overlay_message(Text::literal(format!(
                "Already marked: find another structure ({have} so far)"
            )));
            return;
        }
        self.tweaks.cracker.seen.push(mark);
        let have = have + 1;
        if have < NEEDED {
            self.send_overlay_message(Text::literal(format!(
                "Marked {have}/{NEEDED}. Find the next pyramid, temple or hut"
            )));
            return;
        }
        let seen = self.tweaks.cracker.seen.clone();
        let (send, receive) = channel();
        horizon_os::thread::spawn(move || {
            let _ = send.send(crack(&seen, hashed));
        });
        self.tweaks.cracker.running = Some(receive);
        self.send_overlay_message(Text::literal("Cracking the seed, keep playing..."));
    }

    /// Once per frame: reports a finished search.
    pub(in crate::game) fn seed_cracker_poll(&mut self) {
        let extras = &self.settings.extras;
        let cracker = &self.tweaks.cracker;
        let skip = extras.seed_cracker
            && extras.seed_cracker_skip_marked
            && self.integrated.is_some()
            && self
                .remote
                .as_ref()
                .is_some_and(|r| r.hashed_seed == cracker.world);
        let marked = if skip {
            cracker.seen.iter().map(|s| s.chunk).collect()
        } else {
            Vec::new()
        };
        *horizon_client::vanillagen::LOCATE_SKIP
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = marked;

        let Some(running) = &self.tweaks.cracker.running else {
            return;
        };
        let found = match running.try_recv() {
            Err(TryRecvError::Empty) => return,
            Ok(found) => found,
            Err(TryRecvError::Disconnected) => Outcome::NoMatch,
        };
        self.tweaks.cracker.running = None;
        let line = match found {
            Outcome::Seed(seed) => {
                self.tweaks.cracker.seen.clear();
                self.clipboard.set(&seed.to_string());
                format!("World seed: {seed} (copied)")
            }
            // The marks stay: the next one searches again.
            Outcome::NeedMore => format!(
                "Too many possible seeds after {} marks: mark another structure",
                self.tweaks.cracker.seen.len()
            ),
            Outcome::NoMatch => {
                self.tweaks.cracker.seen.clear();
                "No seed fits. A mark was probably wrong: start again".to_owned()
            }
        };
        self.send_overlay_message(Text::literal(line.clone()));
        self.system_message(Text::literal(line));
    }
}
