//! The tweaks that draw over the world: Echo Vision, Trajectory Preview and
//! Light X-ray. Each is projected onto the HUD, so it shows through walls.
use crate::game::{Game, Screen};
use horizon_client::hud::HudBatch;
use horizon_core::geometry::{Axis, Vec3};
use horizon_os::time::Instant;

/// How far a pulse reaches, in blocks, and how fast.
const ECHO_RANGE: f64 = 32.0;
const ECHO_SPEED: f64 = 16.0;
/// How long a found thing stays lit after the wave passes, in seconds.
const ECHO_GLOW: f64 = 2.5;
const XRAY_RANGE: i32 = 16;

#[derive(Default)]
pub(in crate::game) struct Overlays {
    pulse: Option<Pulse>,
    /// Spawnable cells: `(block, also dark at noon)`.
    dark: Vec<([i32; 3], bool)>,
    torch: Option<[i32; 3]>,
    frames: u32,
}

struct Pulse {
    started: Instant,
    from: [f64; 3],
    caves: Vec<[f64; 3]>,
}

impl Game<'_> {
    /// Sends out an Echo Vision pulse, noting the cave floors around.
    pub(in crate::game) fn echo_pulse(&mut self) {
        let Some(p) = self.player.as_ref().map(|p| p.position) else {
            return;
        };
        let mut caves = Vec::new();
        if self.settings.extras.echo_caves {
            let (px, py, pz) = (p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32);
            let range = ECHO_RANGE as i32;
            // Every other column: enough to show a cave's shape.
            for x in (px - range..=px + range).step_by(2) {
                for z in (pz - range..=pz + range).step_by(2) {
                    for y in py - 24..py + 12 {
                        let air = |y| self.world.is_air(self.world.block(x, y, z));
                        // A floor under air that no sky light reaches.
                        if self.world.loaded(x, z)
                            && air(y)
                            && !air(y - 1)
                            && self.world.light(x, y, z) >> 4 == 0
                        {
                            caves.push([f64::from(x) + 0.5, f64::from(y), f64::from(z) + 0.5]);
                        }
                    }
                }
            }
        }
        self.tweaks.overlays.pulse = Some(Pulse {
            started: Instant::now(),
            from: [p.x, p.y, p.z],
            caves,
        });
    }

    pub(in crate::game) fn draw_overlays(&mut self, batch: &mut HudBatch) {
        if self.screen != Screen::Playing || self.player.is_none() {
            return;
        }
        if self.settings.extras.light_xray {
            self.draw_light_xray(batch);
        }
        if self.settings.extras.echo_vision {
            self.draw_echo(batch);
        }
        if self.settings.extras.trajectory && !self.tweaks.free_camera {
            self.draw_trajectory(batch);
        }
    }

    fn dot(&self, batch: &mut HudBatch, at: [f64; 3], size: f32, color: u32) {
        if let Some([x, y]) = self.native_project(at) {
            let half = size / 2.0;
            batch.fill(&self.gui.atlas, x - half, y - half, size, size, color);
        }
    }

    fn line(&self, batch: &mut HudBatch, a: [f64; 3], b: [f64; 3], color: u32) {
        for step in 0..=12 {
            let t = f64::from(step) / 12.0;
            let at = std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t);
            self.dot(batch, at, 1.5, color);
        }
    }

    /// The twelve edges of a box.
    fn outline(&self, batch: &mut HudBatch, lo: [f64; 3], hi: [f64; 3], color: u32) {
        let corner =
            |n: usize| std::array::from_fn(|i| if n >> i & 1 == 1 { hi[i] } else { lo[i] });
        for n in 0..8 {
            for axis in [1, 2, 4] {
                if n & axis == 0 {
                    self.line(batch, corner(n), corner(n | axis), color);
                }
            }
        }
    }

    fn draw_echo(&self, batch: &mut HudBatch) {
        let Some(pulse) = &self.tweaks.overlays.pulse else {
            return;
        };
        let time = pulse.started.elapsed().as_secs_f64();
        if time > ECHO_RANGE / ECHO_SPEED + ECHO_GLOW {
            return;
        }
        let radius = (time * ECHO_SPEED).min(ECHO_RANGE);
        // Alpha for something `d` blocks from the pulse, once reached.
        let glow = |d: f64| {
            let since = time - d / ECHO_SPEED;
            (d <= radius && since < ECHO_GLOW).then(|| ((1.0 - since / ECHO_GLOW) * 255.0) as u32)
        };
        let from = pulse.from;
        let distance = |at: [f64; 3]| {
            (0..3)
                .map(|i| (at[i] - from[i]).powi(2))
                .sum::<f64>()
                .sqrt()
        };
        // The wave itself: a ring along the ground.
        if time * ECHO_SPEED < ECHO_RANGE {
            for i in 0..180 {
                let angle = f64::from(i) * std::f64::consts::TAU / 180.0;
                let at = [
                    from[0] + angle.cos() * radius,
                    from[1] + 0.2,
                    from[2] + angle.sin() * radius,
                ];
                self.dot(batch, at, 2.0, 0xC055_FFFF);
            }
        }
        for &at in &pulse.caves {
            if let Some(alpha) = glow(distance(at)) {
                self.dot(batch, at, 1.5, alpha << 24 | 0x0033_99FF);
            }
        }
        if self.settings.extras.echo_mobs {
            for mob in &self.mobs {
                let at = [mob.position.x, mob.position.y, mob.position.z];
                if !mob.removed
                    && let Some(alpha) = glow(distance(at))
                {
                    let b = mob.bounds();
                    self.outline(
                        batch,
                        [b.min(Axis::X), b.min(Axis::Y), b.min(Axis::Z)],
                        [b.max(Axis::X), b.max(Axis::Y), b.max(Axis::Z)],
                        alpha << 24 | 0x00FF_5555,
                    );
                }
            }
        }
    }

    /// `(speed, gravity, pitch offset, moves before drag)` of what the player
    /// is about to launch.
    fn launch(&self) -> Option<(f64, f64, f64, bool)> {
        if let Some((slot, ticks)) = self.using {
            match &*self.stack_in(slot)?.item {
                "minecraft:bow" => {
                    let charge = f64::from(ticks) / 20.0;
                    let power = ((charge * charge + charge * 2.0) / 3.0).min(1.0);
                    return (power >= 0.1).then_some((3.0 * power, 0.05, 0.0, true));
                }
                "minecraft:trident" => return Some((2.5, 0.05, 0.0, true)),
                _ => {}
            }
        }
        let stack = self.inventory[self.selected].as_ref()?;
        match &*stack.item {
            "minecraft:ender_pearl"
            | "minecraft:snowball"
            | "minecraft:egg"
            | "minecraft:blue_egg"
            | "minecraft:brown_egg" => Some((1.5, 0.03, 0.0, false)),
            "minecraft:splash_potion" | "minecraft:lingering_potion" => {
                Some((0.5, 0.05, -20.0, false))
            }
            "minecraft:experience_bottle" => Some((0.7, 0.07, -20.0, false)),
            "minecraft:crossbow" => stack
                .data()
                .is_some_and(|d| !d.charged.is_empty())
                .then_some((3.15, 0.05, 0.0, true)),
            _ => None,
        }
    }

    fn draw_trajectory(&mut self, batch: &mut HudBatch) {
        let Some((speed, gravity, offset, arrow)) = self.launch() else {
            return;
        };
        // The player's own aim: a front-view camera looks the other way.
        let Some(aimer) = self.player_camera_entity() else {
            return;
        };
        let (yaw, pitch) = (aimer.y_rot, aimer.x_rot);
        let Some(p) = self.player.as_ref().map(|p| p.position) else {
            return;
        };
        let (yaw, pitch) = (f64::from(yaw).to_radians(), f64::from(pitch));
        let aim = [
            -yaw.sin() * pitch.to_radians().cos(),
            -(pitch + offset).to_radians().sin(),
            yaw.cos() * pitch.to_radians().cos(),
        ];
        let length = aim.iter().map(|v| v * v).sum::<f64>().sqrt();
        let mut velocity = aim.map(|v| v / length * speed);
        // From the eyes, even with the camera behind the player.
        let eye = self
            .player
            .as_ref()
            .map_or(1.62, |p| f64::from(p.dimensions.eye_height));
        let mut at = [p.x, p.y + eye - 0.1, p.z];
        let world = self.mob_world_base(&[]);
        let mut path = vec![at];
        let mut hit = None;
        for _ in 0..200 {
            let drag = |v: &mut [f64; 3]| *v = v.map(|v| v * 0.99);
            if !arrow {
                velocity[1] -= gravity;
                drag(&mut velocity);
            }
            let mut next = std::array::from_fn(|i| at[i] + velocity[i]);
            if arrow {
                drag(&mut velocity);
                velocity[1] -= gravity;
            }
            let v3 = |a: [f64; 3]| Vec3::new(a[0], a[1], a[2]);
            let block = world.clip_block(v3(at), v3(next));
            if let Some(b) = block {
                next = [b.x, b.y, b.z];
            }
            // An entity before that block takes the hit.
            let entity = self
                .mobs
                .iter()
                .filter(|m| !m.removed)
                .map(|m| m.bounds())
                .find(|b| {
                    (0..=8).any(|i| {
                        let t = f64::from(i) / 8.0;
                        let q: [f64; 3] = std::array::from_fn(|k| at[k] + (next[k] - at[k]) * t);
                        q[0] >= b.min(Axis::X) - 0.3
                            && q[0] <= b.max(Axis::X) + 0.3
                            && q[1] >= b.min(Axis::Y) - 0.3
                            && q[1] <= b.max(Axis::Y) + 0.3
                            && q[2] >= b.min(Axis::Z) - 0.3
                            && q[2] <= b.max(Axis::Z) + 0.3
                    })
                });
            if let Some(b) = entity {
                hit = Some((
                    [b.min(Axis::X), b.min(Axis::Y), b.min(Axis::Z)],
                    [b.max(Axis::X), b.max(Axis::Y), b.max(Axis::Z)],
                    true,
                ));
                break;
            }
            path.push(next);
            if block.is_some() {
                hit = Some((next.map(|v| v - 0.25), next.map(|v| v + 0.25), false));
                break;
            }
            at = next;
        }
        for pair in path.windows(2).skip(1) {
            self.line(batch, pair[0], pair[1], 0xE0FF_FFFF);
        }
        if let Some((lo, hi, entity)) = hit {
            let color = if entity { 0xFFFF_5555 } else { 0xFF55_FF55 };
            self.outline(batch, lo, hi, color);
        }
    }

    /// Finds where monsters could spawn, and the torch spot covering most.
    fn scan_light(&mut self) {
        let Some(p) = self.player.as_ref().map(|p| p.position) else {
            return;
        };
        let (px, py, pz) = (p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32);
        let night = self.settings.extras.xray_night;
        let world = self.mob_world_base(&[]);
        let mut dark = Vec::new();
        for x in px - XRAY_RANGE..=px + XRAY_RANGE {
            for z in pz - XRAY_RANGE..=pz + XRAY_RANGE {
                for y in py - 8..=py + 6 {
                    let air = |y| self.world.is_air(self.world.block(x, y, z));
                    let light = self.world.light(x, y, z);
                    // Monsters need block light 0.
                    if air(y - 1) || !air(y) || !air(y + 1) || light & 15 != 0 {
                        continue;
                    }
                    let always = light >> 4 == 0;
                    if !always && !night {
                        continue;
                    }
                    // A whole top face: rays down just inside its corners all hit.
                    let full = [(0.05, 0.05), (0.95, 0.05), (0.05, 0.95), (0.95, 0.95)]
                        .iter()
                        .all(|&(dx, dz)| {
                            let (fx, fz) = (f64::from(x) + dx, f64::from(z) + dz);
                            world
                                .clip_block(
                                    Vec3::new(fx, f64::from(y) + 0.05, fz),
                                    Vec3::new(fx, f64::from(y) - 0.05, fz),
                                )
                                .is_some()
                        });
                    let below = self.world.block(x, y - 1, z);
                    let refuses = self.pack.assets.registry.state(below).is_some_and(|s| {
                        ["glass", "leaves", "bedrock", "barrier"]
                            .iter()
                            .any(|n| s.name.contains(n))
                    });
                    if full && !refuses {
                        dark.push(([x, y, z], always));
                    }
                }
            }
        }
        // A torch lights every cell within 13 steps, walls aside.
        let torch = self
            .settings
            .extras
            .xray_hint
            .then(|| {
                dark.iter()
                    .step_by(dark.len() / 200 + 1)
                    .max_by_key(|(at, _)| {
                        dark.iter()
                            .filter(|(q, _)| (0..3).map(|i| at[i].abs_diff(q[i])).sum::<u32>() < 14)
                            .count()
                    })
                    .map(|d| d.0)
            })
            .flatten();
        self.tweaks.overlays.dark = dark;
        self.tweaks.overlays.torch = torch;
    }

    fn draw_light_xray(&mut self, batch: &mut HudBatch) {
        if self.tweaks.overlays.frames == 0 {
            self.scan_light();
        }
        self.tweaks.overlays.frames = (self.tweaks.overlays.frames + 1) % 30;
        for &([x, y, z], always) in &self.tweaks.overlays.dark {
            let (x, y, z) = (f64::from(x), f64::from(y) + 0.02, f64::from(z));
            // Red: now. Yellow: only once the sky darkens.
            let color = if always { 0xFFFF_4040 } else { 0xC0FF_D040 };
            self.line(batch, [x + 0.3, y, z + 0.3], [x + 0.7, y, z + 0.7], color);
            self.line(batch, [x + 0.7, y, z + 0.3], [x + 0.3, y, z + 0.7], color);
        }
        if let Some([x, y, z]) = self.tweaks.overlays.torch {
            let (x, y, z) = (f64::from(x), f64::from(y), f64::from(z));
            self.outline(
                batch,
                [x + 0.35, y, z + 0.35],
                [x + 0.65, y + 0.7, z + 0.65],
                0xFF55_FF55,
            );
        }
    }
}
