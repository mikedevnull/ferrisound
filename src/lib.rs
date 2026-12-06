//! ferrisound — a web-based RFID jukebox.
//!
//! The binary (`src/main.rs`) is a thin wrapper; everything lives in this
//! library so integration tests can spin up a real server.

pub mod config;
pub mod db;
pub mod lyrion;
pub mod server;
pub mod telemetry;
pub mod web;

pub use config::Settings;
pub use server::Application;
