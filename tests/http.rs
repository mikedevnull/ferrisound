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
    assert!(body.contains("/static/htmx.min.js"));
    assert!(body.contains(r#"id="reader-7F3A""#));
}

#[tokio::test]
async fn reader_and_tags_pages_render() {
    let app = common::spawn_app().await;
    let body = reqwest::get(format!("{}/readers/", app.base_url))
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(body.contains(r#"id="reader-7F3A""#));

    let res = reqwest::get(format!("{}/tags/", app.base_url))
        .await
        .unwrap();
    assert!(res.status().is_success());
    assert!(res.text().await.unwrap().contains("Tags"));
}

#[tokio::test]
async fn reader_partial_renders() {
    let app = common::spawn_app().await;
    let res = reqwest::get(format!("{}/readers/5A6B", app.base_url))
        .await
        .unwrap();
    assert!(res.status().is_success());
    let body = res.text().await.unwrap();
    assert!(body.contains("New card detected"));
    assert!(!body.contains("<html"));

    let res = reqwest::get(format!("{}/readers/nope", app.base_url))
        .await
        .unwrap();
    assert_eq!(res.status(), reqwest::StatusCode::NOT_FOUND);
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
async fn new_reader_form_renders() {
    // Checks routing and app data; the content is covered by the unit tests.
    // Lyrion is unreachable here, so the form comes with a notice.
    let app = common::spawn_app().await;
    let res = reqwest::get(format!("{}/readers/new", app.base_url))
        .await
        .unwrap();
    assert!(res.status().is_success());
    let body = res.text().await.unwrap();
    assert!(body.contains(r#"name="label""#));
    assert!(body.contains(r#"name="player_id""#));
    assert!(body.contains("alert-warning"));
}
