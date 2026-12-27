# Horizon web mods

A mod is a `.zip` with two files at its top level: `mod.json` (see
`example/mod.json`) and `mod.wasm`. Players add it from the Mods button on the
title screen and press Apply mods.

Build the example (needs `rustup target add wasm32-unknown-unknown`):

    cd mods-sdk/example
    cargo build --release --target wasm32-unknown-unknown
    cp target/wasm32-unknown-unknown/release/coords_hud.wasm mod.wasm
    zip coords-hud.zip mod.json mod.wasm

Hooks a mod may export, all optional: `on_load()`, `on_tick(x, y, z)` (20 a
second in a world), `on_draw(width, height)`, `on_key(letter)`. What it can call
is in `horizon-mod/src/lib.rs`. A new feature needs a new hook in the game.

If a mod hangs the game, open the site with `?nomods` added to the address.
