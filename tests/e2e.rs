//! Browser end-to-end tests with playwright-rs.
//!
//! These check what only a browser can: that scripts load, and that a user gets
//! from page to page through the real links, forms and dialogs. Edge cases and
//! page content are covered by `tests/http.rs` and the template unit tests.
//!
//! Run with:
//!   cargo run --example install-browsers -- chromium   # once
//!   cargo test --features e2e --test e2e

mod common;

use actix_web::{App, HttpResponse, HttpServer, dev::ServerHandle, web};
use playwright_rs::{Playwright, expect, expect_page};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};

/// Answers `players` with two players and `playlists` with three playlists.
struct FakeLyrion {
    url: String,
    handle: ServerHandle,
}

/// The fake Lyrion's answer to a JSON-RPC request.
fn fake_lyrion_result(request: &Value) -> Value {
    match request["params"][1][0].as_str() {
        Some("players") => json!({ "players_loop": [
            { "playerid": "aa:aa", "name": "Kitchen speaker", "connected": 1 },
            { "playerid": "bb:bb", "name": "Attic speaker", "connected": 1 },
        ] }),
        Some("playlists") => json!({ "count": 3, "playlists_loop": [
            { "id": 16500, "playlist": "Morning Mix" },
            { "id": 16504, "playlist": "Bedtime Story 16" },
            { "id": 16505, "playlist": "Bedtime Story 3" },
        ] }),
        _ => json!({}),
    }
}

