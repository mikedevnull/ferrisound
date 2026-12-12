use ferrisound::{Application, Settings};

/// A running server on a random port backed by an in-memory database.
pub struct TestApp {
    pub base_url: String,
}

/// An app whose Lyrion is unreachable: nothing listens on port 1.
pub async fn spawn_app() -> TestApp {
    spawn_app_with_lyrion("http://127.0.0.1:1").await
}

/// An app using the (fake) Lyrion at `lyrion_url`. Never pass a real one.
pub async fn spawn_app_with_lyrion(lyrion_url: &str) -> TestApp {
    let mut settings = Settings::defaults().expect("default settings");
    settings.server.host = "127.0.0.1".into();
    settings.server.port = 0;
    // max_connections = 1: each in-memory SQLite connection is its own database.
    settings.database.url = "sqlite::memory:".into();
    settings.database.max_connections = 1;
    settings.lyrion.url = lyrion_url.into();

    let app = Application::build(settings).await.expect("build app");
    let base_url = format!("http://127.0.0.1:{}", app.port());
    tokio::spawn(app.run());
    TestApp { base_url }
}
