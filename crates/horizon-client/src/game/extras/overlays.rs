//! The tweaks that draw over the world: Echo Vision, Trajectory Preview and
//! Light X-ray. Each is projected onto the HUD, so it shows through walls.
use crate::game::{Game, Screen};
use horizon_client::gfx::echo::{Pulse as EchoPulse, VOLUME};
use horizon_client::hud::{HudBatch, rgba};
use horizon_core::geometry::{Aabb, Axis, Vec3};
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
    corner: [i32; 3],
}

impl Game<'_> {
    /// Sends out an Echo Vision pulse, with the blocks around for its shader.
    pub(in crate::game) fn echo_pulse(&mut self) {
        let Some(p) = self.player.as_ref().map(|p| p.position) else {
            return;
        };
        let [w, h, d] = VOLUME.map(|v| v as i32);
        let corner = [
            p.x.floor() as i32 - w / 2,
            p.y.floor() as i32 - h * 2 / 3,
            p.z.floor() as i32 - d / 2,
        ];
        let mut cells = Vec::new();
        if self.settings.extras.echo_caves {
            cells.reserve((w * h * d) as usize);
            for z in corner[2]..corner[2] + d {
                for y in corner[1]..corner[1] + h {
                    for x in corner[0]..corner[0] + w {
                        // 1 rock, 2 air no sky light reaches, 0 other air.
                        cells.push(if !self.world.is_air(self.world.block(x, y, z)) {
                            1
                        } else if self.world.loaded(x, z) && self.world.light(x, y, z) >> 4 == 0 {
                            2
                        } else {
                            0
                        });
                    }
                }
            }
        }
        if let Some(renderer) = &mut self.renderer {
            renderer.set_echo_cells(cells);
        }
        self.tweaks.overlays.pulse = Some(Pulse {
            started: Instant::now(),
            from: [p.x, p.y + 1.0, p.z],
            corner,
        });
    }

    /// Hands the renderer the pulse in progress, if any.
    fn update_echo(&mut self) {
        let mut shown = None;
        if self.settings.extras.echo_vision
            && self.screen != Screen::Dead
            && let Some(pulse) = &self.tweaks.overlays.pulse
        {
            let seconds = pulse.started.elapsed().as_secs_f64();
            if seconds < ECHO_RANGE / ECHO_SPEED + ECHO_GLOW {
                let boxes = self
                    .mobs
                    .iter()
                    .filter(|m| !m.removed && self.settings.extras.echo_mobs)
                    .filter(|m| {
                        let (dx, dz) = (m.position.x - pulse.from[0], m.position.z - pulse.from[2]);
                        dx * dx + dz * dz < ECHO_RANGE * ECHO_RANGE
                    })
                    .map(|m| {
                        let b = m.bounds();
                        let corner = |f: fn(_, Axis) -> f64| {
                            glam::DVec3::new(f(b, Axis::X), f(b, Axis::Y), f(b, Axis::Z))
                        };
                        (corner(Aabb::min), corner(Aabb::max))
                    })
                    .collect();
                shown = Some(EchoPulse {
                    origin: pulse.from.into(),
                    seconds: seconds as f32,
                    radius: (seconds * ECHO_SPEED).min(ECHO_RANGE) as f32,
                    range: ECHO_RANGE as f32,
                    speed: ECHO_SPEED as f32,
                    corner: glam::IVec3::from(pulse.corner).as_dvec3(),
                    boxes,
                });
            }
        }
        if let Some(renderer) = &mut self.renderer {
            renderer.set_echo(shown);
        }
    }

    pub(in crate::game) fn draw_overlays(&mut self, batch: &mut HudBatch) {
        self.update_echo();
        if self.screen != Screen::Playing || self.player.is_none() {
            return;
        }
        if self.settings.extras.light_xray {
            self.draw_light_xray(batch);
        }
        if self.settings.extras.trajectory && !self.tweaks.free_camera {
            self.draw_trajectory(batch);
        }
    }

    /// A solid line in the world, cut into parts so one behind the camera
    /// doesn't lose the rest.
    fn line(&self, batch: &mut HudBatch, a: [f64; 3], b: [f64; 3], color: u32) {
        let point = |i: u32| -> [f64; 3] {
            std::array::from_fn(|k| a[k] + (b[k] - a[k]) * f64::from(i) / 4.0)
        };
        for part in 0..4 {
            let (Some([x0, y0]), Some([x1, y1])) = (
                self.native_project(point(part)),
                self.native_project(point(part + 1)),
            ) else {
                continue;
            };
            let steps = (x1 - x0)
                .abs()
                .max((y1 - y0).abs())
                .ceil()
                .clamp(1.0, 160.0);
            for i in 0..=steps as u32 {
                let t = i as f32 / steps;
                let (x, y) = (x0 + (x1 - x0) * t, y0 + (y1 - y0) * t);
                batch.fill(&self.gui.atlas, x - 0.5, y - 0.5, 1.0, 1.0, color);
            }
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
            self.line(batch, pair[0], pair[1], rgba(255, 255, 255, 230));
        }
        if let Some((lo, hi, entity)) = hit {
            let color = if entity {
                rgba(255, 85, 85, 255)
            } else {
                rgba(85, 255, 85, 255)
            };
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
            let color = if always {
                rgba(255, 45, 45, 255)
            } else {
                rgba(255, 215, 40, 220)
            };
            self.line(batch, [x + 0.3, y, z + 0.3], [x + 0.7, y, z + 0.7], color);
            self.line(batch, [x + 0.7, y, z + 0.3], [x + 0.3, y, z + 0.7], color);
        }
        if let Some([x, y, z]) = self.tweaks.overlays.torch {
            let (x, y, z) = (f64::from(x), f64::from(y), f64::from(z));
            self.outline(
                batch,
                [x + 0.35, y, z + 0.35],
                [x + 0.65, y + 0.7, z + 0.65],
                rgba(85, 255, 85, 255),
            );
        }
    }
}
