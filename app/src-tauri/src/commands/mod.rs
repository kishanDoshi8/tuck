//! Commands the frontend can call, grouped by area. They return `String`
//! errors because Tauri sends errors to the frontend as JSON; messages never
//! contain values.

pub mod app;
pub mod items;
pub mod save;
pub mod vault;
