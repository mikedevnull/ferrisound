//! ferrisound — a web-based RFID jukebox.
//!
//! The binary (`src/main.rs`) is a thin wrapper; everything lives in this
//! library so integration tests can spin up a real server.

mod api_info;
mod assets;
pub mod cards;
pub mod config;
pub mod db;
mod download;
mod error;
mod i18n;
pub mod lyrion;
pub mod playback;
pub mod reader;
mod routes;
pub mod server;
pub mod telemetry;

pub use config::Settings;
pub use server::Application;
