//! Integration tests over real HTTP (no browser).

mod common;

use ferrisound::{
    cards::{Cards, NewCard},
    lyrion::PlaybackRef,
};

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
async fn api_info_identifies_the_server() {
    let app = common::spawn_app().await;
    // No Authorization header: the endpoint is public.
    let res = reqwest::get(format!("{}/api/info", app.base_url))
        .await
        .unwrap();
    assert_eq!(res.status(), reqwest::StatusCode::OK);
    assert_eq!(res.headers()["content-type"], "application/json");
    assert_eq!(res.headers()["cache-control"], "no-cache");

    let info: serde_json::Value = res.json().await.unwrap();
    assert_eq!(info["service"], "ferrisound");
    assert_eq!(info["version"], env!("CARGO_PKG_VERSION"));
    let api = info["api"].as_array().expect("api is a list");
    assert!(api.contains(&serde_json::json!(1)), "{info}");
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
async fn readers_page_renders() {
    let app = common::spawn_app().await;
    let body = reqwest::get(format!("{}/readers/", app.base_url))
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(body.contains("No readers registered yet."));
}

#[tokio::test]
async fn reader_partial_renders() {
    let app = common::spawn_app().await;
    let id = create_reader(&app).await;

    let res = reqwest::get(format!("{}/readers/{id}/status", app.base_url))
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
        for path in ["", "/status"] {
            let res = get(&app, &format!("/readers/{id}{path}")).await;
            assert_eq!(res.status(), reqwest::StatusCode::NOT_FOUND, "{id}{path}");
        }
        let res = post_form(&app, &format!("/readers/{id}"), "label=Den").await;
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
        ("/card-placeholder-1.webp", "image/webp"),
        ("/card-placeholder-2.webp", "image/webp"),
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

async fn get(app: &common::TestApp, path: &str) -> reqwest::Response {
    reqwest::get(format!("{}{path}", app.base_url))
        .await
        .unwrap()
}

async fn post_reader(app: &common::TestApp, body: &'static str) -> reqwest::Response {
    post_form(app, "/readers/", body).await
}

/// Create a reader called "Kitchen" playing on `aa:bb` and return its id.
async fn create_reader(app: &common::TestApp) -> String {
    post_reader(app, "label=Kitchen&player_id=aa%3Abb").await;
    // The list is the only place that shows the generated id.
    let list = get(app, "/readers/").await.text().await.unwrap();
    let (_, rest) = list.split_once(r#"id="reader-"#).expect("reader is listed");
    let (id, _) = rest.split_once('"').unwrap();
    id.to_owned()
}

/// Follows redirects, like a browser.
async fn post_form(app: &common::TestApp, path: &str, body: &'static str) -> reqwest::Response {
    reqwest::Client::new()
        .post(format!("{}{path}", app.base_url))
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

#[tokio::test]
async fn configuring_a_reader() {
    let app = common::spawn_app().await;
    let path = format!("/readers/{}", create_reader(&app).await);
    let selected = |id: &str| format!(r#"<option value="{id}" selected>"#);

    let body = get(&app, &path).await.text().await.unwrap();
    assert!(body.contains(r#"value="Kitchen""#), "{body}");
    assert!(body.contains(&selected("aa:bb")), "{body}");

    // Without a player, as submitted while Lyrion is unreachable: it is kept.
    let res = post_form(&app, &path, "label=+Den+").await;
    assert!(res.status().is_success());
    assert_eq!(res.url().path(), "/readers/");
    let body = get(&app, &path).await.text().await.unwrap();
    assert!(body.contains(r#"value="Den""#), "{body}");
    assert!(body.contains(&selected("aa:bb")), "{body}");

    post_form(&app, &path, "label=Den&player_id=cc%3Add").await;
    let body = get(&app, &path).await.text().await.unwrap();
    assert!(body.contains(&selected("cc:dd")), "{body}");
}

#[tokio::test]
async fn configuring_a_reader_with_invalid_name_changes_nothing() {
    let app = common::spawn_app().await;
    let path = format!("/readers/{}", create_reader(&app).await);

    let res = post_form(&app, &path, "label=++&player_id=cc%3Add").await;
    assert_eq!(res.status(), reqwest::StatusCode::UNPROCESSABLE_ENTITY);
    assert!(res.text().await.unwrap().contains("alert-error"));

    let body = get(&app, &path).await.text().await.unwrap();
    assert!(body.contains(r#"value="Kitchen""#), "{body}");
    assert!(body.contains(r#"value="aa:bb""#), "{body}");
}

#[tokio::test]
async fn deleting_a_reader() {
    let app = common::spawn_app().await;
    let id = create_reader(&app).await;

    // The second time, it is already gone, which is just as good.
    for _ in 0..2 {
        let res = reqwest::Client::new()
            .delete(format!("{}/readers/{id}", app.base_url))
            .send()
            .await
            .unwrap();
        assert!(res.status().is_success());
        assert_eq!(res.headers()["hx-redirect"], "/readers/");
    }

    let body = get(&app, "/readers/").await.text().await.unwrap();
    assert!(body.contains("No readers registered yet."));
}

// ---- reader API ----------------------------------------------------------------

/// Create a reader called "Kitchen" and return its id and token.
async fn create_reader_with_token(app: &common::TestApp) -> (String, String) {
    let page = post_reader(app, "label=Kitchen&player_id=aa%3Abb")
        .await
        .text()
        .await
        .unwrap();
    let (_, rest) = page.split_once(r#"value="fs_"#).expect("token is shown");
    let (token, _) = rest.split_once('"').unwrap();
    let list = get(app, "/readers/").await.text().await.unwrap();
    let (_, rest) = list.split_once(r#"id="reader-"#).expect("reader is listed");
    let (id, _) = rest.split_once('"').unwrap();
    (id.to_owned(), format!("fs_{token}"))
}

async fn report(app: &common::TestApp, auth: Option<&str>, body: &str) -> reqwest::Response {
    let mut request = reqwest::Client::new()
        .put(format!("{}/api/v1/reader/state", app.base_url))
        .body(body.to_owned());
    if let Some(auth) = auth {
        request = request.header("authorization", auth);
    }
    request.send().await.unwrap()
}

async fn status(app: &common::TestApp, id: &str) -> String {
    get(app, &format!("/readers/{id}/status"))
        .await
        .text()
        .await
        .unwrap()
}

#[tokio::test]
async fn reports_show_on_the_reader_status() {
    let app = common::spawn_app().await;
    let (id, token) = create_reader_with_token(&app).await;
    let auth = format!("Bearer {token}");
    assert!(status(&app, &id).await.contains("Not connected"));

    // Without Content-Type, as some small HTTP clients send it.
    let res = report(&app, Some(&auth), r#"{"tag": null}"#).await;
    assert_eq!(res.status(), reqwest::StatusCode::NO_CONTENT);
    assert!(status(&app, &id).await.contains("Waiting for a tag"));

    let res = report(&app, Some(&auth), r#"{"tag": "04:e1:9c:77", "extra": 1}"#).await;
    assert_eq!(res.status(), reqwest::StatusCode::NO_CONTENT);
    let body = status(&app, &id).await;
    assert!(body.contains("Unknown tag"), "{body}");
    assert!(body.contains("UID 04E19C77"), "{body}");

    // The scheme is case-insensitive.
    report(&app, Some(&format!("bearer {token}")), r#"{"tag": null}"#).await;
    assert!(status(&app, &id).await.contains("Waiting for a tag"));
}

#[tokio::test]
async fn reports_need_a_valid_token() {
    let app = common::spawn_app().await;
    let (id, token) = create_reader_with_token(&app).await;
    let body = r#"{"tag": null}"#;

    for auth in [
        None,
        Some("Bearer fs_wrong".to_owned()),
        Some(format!("Basic {token}")),
        Some(token.clone()),
    ] {
        let res = report(&app, auth.as_deref(), body).await;
        assert_eq!(res.status(), reqwest::StatusCode::UNAUTHORIZED, "{auth:?}");
        assert_eq!(res.headers()["www-authenticate"], "Bearer");
    }
    assert!(status(&app, &id).await.contains("Not connected"));

    // A deleted reader's token stops working.
    reqwest::Client::new()
        .delete(format!("{}/readers/{id}", app.base_url))
        .send()
        .await
        .unwrap();
    let res = report(&app, Some(&format!("Bearer {token}")), body).await;
    assert_eq!(res.status(), reqwest::StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn invalid_reports_are_rejected() {
    let app = common::spawn_app().await;
    let (id, token) = create_reader_with_token(&app).await;
    let auth = format!("Bearer {token}");

    for body in ["{}", r#"{"tag": "xyz"}"#, r#"{"tag": ""}"#, "not json", ""] {
        let res = report(&app, Some(&auth), body).await;
        assert_eq!(res.status(), reqwest::StatusCode::BAD_REQUEST, "{body:?}");
    }
    let huge = format!(r#"{{"tag": null, "x": "{}"}}"#, "a".repeat(2000));
    let res = report(&app, Some(&auth), &huge).await;
    assert!(res.status().is_client_error(), "{}", res.status());

    assert!(status(&app, &id).await.contains("Not connected"));
}

async fn me(app: &common::TestApp, auth: Option<&str>) -> reqwest::Response {
    let mut request = reqwest::Client::new().get(format!("{}/api/v1/reader/me", app.base_url));
    if let Some(auth) = auth {
        request = request.header("authorization", auth);
    }
    request.send().await.unwrap()
}

#[tokio::test]
async fn readers_can_check_their_token() {
    let app = common::spawn_app().await;
    let (id, token) = create_reader_with_token(&app).await;

    let res = me(&app, Some(&format!("Bearer {token}"))).await;
    assert_eq!(res.status(), reqwest::StatusCode::OK);
    assert_eq!(res.headers()["content-type"], "application/json");
    let body: serde_json::Value = res.json().await.unwrap();
    assert_eq!(body, serde_json::json!({ "id": id, "label": "Kitchen" }));

    // Checking isn't reporting: the reader doesn't show as online.
    assert!(status(&app, &id).await.contains("Not connected"));
}

#[tokio::test]
async fn token_check_rejects_bad_tokens() {
    let app = common::spawn_app().await;
    let (_, token) = create_reader_with_token(&app).await;

    for auth in [
        None,
        Some("Bearer fs_wrong".to_owned()),
        Some(format!("Basic {token}")),
        Some(token.clone()),
    ] {
        let res = me(&app, auth.as_deref()).await;
        assert_eq!(res.status(), reqwest::StatusCode::UNAUTHORIZED, "{auth:?}");
        assert_eq!(res.headers()["www-authenticate"], "Bearer");
    }

    // A token from before a regenerate stops working; the new one works.
    let reader = app.readers.list().await.unwrap().remove(0);
    let new = app
        .readers
        .regenerate_token(reader.id)
        .await
        .unwrap()
        .unwrap();
    let res = me(&app, Some(&format!("Bearer {token}"))).await;
    assert_eq!(res.status(), reqwest::StatusCode::UNAUTHORIZED);
    assert_eq!(res.headers()["www-authenticate"], "Bearer");
    let res = me(&app, Some(&format!("Bearer {}", new.as_str()))).await;
    assert_eq!(res.status(), reqwest::StatusCode::OK);
}

// ---- cards -----------------------------------------------------------------------

#[tokio::test]
async fn cards_page_without_cards_invites_to_create_one() {
    let app = common::spawn_app().await;
    let res = get(&app, "/cards/").await;
    assert!(res.status().is_success());
    let body = res.text().await.unwrap();
    assert!(body.contains("No cards yet."), "{body}");
    assert!(body.contains(r#"href="/cards/new""#));
}

#[tokio::test]
async fn cards_page_lists_cards_sorted_by_title() {
    let app = common::spawn_app().await;
    let bedtime = app.create_card("bedtime Story 3", Some("Side B")).await;
    let morning = app.create_card("Morning Mix", None).await;
    app.create_card("Animal Songs", None).await;
    app.cards
        .link(bedtime, &"04E1".parse().unwrap())
        .await
        .unwrap();

    let body = get(&app, "/cards/").await.text().await.unwrap();

    assert!(!body.contains("No cards yet."));
    let pos = |s: &str| {
        body.find(s)
            .unwrap_or_else(|| panic!("{s} missing: {body}"))
    };
    assert!(pos("Animal Songs") < pos("bedtime Story 3"));
    assert!(pos("bedtime Story 3") < pos("Morning Mix"));
    assert!(body.contains("Side B"));
    assert!(body.contains(">1 tag<"), "{body}");
    assert!(body.contains(">0 tags<"), "{body}");
    assert!(body.contains(&format!(r#"href="/cards/{morning}""#)));
    assert!(body.contains(r#"src="/card-placeholder-"#));
}

/// A POST with a form body that doesn't follow redirects, to check where they lead.
async fn post_form_no_redirect(app: &common::TestApp, path: &str, body: &str) -> reqwest::Response {
    reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .unwrap()
        .post(format!("{}{path}", app.base_url))
        .header("content-type", "application/x-www-form-urlencoded")
        .body(body.to_owned())
        .send()
        .await
        .unwrap()
}

/// The id of the card a `303` leads to.
fn created_card_id(res: &reqwest::Response) -> ferrisound::cards::CardId {
    assert_eq!(res.status(), reqwest::StatusCode::SEE_OTHER);
    let location = res.headers()["location"].to_str().unwrap();
    let (path, query) = location.split_once('?').expect("says what happened");
    assert_eq!(query, "done=created");
    path.strip_prefix("/cards/")
        .expect("redirects to the card")
        .parse()
        .unwrap()
}

#[tokio::test]
async fn creating_a_card_without_a_tag() {
    let app = common::spawn_app().await;
    let res = post_form_no_redirect(
        &app,
        "/cards",
        "title=+Morning+Mix+&subtitle=&image_url=&playback_ref=playlist_id%3A7&uid=",
    )
    .await;
    let id = created_card_id(&res);

    let card = app.cards.get(id).await.unwrap().unwrap();
    assert_eq!(card.title, "Morning Mix");
    assert_eq!(card.subtitle, None);
    assert_eq!(card.playback_ref.as_str(), "playlist_id:7");
    assert!(app.cards.tags(id).await.unwrap().is_empty());

    let body = get(&app, &format!("/cards/{id}?done=created"))
        .await
        .text()
        .await
        .unwrap();
    assert!(body.contains("Morning Mix"), "{body}");
    assert!(body.contains(">Card created.<"), "{body}");
}

#[tokio::test]
async fn creating_a_card_links_the_tag() {
    let app = common::spawn_app().await;
    let res = post_form_no_redirect(
        &app,
        "/cards",
        "title=Morning+Mix&playback_ref=playlist_id%3A7&uid=04%3Ae1",
    )
    .await;
    let id = created_card_id(&res);

    assert_eq!(app.cards.tags(id).await.unwrap(), ["04E1".parse().unwrap()]);
    let body = get(&app, &format!("/cards/{id}?done=created"))
        .await
        .text()
        .await
        .unwrap();
    assert!(
        body.contains("Card created. Tag 04E1 is linked to it."),
        "{body}"
    );
}

#[tokio::test]
async fn creating_a_card_with_invalid_input_keeps_the_values() {
    let app = common::spawn_app().await;
    for (input, kept) in [
        (
            "title=++&subtitle=Side+A&playback_ref=playlist_id%3A7",
            r#"value="Side A""#,
        ),
        (
            "title=Mix&image_url=javascript%3Ax&playback_ref=playlist_id%3A7",
            r#"value="javascript:x""#,
        ),
        (
            "title=Mix&playback_ref=playlist_id%3A7&uid=nope",
            r#"value="nope""#,
        ),
        ("title=Mix&playback_ref=", r#"value="Mix""#),
    ] {
        let res = post_form_no_redirect(&app, "/cards", input).await;
        assert_eq!(
            res.status(),
            reqwest::StatusCode::UNPROCESSABLE_ENTITY,
            "{input}"
        );
        let body = res.text().await.unwrap();
        assert!(body.contains("alert-error"), "{input}");
        assert!(body.contains(kept), "{input}: {body}");
    }
    assert!(app.cards.list().await.unwrap().is_empty());
}

#[tokio::test]
async fn create_flow_pages_render() {
    // Lyrion is unreachable here; the picker's content is covered by unit tests.
    let app = common::spawn_app().await;
    let body = get(&app, "/cards/new?uid=04E1").await.text().await.unwrap();
    assert!(body.contains("alert-warning"), "{body}");

    let res = get(&app, "/cards/new?uid=nope").await;
    assert_eq!(res.status(), reqwest::StatusCode::BAD_REQUEST);

    let res = get(
        &app,
        "/cards/new/form?playback_ref=playlist_id%3A7&title=Morning+Mix&uid=04E1",
    )
    .await;
    assert!(res.status().is_success());
    let body = res.text().await.unwrap();
    assert!(body.contains(r#"value="Morning Mix""#), "{body}");
    assert!(body.contains("will be linked"), "{body}");

    // Without a pick, back to the picker.
    let res = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .unwrap()
        .get(format!("{}/cards/new/form?uid=04E1", app.base_url))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), reqwest::StatusCode::SEE_OTHER);
    assert_eq!(res.headers()["location"], "/cards/new?uid=04E1");
}

#[tokio::test]
async fn unknown_card_is_not_found() {
    let app = common::spawn_app().await;
    for id in ["nope", "00000000-0000-4000-8000-000000000000"] {
        for path in ["", "/playlist"] {
            let res = get(&app, &format!("/cards/{id}{path}")).await;
            assert_eq!(res.status(), reqwest::StatusCode::NOT_FOUND, "{id}{path}");
        }
        for (path, body) in [
            ("", "title=Mix"),
            ("/playback", "title=Mix&playback_ref=playlist_id%3A3"),
        ] {
            let res = post_form_no_redirect(&app, &format!("/cards/{id}{path}"), body).await;
            assert_eq!(res.status(), reqwest::StatusCode::NOT_FOUND, "{id}{path}");
        }
    }
}

#[tokio::test]
async fn card_page_shows_the_form_and_tags() {
    let app = common::spawn_app().await;
    let id = app.create_card("Morning Mix", Some("Side A")).await;
    for uid in ["04E1", "04E2"] {
        app.cards.link(id, &uid.parse().unwrap()).await.unwrap();
    }

    let body = get(&app, &format!("/cards/{id}"))
        .await
        .text()
        .await
        .unwrap();

    assert!(body.contains(r#"value="Morning Mix""#), "{body}");
    assert!(body.contains(r#"value="Side A""#), "{body}");
    assert!(body.contains(&format!(r#"href="/cards/{id}/playlist""#)));
    assert!(body.contains(&format!(r#"hx-delete="/cards/{id}""#)));
    assert!(body.contains("2 linked tags will be unlinked."), "{body}");
    assert!(body.contains("04E2"));
}

#[tokio::test]
async fn editing_a_card() {
    let app = common::spawn_app().await;
    let id = app.create_card("Morning Mix", Some("Side A")).await;
    let path = format!("/cards/{id}");

    let res = post_form_no_redirect(
        &app,
        &path,
        "title=+Evening+Mix+&subtitle=&image_url=http%3A%2F%2F127.0.0.1%3A1%2Fmix.jpg",
    )
    .await;
    assert_eq!(res.status(), reqwest::StatusCode::SEE_OTHER);
    let location = res.headers()["location"].to_str().unwrap().to_owned();
    assert_eq!(location, format!("{path}?done=saved"));
    let body = get(&app, &location).await.text().await.unwrap();
    assert!(body.contains("Changes saved."), "{body}");

    let card = app.cards.get(id).await.unwrap().unwrap();
    assert_eq!(card.title, "Evening Mix");
    assert_eq!(card.subtitle, None);
    assert_eq!(
        card.image_url.as_deref(),
        Some("http://127.0.0.1:1/mix.jpg")
    );
    assert_eq!(card.playback_ref.as_str(), "playlist_id:7");
}

#[tokio::test]
async fn editing_a_card_with_invalid_input_changes_nothing() {
    let app = common::spawn_app().await;
    let id = app.create_card("Morning Mix", None).await;
    let path = format!("/cards/{id}");

    for (input, kept) in [
        ("title=++&subtitle=Side+B", r#"value="Side B""#),
        ("title=Mix&image_url=nope", r#"value="nope""#),
    ] {
        let res = post_form_no_redirect(&app, &path, input).await;
        assert_eq!(
            res.status(),
            reqwest::StatusCode::UNPROCESSABLE_ENTITY,
            "{input}"
        );
        let body = res.text().await.unwrap();
        assert!(body.contains("alert-error"), "{input}");
        assert!(body.contains(kept), "{input}: {body}");
    }
    let card = app.cards.get(id).await.unwrap().unwrap();
    assert_eq!(card.title, "Morning Mix");
    assert_eq!(card.image_url, None);
}

#[tokio::test]
async fn changing_the_playlist_overwrites_the_details() {
    let app = common::spawn_app().await;
    let id = app.create_card("Morning Mix", Some("Side A")).await;

    // Lyrion is unreachable here; the picker's content is covered by unit tests.
    let body = get(&app, &format!("/cards/{id}/playlist"))
        .await
        .text()
        .await
        .unwrap();
    assert!(body.contains("alert-warning"), "{body}");

    let res = post_form_no_redirect(
        &app,
        &format!("/cards/{id}/playback"),
        "playback_ref=playlist_id%3A3&title=Bedtime+Story+3",
    )
    .await;
    assert_eq!(res.status(), reqwest::StatusCode::SEE_OTHER);
    let location = res.headers()["location"].to_str().unwrap().to_owned();
    assert_eq!(location, format!("/cards/{id}?done=playlist"));
    let body = get(&app, &location).await.text().await.unwrap();
    assert!(
        body.contains("The card now plays Bedtime Story 3"),
        "{body}"
    );

    let card = app.cards.get(id).await.unwrap().unwrap();
    assert_eq!(card.title, "Bedtime Story 3");
    assert_eq!(card.subtitle, None);
    assert_eq!(card.playback_ref.as_str(), "playlist_id:3");

    for invalid in [
        "playback_ref=&title=X",
        "playback_ref=playlist_id%3A3&title=",
    ] {
        let res = post_form_no_redirect(&app, &format!("/cards/{id}/playback"), invalid).await;
        assert_eq!(res.status(), reqwest::StatusCode::BAD_REQUEST, "{invalid}");
    }
}

#[tokio::test]
async fn deleting_a_card_unlinks_its_tags() {
    let app = common::spawn_app().await;
    let id = app.create_card("Morning Mix", None).await;
    app.cards.link(id, &"04E1".parse().unwrap()).await.unwrap();

    // The second time, it is already gone, which is just as good.
    for _ in 0..2 {
        let res = reqwest::Client::new()
            .delete(format!("{}/cards/{id}", app.base_url))
            .send()
            .await
            .unwrap();
        assert!(res.status().is_success());
        assert_eq!(res.headers()["hx-redirect"], "/cards/?done=deleted");
    }
    let body = get(&app, "/cards/?done=deleted")
        .await
        .text()
        .await
        .unwrap();
    assert!(body.contains("Card deleted."), "{body}");

    assert_eq!(app.cards.get(id).await.unwrap(), None);
    let owner = app.cards.find_by_uid(&"04E1".parse().unwrap()).await;
    assert_eq!(owner.unwrap(), None);
}

/// Create a reader with this label, put `tag` on it, and return its token.
async fn reader_with_tag(app: &common::TestApp, label: &str, tag: &str) -> String {
    let body = format!("label={label}&player_id=aa%3Abb");
    let page = reqwest::Client::new()
        .post(format!("{}/readers/", app.base_url))
        .header("content-type", "application/x-www-form-urlencoded")
        .body(body)
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    let (_, rest) = page.split_once(r#"value="fs_"#).expect("token is shown");
    let token = format!("fs_{}", rest.split_once('"').unwrap().0);
    let res = report(
        app,
        Some(&format!("Bearer {token}")),
        &format!(r#"{{"tag": "{tag}"}}"#),
    )
    .await;
    assert_eq!(res.status(), reqwest::StatusCode::NO_CONTENT);
    token
}

async fn card_tags(app: &common::TestApp, id: ferrisound::cards::CardId) -> String {
    let res = get(app, &format!("/cards/{id}/tags")).await;
    assert!(res.status().is_success());
    res.text().await.unwrap()
}

async fn link(
    app: &common::TestApp,
    id: ferrisound::cards::CardId,
    uid: &str,
) -> reqwest::Response {
    post_form_no_redirect(app, &format!("/cards/{id}/tags"), &format!("uid={uid}")).await
}

#[tokio::test]
async fn linking_a_tag_on_a_reader() {
    let app = common::spawn_app().await;
    let id = app.create_card("Morning Mix", None).await;
    assert!(
        card_tags(&app, id)
            .await
            .contains("Put a tag on a reader to link it.")
    );

    reader_with_tag(&app, "Kitchen", "04:e1").await;
    let body = card_tags(&app, id).await;
    assert!(body.contains("Unknown tag"), "{body}");
    assert!(body.contains("on Kitchen"), "{body}");
    assert!(body.contains(">Link<"), "{body}");
    assert!(body.contains(r#"hx-trigger="every 3s""#));

    let res = link(&app, id, "04E1").await;
    assert!(res.status().is_success());
    let body = res.text().await.unwrap();
    assert!(
        body.contains(&format!(r#"hx-delete="/cards/{id}/tags/04E1""#)),
        "{body}"
    );
    assert!(body.contains("Put a tag on a reader to link it."), "{body}");
    assert!(
        body.contains(r#"hx-swap-oob="innerHTML:#card-notice""#),
        "{body}"
    );
    assert!(body.contains("Tag 04E1 linked."), "{body}");
    // Polling leaves the notice alone.
    assert!(!card_tags(&app, id).await.contains("hx-swap-oob"));
    assert_eq!(app.cards.tags(id).await.unwrap(), ["04E1".parse().unwrap()]);

    // The reader now shows the card.
    let list = get(&app, "/readers/").await.text().await.unwrap();
    assert!(list.contains("Morning Mix"), "{list}");
}

#[tokio::test]
async fn moving_a_tag_from_another_card() {
    let app = common::spawn_app().await;
    let old = app.create_card("Bedtime Story 3", None).await;
    let new = app.create_card("Morning Mix", None).await;
    app.cards.link(old, &"04E1".parse().unwrap()).await.unwrap();
    reader_with_tag(&app, "Kitchen", "04E1").await;

    let body = card_tags(&app, new).await;
    assert!(body.contains("belongs to"), "{body}");
    assert!(body.contains("Bedtime Story 3"), "{body}");
    assert!(body.contains(">Move here<"), "{body}");
    assert!(body.contains("hx-confirm="), "{body}");
    // On its own card, the tag is linked and on the reader.
    let body = card_tags(&app, old).await;
    assert!(body.contains("on Kitchen"), "{body}");
    assert!(!body.contains("Move here"), "{body}");

    let body = link(&app, new, "04E1").await.text().await.unwrap();
    assert!(
        body.contains("Tag 04E1 moved here from Bedtime Story 3."),
        "{body}"
    );

    assert!(app.cards.tags(old).await.unwrap().is_empty());
    assert_eq!(
        app.cards.tags(new).await.unwrap(),
        ["04E1".parse().unwrap()]
    );
}

#[tokio::test]
async fn unlinking_a_tag() {
    let app = common::spawn_app().await;
    let id = app.create_card("Morning Mix", None).await;
    app.cards.link(id, &"04E1".parse().unwrap()).await.unwrap();

    // Twice: the second time, it is already unlinked, which is just as good,
    // but there's nothing to report.
    for unlinked in [true, false] {
        let res = reqwest::Client::new()
            .delete(format!("{}/cards/{id}/tags/04E1", app.base_url))
            .send()
            .await
            .unwrap();
        assert!(res.status().is_success());
        let body = res.text().await.unwrap();
        assert!(body.contains("No tags linked yet."));
        assert_eq!(body.contains("Tag 04E1 unlinked."), unlinked, "{body}");
    }
    assert!(app.cards.tags(id).await.unwrap().is_empty());
}

#[tokio::test]
async fn linking_needs_a_card_and_a_valid_uid() {
    let app = common::spawn_app().await;
    let id = app.create_card("Morning Mix", None).await;
    let client = reqwest::Client::new();

    assert_eq!(
        link(&app, id, "nope").await.status(),
        reqwest::StatusCode::BAD_REQUEST
    );
    let res = client
        .delete(format!("{}/cards/{id}/tags/nope", app.base_url))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), reqwest::StatusCode::BAD_REQUEST);

    for unknown in ["nope", "00000000-0000-4000-8000-000000000000"] {
        let res = get(&app, &format!("/cards/{unknown}/tags")).await;
        assert_eq!(res.status(), reqwest::StatusCode::NOT_FOUND, "{unknown}");
        let res = post_form_no_redirect(&app, &format!("/cards/{unknown}/tags"), "uid=04E1").await;
        assert_eq!(res.status(), reqwest::StatusCode::NOT_FOUND, "{unknown}");
        let res = client
            .delete(format!("{}/cards/{unknown}/tags/04E1", app.base_url))
            .send()
            .await
            .unwrap();
        assert_eq!(res.status(), reqwest::StatusCode::NOT_FOUND, "{unknown}");
    }
    assert!(
        app.cards
            .find_by_uid(&"04E1".parse().unwrap())
            .await
            .unwrap()
            .is_none()
    );
}

#[tokio::test]
async fn unknown_tags_on_readers_are_offered_on_the_cards_page() {
    let app = common::spawn_app().await;
    let unknown = async || get(&app, "/cards/unknown-tags").await.text().await.unwrap();
    let partial = unknown().await;
    assert!(!partial.contains("Unknown tag"), "{partial}");
    assert!(
        partial.contains(r#"hx-trigger="every 3s""#),
        "keeps polling"
    );

    reader_with_tag(&app, "Kitchen", "04E1").await;
    // A linked tag on another reader isn't offered.
    let id = app.create_card("Morning Mix", None).await;
    app.cards.link(id, &"04E2".parse().unwrap()).await.unwrap();
    reader_with_tag(&app, "Attic", "04E2").await;

    for body in [
        unknown().await,
        get(&app, "/cards/").await.text().await.unwrap(),
    ] {
        assert!(body.contains("Unknown tag"), "{body}");
        assert!(body.contains("04E1") && body.contains("Kitchen"), "{body}");
        assert!(body.contains(r#"href="/cards/new?uid=04E1""#), "{body}");
        assert!(body.contains(r#"href="/cards/link/04E1""#), "{body}");
        assert!(!body.contains("04E2"), "{body}");
    }
}

#[tokio::test]
async fn linking_an_unknown_tag_to_an_existing_card() {
    let app = common::spawn_app().await;
    let mix = app.create_card("Morning Mix", Some("Side A")).await;
    app.create_card("Bedtime Story 3", None).await;

    let body = get(&app, "/cards/link/04:e1").await.text().await.unwrap();
    assert!(
        body.contains("Morning Mix") && body.contains("Bedtime Story 3"),
        "{body}"
    );
    assert!(body.contains(r#"action="/cards/link/04E1""#), "{body}");
    assert!(
        body.contains(&format!(r#"name="card_id" value="{mix}""#)),
        "{body}"
    );

    let res = post_form_no_redirect(&app, "/cards/link/04E1", &format!("card_id={mix}")).await;
    assert_eq!(res.status(), reqwest::StatusCode::SEE_OTHER);
    let location = res.headers()["location"].to_str().unwrap().to_owned();
    assert_eq!(location, format!("/cards/{mix}?done=linked"));
    let body = get(&app, &location).await.text().await.unwrap();
    assert!(body.contains("Tag linked to this card."), "{body}");
    assert_eq!(
        app.cards.tags(mix).await.unwrap(),
        ["04E1".parse().unwrap()]
    );

    let res = get(&app, "/cards/link/nope").await;
    assert_eq!(res.status(), reqwest::StatusCode::BAD_REQUEST);
    let res = post_form_no_redirect(&app, "/cards/link/nope", &format!("card_id={mix}")).await;
    assert_eq!(res.status(), reqwest::StatusCode::BAD_REQUEST);
    for card_id in ["nope", "00000000-0000-4000-8000-000000000000"] {
        let body = format!("card_id={card_id}");
        let res = post_form_no_redirect(&app, "/cards/link/04E2", &body).await;
        assert_eq!(res.status(), reqwest::StatusCode::NOT_FOUND, "{card_id}");
    }
}

#[tokio::test]
async fn reader_with_an_unknown_tag_offers_to_create_a_card() {
    let app = common::spawn_app().await;
    reader_with_tag(&app, "Kitchen", "04:e1").await;

    let body = get(&app, "/readers/").await.text().await.unwrap();

    assert!(body.contains("Unknown tag"), "{body}");
    assert!(body.contains(r#"href="/cards/new?uid=04E1""#), "{body}");
}

#[tokio::test]
async fn unknown_done_values_show_no_notice() {
    let app = common::spawn_app().await;
    let id = app.create_card("Morning Mix", None).await;
    for path in [
        format!("/cards/{id}?done=nope"),
        "/cards/?done=saved".into(),
    ] {
        let res = get(&app, &path).await;
        assert!(res.status().is_success(), "{path}");
        let body = res.text().await.unwrap();
        assert!(
            !body.contains(r#"role="status" class="alert"#),
            "{path}: {body}"
        );
    }
}

// ---- playback ---------------------------------------------------------------

/// A card playing playlist 7 with tag `04E1` linked, and a reader on player
/// `aa:bb` with no tag on it yet. Returns the reader's `Authorization` header.
async fn card_and_reader(app: &common::TestApp) -> String {
    let card = app.create_card("Bedtime Story 7", None).await;
    let uid = "04E1".parse().unwrap();
    assert!(app.cards.link(card, &uid).await.unwrap());
    let (_, token) = create_reader_with_token(app).await;
    let auth = format!("Bearer {token}");
    // The first report after a server start is only remembered, see the protocol.
    report(app, Some(&auth), r#"{"tag": null}"#).await;
    auth
}

#[tokio::test]
async fn tags_play_pause_and_resume_their_card() {
    let lyrion = common::FakeLyrion::spawn().unwrap();
    let app = common::spawn_app_with_lyrion(&lyrion.url).await;
    let auth = card_and_reader(&app).await;

    // An unknown tag plays nothing: the first commands are for the linked one.
    report(&app, Some(&auth), r#"{"tag": "FF"}"#).await;
    let res = report(&app, Some(&auth), r#"{"tag": "04:e1"}"#).await;
    assert_eq!(res.status(), reqwest::StatusCode::NO_CONTENT);
    assert_eq!(
        lyrion.wait_for_commands("aa:bb", 2).await,
        ["power 1", "playlistcontrol cmd:load playlist_id:7"]
    );

    report(&app, Some(&auth), r#"{"tag": null}"#).await;
    assert_eq!(lyrion.wait_for_commands("aa:bb", 3).await[2], "pause 1");

    report(&app, Some(&auth), r#"{"tag": "04E1"}"#).await;
    assert_eq!(
        lyrion.wait_for_commands("aa:bb", 5).await[3..],
        ["status - 1", "pause 0"]
    );
}

#[tokio::test]
async fn reports_are_answered_without_waiting_for_lyrion() {
    let lyrion = common::FakeLyrion::spawn_with_delay(std::time::Duration::from_secs(5)).unwrap();
    let app = common::spawn_app_with_lyrion(&lyrion.url).await;
    let auth = card_and_reader(&app).await;

    let started = std::time::Instant::now();
    let res = report(&app, Some(&auth), r#"{"tag": "04E1"}"#).await;

    assert_eq!(res.status(), reqwest::StatusCode::NO_CONTENT);
    assert!(started.elapsed() < std::time::Duration::from_secs(1));
}

#[tokio::test]
async fn reports_are_accepted_while_lyrion_is_unreachable() {
    let app = common::spawn_app().await;
    let auth = card_and_reader(&app).await;

    let res = report(&app, Some(&auth), r#"{"tag": "04E1"}"#).await;
    assert_eq!(res.status(), reqwest::StatusCode::NO_CONTENT);
}

/// The card's image URL as the cards page shows it.
async fn shown_image(app: &common::TestApp) -> String {
    app.cards.list().await.unwrap()[0].image()
}

#[tokio::test]
async fn entered_image_is_stored_and_survives_its_source() {
    let lyrion = common::FakeLyrion::spawn().unwrap();
    let app = common::spawn_app().await;
    let image_url = lyrion.cover_url();
    let form = format!("title=Mix&playback_ref=playlist_id%3A7&image_url={image_url}");
    let id = created_card_id(&post_form_no_redirect(&app, "/cards", &form).await);
    lyrion.stop().await;

    let image = shown_image(&app).await;
    assert!(
        image.starts_with(&format!("/cards/{id}/cover?v=")),
        "{image}"
    );
    let res = get(&app, &image).await;
    assert!(res.status().is_success());
    assert_eq!(res.headers()["content-type"], "image/jpeg");
    assert_eq!(
        res.headers()["cache-control"],
        "public, max-age=31536000, immutable"
    );
    let etag = res.headers()["etag"].clone();
    let cover = image::load_from_memory(&res.bytes().await.unwrap()).unwrap();
    assert_eq!((cover.width(), cover.height()), (512, 256));

    // Without the version, browsers must check for a new one.
    let res = reqwest::Client::new()
        .get(format!("{}/cards/{id}/cover", app.base_url))
        .header("if-none-match", etag)
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), reqwest::StatusCode::NOT_MODIFIED);
    assert_eq!(res.headers()["cache-control"], "no-cache");

    // The form remembers the URL. Saving it unchanged keeps the cover.
    let body = get(&app, &format!("/cards/{id}"))
        .await
        .text()
        .await
        .unwrap();
    assert!(body.contains(&format!(r#"value="{image_url}""#)), "{body}");
    assert!(body.contains(&format!(r#"src="{image}""#)), "{body}");
    let form = format!("title=Evening+Mix&image_url={image_url}");
    post_form_no_redirect(&app, &format!("/cards/{id}"), &form).await;
    assert_eq!(shown_image(&app).await, image);

    // Clearing it removes the cover.
    post_form_no_redirect(&app, &format!("/cards/{id}"), "title=Mix&image_url=").await;
    assert!(shown_image(&app).await.starts_with("/card-placeholder-"));
    let res = get(&app, &image).await;
    assert_eq!(res.status(), reqwest::StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn picked_lyrion_artwork_is_fetched_by_its_id() {
    let lyrion = common::FakeLyrion::spawn().unwrap();
    let app = common::spawn_app_with_lyrion(&lyrion.url).await;
    let id = app.create_card("Mix", None).await;

    let res = post_form_no_redirect(
        &app,
        &format!("/cards/{id}/playback"),
        "title=Mix&playback_ref=playlist_id%3A3&image_url=lyrion%3A1a2b3c4d",
    )
    .await;
    assert_eq!(res.status(), reqwest::StatusCode::SEE_OTHER);

    let card = app.cards.get(id).await.unwrap().unwrap();
    assert_eq!(card.image_url.as_deref(), Some("lyrion:1a2b3c4d"));
    assert!(get(&app, &card.image()).await.status().is_success());
}

#[tokio::test]
async fn new_playlist_card_gets_the_artwork_of_a_track() {
    let lyrion = common::FakeLyrion::spawn().unwrap();
    let app = common::spawn_app_with_lyrion(&lyrion.url).await;
    let form = async |query: &str| {
        let res = get(&app, &format!("/cards/new/form?title=Mix&{query}")).await;
        assert!(res.status().is_success());
        res.text().await.unwrap()
    };

    let body = form("playback_ref=playlist_id%3A16505").await;
    assert!(body.contains(r#"value="lyrion:1a2b3c4d""#), "{body}");
    assert!(body.contains(r#"src="/cards/artwork/1a2b3c4d""#), "{body}");

    // No track has artwork.
    let body = form("playback_ref=playlist_id%3A16500").await;
    assert!(!body.contains("lyrion:"), "{body}");
    assert!(body.contains(r#"src="/card-placeholder-"#), "{body}");

    // A pick's own image wins.
    let body = form("playback_ref=playlist_id%3A16505&image_url=lyrion%3Affff").await;
    assert!(body.contains(r#"value="lyrion:ffff""#), "{body}");
}

#[tokio::test]
async fn changing_the_playlist_takes_the_artwork_of_a_track() {
    let lyrion = common::FakeLyrion::spawn().unwrap();
    let app = common::spawn_app_with_lyrion(&lyrion.url).await;
    let id = app.create_card("Mix", None).await;
    let pick = async |playlist: &str| {
        let form = format!("title=Mix&playback_ref=playlist_id%3A{playlist}");
        let res = post_form_no_redirect(&app, &format!("/cards/{id}/playback"), &form).await;
        assert_eq!(res.status(), reqwest::StatusCode::SEE_OTHER);
        app.cards.get(id).await.unwrap().unwrap()
    };

    let card = pick("16505").await;
    assert_eq!(card.image_url.as_deref(), Some("lyrion:1a2b3c4d"));
    assert!(card.image().starts_with(&format!("/cards/{id}/cover?v=")));

    // Without any artwork, the old cover goes too.
    let card = pick("16500").await;
    assert_eq!(card.image_url, None);
    assert!(card.image().starts_with("/card-placeholder-"));
}

#[tokio::test]
async fn lyrion_artwork_can_be_previewed() {
    let lyrion = common::FakeLyrion::spawn().unwrap();
    let app = common::spawn_app_with_lyrion(&lyrion.url).await;

    let res = get(&app, "/cards/artwork/1a2b3c4d").await;
    assert!(res.status().is_success());
    assert_eq!(res.headers()["content-type"], "image/jpeg");
    let image = image::load_from_memory(&res.bytes().await.unwrap()).unwrap();
    assert_eq!((image.width(), image.height()), (512, 256));

    for id in ["ffff", "a%2Fb", "%2E%2E%2Fx"] {
        let res = get(&app, &format!("/cards/artwork/{id}")).await;
        assert_eq!(res.status(), reqwest::StatusCode::NOT_FOUND, "{id}");
    }
}

#[tokio::test]
async fn card_is_saved_even_if_its_image_cannot_be_fetched() {
    let lyrion = common::FakeLyrion::spawn().unwrap();
    let app = common::spawn_app_with_lyrion(&lyrion.url).await;
    for image_url in [
        "http://127.0.0.1:1/a.jpg".to_owned(),
        // Not found, and not an image.
        format!("{}/nope.jpg", lyrion.url),
        format!("{}/cards/", app.base_url),
        "lyrion:ffff".to_owned(),
    ] {
        let form = format!("title=Mix&playback_ref=playlist_id%3A7&image_url={image_url}");
        let id = created_card_id(&post_form_no_redirect(&app, "/cards", &form).await);

        let card = app.cards.get(id).await.unwrap().unwrap();
        assert_eq!(card.image_url, Some(image_url.clone()));
        assert!(card.image().starts_with("/card-placeholder-"));
        let body = get(&app, &format!("/cards/{id}"))
            .await
            .text()
            .await
            .unwrap();
        assert!(
            body.contains("image couldn&#39;t be fetched"),
            "{image_url}: {body}"
        );
    }
}

#[tokio::test]
async fn missing_covers_are_fetched_at_startup() {
    let lyrion = common::FakeLyrion::spawn().unwrap();
    let app = common::build_app(&lyrion.url).await;
    let cards = Cards::new(app.db().clone());
    let card = |image_url: String| NewCard {
        title: "Mix".into(),
        subtitle: None,
        image_url: Some(image_url),
        playback_ref: PlaybackRef::playlist(7),
    };
    // One that fails must not keep the others from being fetched. Version
    // 0.1.0 also accepted paths.
    cards.create(card("/a.jpg".into()), None).await.unwrap();
    let id = cards.create(card(lyrion.cover_url()), None).await.unwrap();

    tokio::spawn(app.run());

    for _ in 0..500 {
        if cards.cover(id).await.unwrap().is_some() {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    panic!("the cover was not fetched");
}

// ---- language ---------------------------------------------------------------

#[tokio::test]
async fn page_language_follows_accept_language() {
    let app = common::spawn_app().await;
    let body = reqwest::Client::new()
        .get(format!("{}/cards/", app.base_url))
        .header("Accept-Language", "de-DE,de;q=0.9,en;q=0.8")
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(body.contains(r#"<html lang="de">"#), "{body}");
    assert!(body.contains(">Karten</a>"), "{body}");
}

#[tokio::test]
async fn switching_language_sets_cookie_and_returns_to_page() {
    let app = common::spawn_app().await;
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .unwrap();
    let res = client
        .post(format!("{}/language", app.base_url))
        .header("Referer", format!("{}/cards/new?uid=04E1", app.base_url))
        .header("Content-Type", "application/x-www-form-urlencoded")
        .body("lang=de")
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 303);
    assert_eq!(res.headers()["location"], "/cards/new?uid=04E1");
    let cookie = res.headers()["set-cookie"].to_str().unwrap();
    assert!(cookie.starts_with("lang=de;"), "{cookie}");

    // The cookie beats the browser's language.
    let body = client
        .get(format!("{}/cards/", app.base_url))
        .header("Cookie", "lang=de")
        .header("Accept-Language", "en")
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(body.contains(">Karten</a>"), "{body}");
}

#[tokio::test]
async fn switching_to_unsupported_language_is_rejected() {
    let app = common::spawn_app().await;
    let res = reqwest::Client::new()
        .post(format!("{}/language", app.base_url))
        .header("Content-Type", "application/x-www-form-urlencoded")
        .body("lang=xx")
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 400);
}

/// `GET path` in German.
async fn get_german(app: &common::TestApp, path: &str) -> String {
    let res = reqwest::Client::new()
        .get(format!("{}{path}", app.base_url))
        .header("Cookie", "lang=de")
        .send()
        .await
        .unwrap();
    assert!(res.status().is_success(), "{path}: {}", res.status());
    res.text().await.unwrap()
}

#[tokio::test]
async fn pages_and_partials_are_translated() {
    let lyrion = common::FakeLyrion::spawn().unwrap();
    let app = common::spawn_app_with_lyrion(&lyrion.url).await;
    let auth = card_and_reader(&app).await;
    let card = app.cards.list().await.unwrap()[0].id;
    report(&app, Some(&auth), r#"{"tag": "FF"}"#).await;

    for (path, expected) in [
        ("/readers/", "Unbekannter Tag"),
        ("/readers/new", "Lesegerät hinzufügen"),
        ("/cards/", "Neue Karte"),
        ("/cards/", "1 Tag"),
        ("/cards/unknown-tags", "Karte erstellen"),
        ("/cards/link/FF", "Wähle die Karte, die er abspielen soll."),
        ("/cards/new", "Neue Karte: Playlist auswählen"),
        (
            &format!("/cards/{card}?done=saved"),
            "Änderungen gespeichert.",
        ),
        (&format!("/cards/{card}/tags"), "Gerade auf Lesegeräten"),
        (&format!("/cards/{card}/playlist"), "Playlists filtern"),
    ] {
        let body = get_german(&app, path).await;
        assert!(body.contains(expected), "{path}: {body}");
    }
}

#[tokio::test]
async fn form_errors_are_translated() {
    let app = common::spawn_app().await;
    for (path, expected) in [
        ("/cards", "Gib einen Titel für die Karte ein."),
        ("/readers/", "Gib einen Namen für das Lesegerät ein."),
    ] {
        let res = reqwest::Client::new()
            .post(format!("{}{path}", app.base_url))
            .header("Cookie", "lang=de")
            .header("Content-Type", "application/x-www-form-urlencoded")
            .body("title=&label=&playback_ref=playlist_id%3A7")
            .send()
            .await
            .unwrap();
        assert_eq!(res.status(), reqwest::StatusCode::UNPROCESSABLE_ENTITY);
        let body = res.text().await.unwrap();
        let (_, alert) = body.split_once("alert-error").expect("shows an error");
        assert!(
            alert.contains(&format!("<span>{expected}</span>")),
            "{body}"
        );
    }
}

/// Switching the language loads the page again with GET.
#[tokio::test]
async fn switching_language_after_a_form_post() {
    let app = common::spawn_app().await;
    // A rejected new card was shown at `/cards`.
    assert!(get(&app, "/cards").await.status().is_success());

    // The token can't be shown again, so its page doesn't offer to switch.
    let page = |path: &str, form: &'static str| {
        reqwest::Client::new()
            .post(format!("{}{path}", app.base_url))
            .header("Content-Type", "application/x-www-form-urlencoded")
            .body(form)
            .send()
    };
    let rejected = page("/readers/", "label=").await.unwrap();
    assert!(rejected.text().await.unwrap().contains("/language"));
    let created = page("/readers/", "label=Den&player_id=aa%3Abb")
        .await
        .unwrap();
    assert_eq!(created.status(), reqwest::StatusCode::CREATED);
    assert!(!created.text().await.unwrap().contains("/language"));
}
