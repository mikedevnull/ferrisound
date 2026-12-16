use std::net::TcpListener;

use actix_web::{App, HttpServer, dev::Server, middleware::Condition, web::Data};
use actix_web_livereload::LiveReload;
use sqlx::SqlitePool;
use tracing_actix_web::TracingLogger;

use crate::{
    cards::{Cards, Covers},
    config::Settings,
    db,
    lyrion::LyrionClient,
    playback::Playback,
    reader::{LiveReaders, Readers},
    routes,
};

/// Shared state handed to every handler.
#[derive(Clone)]
pub struct AppState {
    pub db: SqlitePool,
}

/// A bound, not-yet-running server. Bind to port 0 to get a random free port (tests).
pub struct Application {
    address: std::net::SocketAddr,
    server: Server,
    db: SqlitePool,
    covers: Covers,
}

/// Live reload is a dev convenience: it needs a debug build *and* `dev.hot_reload`.
fn hot_reload_enabled(settings: &Settings) -> bool {
    if !settings.dev.hot_reload {
        return false;
    }
    if !cfg!(debug_assertions) {
        tracing::warn!("dev.hot_reload is ignored in release builds");
        return false;
    }
    tracing::info!("hot reload enabled");
    true
}

impl Application {
    pub async fn build(settings: Settings) -> anyhow::Result<Self> {
        let pool = db::connect(&settings.database).await?;
        let readers = Data::new(Readers::new(pool.clone()));
        let cards = Data::new(Cards::new(pool.clone()));
        // One instance for all workers, so they share what readers report.
        let live = Data::new(LiveReaders::new());
        let state = AppState { db: pool.clone() };
        let lyrion_client = LyrionClient::new(&settings.lyrion)?;
        // One task for all workers, so Lyrion gets commands in order.
        let playback = Data::new(Playback::spawn(
            Cards::new(pool.clone()),
            lyrion_client.clone(),
        ));
        let covers = Covers::new(Cards::new(pool.clone()), lyrion_client.clone())?;
        let covers_data = Data::new(covers.clone());
        let lyrion = Data::new(lyrion_client);

        let listener = TcpListener::bind((settings.server.host.as_str(), settings.server.port))?;
        let address = listener.local_addr()?;

        let hot_reload = hot_reload_enabled(&settings);
        // One instance for all workers, so they share a boot id.
        let livereload = LiveReload::new();

        let data = Data::new(state);
        let server = HttpServer::new(move || {
            App::new()
                .wrap(Condition::new(hot_reload, livereload.clone()))
                .wrap(TracingLogger::default())
                .app_data(data.clone())
                .app_data(lyrion.clone())
                .app_data(readers.clone())
                .app_data(cards.clone())
                .app_data(covers_data.clone())
                .app_data(live.clone())
                .app_data(playback.clone())
                .configure(routes::init_routes)
        })
        .listen(listener)?
        .run();

        Ok(Self {
            address,
            server,
            db: pool,
            covers,
        })
    }

    pub fn address(&self) -> std::net::SocketAddr {
        self.address
    }

    pub fn port(&self) -> u16 {
        self.address.port()
    }

    /// The app's database, e.g. for tests to set up data.
    pub fn db(&self) -> &SqlitePool {
        &self.db
    }

    pub async fn run(self) -> std::io::Result<()> {
        // In the background: slow or unreachable hosts must not delay the start.
        tokio::spawn(async move {
            if let Err(error) = self.covers.fetch_missing().await {
                tracing::error!(?error, "could not complete missing covers");
            }
        });
        self.server.await
    }
}
