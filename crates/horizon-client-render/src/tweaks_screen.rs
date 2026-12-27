//! The Tweaks screen: a searchable list of tweaks on the left, each with an
//! on/off box, and the picked one's Config menu on the right.
use crate::extras::Extras;
use crate::screen_draw::{self as d, Draw, Measure};
use crate::text::Text;
use winit::keyboard::KeyCode;

const ROW_HEIGHT: i32 = 28;
const BOX: i32 = 17;
/// The most options a tweak has, which sets their spacing.
const OPTIONS: usize = 6;

struct Tweak {
    title: &'static str,
    subtitle: &'static str,
    description: &'static str,
}

/// In the order `enabled` and `press` number them.
const TWEAKS: [Tweak; 8] = [
    Tweak {
        title: "Mouse Tweaks",
        subtitle: "Faster inventory moves",
        description: "Drag or scroll to move items quickly in inventories.",
    },
    Tweak {
        title: "Death Coordinates",
        subtitle: "Where you died",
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
        description: "Stand on a desert pyramid, jungle temple or witch hut and press the key. Six or more give the seed.",
    },
    Tweak {
        title: "Echo Vision",
        subtitle: "Sonar for caves and mobs",
        description: "Press the key to send a scanning wave that reveals terrain, hidden caves and mobs through walls.",
    },
    Tweak {
        title: "Trajectory Preview",
        subtitle: "See where it will land",
        description: "Shows the flight path of a drawn bow or trident, a loaded crossbow, pearls and other throwables.",
    },
    Tweak {
        title: "Light X-ray",
        subtitle: "Where monsters can spawn",
        description: "Red crosses are dark now, yellow ones at night. The green box suggests where a torch helps most.",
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

fn enabled(e: &mut Extras, tweak: usize) -> &mut bool {
    match tweak {
        0 => &mut e.mouse_tweaks,
        1 => &mut e.death_coordinates,
        2 => &mut e.tool_swap,
        3 => &mut e.free_camera,
        4 => &mut e.seed_cracker,
        5 => &mut e.echo_vision,
        6 => &mut e.trajectory,
        _ => &mut e.light_xray,
    }
}

/// The key a tweak is bound to, when it has one.
fn bound_key(e: &mut Extras, tweak: usize) -> Option<&mut KeyCode> {
    match tweak {
        3 => Some(&mut e.free_camera_key),
        4 => Some(&mut e.seed_cracker_key),
        5 => Some(&mut e.echo_key),
        _ => None,
    }
}

fn key_label(key: KeyCode) -> String {
    let name = horizon_client_input::keybinds::key_name(key).unwrap_or_default();
    let name = name.trim_start_matches("key.keyboard.").replace('.', " ");
    format!("Key: {}", name.to_uppercase())
}

fn on(label: &str, value: bool) -> String {
    format!("{label}: {}", if value { "ON" } else { "OFF" })
}

/// The buttons of tweak `tweak`'s Config menu.
fn option_labels(e: &Extras, tweak: usize, on_server: bool) -> Vec<String> {
    let pick = |value: bool, yes: &str, no: &str| (if value { yes } else { no }).to_owned();
    match tweak {
        0 => vec![
            on("RMB drag", e.mouse_tweaks_rmb),
            on("LMB with item", e.mouse_tweaks_lmb_with),
            on("LMB empty hand", e.mouse_tweaks_lmb_without),
            on("Wheel", e.mouse_tweaks_wheel),
            pick(
                e.mouse_tweaks_last_first,
                "Search: last first",
                "Search: first first",
            ),
            format!(
                "Scroll: {}",
                ["normal", "inverted", "by position"][usize::from(e.mouse_tweaks_scroll.min(2))]
            ),
        ],
        2 => vec![
            on("Refill blocks", e.tool_swap_blocks),
            on("Swap early", e.tool_swap_early),
            on("Any material", e.tool_swap_any_material),
            pick(
                e.tool_swap_best_first,
                "Pick: best first",
                "Pick: worst first",
            ),
        ],
        3 => vec![key_label(e.free_camera_key)],
        4 => {
            let mut list = vec![
                key_label(e.seed_cracker_key),
                on("Show structures", e.seed_cracker_boxes),
            ];
            if !on_server {
                list.push(on("Locate skips marked", e.seed_cracker_skip_marked));
            }
            list
        }
        5 => vec![
            key_label(e.echo_key),
            on("Show mobs", e.echo_mobs),
            on("Show caves", e.echo_caves),
        ],
        7 => vec![
            on("Night spots", e.xray_night),
            on("Torch hint", e.xray_hint),
        ],
        _ => Vec::new(),
    }
}

/// Option `i` of `tweak` was clicked. True when it is the key button.
fn press(e: &mut Extras, tweak: usize, i: usize) -> bool {
    if i == 0 && bound_key(e, tweak).is_some() {
        return true;
    }
    let flag = match (tweak, i) {
        (0, 0) => &mut e.mouse_tweaks_rmb,
        (0, 1) => &mut e.mouse_tweaks_lmb_with,
        (0, 2) => &mut e.mouse_tweaks_lmb_without,
        (0, 3) => &mut e.mouse_tweaks_wheel,
        (0, 4) => &mut e.mouse_tweaks_last_first,
        (0, _) => {
            e.mouse_tweaks_scroll = (e.mouse_tweaks_scroll + 1) % 3;
            return false;
        }
        (2, 0) => &mut e.tool_swap_blocks,
        (2, 1) => &mut e.tool_swap_early,
        (2, 2) => &mut e.tool_swap_any_material,
        (2, _) => &mut e.tool_swap_best_first,
        (4, 1) => &mut e.seed_cracker_boxes,
        (4, _) => &mut e.seed_cracker_skip_marked,
        (5, 1) => &mut e.echo_mobs,
        (5, _) => &mut e.echo_caves,
        (7, 0) => &mut e.xray_night,
        _ => &mut e.xray_hint,
    };
    *flag = !*flag;
    false
}

/// The top of option button `i`, fitted to the panel's height.
fn option_box(size: (i32, i32), i: usize) -> (i32, i32, i32, i32) {
    let (_, x, width, top, bottom) = panels(size);
    let step = ((bottom - top - 40) / OPTIONS as i32).clamp(14, 22);
    let first = bottom - step * OPTIONS as i32;
    (x + 4, first + step * i as i32, width - 8, step - 2)
}

#[derive(Default)]
pub struct TweaksScreen {
    /// Playing on a server: the singleplayer-only options are hidden.
    pub on_server: bool,
    selected: Option<usize>,
    /// The next key press becomes the picked tweak's key.
    listening: bool,
    /// Typed into the search box, which always has the keyboard.
    search: String,
    /// Rows scrolled off the top of the list.
    scroll: usize,
}

impl TweaksScreen {
    /// The tweaks whose title, subtitle or description holds the search.
    fn matches(&self) -> Vec<usize> {
        let wanted = self.search.to_lowercase();
        (0..TWEAKS.len())
            .filter(|&i| {
                let t = &TWEAKS[i];
                [t.title, t.subtitle, t.description]
                    .iter()
                    .any(|s| s.to_lowercase().contains(&wanted))
            })
            .collect()
    }

    /// `(tweak, row top)` of the rows in view.
    fn rows(&self, size: (i32, i32)) -> Vec<(usize, i32)> {
        let (_, _, _, top, bottom) = panels(size);
        let first = top + 32;
        let fit = ((bottom - first) / ROW_HEIGHT).max(1) as usize;
        let found = self.matches();
        let skip = self.scroll.min(found.len().saturating_sub(fit));
        found
            .into_iter()
            .skip(skip)
            .take(fit)
            .enumerate()
            .map(|(row, i)| (i, first + row as i32 * ROW_HEIGHT))
            .collect()
    }

    pub fn wheel(&mut self, amount: f32) {
        if amount < 0.0 {
            self.scroll = (self.scroll + 1).min(self.matches().len().saturating_sub(1));
        } else if amount > 0.0 {
            self.scroll = self.scroll.saturating_sub(1);
        }
    }

    pub fn type_text(&mut self, text: &str) {
        if !self.listening && self.search.chars().count() < 30 {
            self.search.extend(text.chars().filter(|c| !c.is_control()));
            self.scroll = 0;
        }
    }

    /// A key press the screen wants: the new binding, or Backspace in the
    /// search. Escape keeps the old key, as do the camera's flight keys.
    pub fn key(&mut self, e: &mut Extras, key: KeyCode) -> bool {
        use KeyCode as K;
        if !std::mem::take(&mut self.listening) {
            if key != K::Backspace {
                return false;
            }
            self.search.pop();
            return true;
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
        if !taken
            && horizon_client_input::keybinds::key_name(key).is_some()
            && let Some(bound) = self.selected.and_then(|t| bound_key(e, t))
        {
            *bound = key;
        }
        true
    }

    pub fn click(&mut self, e: &mut Extras, at: (i32, i32), size: (i32, i32)) -> Click {
        let (left, _, width, _, _) = panels(size);
        // A click anywhere stops waiting for a key.
        let was_listening = std::mem::take(&mut self.listening);
        if d::inside(at, size.0 / 2 - 100, size.1 - 27, 200, 20) {
            return Click::Done;
        }
        for (i, y) in self.rows(size) {
            if d::inside(at, left + width - BOX - 6, y + 5, BOX, BOX) {
                let flag = enabled(e, i);
                *flag = !*flag;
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
        let count = option_labels(e, tweak, self.on_server).len();
        let Some(i) = (0..count).find(|&i| {
            let (x, y, w, h) = option_box(size, i);
            d::inside(at, x, y, w, h)
        }) else {
            return Click::Nothing;
        };
        if press(e, tweak, i) {
            self.listening = !was_listening;
            return Click::Pressed;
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
        let mut on_flags = e.clone();
        let centered = |out: &mut Vec<Draw>, s: &str, mid: i32, y: i32| {
            let text = Text::literal(s);
            let x = mid - m.width(&text) / 2;
            d::text(out, text, x, y, d::WHITE, true);
        };
        centered(&mut out, "Tweaks", size.0 / 2, 9);
        for x in [left, right] {
            d::fill(&mut out, x, top, x + width, bottom, 0x7000_0000);
        }
        let black = 0xFF00_0000u32 as i32;
        d::fill(&mut out, left + 3, top + 3, left + width - 3, top + 19, -1);
        d::fill(
            &mut out,
            left + 4,
            top + 4,
            left + width - 4,
            top + 18,
            black,
        );
        let typed = if self.search.is_empty() {
            Text::literal("Search...").with_color(d::GRAY)
        } else {
            Text::literal(format!("{}_", self.search))
        };
        d::text(&mut out, typed, left + 7, top + 7, d::WHITE, true);
        let rows = self.rows(size);
        if rows.is_empty() {
            centered(&mut out, "Nothing found", left + width / 2, top + 40);
        }
        for (i, y) in rows {
            let tweak = &TWEAKS[i];
            if self.selected == Some(i) {
                d::fill(&mut out, left + 1, y, left + width - 1, y + ROW_HEIGHT, -1);
                d::fill(
                    &mut out,
                    left + 2,
                    y + 1,
                    left + width - 2,
                    y + ROW_HEIGHT - 1,
                    black,
                );
            }
            let text_width = width - BOX - 16;
            let title = Text::literal(tweak.title);
            d::string_widget(&mut out, m, &title, left + 5, y + 5, text_width);
            let subtitle = Text::literal(tweak.subtitle).with_color(d::GRAY);
            d::text(&mut out, subtitle, left + 5, y + 16, d::WHITE, true);
            let (x, by) = (left + width - BOX - 6, y + 5);
            let sprite = match (
                *enabled(&mut on_flags, i),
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
        match self.selected {
            None => {
                centered(&mut out, "Click on a tweak", mid, (top + bottom) / 2 - 10);
                centered(&mut out, "to select it", mid, (top + bottom) / 2);
            }
            Some(picked) => {
                let tweak = &TWEAKS[picked];
                centered(&mut out, tweak.title, mid, top + 3);
                // As many lines as fit above the first option.
                let lines = ((option_box(size, 0).1 - top - 14) / 9).max(0) as usize;
                for (i, text) in m
                    .split(&Text::literal(tweak.description), width - 8)
                    .into_iter()
                    .take(lines)
                    .enumerate()
                {
                    let y = top + 14 + 9 * i as i32;
                    d::text(&mut out, text, right + 4, y, d::WHITE, true);
                }
                let options = option_labels(e, picked, self.on_server);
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
