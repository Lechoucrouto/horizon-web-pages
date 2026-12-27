//! The API of a Horizon web mod. Colours are `0xRRGGBBAA`; positions on the
//! HUD are in GUI pixels.
mod raw {
    #[link(wasm_import_module = "horizon")]
    extern "C" {
        pub fn chat(at: *const u8, len: usize);
        pub fn action_bar(at: *const u8, len: usize);
        pub fn log(at: *const u8, len: usize);
        pub fn config(at: *const u8, len: usize) -> f64;
        pub fn fill(x: f32, y: f32, w: f32, h: f32, color: u32);
        pub fn text(x: f32, y: f32, at: *const u8, len: usize, color: u32);
    }
}
/// A line in your own chat.
pub fn chat(message: &str) {
    unsafe { raw::chat(message.as_ptr(), message.len()) }
}
/// A message over the hotbar.
pub fn action_bar(message: &str) {
    unsafe { raw::action_bar(message.as_ptr(), message.len()) }
}
/// A line in the browser console.
pub fn log(message: &str) {
    unsafe { raw::log(message.as_ptr(), message.len()) }
}
/// A setting from `mod.json`: a number, or 0 and 1 for a checkbox.
pub fn config(key: &str) -> f64 {
    unsafe { raw::config(key.as_ptr(), key.len()) }
}
/// A rectangle on the HUD; call from `on_draw`.
pub fn fill(x: f32, y: f32, w: f32, h: f32, color: u32) {
    unsafe { raw::fill(x, y, w, h, color) }
}
/// Text on the HUD; call from `on_draw`.
pub fn text(x: f32, y: f32, message: &str, color: u32) {
    unsafe { raw::text(x, y, message.as_ptr(), message.len(), color) }
}
