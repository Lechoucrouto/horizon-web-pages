//! The Tweaks screen: the list of small tweaks on the left, each with an
//! on/off box, and the picked one's Config menu on the right.
use crate::extras::Extras;
use crate::screen_draw::{self as d, Draw, Measure};
use crate::text::Text;

const ROW_HEIGHT: i32 = 32;
const BOX: i32 = 17;
/// The most options a tweak has, which sets their spacing.
const OPTIONS: usize = 6;

struct Tweak {
    title: &'static str,
    subtitle: &'static str,
    description: &'static str,
}

const TWEAKS: [Tweak; 5] = [
    Tweak {
        title: "Mouse Tweaks",
        subtitle: "Inventory dragging and scrolling",
        description: "Drag or scroll to move items quickly in inventories.",
    },
    Tweak {
        title: "Death Coordinates",
        subtitle: "Where you died, on death",
        description: "Shows your coordinates on the death screen, with a button to copy them.",
    },
    Tweak {
        title: "Tool Swap",
        subtitle: "Spares for broken tools",
        description: "Moves a spare into your hand when a tool breaks or blocks run out.",
    },
    Tweak {
        title: "Free Camera",
        subtitle: "Look around without moving",
        description: "Press the key to fly the camera. WASD, Space and Shift move, Ctrl is faster, the wheel sets speed.",
    },
    Tweak {
        title: "Seed Cracker",
        subtitle: "Work out the world seed",
        description: "Stand on the north-west corner of a desert pyramid, jungle temple or witch hut and press the key. Six or more give the seed.",
    },
];

pub enum Click {
    Nothing,
    Pressed,
    Changed,
    Done,
}

/// `(left x, right x, panel width, top, bottom)` in GUI pixels.
fn panels((w, h): (i32, i32)) -> (i32, i32, i32, i32, i32) {
    let width = (w / 2 - 12).clamp(100, 200);
    (w / 2 - 4 - width, w / 2 + 4, width, 24, h - 33)
}

fn key_label(key: winit::keyboard::KeyCode) -> String {
    let name = horizon_client_input::keybinds::key_name(key).unwrap_or_default();
    let name = name.trim_start_matches("key.keyboard.").replace('.', " ");
    format!("Key: {}", name.to_uppercase())
}

/// The buttons of tweak `tweak`'s Config menu.
fn option_labels(e: &Extras, tweak: usize, on_server: bool) -> Vec<String> {
    let on = |b: bool| if b { "ON" } else { "OFF" };
    match tweak {
        0 => vec![
            format!("RMB drag: {}", on(e.mouse_tweaks_rmb)),
            format!("LMB with item: {}", on(e.mouse_tweaks_lmb_with)),
            format!("LMB empty hand: {}", on(e.mouse_tweaks_lmb_without)),
            format!("Wheel: {}", on(e.mouse_tweaks_wheel)),
            format!(
                "Search: {}",
                if e.mouse_tweaks_last_first {
                    "last first"
                } else {
                    "first first"
                }
            ),
            format!(
                "Scroll: {}",
                ["normal", "inverted", "by position"][usize::from(e.mouse_tweaks_scroll.min(2))]
            ),
        ],
        2 => vec![
            format!("Refill blocks: {}", on(e.tool_swap_blocks)),
            format!("Swap early: {}", on(e.tool_swap_early)),
            format!("Any material: {}", on(e.tool_swap_any_material)),
            format!(
                "Pick: {}",
                if e.tool_swap_best_first {
                    "best first"
                } else {
                    "worst first"
                }
            ),
        ],
        3 => vec![key_label(e.free_camera_key)],
        4 => {
            let mut list = vec![
                key_label(e.seed_cracker_key),
                format!(
                    "Show structures: {}",
                    if e.seed_cracker_boxes { "ON" } else { "OFF" }
                ),
            ];
            if !on_server {
                list.push(format!(
                    "Locate skips marked: {}",
                    if e.seed_cracker_skip_marked {
                        "ON"
                    } else {
                        "OFF"
                    }
                ));
            }
            list
        }
        _ => Vec::new(),
    }
}

