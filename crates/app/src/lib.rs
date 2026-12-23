//! MathCraft desktop and web application library.
//!
//! The native binary in `src/main.rs` and the browser shell in `crates/web` share this crate.

pub mod app;
pub mod help;
pub mod pdf_export;
pub mod latex_export;
pub mod markdown_export;
pub mod math_render;
pub mod notebook;
pub mod plot;
pub mod prefs;
#[cfg(target_arch = "wasm32")]
pub mod web_bridge;
