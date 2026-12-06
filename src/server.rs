use std::net::TcpListener;

use actix_web::{App, HttpServer, dev::Server, web::Data};
use sqlx::SqlitePool;
use tracing_actix_web::TracingLogger;

use crate::{config::Settings, db, lyrion::LyrionClient, web};

/// Shared state handed to every handler.
#[derive(Clone)]
pub struct AppState {
    pub db: SqlitePool,
    pub lyrion: LyrionClient,
}

/// A bound, not-yet-running server. Bind to port 0 to get a random free port (tests).
pub struct Application {
    address: std::net::SocketAddr,
    server: Server,
}

impl Application {
    pub async fn build(settings: Settings) -> anyhow::Result<Self> {
        let pool = db::connect(&settings.database).await?;
        let state = AppState {
            db: pool,
            lyrion: LyrionClient::new(&settings.lyrion),
        };

        let listener = TcpListener::bind((settings.server.host.as_str(), settings.server.port))?;
        let address = listener.local_addr()?;

        let data = Data::new(state);
        let server = HttpServer::new(move || {
            App::new()
                .wrap(TracingLogger::default())
                .app_data(data.clone())
                .configure(web::routes)
        })
        .listen(listener)?
        .run();

        Ok(Self { address, server })
    }

    pub fn address(&self) -> std::net::SocketAddr {
        self.address
    }

    pub fn port(&self) -> u16 {
        self.address.port()
    }

    pub async fn run(self) -> std::io::Result<()> {
        self.server.await
    }
}
