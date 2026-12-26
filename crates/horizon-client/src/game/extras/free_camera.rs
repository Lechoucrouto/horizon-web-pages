//! The Free Camera tweak: the view leaves the player, who stands still. It
//! flies Studio's free camera without a replay.
use crate::game::{Game, Screen};
use horizon_client::held::Source;
use horizon_os::time::Duration;
use winit::keyboard::KeyCode as K;

impl Game<'_> {
    /// A key while playing. True when the free camera took it.
    pub(in crate::game) fn free_camera_key(
        &mut self,
        key: K,
        pressed: bool,
        repeat: bool,
        raw: K,
        source: Source,
    ) -> bool {
        let extras = &self.settings.extras;
        let toggle = extras.free_camera && raw == extras.free_camera_key;
        let active = self.tweaks.free_camera;
        if toggle {
            if pressed && !repeat {
                if active {
                    self.stop_free_camera();
                } else {
                    self.start_free_camera();
                }
            }
            return true;
        }
        if !active || !pressed {
            return false;
        }
        match key {
            // Esc opens the menu as usual; the camera stays where it is.
            K::Escape => return false,
            // Held for the camera; the player doesn't read them meanwhile.
            K::KeyW | K::KeyA | K::KeyS | K::KeyD | K::Space | K::ShiftLeft | K::ControlLeft => {
                self.keys.press(key, source);
            }
            // HUD, screenshot, debug and fullscreen keys still work.
            K::F1 | K::F2 | K::F3 | K::F11 => return false,
            _ => {}
        }
        true
    }

    fn start_free_camera(&mut self) {
        if self.studio.flying()
            || self
                .player
                .as_ref()
                .is_none_or(|p| p.health.dead_or_dying())
        {
            return;
        }
        let Some((position, yaw, pitch)) = self.camera_view(1.0) else {
            return;
        };
        let fov = self.settings.fov.clamp(1.0, 179.0);
        self.studio.freecam.activate(position, yaw, pitch, fov);
        self.tweaks.free_camera = true;
        // Whatever the player was digging or using stops.
        self.left = false;
        self.attack_clicks = 0;
    }

    pub(in crate::game) fn stop_free_camera(&mut self) {
        if std::mem::take(&mut self.tweaks.free_camera) {
            self.studio.freecam.deactivate();
        }
    }

    /// Once per frame: flies the camera, or gives the view back on death.
    pub(in crate::game) fn free_camera_frame(&mut self, elapsed: Duration) {
        if !self.tweaks.free_camera {
            return;
        }
        if !self.settings.extras.free_camera
            || self
                .player
                .as_ref()
                .is_none_or(|p| p.health.dead_or_dying())
        {
            self.stop_free_camera();
            return;
        }
        // A menu or chat leaves the camera where it is.
        if self.screen != Screen::Playing || self.dialog_open() {
            return;
        }
        let held = |key| f64::from(u8::from(self.keys.raw(&key)));
        let forward = held(K::KeyW) - held(K::KeyS);
        let strafe = held(K::KeyD) - held(K::KeyA);
        let vertical = held(K::Space) - held(K::ShiftLeft);
        let fast = self.keys.raw(&K::ControlLeft);
        self.studio.freecam.update_flight_motion(
            forward,
            strafe,
            vertical,
            fast,
            elapsed.as_secs_f64().min(0.1),
        );
    }
}