/// The top of option button `i`, fitted to the panel's height.
fn option_box((w, h): (i32, i32), i: usize) -> (i32, i32, i32, i32) {
    let (_, x, width, top, bottom) = panels((w, h));
    let step = ((bottom - top - 40) / OPTIONS as i32).clamp(14, 22);
    let first = bottom - step * OPTIONS as i32;
    (x + 4, first + step * i as i32, width - 8, step - 2)
}

#[derive(Default)]
pub struct TweaksScreen {
    /// Playing on a server: the singleplayer-only options are hidden.
    pub on_server: bool,
    selected: Option<usize>,
    /// The next key press becomes the Free Camera key.
    listening: bool,
}

impl TweaksScreen {
    /// A key press while the screen waits for one; false when it doesn't.
    /// Escape keeps the old key, as do the keys the camera flies by.
    pub fn key(&mut self, e: &mut Extras, key: winit::keyboard::KeyCode) -> bool {
        use winit::keyboard::KeyCode as K;
        if !std::mem::take(&mut self.listening) {
            return false;
        }
        let taken = matches!(
            key,
            K::Escape
                | K::KeyW
                | K::KeyA
                | K::KeyS
                | K::KeyD
                | K::Space
                | K::ShiftLeft
                | K::ControlLeft
        );
        if !taken && horizon_client_input::keybinds::key_name(key).is_some() {
            if self.selected == Some(4) {
                e.seed_cracker_key = key;
            } else {
                e.free_camera_key = key;
            }
        }
        true
    }

    pub fn click(&mut self, e: &mut Extras, at: (i32, i32), size: (i32, i32)) -> Click {
        let (left, _, width, top, _) = panels(size);
        // A click anywhere stops waiting for a key.
        let was_listening = std::mem::take(&mut self.listening);
        if d::inside(at, size.0 / 2 - 100, size.1 - 27, 200, 20) {
            return Click::Done;
        }
        for i in 0..TWEAKS.len() {
            let y = top + 14 + i as i32 * ROW_HEIGHT;
            if d::inside(at, left + width - BOX - 6, y + 7, BOX, BOX) {
                let on = match i {
                    0 => &mut e.mouse_tweaks,
                    1 => &mut e.death_coordinates,
                    2 => &mut e.tool_swap,
                    3 => &mut e.free_camera,
                    _ => &mut e.seed_cracker,
                };
                *on = !*on;
                return Click::Changed;
            }
            if d::inside(at, left, y, width, ROW_HEIGHT) {
                self.selected = Some(i);
                return Click::Pressed;
            }
        }
        let Some(tweak) = self.selected else {
            return Click::Nothing;
        };
        let Some(i) = (0..option_labels(e, tweak, self.on_server).len()).find(|&i| {
            let (x, y, w, h) = option_box(size, i);
            d::inside(at, x, y, w, h)
        }) else {
            return Click::Nothing;
        };
        let flip = |b: &mut bool| *b = !*b;
        if tweak == 4 && i == 1 {
            e.seed_cracker_boxes = !e.seed_cracker_boxes;
            return Click::Changed;
        }
        if tweak == 4 && i == 2 {
            e.seed_cracker_skip_marked = !e.seed_cracker_skip_marked;
            return Click::Changed;
        }
        if tweak >= 3 {
            self.listening = !was_listening;
            return Click::Pressed;
        }
        if tweak == 2 {
            match i {
                0 => flip(&mut e.tool_swap_blocks),
                1 => flip(&mut e.tool_swap_early),
                2 => flip(&mut e.tool_swap_any_material),
                _ => flip(&mut e.tool_swap_best_first),
            }
            return Click::Changed;
        }
        match i {
            0 => flip(&mut e.mouse_tweaks_rmb),
            1 => flip(&mut e.mouse_tweaks_lmb_with),
            2 => flip(&mut e.mouse_tweaks_lmb_without),
            3 => flip(&mut e.mouse_tweaks_wheel),
            4 => flip(&mut e.mouse_tweaks_last_first),
            _ => e.mouse_tweaks_scroll = (e.mouse_tweaks_scroll + 1) % 3,
        }
        Click::Changed
    }

