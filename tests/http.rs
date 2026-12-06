//! Integration tests over real HTTP (no browser).

mod common;

#[tokio::test]
async fn healthz_returns_ok() {
    let app = common::spawn_app().await;
    let res = reqwest::get(format!("{}/healthz", app.base_url))
        .await
        .unwrap();
    assert!(res.status().is_success());
    assert_eq!(res.text().await.unwrap(), "ok");
}

#[tokio::test]
async fn index_renders() {
    let app = common::spawn_app().await;
    let body = reqwest::get(&app.base_url)
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(body.contains("RFID jukebox"));
    assert!(body.contains("/static/htmx.min.js"));
}

#[tokio::test]
async fn brand_assets_are_served() {
    let app = common::spawn_app().await;
    for (path, content_type) in [
        ("/favicon.ico", "image/x-icon"),
        ("/ferrisound-icon.svg", "image/svg+xml"),
        ("/site.webmanifest", "application/manifest+json"),
        ("/og-image-1200x630.png", "image/png"),
    ] {
        let res = reqwest::get(format!("{}{path}", app.base_url))
            .await
            .unwrap();
        assert!(res.status().is_success(), "{path}: {}", res.status());
        assert_eq!(res.headers()["content-type"], content_type, "{path}");
    }
}

#[tokio::test]
async fn static_assets_revalidate_via_etag() {
    let app = common::spawn_app().await;
    let client = reqwest::Client::new();
    let url = format!("{}/static/app.css", app.base_url);

    let res = client.get(&url).send().await.unwrap();
    assert_eq!(res.headers()["cache-control"], "no-cache");
    let etag = res.headers()["etag"].clone();

    let res = client
        .get(&url)
        .header("if-none-match", etag)
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), reqwest::StatusCode::NOT_MODIFIED);
}

#[tokio::test]
async fn hello_partial_greets() {
    let app = common::spawn_app().await;
    let body = reqwest::get(format!("{}/hello?name=Ferris", app.base_url))
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(body.contains("Hello, Ferris!"));
}
