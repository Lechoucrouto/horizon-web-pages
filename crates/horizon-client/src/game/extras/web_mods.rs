//! The game's side of player mods (`web/mods.js`): tells them what happens and
//! carries out what they ask. Does nothing outside the browser.
use crate::game::{Game, Screen};
use horizon_client::hud::{HudBatch, rgba};
use horizon_client::text::Text;

#[cfg(target_arch = "wasm32")]
fn event(kind: u32, a: f64, b: f64, c: f64) -> String {
    horizon_os::web::mods_event(kind, a, b, c)
}
#[cfg(not(target_arch = "wasm32"))]
fn event(_: u32, _: f64, _: f64, _: f64) -> String {
    String::new()
}

impl Game<'_> {
    pub(in crate::game) fn web_mods_tick(&mut self) {
        let Some(p) = self.player.as_ref().map(|p| p.position) else {
            return;
        };
        for line in event(0, p.x, p.y, p.z).lines() {
            match line.split_once('\t') {
                Some(("C", text)) => self.system_message(Text::literal(text)),
                Some(("A", text)) => self.send_overlay_message(Text::literal(text)),
                _ => {}
            }
        }
    }

    pub(in crate::game) fn web_mods_draw(&mut self, batch: &mut HudBatch) {
        if self.screen != Screen::Playing || self.player.is_none() {
            return;
        }
        let commands = event(1, f64::from(batch.width), f64::from(batch.height), 0.0);
        for line in commands.lines() {
            let parts: Vec<&str> = line.split('\t').collect();
            let number = |i: usize| parts.get(i).and_then(|v| v.parse::<f64>().ok());
            // `0xRRGGBBAA`.
            let color = |v: f64| {
                let [r, g, b, a] = (v as u32).to_be_bytes();
                rgba(r, g, b, a)
            };
            let (Some(x), Some(y)) = (number(1), number(2)) else {
                continue;
            };
            let (x, y) = (x as f32, y as f32);
            match parts[0] {
                "F" => {
                    if let (Some(w), Some(h), Some(c)) = (number(3), number(4), number(5)) {
                        batch.fill(&self.gui.atlas, x, y, w as f32, h as f32, color(c));
                    }
                }
                "T" => {
                    if let (Some(c), Some(text)) = (number(3), parts.get(4)) {
                        let text = Text::literal(*text);
                        batch.text_styled(&self.gui.atlas, &text, x, y, color(c), true);
                    }
                }
                _ => {}
            }
        }
    }

    /// A key pressed while playing. The game still acts on it too.
    pub(in crate::game) fn web_mods_key(&mut self, key: winit::keyboard::KeyCode) {
        // `KeyH` is 'H', `Digit1` is '1'.
        let name = format!("{key:?}");
        let letter = name
            .strip_prefix("Key")
            .or_else(|| name.strip_prefix("Digit"))
            .and_then(|n| n.bytes().next());
        if let Some(letter) = letter {
            event(2, f64::from(letter), 0.0, 0.0);
        }
    }
}
