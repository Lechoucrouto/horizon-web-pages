//! Recovers a world seed from where region-placed structures started and the
//! hashed seed the server sends.
//!
//! A structure's chunk within its region is two `nextInt(24)` draws from a
//! 48-bit generator. Their low three bits depend only on the low 20 bits of
//! the seed, so those are found first, then the other 28. The top 16 bits
//! never reach the generator: the hashed seed settles them.
use crate::biome::obfuscate_seed;

/// Spacing and offset range shared by pyramids, temples and huts.
const SPACING: i32 = 32;
const RANGE: u32 = 24;
const MULTIPLIER: u64 = 0x5_deec_e66d;
const MASK: u64 = (1 << 48) - 1;
/// Observations needed. What they say overlaps a lot: fewer leave too many
/// candidates to check.
pub const NEEDED: usize = 6;
/// More candidates than this means the observations say too little.
const MOST: usize = 1 << 17;

/// A structure's start chunk and its placement salt.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Sighting {
    pub chunk: (i32, i32),
    pub salt: i32,
}

impl Sighting {
    /// Whether a structure of this spacing can start in the chunk.
    pub fn possible(chunk: (i32, i32)) -> bool {
        chunk.0.rem_euclid(SPACING) < RANGE as i32 && chunk.1.rem_euclid(SPACING) < RANGE as i32
    }
}

/// `(what to add to the seed, x offset, z offset)`.
fn prepare(s: &Sighting) -> (u64, u32, u32) {
    let (rx, rz) = (s.chunk.0.div_euclid(SPACING), s.chunk.1.div_euclid(SPACING));
    let add = i64::from(rx)
        .wrapping_mul(341873128712)
        .wrapping_add(i64::from(rz).wrapping_mul(132897987541))
        .wrapping_add(i64::from(s.salt));
    (
        add as u64,
        s.chunk.0.rem_euclid(SPACING) as u32,
        s.chunk.1.rem_euclid(SPACING) as u32,
    )
}

fn step(state: u64) -> u64 {
    state.wrapping_mul(MULTIPLIER).wrapping_add(0xB)
}

/// The low 48 bits of every seed that places all the sightings, or `None`
/// when there are too many to list.
fn candidates(sightings: &[Sighting]) -> Option<Vec<u64>> {
    let seen: Vec<_> = sightings.iter().map(prepare).collect();
    let mut candidates = Vec::new();
    for low in 0..1u64 << 20 {
        let fits = seen.iter().all(|&(add, x, z)| {
            let first = step(low.wrapping_add(add) ^ MULTIPLIER);
            let second = step(first);
            // `next(31) % 8` is bits 17 to 19 of the state.
            (first >> 17) & 7 == u64::from(x & 7) && (second >> 17) & 7 == u64::from(z & 7)
        });
        if !fits {
            continue;
        }
        for high in 0..1u64 << 28 {
            let seed = high << 20 | low;
            let fits = seen.iter().all(|&(add, x, z)| {
                let first = step((seed.wrapping_add(add) ^ MULTIPLIER) & MASK) & MASK;
                if ((first >> 17) as u32) % RANGE != x {
                    return false;
                }
                let second = step(first) & MASK;
                ((second >> 17) as u32) % RANGE == z
            });
            if fits {
                candidates.push(seed);
                if candidates.len() > MOST {
                    eprintln!("OVER LIMIT");
                    return None;
                }
            }
        }
    }
    eprintln!("candidates {}", candidates.len());
    Some(candidates)
}

/// Up to this many candidates, every top half of each is hashed.
const SEARCH_ALL: usize = 2048;

/// What a search came to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Outcome {
    Seed(i64),
    /// Too many candidates left to search: another sighting will narrow them.
    NeedMore,
    /// No seed fits: a sighting is wrong.
    NoMatch,
}

pub fn crack(sightings: &[Sighting], hashed: i64) -> Outcome {
    let Some(candidates) = candidates(sightings) else {
        return Outcome::NeedMore;
    };
    // First the cheap ones: seeds `nextLong` returns (Minecraft's random
    // worlds) and those that fit in 32 bits with their sign (typed text).
    let likely = candidates.iter().find_map(|&low48| {
        with_tops(low48, [0, 0xFFFF].into_iter(), hashed).or_else(|| from_next_long(low48, hashed))
    });
    if let Some(seed) = likely {
        return Outcome::Seed(seed);
    }
    // Anything else, such as Horizon's own random seeds, needs every top half.
    if candidates.len() > SEARCH_ALL {
        return Outcome::NeedMore;
    }
    candidates
        .iter()
        .find_map(|&low48| with_tops(low48, 1..0xFFFF, hashed))
        .map_or(Outcome::NoMatch, Outcome::Seed)
}

fn with_tops(low48: u64, tops: impl Iterator<Item = u64>, hashed: i64) -> Option<i64> {
    tops.map(|top| (top << 48 | low48) as i64)
        .find(|&seed| obfuscate_seed(seed) == hashed)
}

/// `MULTIPLIER`'s inverse modulo 2^48, to step the generator backwards.
const INVERSE: u64 = 0xDFE0_5BCB_1365;

/// The `nextLong` output with these low 48 bits and this hash. Its halves are
/// two successive draws, and the second is known whole.
fn from_next_long(low48: u64, hashed: i64) -> Option<i64> {
    let second = low48 as u32;
    let lower = i64::from(second as i32);
    let first_low = ((low48 as i64).wrapping_sub(lower) >> 32) as u64 & 0xFFFF;
    (0..1u64 << 16).find_map(|rest| {
        let after = u64::from(second) << 16 | rest;
        let before = after.wrapping_sub(0xB).wrapping_mul(INVERSE) & MASK;
        if (before >> 16) & 0xFFFF != first_low {
            return None;
        }
        let first = i64::from((before >> 16) as u32 as i32);
        let seed = (first << 32).wrapping_add(lower);
        (obfuscate_seed(seed) == hashed).then_some(seed)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::random::{LegacyRandom, RandomSource, WorldgenRandom};

    /// Sightings as the game would place them for `seed`, two of each kind.
    fn sightings(seed: i64, trial: i32, count: i32) -> Vec<Sighting> {
        let salts = [14357617, 14357617, 14357619, 14357619, 14357620, 14357620];
        (0..count)
            .map(|i| {
                let salt = salts[i as usize % 6];
                let (rx, rz) = ((i * 7 + trial * 3) % 11 - 5, (i * 5 + trial) % 9 - 4);
                let mut r = WorldgenRandom::new(LegacyRandom::new(0));
                r.set_large_feature_with_salt(seed, rx, rz, salt);
                let x = r.next_int_bound(24).unwrap();
                let z = r.next_int_bound(24).unwrap();
                let chunk = (rx * 32 + x, rz * 32 + z);
                Sighting { chunk, salt }
            })
            .collect()
    }

    #[test]
    fn finds_likely_seeds() {
        let random = LegacyRandom::new(987_654_321).next_long();
        for seed in [random, 12345, -98765] {
            let found = crack(&sightings(seed, 2, 6), obfuscate_seed(seed));
            assert_eq!(found, Outcome::Seed(seed));
        }
    }

    /// Horizon scrambles the clock for a random world: any 64 bits.
    #[test]
    fn asks_for_more_until_any_seed_is_found() {
        let seed = 0x6d3f_91a2_c4e8_57b1_u64 as i64;
        let hashed = obfuscate_seed(seed);
        assert_eq!(crack(&sightings(seed, 1, 6), hashed), Outcome::NeedMore);
        assert_eq!(crack(&sightings(seed, 1, 9), hashed), Outcome::Seed(seed));
    }
}