impl FakeLyrion {
    fn spawn() -> std::io::Result<Self> {
        let server = HttpServer::new(|| {
            App::new().route(
                "/jsonrpc.js",
                web::post().to(|request: web::Json<Value>| async move {
                    HttpResponse::Ok().json(json!({ "result": fake_lyrion_result(&request) }))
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
        Ok(Self { url, handle })
    }

    /// Make Lyrion unreachable.
    async fn stop(self) {
        self.handle.stop(false).await;
    }
}

#[tokio::test]
async fn navbar_navigation_with_scripts_loaded() -> Result<(), Box<dyn std::error::Error>> {
    let app = common::spawn_app().await;

    let pw = Playwright::launch().await?;
    let browser = pw.chromium().launch().await?;
    let page = browser.new_page().await?;

    page.goto(&app.base_url, None).await?;

    // The bundled htmx is served and executes.
    let htmx_loaded: bool = page
        .evaluate::<(), _>("typeof window.htmx === 'object'", None)
        .await?;
    assert!(htmx_loaded, "htmx did not load");

    // Every navbar entry leads to a page that marks itself as current.
    for (label, path) in [("Cards", "/cards/"), ("Readers", "/readers/")] {
        page.locator(format!("header a[href='{path}']"))
            .click(None)
            .await?;
        expect_page(&page)
            .to_have_url(&format!("{}{path}", app.base_url))
            .await?;
        expect(page.locator("header [aria-current=page]"))
            .to_have_text(label)
            .await?;
    }

    browser.close().await?;
    Ok(())
}

#[tokio::test]
async fn reader_lifecycle() -> Result<(), Box<dyn std::error::Error>> {
    let lyrion = FakeLyrion::spawn()?;
    let app = common::spawn_app_with_lyrion(&lyrion.url).await;
    let list_url = format!("{}/readers/", app.base_url);

    let pw = Playwright::launch().await?;
    let browser = pw.chromium().launch().await?;
    let page = browser.new_page().await?;
    let name = page.locator("#label");
    let player = page.locator("#player_id");
    let save = page.locator("button:text-is('Save')");

    // Add a reader; its token is shown.
    page.goto(&list_url, None).await?;
    page.locator("a:text-is('Add reader')").click(None).await?;
    name.fill("Kitchen", None).await?;
    player.select_option("aa:aa", None).await?;
    page.locator("button:text-is('Add reader')")
        .click(None)
        .await?;
    expect(page.locator("h1"))
        .to_have_text("Reader added")
        .await?;
    let token = page.locator("#token").input_value(None).await?;
    assert!(token.starts_with("fs_"), "{token}");

    // It is listed, and its card leads to its current configuration.
    page.locator("a:text-is('Done')").click(None).await?;
    expect_page(&page).to_have_url(&list_url).await?;
    page.locator("a[aria-label='Configure reader Kitchen']")
        .click(None)
        .await?;
    expect(name.clone()).to_have_value("Kitchen").await?;
    expect(player.clone()).to_have_value("aa:aa").await?;

    // Change both name and player.
    name.fill("Attic", None).await?;
    player.select_option("bb:bb", None).await?;
    save.click(None).await?;
    expect_page(&page).to_have_url(&list_url).await?;
    page.locator("a[aria-label='Configure reader Attic']")
        .click(None)
        .await?;
    expect(name.clone()).to_have_value("Attic").await?;
    expect(player.clone()).to_have_value("bb:bb").await?;

    // Without Lyrion the player is locked, and renaming keeps it.
    lyrion.stop().await;
    page.reload(None).await?;
    expect(player.clone()).to_be_disabled().await?;
    name.fill("Den", None).await?;
    save.click(None).await?;
    expect_page(&page).to_have_url(&list_url).await?;
    page.locator("a[aria-label='Configure reader Den']")
        .click(None)
        .await?;
    expect(player).to_have_value("bb:bb").await?;

    // Deleting asks first; cancelling keeps the reader.
    let delete = page.locator("button:text-is('Delete reader')");
    let dialog = page.locator("#delete-reader");
    delete.click(None).await?;
    expect(dialog.clone()).to_be_visible().await?;
    page.locator("#delete-reader button:text-is('Cancel')")
        .click(None)
        .await?;
    expect(dialog).to_be_hidden().await?;
    page.goto(&list_url, None).await?;

    // Confirming deletes it and leads back to the list.
    page.locator("a[aria-label='Configure reader Den']")
        .click(None)
        .await?;
    delete.click(None).await?;
    page.locator("#delete-reader button:text-is('Delete')")
        .click(None)
        .await?;
    expect_page(&page).to_have_url(&list_url).await?;
    expect(page.locator("main"))
        .to_contain_text("No readers registered yet.")
        .await?;

    browser.close().await?;
    Ok(())
}

/// Register a reader called "Kitchen" and put the tag `04:e1` on it.
async fn kitchen_reader_with_unknown_tag(
    app: &common::TestApp,
) -> Result<(), Box<dyn std::error::Error>> {
    let client = reqwest::Client::new();
    let page = client
        .post(format!("{}/readers/", app.base_url))
        .header("content-type", "application/x-www-form-urlencoded")
        .body("label=Kitchen&player_id=aa%3Aaa")
        .send()
        .await?
        .text()
        .await?;
    let (_, rest) = page.split_once(r#"value="fs_"#).ok_or("token is shown")?;
    let token = format!("fs_{}", rest.split_once('"').ok_or("token ends")?.0);
    let res = client
        .put(format!("{}/api/v1/reader/state", app.base_url))
        .bearer_auth(token)
        .body(r#"{"tag": "04:e1"}"#)
        .send()
        .await?;
    assert_eq!(res.status(), reqwest::StatusCode::NO_CONTENT);
    Ok(())
}

#[tokio::test]
async fn card_lifecycle() -> Result<(), Box<dyn std::error::Error>> {
    let lyrion = FakeLyrion::spawn()?;
    let app = common::spawn_app_with_lyrion(&lyrion.url).await;
    kitchen_reader_with_unknown_tag(&app).await?;

    let pw = Playwright::launch().await?;
    let browser = pw.chromium().launch().await?;
    let page = browser.new_page().await?;
    let dialogs = Arc::new(Mutex::new(Vec::new()));
    let seen = dialogs.clone();
    page.on_dialog(move |dialog| {
        seen.lock().unwrap().push(dialog.message().to_owned());
        async move { dialog.accept(None).await }
    })
    .await?;

    // The unknown tag is offered on the Cards page.
    page.goto(&format!("{}/cards/", app.base_url), None).await?;
    let banner = page.locator("#unknown-tags");
    expect(banner.clone())
        .to_contain_text("Unknown tag 04E1 on Kitchen")
        .await?;
    banner
        .locator("a:text-is('Create card')")
        .click(None)
        .await?;

    // Filter the playlists in the browser and pick one.
    page.locator("#pick-filter").fill("story 3", None).await?;
    expect(page.locator("#picks li:has-text('Morning Mix')"))
        .to_be_hidden()
        .await?;
    expect(page.locator("#picks li:has-text('Bedtime Story 16')"))
        .to_be_hidden()
        .await?;
    page.locator("#picks a:has-text('Bedtime Story 3')")
        .click(None)
        .await?;

    // The form is prefilled, and saving links the tag.
    expect(page.locator("#title"))
        .to_have_value("Bedtime Story 3")
        .await?;
    expect(page.locator("main"))
        .to_contain_text("Tag 04E1 will be linked")
        .await?;
    page.locator("button:text-is('Save')").click(None).await?;
    expect_page(&page)
        .to_have_url_regex(r"/cards/[0-9a-f-]{36}$")
        .await?;
    // The address loses `?done=`, so reloading doesn't repeat the message.
    let card_url = page.url();
    let notice = page.locator("#card-notice");
    expect(notice.clone())
        .to_contain_text("Card created. Tag 04E1 is linked to it.")
        .await?;
    let tags = page.locator("#card-tags");
    expect(tags.locator("[aria-label='Linked tags']"))
        .to_contain_text("04E1 on Kitchen")
        .await?;

    // The reader shows the card.
    page.goto(&format!("{}/readers/", app.base_url), None)
        .await?;
    expect(page.locator("main"))
        .to_contain_text("Bedtime Story 3")
        .await?;

    // Unlink, then link again: the tag is still on the reader.
    page.goto(&card_url, None).await?;
    tags.locator("button:text-is('Unlink')").click(None).await?;
    expect(tags.clone())
        .to_contain_text("No tags linked yet.")
        .await?;
    expect(notice.clone())
        .to_contain_text("Tag 04E1 unlinked.")
        .await?;
    tags.locator("button:text-is('Link')").click(None).await?;
    expect(notice.clone())
        .to_contain_text("Tag 04E1 linked.")
        .await?;
    expect(tags.locator("[aria-label='Linked tags']"))
        .to_contain_text("04E1")
        .await?;

    // Deleting asks first, then leads back to the list.
    page.locator("button:text-is('Delete card')")
        .click(None)
        .await?;
    expect_page(&page)
        .to_have_url(&format!("{}/cards/", app.base_url))
        .await?;
    expect(page.locator("main"))
        .to_contain_text("No cards yet.")
        .await?;
    expect(notice).to_contain_text("Card deleted.").await?;
    assert_eq!(
        *dialogs.lock().unwrap(),
        ["Delete this card? 1 linked tag will be unlinked."]
    );

    browser.close().await?;
    Ok(())
}
