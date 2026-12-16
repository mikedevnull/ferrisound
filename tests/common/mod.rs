mod fake_lyrion;

pub use fake_lyrion::FakeLyrion;
use ferrisound::{
    Application, Settings,
    cards::{CardId, Cards, NewCard},
    lyrion::PlaybackRef,
    reader::Readers,
};

/// A running server on a random port backed by an in-memory database.
pub struct TestApp {
    pub base_url: String,
    /// The app's own store, to set up and check data directly.
    pub cards: Cards,
    #[allow(dead_code)] // not every test binary uses it
    pub readers: Readers,
}

impl TestApp {
    /// Create a card playing playlist 7, optionally with a subtitle.
    #[allow(dead_code)] // not every test binary uses it
    pub async fn create_card(&self, title: &str, subtitle: Option<&str>) -> CardId {
        let card = NewCard {
            title: title.into(),
            subtitle: subtitle.map(Into::into),
            image_url: None,
            playback_ref: PlaybackRef::playlist(7),
        };
        self.cards.create(card, None).await.expect("create card")
    }
}

/// An app whose Lyrion is unreachable: nothing listens on port 1.
pub async fn spawn_app() -> TestApp {
    spawn_app_with_lyrion("http://127.0.0.1:1").await
}

/// An app that isn't running yet, using the (fake) Lyrion at `lyrion_url`.
/// Never pass a real one.
pub async fn build_app(lyrion_url: &str) -> Application {
    let mut settings = Settings::defaults().expect("default settings");
    settings.server.host = "127.0.0.1".into();
    settings.server.port = 0;
    // max_connections = 1: each in-memory SQLite connection is its own database.
    settings.database.url = "sqlite::memory:".into();
    settings.database.max_connections = 1;
    settings.lyrion.url = lyrion_url.into();

    Application::build(settings).await.expect("build app")
}

/// A running app using the (fake) Lyrion at `lyrion_url`. Never pass a real one.
pub async fn spawn_app_with_lyrion(lyrion_url: &str) -> TestApp {
    let app = build_app(lyrion_url).await;
    let base_url = format!("http://127.0.0.1:{}", app.port());
    let cards = Cards::new(app.db().clone());
    let readers = Readers::new(app.db().clone());
    tokio::spawn(app.run());
    TestApp {
        base_url,
        cards,
        readers,
    }
}
