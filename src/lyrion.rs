//! Lyrion Music Server backend (placeholder).
//!
//! Lyrion exposes a JSON-RPC API at `POST {url}/jsonrpc.js`. The real client
//! will translate tag actions into `playlistcontrol` / `playlist play`
//! commands for a given player.

use crate::config::LyrionSettings;

/// What a scanned tag should play, in the backend's own addressing scheme,
/// e.g. `album_id:42` or `playlist_id:7` for Lyrion's `playlistcontrol`.
/// Opaque outside this module.
#[derive(Debug, Clone, PartialEq, Eq, sqlx::Type)]
#[sqlx(transparent)]
pub struct PlaybackRef(String);

impl PlaybackRef {
    pub fn new(reference: impl Into<String>) -> Self {
        Self(reference.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone)]
pub struct LyrionClient {
    base_url: String,
}

impl LyrionClient {
    pub fn new(settings: &LyrionSettings) -> Self {
        Self {
            base_url: settings.url.trim_end_matches('/').to_owned(),
        }
    }

    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    /// Start playback of `playback` on `player_id`.
    pub async fn play(&self, player_id: &str, playback: &PlaybackRef) -> anyhow::Result<()> {
        tracing::warn!(
            player_id,
            ?playback,
            "LyrionClient::play is not implemented yet"
        );
        Ok(())
    }
}
