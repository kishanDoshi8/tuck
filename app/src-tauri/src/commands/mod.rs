//! Commands the frontend can call, grouped by area. Every command returns
//! `CommandResult`: errors reach the frontend as `{ code, message }`
//! (see `error.rs`); messages never contain values.

pub mod app;
pub mod items;
pub mod save;
pub mod vault;
