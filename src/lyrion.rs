//! Lyrion Music Server backend (placeholder).
//!
//! Lyrion exposes a JSON-RPC API at `POST {url}/jsonrpc.js`. The real client
//! will translate card actions into `playlistcontrol` / `playlist play`
//! commands for a given player.

use crate::config::LyrionSettings;

/// What a scanned card should do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlaybackTarget {
    Album(String),
    ArtistRadio(String),
    Playlist(String),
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

    /// Start playback of `target` on `player_id`.
    pub async fn play(&self, player_id: &str, target: &PlaybackTarget) -> anyhow::Result<()> {
        tracing::warn!(
            player_id,
            ?target,
            "LyrionClient::play is not implemented yet"
        );
        Ok(())
    }
}
