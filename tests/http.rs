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
    assert!(body.contains("No readers registered yet."));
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
    assert!(body.contains("No readers registered yet."));

    let res = reqwest::get(format!("{}/tags/", app.base_url))
        .await
        .unwrap();
    assert!(res.status().is_success());
    assert!(res.text().await.unwrap().contains("Tags"));
}

#[tokio::test]
async fn reader_partial_renders() {
    let app = common::spawn_app().await;
    post_reader(&app, "label=Kitchen&player_id=aa%3Abb").await;

    // The list is the only place that shows the generated id.
    let list = reqwest::get(format!("{}/readers/", app.base_url))
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    let (_, rest) = list.split_once(r#"id="reader-"#).expect("reader is listed");
    let (id, _) = rest.split_once('"').unwrap();

    let res = reqwest::get(format!("{}/readers/{id}", app.base_url))
        .await
        .unwrap();
    assert!(res.status().is_success());
    let body = res.text().await.unwrap();
    assert!(body.contains("Kitchen"));
    assert!(body.contains("Offline"));
    assert!(!body.contains("<html"));
}

#[tokio::test]
async fn unknown_reader_is_not_found() {
    let app = common::spawn_app().await;
    for id in ["nope", "00000000-0000-4000-8000-000000000000"] {
        let res = reqwest::get(format!("{}/readers/{id}", app.base_url))
            .await
            .unwrap();
        assert_eq!(res.status(), reqwest::StatusCode::NOT_FOUND, "{id}");
    }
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

async fn post_reader(app: &common::TestApp, body: &'static str) -> reqwest::Response {
    reqwest::Client::new()
        .post(format!("{}/readers/", app.base_url))
        .header("content-type", "application/x-www-form-urlencoded")
        .body(body)
        .send()
        .await
        .unwrap()
}

#[tokio::test]
async fn creating_a_reader_shows_its_token() {
    let app = common::spawn_app().await;
    let res = post_reader(&app, "label=+Kids+%26+co+&player_id=aa%3Abb").await;

    assert_eq!(res.status(), reqwest::StatusCode::CREATED);
    assert_eq!(res.headers()["cache-control"], "no-store");
    let body = res.text().await.unwrap();
    assert!(body.contains(">Kids &#38; co</strong>"), "{body}");
    assert!(body.contains(r#"value="fs_"#));
    assert!(body.contains("only time"));
}

#[tokio::test]
async fn creating_a_reader_with_invalid_input_returns_the_form() {
    let app = common::spawn_app().await;
    for input in ["label=++&player_id=aa%3Abb", "label=Kitchen"] {
        let res = post_reader(&app, input).await;
        assert_eq!(res.status(), reqwest::StatusCode::UNPROCESSABLE_ENTITY);
        let body = res.text().await.unwrap();
        assert!(body.contains("alert-error"), "{input}");
        assert!(body.contains(r#"name="label""#), "{input}");
        assert!(!body.contains("fs_"), "{input}");
    }
}
