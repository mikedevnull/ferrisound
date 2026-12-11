//! Layered configuration.
//!
//! Sources, later ones win:
//! 1. built-in defaults (below)
//! 2. a TOML file: `ferrisound.toml` in the working directory, or the path in
//!    `FERRISOUND_CONFIG` (then the file must exist)
//! 3. environment variables prefixed `FERRISOUND__`, with `__` separating
//!    nesting levels, e.g. `FERRISOUND__SERVER__PORT=9000`

use config::{Config, ConfigError, Environment, File};
use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
pub struct Settings {
    pub server: ServerSettings,
    pub database: DatabaseSettings,
    pub log: LogSettings,
    pub lyrion: LyrionSettings,
    pub dev: DevSettings,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ServerSettings {
    pub host: String,
    pub port: u16,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DatabaseSettings {
    /// sqlx SQLite URL, e.g. `sqlite://ferrisound.db?mode=rwc` or `sqlite::memory:`.
    pub url: String,
    pub max_connections: u32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct LogSettings {
    /// `tracing` env-filter directive, e.g. `info` or `ferrisound=debug,actix_web=info`.
    /// `RUST_LOG` overrides it when set.
    pub level: String,
    pub format: LogFormat,
}

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum LogFormat {
    Pretty,
    Json,
}

#[derive(Debug, Clone, Deserialize)]
pub struct LyrionSettings {
    /// Base URL of the Lyrion Music Server, e.g. `http://lyrion.local:9000`.
    pub url: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DevSettings {
    /// Reload open pages when the server restarts (e.g. after a recompile).
    /// Only honoured in debug builds.
    pub hot_reload: bool,
}

impl Settings {
    /// Load from defaults, config file and environment.
    pub fn load() -> Result<Self, ConfigError> {
        let file = match std::env::var("FERRISOUND_CONFIG") {
            Ok(path) => File::with_name(&path).required(true),
            Err(_) => File::with_name("ferrisound").required(false),
        };
        Self::builder()?
            .add_source(file)
            .add_source(env_source())
            .build()?
            .try_deserialize()
    }

    /// Defaults only, plus environment. Handy for tests.
    pub fn defaults() -> Result<Self, ConfigError> {
        Self::builder()?.build()?.try_deserialize()
    }

    fn builder() -> Result<config::ConfigBuilder<config::builder::DefaultState>, ConfigError> {
        Config::builder()
            .set_default("server.host", "0.0.0.0")?
            .set_default("server.port", 8080)?
            .set_default("database.url", "sqlite://ferrisound.db?mode=rwc")?
            .set_default("database.max_connections", 5)?
            .set_default("log.level", "info")?
            .set_default("log.format", "pretty")?
            .set_default("lyrion.url", "http://localhost:9000")?
            .set_default("dev.hot_reload", false)
    }
}

fn env_source() -> Environment {
    Environment::with_prefix("FERRISOUND")
        .prefix_separator("__")
        .separator("__")
        .try_parsing(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_deserialize() {
        let s = Settings::defaults().expect("defaults are valid");
        assert_eq!(s.server.port, 8080);
        assert_eq!(s.log.format, LogFormat::Pretty);
    }
}
