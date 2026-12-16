//! A fake Lyrion for tests: two players, three playlists, and players that
//! remember whether they play or are paused.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::Duration,
};

use actix_web::{App, HttpResponse, HttpServer, dev::ServerHandle, web};
use image::{ImageFormat, Rgb, RgbImage};
use serde_json::{Value, json};

#[derive(Default)]
struct State {
    /// `[player id, command…]` of every request, in order.
    requests: Vec<Vec<String>>,
    /// Mode (`play`, `pause`, `stop`) per player id; `stop` if unknown.
    modes: HashMap<String, &'static str>,
}

pub struct FakeLyrion {
    pub url: String,
    handle: ServerHandle,
    state: Arc<Mutex<State>>,
}

/// The fake Lyrion's answer to a JSON-RPC request.
fn result(state: &Mutex<State>, request: &Value) -> Value {
    let player = request["params"][0].as_str().unwrap_or_default().to_owned();
    let command: Vec<String> = request["params"][1]
        .as_array()
        .into_iter()
        .flatten()
        .map(|part| part.as_str().unwrap_or_default().to_owned())
        .collect();
    let mut state = state.lock().unwrap();
    let mut logged = vec![player.clone()];
    logged.extend(command.iter().cloned());
    state.requests.push(logged);

    let command: Vec<&str> = command.iter().map(String::as_str).collect();
    match command.as_slice() {
        ["players", ..] => json!({ "players_loop": [
            { "playerid": "aa:aa", "name": "Kitchen speaker", "connected": 1 },
            { "playerid": "bb:bb", "name": "Attic speaker", "connected": 1 },
        ] }),
        // Only Bedtime Story 3 has artwork, and not on its first track.
        ["playlists", "tracks", _, _, "playlist_id:16505", "tags:J"] => json!({
            "count": 2, "playlisttracks_loop": [
                { "playlist index": "0", "id": 1, "title": "Intro" },
                { "playlist index": "1", "id": 2, "title": "Chapter 1",
                  "artwork_track_id": "1a2b3c4d" },
            ]
        }),
        ["playlists", "tracks", ..] => json!({ "count": 1, "playlisttracks_loop": [
            { "playlist index": "0", "id": 3, "title": "Song" },
        ] }),
        ["playlists", ..] => json!({ "count": 3, "playlists_loop": [
            { "id": 16500, "playlist": "Morning Mix" },
            { "id": 16504, "playlist": "Bedtime Story 16" },
            { "id": 16505, "playlist": "Bedtime Story 3" },
        ] }),
        ["playlistcontrol", "cmd:load", ..] | ["pause", "0"] => {
            state.modes.insert(player, "play");
            json!({})
        }
        ["pause", "1"] => {
            state.modes.insert(player, "pause");
            json!({})
        }
        ["status", ..] => json!({ "mode": state.modes.get(&player).copied().unwrap_or("stop") }),
        _ => json!({}),
    }
}

/// A 600 × 300 PNG, despite the URL: Lyrion also serves the original format.
async fn cover() -> HttpResponse {
    let mut png = std::io::Cursor::new(Vec::new());
    RgbImage::from_pixel(600, 300, Rgb([200, 30, 30]))
        .write_to(&mut png, ImageFormat::Png)
        .unwrap();
    HttpResponse::Ok()
        .content_type("image/png")
        .body(png.into_inner())
}

#[allow(dead_code)] // not every test binary uses every method
impl FakeLyrion {
    pub fn spawn() -> std::io::Result<Self> {
        Self::spawn_with_delay(Duration::ZERO)
    }

    /// A Lyrion that takes `delay` to answer each request.
    pub fn spawn_with_delay(delay: Duration) -> std::io::Result<Self> {
        let state = Arc::new(Mutex::new(State::default()));
        let server_state = state.clone();
        let server = HttpServer::new(move || {
            let state = server_state.clone();
            App::new()
                .route("/music/1a2b3c4d/cover.jpg", web::get().to(cover))
                .route(
                    "/jsonrpc.js",
                    web::post().to(move |request: web::Json<Value>| {
                        let state = state.clone();
                        async move {
                            tokio::time::sleep(delay).await;
                            HttpResponse::Ok().json(json!({ "result": result(&state, &request) }))
                        }
                    }),
                )
        })
        .workers(1)
        .disable_signals()
        .bind(("127.0.0.1", 0))?;
        let url = format!("http://{}", server.addrs()[0]);
        let server = server.run();
        let handle = server.handle();
        tokio::spawn(server);
        Ok(Self { url, handle, state })
    }

    /// Where its one artwork is, with the cover id `1a2b3c4d`.
    pub fn cover_url(&self) -> String {
        format!("{}/music/1a2b3c4d/cover.jpg", self.url)
    }

    /// The commands sent to `player` so far, each joined with spaces.
    pub fn commands(&self, player: &str) -> Vec<String> {
        self.state
            .lock()
            .unwrap()
            .requests
            .iter()
            .filter(|request| request[0] == player)
            .map(|request| request[1..].join(" "))
            .collect()
    }

    /// Wait until `player` has received `count` commands, and return them.
    /// Playback runs in the background, so commands arrive after the
    /// reader's request has been answered.
    pub async fn wait_for_commands(&self, player: &str, count: usize) -> Vec<String> {
        for _ in 0..200 {
            let commands = self.commands(player);
            if commands.len() >= count {
                return commands;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!(
            "expected {count} commands to {player}, got {:?}",
            self.commands(player)
        );
    }

    /// Make Lyrion unreachable.
    pub async fn stop(self) {
        self.handle.stop(false).await;
    }
}
