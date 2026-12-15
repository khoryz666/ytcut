//! The demo's entry point in the browser.

#[cfg(target_arch = "wasm32")]
fn main() {
    ytcut_demo::start();
}

#[cfg(not(target_arch = "wasm32"))]
fn main() {
    eprintln!("The demo runs in a browser. Build it with: cd site && trunk build");
}
