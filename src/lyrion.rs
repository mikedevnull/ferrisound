//! Lyrion Music Server backend.
//!
//! Lyrion exposes a JSON-RPC API at `POST {url}/jsonrpc.js`. Players,
//! artists and playlists can be queried, and a player can be told to play a
//! [`PlaybackRef`] (`playlistcontrol cmd:load`), pause and resume. Artwork is
//! served at `GET {url}/music/{cover id}/cover.jpg`.

use std::{cmp::Ordering, fmt, future::Future, time::Duration};

use serde::{
    Deserialize, Serialize,
    de::{DeserializeOwned, IgnoredAny},
};
use serde_aux::prelude::deserialize_bool_from_anything;
use url::Url;

use crate::{
    config::LyrionSettings,
    download::{MAX_IMAGE_BYTES, read_limited},
};

const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);

#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum LyrionClientError {
    /// `lyrion.url` is not a valid URL.
    #[error("invalid Lyrion URL")]
    InvalidUrl(#[from] url::ParseError),
    /// `lyrion.url` uses a scheme other than `http`.
    #[error("unsupported scheme {0:?} in Lyrion URL, expected \"http\"")]
    UnsupportedScheme(String),
    /// Client setup failure, connection failure, timeout, error status or
    /// undecodable body.
    #[error("request to Lyrion failed")]
    Http(#[from] reqwest::Error),
    /// Lyrion answered with a JSON-RPC error.
    #[error("Lyrion rejected the request: {0}")]
    Rpc(String),
    /// Lyrion answered with neither a result nor an error.
    #[error("Lyrion response contains no result")]
    MissingResult,
    /// The artwork is too large to download.
    #[error("artwork is too large")]
    CoverTooLarge,
}

const PLAYLIST_PREFIX: &str = "playlist_id:";

/// What a scanned tag should play, in the backend's own addressing scheme,
/// e.g. `album_id:42` or `playlist_id:7` for Lyrion's `playlistcontrol`.
/// Opaque outside this module.
#[derive(Debug, Clone, PartialEq, Eq, sqlx::Type)]
#[sqlx(transparent)]
pub struct PlaybackRef(String);

impl PlaybackRef {
    #[must_use]
    pub fn new(reference: impl Into<String>) -> Self {
        Self(reference.into())
    }

    /// Play a saved playlist.
    #[must_use]
    pub fn playlist(id: u32) -> Self {
        Self(format!("{PLAYLIST_PREFIX}{id}"))
    }

    /// The playlist it plays, if it is one.
    fn playlist_id(&self) -> Option<u32> {
        self.0.strip_prefix(PLAYLIST_PREFIX)?.parse().ok()
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for PlaybackRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl AsRef<str> for PlaybackRef {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

/// A Lyrion player's id, usually its MAC address, e.g. `00:11:22:33:44:55`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Deserialize, Serialize, sqlx::Type)]
#[serde(transparent)]
#[sqlx(transparent)]
pub struct PlayerId(String);

impl PlayerId {
    #[must_use]
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for PlayerId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl AsRef<str> for PlayerId {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

/// The id of an artwork in Lyrion, e.g. the `artwork_track_id` of an album.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoverId(String);

impl CoverId {
    /// `None` if it can't be an id. It becomes part of a URL path, so it must
    /// not contain anything with a meaning there.
    #[must_use]
    pub fn new(id: &str) -> Option<Self> {
        let valid = !id.is_empty()
            && id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'));
        valid.then(|| Self(id.to_owned()))
    }
}

impl fmt::Display for CoverId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Which slice of a long listing to fetch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Paging {
    pub offset: u32,
    pub limit: u32,
}

impl Paging {
    pub const DEFAULT_LIMIT: u32 = 50;

    #[must_use]
    pub const fn new(offset: u32, limit: u32) -> Self {
        Self { offset, limit }
    }
}

impl Default for Paging {
    fn default() -> Self {
        Self::new(0, Self::DEFAULT_LIMIT)
    }
}

/// One slice of a listing, plus the size of the whole listing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paged<T> {
    pub items: Vec<T>,
    pub total: u32,
}

#[derive(Debug, Serialize)]
struct LyrionRequest<'a> {
    /// Echoed back by Lyrion; responses are never matched against it, so it is constant.
    id: u32,
    method: &'static str,
    /// Player id (empty for server-wide queries) and the command with its arguments.
    params: (&'a str, &'a [&'a str]),
}

#[derive(Debug, Deserialize)]
struct LyrionResponse<T> {
    result: Option<T>,
    error: Option<serde_json::Value>,
}

// Lyrion omits the `*_loop` arrays when there are no entries, hence the defaults.

#[derive(Debug, Deserialize)]
struct PlayerList {
    #[serde(default)]
    players_loop: Vec<Player>,
}

#[derive(Debug, Deserialize)]
struct PlaylistList {
    #[serde(default)]
    count: u32,
    #[serde(default)]
    playlists_loop: Vec<Playlist>,
}

#[derive(Debug, Deserialize)]
struct PlaylistTracks {
    #[serde(default)]
    playlisttracks_loop: Vec<PlaylistTrack>,
}

#[derive(Debug, Deserialize)]
struct PlaylistTrack {
    /// Missing if the track has no artwork. Not required to be a string: one
    /// odd track must not hide the artwork of the others.
    #[serde(default)]
    artwork_track_id: serde_json::Value,
}

impl PlaylistTrack {
    fn cover(&self) -> Option<CoverId> {
        match &self.artwork_track_id {
            serde_json::Value::String(id) => CoverId::new(id),
            serde_json::Value::Number(id) => CoverId::new(&id.to_string()),
            _ => None,
        }
    }
}

#[derive(Debug, Deserialize)]
struct ArtistList {
    #[serde(default)]
    count: u32,
    #[serde(default)]
    artists_loop: Vec<Artist>,
}

/// What a player is doing, from its `status`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PlayerMode {
    Play,
    Pause,
    /// Also anything Lyrion reports that isn't `play` or `pause`: better to
    /// load a card again than to resume something unknown.
    #[default]
    #[serde(other)]
    Stop,
}

#[derive(Debug, Deserialize)]
struct PlayerStatus {
    #[serde(default)]
    mode: PlayerMode,
}

/// A player as listed by Lyrion.
///
/// Only the identifying fields are required: the others vary between player
/// types, and one odd player must not break the whole list.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Player {
    #[serde(rename = "playerid")]
    pub id: PlayerId,
    pub name: String,
    #[serde(rename = "modelname", default)]
    pub model_name: String,
    #[serde(default, deserialize_with = "deserialize_bool_from_anything")]
    pub connected: bool,
    #[serde(default, deserialize_with = "deserialize_bool_from_anything")]
    pub power: bool,
    #[serde(
        rename = "isplaying",
        default,
        deserialize_with = "deserialize_bool_from_anything"
    )]
    pub is_playing: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Artist {
    pub id: u32,
    pub textkey: String,
    #[serde(rename = "artist")]
    pub name: String,
}

/// A saved playlist. Lyrion has no artwork for playlists, only for their
/// tracks, see [`LyrionApi::find_cover`].
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Playlist {
    pub id: u32,
    #[serde(rename = "playlist")]
    pub name: String,
}

/// Compares names the way people expect: numbers by value, so "Episode 3"
/// comes before "Episode 16", and letters ignoring case.
fn natural_cmp(a: &str, b: &str) -> Ordering {
    let (mut a, mut b) = (a, b);
    loop {
        let (Some(ca), Some(cb)) = (a.chars().next(), b.chars().next()) else {
            return a.len().cmp(&b.len());
        };
        let ordering = if ca.is_ascii_digit() && cb.is_ascii_digit() {
            let (na, rest_a) = split_digits(a);
            let (nb, rest_b) = split_digits(b);
            (a, b) = (rest_a, rest_b);
            // Without leading zeros, the longer number is the larger one.
            let (na, nb) = (na.trim_start_matches('0'), nb.trim_start_matches('0'));
            na.len().cmp(&nb.len()).then_with(|| na.cmp(nb))
        } else {
            (a, b) = (&a[ca.len_utf8()..], &b[cb.len_utf8()..]);
            ca.to_lowercase().cmp(cb.to_lowercase())
        };
        if ordering != Ordering::Equal {
            return ordering;
        }
    }
}

/// The leading ASCII digits of `s`, and the rest.
fn split_digits(s: &str) -> (&str, &str) {
    let end = s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len());
    s.split_at(end)
}

/// The Lyrion operations the app uses. Implemented by [`LyrionClient`]; tests
/// can use `MockLyrionApi` instead.
#[cfg_attr(test, mockall::automock)]
pub trait LyrionApi {
    /// Players known to the server (at most 100).
    fn players(&self) -> impl Future<Output = Result<Vec<Player>, LyrionClientError>> + Send;

    /// Album artists, one page at a time.
    fn artists(
        &self,
        paging: Paging,
    ) -> impl Future<Output = Result<Paged<Artist>, LyrionClientError>> + Send;

    /// Saved playlists, naturally sorted by name (at most 1000).
    fn playlists(&self) -> impl Future<Output = Result<Vec<Playlist>, LyrionClientError>> + Send;

    /// Switch `player` on, replace its queue with `playback` and play it
    /// from the start.
    fn play(
        &self,
        player: &PlayerId,
        playback: &PlaybackRef,
    ) -> impl Future<Output = Result<(), LyrionClientError>> + Send;

    /// Pause `player`, keeping its queue and position.
    fn pause(
        &self,
        player: &PlayerId,
    ) -> impl Future<Output = Result<(), LyrionClientError>> + Send;

    /// Continue where `player` was paused.
    fn resume(
        &self,
        player: &PlayerId,
    ) -> impl Future<Output = Result<(), LyrionClientError>> + Send;

    /// Whether `player` is playing, paused or stopped.
    fn mode(
        &self,
        player: &PlayerId,
    ) -> impl Future<Output = Result<PlayerMode, LyrionClientError>> + Send;

    /// An artwork for `playback`: for a playlist, that of the first track that
    /// has any (among the first 1000). `None` if there is none.
    fn find_cover(
        &self,
        playback: &PlaybackRef,
    ) -> impl Future<Output = Result<Option<CoverId>, LyrionClientError>> + Send;

    /// The image file of an artwork, in its original size and format.
    fn cover(
        &self,
        id: &CoverId,
    ) -> impl Future<Output = Result<Vec<u8>, LyrionClientError>> + Send;
}

/// Cheap to clone; clones share the connection pool.
#[derive(Debug, Clone)]
pub struct LyrionClient {
    /// `lyrion.url`, with a path ending in `/`.
    base: Url,
    /// `{lyrion.url}/jsonrpc.js`, resolved once.
    endpoint: Url,
    http: reqwest::Client,
}

impl LyrionClient {
    /// Validate `settings.url` and set up the HTTP client. No request is sent.
    pub fn new(settings: &LyrionSettings) -> Result<Self, LyrionClientError> {
        let mut base = Url::parse(&settings.url)?;
        // Lyrion itself only speaks plain HTTP, and a bare
        // `host:port` parses with the host as scheme: reject both up front.
        if base.scheme() != "http" {
            return Err(LyrionClientError::UnsupportedScheme(
                base.scheme().to_owned(),
            ));
        }
        // `join` replaces the last path segment unless the path ends in `/`,
        // which would drop a path prefix like `/lms`.
        if !base.path().ends_with('/') {
            base.set_path(&format!("{}/", base.path()));
        }
        let http = reqwest::Client::builder()
            .timeout(REQUEST_TIMEOUT)
            .connect_timeout(CONNECT_TIMEOUT)
            .build()?;
        Ok(Self {
            endpoint: base.join("jsonrpc.js")?,
            base,
            http,
        })
    }

    /// Send a command and return the `result` of the response.
    async fn request<T: DeserializeOwned>(
        &self,
        player_id: &str,
        command: &[&str],
    ) -> Result<T, LyrionClientError> {
        let request = LyrionRequest {
            id: 1,
            method: "slim.request",
            params: (player_id, command),
        };
        tracing::debug!(?request, "sending Lyrion request");
        let response: LyrionResponse<T> = self
            .http
            .post(self.endpoint.clone())
            .json(&request)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        match (response.result, response.error) {
            (Some(result), _) => Ok(result),
            (None, Some(serde_json::Value::String(message))) => {
                Err(LyrionClientError::Rpc(message))
            }
            (None, Some(error)) => Err(LyrionClientError::Rpc(error.to_string())),
            (None, None) => Err(LyrionClientError::MissingResult),
        }
    }

    /// Send a command to `player` whose response carries no data.
    async fn command(&self, player: &PlayerId, command: &[&str]) -> Result<(), LyrionClientError> {
        match self.request::<IgnoredAny>(player.as_str(), command).await {
            // Commands answer with an empty or no `result`; both mean success.
            Ok(_) | Err(LyrionClientError::MissingResult) => Ok(()),
            Err(error) => Err(error),
        }
    }
}

impl LyrionApi for LyrionClient {
    #[tracing::instrument(level = "debug", skip(self), err)]
    async fn players(&self) -> Result<Vec<Player>, LyrionClientError> {
        let list: PlayerList = self.request("", &["players", "0", "100"]).await?;
        Ok(list.players_loop)
    }

    #[tracing::instrument(level = "debug", skip(self), err)]
    async fn artists(&self, paging: Paging) -> Result<Paged<Artist>, LyrionClientError> {
        let offset = paging.offset.to_string();
        let limit = paging.limit.to_string();
        let list: ArtistList = self
            .request(
                "",
                &[
                    "artists",
                    &offset,
                    &limit,
                    "role_id:ALBUMARTIST",
                    "tags:4sE",
                ],
            )
            .await?;
        Ok(Paged {
            items: list.artists_loop,
            total: list.count,
        })
    }

    #[tracing::instrument(level = "debug", skip(self), err)]
    async fn playlists(&self) -> Result<Vec<Playlist>, LyrionClientError> {
        const LIMIT: u32 = 1000;
        let list: PlaylistList = self
            .request("", &["playlists", "0", &LIMIT.to_string()])
            .await?;
        let mut playlists = list.playlists_loop;
        if list.count as usize > playlists.len() {
            tracing::warn!(
                total = list.count,
                listed = playlists.len(),
                "Lyrion has more playlists than are listed"
            );
        }
        // Lyrion sorts them as plain strings.
        playlists.sort_by(|a, b| natural_cmp(&a.name, &b.name));
        Ok(playlists)
    }

    #[tracing::instrument(level = "debug", skip(self, player, playback), fields(%player, %playback), err)]
    async fn play(
        &self,
        player: &PlayerId,
        playback: &PlaybackRef,
    ) -> Result<(), LyrionClientError> {
        // Harmless if it is on already. Whether `playlistcontrol` switches a
        // player on by itself varies, so don't rely on it.
        self.command(player, &["power", "1"]).await?;
        self.command(player, &["playlistcontrol", "cmd:load", playback.as_str()])
            .await
    }

    #[tracing::instrument(level = "debug", skip(self, player), fields(%player), err)]
    async fn pause(&self, player: &PlayerId) -> Result<(), LyrionClientError> {
        self.command(player, &["pause", "1"]).await
    }

    #[tracing::instrument(level = "debug", skip(self, player), fields(%player), err)]
    async fn resume(&self, player: &PlayerId) -> Result<(), LyrionClientError> {
        self.command(player, &["pause", "0"]).await
    }

    #[tracing::instrument(level = "debug", skip(self, player), fields(%player), err)]
    async fn mode(&self, player: &PlayerId) -> Result<PlayerMode, LyrionClientError> {
        let status: PlayerStatus = self.request(player.as_str(), &["status", "-", "1"]).await?;
        Ok(status.mode)
    }

    #[tracing::instrument(level = "debug", skip(self, playback), fields(%playback), err)]
    async fn find_cover(
        &self,
        playback: &PlaybackRef,
    ) -> Result<Option<CoverId>, LyrionClientError> {
        let Some(id) = playback.playlist_id() else {
            return Ok(None);
        };
        let id = format!("{PLAYLIST_PREFIX}{id}");
        let tracks: PlaylistTracks = self
            .request("", &["playlists", "tracks", "0", "1000", &id, "tags:J"])
            .await?;
        Ok(tracks
            .playlisttracks_loop
            .iter()
            .find_map(PlaylistTrack::cover))
    }

    #[tracing::instrument(level = "debug", skip(self, id), fields(%id), err)]
    async fn cover(&self, id: &CoverId) -> Result<Vec<u8>, LyrionClientError> {
        let url = self.base.join(&format!("music/{id}/cover.jpg"))?;
        let response = self.http.get(url).send().await?.error_for_status()?;
        read_limited(response, MAX_IMAGE_BYTES)
            .await?
            .ok_or(LyrionClientError::CoverTooLarge)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use actix_web::{App, HttpResponse, HttpServer, http::StatusCode, web};
    use serde_json::{Value, json};

    use super::*;

    /// A client for a fake Lyrion that answers every request with `status` and
    /// `body`, plus a log of the requests it received.
    async fn client_for(status: StatusCode, body: Value) -> (LyrionClient, RequestLog) {
        let log = RequestLog::default();
        let server_log = log.clone();
        let server = HttpServer::new(move || {
            let (log, body) = (server_log.clone(), body.clone());
            App::new().route(
                "/jsonrpc.js",
                web::post().to(move |request: web::Json<Value>| {
                    log.lock().unwrap().push(request.into_inner());
                    let response = HttpResponse::build(status).json(&body);
                    async move { response }
                }),
            )
        })
        .workers(1)
        .disable_signals()
        .bind(("127.0.0.1", 0))
        .expect("bind fake Lyrion");
        let url = format!("http://{}/", server.addrs()[0]);
        tokio::spawn(server.run());
        (client(&url).expect("valid URL"), log)
    }

    type RequestLog = Arc<Mutex<Vec<Value>>>;

    fn client(url: &str) -> Result<LyrionClient, LyrionClientError> {
        LyrionClient::new(&LyrionSettings {
            url: url.to_owned(),
        })
    }

    #[tokio::test]
    async fn lists_players() {
        // Lyrion mixes numbers and strings for flags and indices.
        let (client, log) = client_for(
            StatusCode::OK,
            json!({"id": 1, "result": {"count": 1, "players_loop": [{
                "modelname": "Squeezelite", "isplayer": 1, "ip": "10.0.0.2:1234",
                "uuid": null, "isplaying": 0, "displaytype": "none", "name": "Kitchen",
                "playerid": "aa:bb:cc:dd:ee:ff", "canpoweroff": 1, "power": "1",
                "connected": 1, "model": "squeezelite", "playerindex": "0"
            }]}}),
        )
        .await;

        let players = client.players().await.unwrap();

        assert_eq!(players.len(), 1);
        assert_eq!(players[0].name, "Kitchen");
        assert_eq!(players[0].id, PlayerId::new("aa:bb:cc:dd:ee:ff"));
        assert_eq!(players[0].model_name, "Squeezelite");
        assert!(players[0].power);
        assert!(players[0].connected);
        assert!(!players[0].is_playing);
        assert_eq!(
            log.lock().unwrap()[0],
            json!({"id": 1, "method": "slim.request", "params": ["", ["players", "0", "100"]]})
        );
    }

    #[tokio::test]
    async fn browses_artists_with_paging() {
        let (client, log) = client_for(
            StatusCode::OK,
            json!({"id": 1, "result": {"count": 1, "artists_loop": [
                {"id": 7, "textkey": "T", "artist": "The Paper Kites and Crows"}
            ]}}),
        )
        .await;

        let artists = client.artists(Paging::new(20, 10)).await.unwrap();
        client.clone().artists(Paging::default()).await.unwrap();

        assert_eq!(artists.total, 1);
        assert_eq!(artists.items[0].id, 7);
        assert_eq!(artists.items[0].name, "The Paper Kites and Crows");
        let log = log.lock().unwrap();
        assert_eq!(
            log[0]["params"][1],
            json!(["artists", "20", "10", "role_id:ALBUMARTIST", "tags:4sE"])
        );
        assert_eq!(log[1]["params"][1][1], "0");
        assert_eq!(log[1]["params"][1][2], "50");
    }

    /// A real response, with the shape verified and the names made up.
    fn playlists_response() -> Value {
        json!({"id": 1, "method": "slim.request",
        "params": ["", ["playlists", "0", "5", "tags:su"]],
        "result": {
          "count": 6,
          "playlists_loop": [
            {"id": 16500, "playlist": "Morning Mix", "textkey": "M",
             "url": "file:///playlists/Morning%20Mix.m3u",
             "favorites_url": "file:///playlists/Morning%20Mix.m3u"},
            {"id": 16504, "playlist": "Bedtime Story 16", "textkey": "B",
             "url": "file:///playlists/Bedtime%20Story%2016.m3u",
             "favorites_url": "file:///playlists/Bedtime%20Story%2016.m3u"},
            {"textkey": "B", "playlist": "Bedtime Story 3", "id": 16505,
             "favorites_url": "file:///playlists/Bedtime%20Story%203.m3u",
             "url": "file:///playlists/Bedtime%20Story%203.m3u"}
          ]}})
    }

    #[tokio::test]
    async fn lists_playlists_naturally_sorted() {
        let (client, log) = client_for(StatusCode::OK, playlists_response()).await;

        let playlists = client.playlists().await.unwrap();

        let playlist = |id, name: &str| Playlist {
            id,
            name: name.into(),
        };
        assert_eq!(
            playlists,
            [
                playlist(16505, "Bedtime Story 3"),
                playlist(16504, "Bedtime Story 16"),
                playlist(16500, "Morning Mix"),
            ]
        );
        assert_eq!(
            log.lock().unwrap()[0],
            json!({"id": 1, "method": "slim.request", "params": ["", ["playlists", "0", "1000"]]})
        );
    }

    #[tokio::test]
    async fn finds_the_first_artwork_of_a_playlist() {
        // Shape of a real response, with made-up titles and ids.
        let (client, log) = client_for(
            StatusCode::OK,
            json!({"id": 1, "result": {
            "count": 5, "__playlistTitle": "Morning Mix",
            "playlisttracks_loop": [
                {"playlist index": "0", "id": 1, "title": "One"},
                {"playlist index": "1", "id": 2, "title": "Two", "artwork_track_id": null},
                {"playlist index": "2", "id": 3, "title": "Three", "artwork_track_id": ""},
                {"playlist index": "3", "id": 4, "title": "Four", "artwork_track_id": "1a2b3c4d"},
                {"playlist index": "4", "id": 5, "title": "Five", "artwork_track_id": "5e6f7a8b"}
            ]}}),
        )
        .await;

        let cover = client.find_cover(&PlaybackRef::playlist(7)).await.unwrap();

        assert_eq!(cover, CoverId::new("1a2b3c4d"));
        assert_eq!(
            log.lock().unwrap()[0]["params"],
            json!([
                "",
                [
                    "playlists",
                    "tracks",
                    "0",
                    "1000",
                    "playlist_id:7",
                    "tags:J"
                ]
            ])
        );
    }

    #[tokio::test]
    async fn finds_no_artwork() {
        // Also Lyrion's answer for a playlist that doesn't exist.
        let (client, log) =
            client_for(StatusCode::OK, json!({"id": 1, "result": {"count": 0}})).await;

        let playlist = client.find_cover(&PlaybackRef::playlist(7)).await;
        assert_eq!(playlist.unwrap(), None);
        // Anything else isn't looked up.
        for other in ["album_id:42", "playlist_id:x", "7"] {
            let cover = client.find_cover(&PlaybackRef::new(other)).await;
            assert_eq!(cover.unwrap(), None, "{other}");
        }
        assert_eq!(log.lock().unwrap().len(), 1);
    }

    #[test]
    fn natural_order() {
        let mut names = vec![
            "episode 10",
            "Episode 9",
            "Episode 010b",
            "Episode",
            "Ärger",
            "apple",
            "Banana 2",
            "Banana 2a",
            "banana 12",
            "Track 99999999999999999999999",
            "Track 100000000000000000000000",
        ];
        names.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(
            names,
            [
                "apple",
                "Banana 2",
                "Banana 2a",
                "banana 12",
                "Episode",
                "Episode 9",
                "episode 10",
                "Episode 010b",
                "Track 99999999999999999999999",
                "Track 100000000000000000000000",
                "Ärger",
            ]
        );
    }

    fn player_request(command: &[&str]) -> Value {
        json!({"id": 1, "method": "slim.request", "params": ["aa:bb:cc:dd:ee:ff", command]})
    }

    fn player() -> PlayerId {
        PlayerId::new("aa:bb:cc:dd:ee:ff")
    }

    #[tokio::test]
    async fn play_switches_on_and_loads() {
        let (client, log) = client_for(StatusCode::OK, json!({"id": 1, "result": {}})).await;

        client
            .play(&player(), &PlaybackRef::playlist(7))
            .await
            .unwrap();

        assert_eq!(
            *log.lock().unwrap(),
            [
                player_request(&["power", "1"]),
                player_request(&["playlistcontrol", "cmd:load", "playlist_id:7"]),
            ]
        );
    }

    #[tokio::test]
    async fn pauses_and_resumes() {
        let (client, log) = client_for(StatusCode::OK, json!({"id": 1, "result": {}})).await;

        client.pause(&player()).await.unwrap();
        client.resume(&player()).await.unwrap();

        assert_eq!(
            *log.lock().unwrap(),
            [
                player_request(&["pause", "1"]),
                player_request(&["pause", "0"])
            ]
        );
    }

    #[tokio::test]
    async fn command_without_result_succeeds() {
        let (client, _) = client_for(StatusCode::OK, json!({"id": 1})).await;

        client.pause(&player()).await.unwrap();
    }

    #[tokio::test]
    async fn rejected_command_is_an_error() {
        let (client, _) =
            client_for(StatusCode::OK, json!({"id": 1, "error": "Invalid request"})).await;

        let err = client.pause(&player()).await.unwrap_err();
        assert!(matches!(err, LyrionClientError::Rpc(_)));
    }

    #[tokio::test]
    async fn reads_the_player_mode() {
        // Shape of a real response, trimmed.
        let (client, log) = client_for(
            StatusCode::OK,
            json!({"id": 1, "result": {
                "mode": "pause", "power": 1, "player_connected": 1, "time": 12.5,
                "player_name": "Kitchen", "playlist_tracks": 16, "playlist_cur_index": "3",
                "playlist mode": "off", "mixer volume": 15
            }}),
        )
        .await;

        assert_eq!(client.mode(&player()).await.unwrap(), PlayerMode::Pause);
        assert_eq!(
            log.lock().unwrap()[0],
            player_request(&["status", "-", "1"])
        );
    }

    #[test]
    fn player_modes() {
        let mode = |v: Value| serde_json::from_value::<PlayerStatus>(v).unwrap().mode;
        assert_eq!(mode(json!({"mode": "play"})), PlayerMode::Play);
        assert_eq!(mode(json!({"mode": "pause"})), PlayerMode::Pause);
        assert_eq!(mode(json!({"mode": "stop"})), PlayerMode::Stop);
        assert_eq!(mode(json!({"mode": "rewinding"})), PlayerMode::Stop);
        assert_eq!(mode(json!({})), PlayerMode::Stop);
    }

    #[tokio::test]
    async fn fetches_covers_below_the_lyrion_url_with_its_credentials() {
        let server = HttpServer::new(|| {
            App::new().route(
                "/lms/music/1a2b3c4d/cover.jpg",
                web::get().to(|request: actix_web::HttpRequest| async move {
                    // user:secret
                    match request.headers().get("authorization") {
                        Some(value) if value == "Basic dXNlcjpzZWNyZXQ=" => {
                            HttpResponse::Ok().body("image")
                        }
                        _ => HttpResponse::Unauthorized().finish(),
                    }
                }),
            )
        })
        .workers(1)
        .disable_signals()
        .bind(("127.0.0.1", 0))
        .expect("bind fake Lyrion");
        let address = server.addrs()[0];
        tokio::spawn(server.run());
        let client = client(&format!("http://user:secret@{address}/lms")).unwrap();

        let cover = client.cover(&CoverId::new("1a2b3c4d").unwrap()).await;
        assert_eq!(cover.unwrap(), b"image");
        let missing = client.cover(&CoverId::new("ffff").unwrap()).await;
        assert!(matches!(missing, Err(LyrionClientError::Http(_))));
    }

    #[test]
    fn cover_ids_are_safe_in_a_path() {
        for id in ["1a2b3c4d", "-12", "a_b"] {
            assert_eq!(CoverId::new(id).unwrap().to_string(), id);
        }
        for id in ["", "..", "a/b", "a?b", "a#b", "a%2Fb", "a b"] {
            assert_eq!(CoverId::new(id), None, "{id}");
        }
    }

    #[test]
    fn playlist_playback_ref() {
        assert_eq!(PlaybackRef::playlist(7).as_str(), "playlist_id:7");
    }

    #[tokio::test]
    async fn player_with_only_id_and_name_is_listed() {
        let (client, _) = client_for(
            StatusCode::OK,
            json!({"id": 1, "result": {"count": 1, "players_loop": [
                {"playerid": "aa:bb:cc:dd:ee:ff", "name": "Odd one"}
            ]}}),
        )
        .await;

        let players = client.players().await.unwrap();

        assert_eq!(players[0].name, "Odd one");
        assert_eq!(players[0].model_name, "");
        assert!(!players[0].connected);
    }

    #[tokio::test]
    async fn missing_loop_is_an_empty_list() {
        let (client, _) =
            client_for(StatusCode::OK, json!({"id": 1, "result": {"count": 0}})).await;

        assert!(client.players().await.unwrap().is_empty());
        assert!(client.playlists().await.unwrap().is_empty());
        assert_eq!(
            client.artists(Paging::default()).await.unwrap(),
            Paged {
                items: vec![],
                total: 0
            }
        );
    }

    #[tokio::test]
    async fn missing_result_is_an_error() {
        let (client, _) = client_for(StatusCode::OK, json!({"id": 1})).await;

        let err = client.players().await.unwrap_err();
        assert!(matches!(err, LyrionClientError::MissingResult));
    }

    #[tokio::test]
    async fn rpc_error_is_reported() {
        let (client, _) =
            client_for(StatusCode::OK, json!({"id": 1, "error": "Invalid request"})).await;

        let err = client.players().await.unwrap_err();
        assert!(matches!(&err, LyrionClientError::Rpc(message) if message == "Invalid request"));
    }

    #[test]
    fn endpoint_keeps_path_prefix() {
        for url in ["http://lms:9000", "http://lms:9000/"] {
            assert_eq!(
                client(url).unwrap().endpoint.as_str(),
                "http://lms:9000/jsonrpc.js"
            );
        }
        for url in ["http://host/lms", "http://host/lms/"] {
            assert_eq!(
                client(url).unwrap().endpoint.as_str(),
                "http://host/lms/jsonrpc.js"
            );
        }
    }

    #[test]
    fn rejects_invalid_urls() {
        assert!(matches!(
            client("not a url"),
            Err(LyrionClientError::InvalidUrl(_))
        ));
        assert!(matches!(
            client("lms.local:9000"),
            Err(LyrionClientError::UnsupportedScheme(scheme)) if scheme == "lms.local"
        ));
        assert!(matches!(
            client("https://lms.local"),
            Err(LyrionClientError::UnsupportedScheme(scheme)) if scheme == "https"
        ));
    }

    #[tokio::test]
    async fn error_status_is_an_http_error() {
        let (client, _) = client_for(StatusCode::INTERNAL_SERVER_ERROR, json!({})).await;

        let err = client.players().await.unwrap_err();
        assert!(matches!(err, LyrionClientError::Http(_)));
    }
}