    pub fn draw(
        &self,
        e: &Extras,
        m: &Measure,
        mouse: (i32, i32),
        size: (i32, i32),
        now_ms: i64,
    ) -> Vec<Draw> {
        let mut out = Vec::new();
        let (left, right, width, top, bottom) = panels(size);
        let line = |out: &mut Vec<Draw>, s: &str, x: i32, y: i32, max: i32| {
            d::string_widget(out, m, &Text::literal(s), x, y, max);
        };
        let centered = |out: &mut Vec<Draw>, s: &str, mid: i32, y: i32| {
            let text = Text::literal(s);
            let x = mid - m.width(&text) / 2;
            d::text(out, text, x, y, d::WHITE, true);
        };
        centered(&mut out, "Tweaks", size.0 / 2, 9);
        for x in [left, right] {
            d::fill(&mut out, x, top, x + width, bottom, 0x7000_0000);
        }
        centered(&mut out, "Tweaks", left + width / 2, top + 3);
        for (i, tweak) in TWEAKS.iter().enumerate() {
            let y = top + 14 + i as i32 * ROW_HEIGHT;
            if self.selected == Some(i) {
                d::fill(&mut out, left + 1, y, left + width - 1, y + ROW_HEIGHT, -1);
                d::fill(
                    &mut out,
                    left + 2,
                    y + 1,
                    left + width - 2,
                    y + ROW_HEIGHT - 1,
                    0xFF00_0000u32 as i32,
                );
            }
            let text_width = width - BOX - 16;
            line(&mut out, tweak.title, left + 5, y + 6, text_width);
            d::text(
                &mut out,
                Text::literal(tweak.subtitle).with_color(d::GRAY),
                left + 5,
                y + 18,
                d::WHITE,
                true,
            );
            let (x, by) = (left + width - BOX - 6, y + 7);
            let sprite = match (
                [
                    e.mouse_tweaks,
                    e.death_coordinates,
                    e.tool_swap,
                    e.free_camera,
                    e.seed_cracker,
                ][i],
                d::inside(mouse, x, by, BOX, BOX),
            ) {
                (false, false) => "widget/checkbox",
                (false, true) => "widget/checkbox_highlighted",
                (true, false) => "widget/checkbox_selected",
                (true, true) => "widget/checkbox_selected_highlighted",
            };
            out.push(Draw::Sprite {
                sprite: sprite.into(),
                x,
                y: by,
                w: BOX,
                h: BOX,
                color: d::WHITE,
            });
        }
        let mid = right + width / 2;
        match self.selected.map(|i| &TWEAKS[i]) {
            None => {
                centered(&mut out, "Click on a tweak", mid, (top + bottom) / 2 - 10);
                centered(&mut out, "to select it", mid, (top + bottom) / 2);
            }
            Some(tweak) => {
                centered(&mut out, tweak.title, mid, top + 3);
                // As many lines as fit above the first option.
                let rows = ((option_box(size, 0).1 - top - 14) / 9).max(0) as usize;
                for (i, text) in m
                    .split(&Text::literal(tweak.description), width - 8)
                    .into_iter()
                    .take(rows)
                    .enumerate()
                {
                    d::text(
                        &mut out,
                        text,
                        right + 4,
                        top + 14 + 9 * i as i32,
                        d::WHITE,
                        true,
                    );
                }
                let options = option_labels(e, self.selected.unwrap_or(0), self.on_server);
                for (i, label) in options.iter().enumerate() {
                    let (x, y, w, h) = option_box(size, i);
                    let hover = d::inside(mouse, x, y, w, h);
                    let label = Text::literal(if self.listening && i == 0 {
                        "Press a key..."
                    } else {
                        label
                    });
                    d::button(&mut out, m, &label, x, y, w, h, true, hover, now_ms);
                }
            }
        }
        let (x, y) = (size.0 / 2 - 100, size.1 - 27);
        let hover = d::inside(mouse, x, y, 200, 20);
        let done = Text::translate("gui.done", &[]);
        d::button(&mut out, m, &done, x, y, 200, 20, true, hover, now_ms);
        out
    }
}
