//! Shows your position on the HUD; H hides it.
use std::sync::Mutex;

struct State {
    position: [f64; 3],
    hidden: bool,
}
static STATE: Mutex<State> = Mutex::new(State {
    position: [0.0; 3],
    hidden: false,
});

#[no_mangle]
pub extern "C" fn on_tick(x: f64, y: f64, z: f64) {
    STATE.lock().unwrap().position = [x, y, z];
}

/// Keys arrive as their capital letter or digit.
#[no_mangle]
pub extern "C" fn on_key(key: f64) {
    if key as u8 == b'H' {
        let mut state = STATE.lock().unwrap();
        state.hidden = !state.hidden;
    }
}

#[no_mangle]
pub extern "C" fn on_draw(_width: f64, _height: f64) {
    let state = STATE.lock().unwrap();
    if state.hidden {
        return;
    }
    let [x, y, z] = state.position.map(|v| v.floor() as i64);
    let top = horizon_mod::config("top") as f32;
    if horizon_mod::config("background") != 0.0 {
        horizon_mod::fill(4.0, top, 110.0, 13.0, 0x0000_0090);
    }
    horizon_mod::text(7.0, top + 3.0, &format!("XYZ {x} {y} {z}"), 0xFFD8_40FF);
}
