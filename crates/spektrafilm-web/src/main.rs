//! The browser editor.

#[cfg(target_arch = "wasm32")]
mod app;
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
mod film;
#[cfg(target_arch = "wasm32")]
mod film_preview;
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
mod photo;
#[cfg(target_arch = "wasm32")]
mod start;

#[cfg(target_arch = "wasm32")]
fn main() {
    start::start();
}

#[cfg(not(target_arch = "wasm32"))]
fn main() {
    eprintln!("This program runs in a browser. See the README for how to build the page.");
}
