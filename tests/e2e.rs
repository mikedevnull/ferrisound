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
use serde_json::json;

/// Answers every request with the same two players.
struct FakeLyrion {
    url: String,
    handle: ServerHandle,
}

impl FakeLyrion {
    fn spawn() -> std::io::Result<Self> {
        let server = HttpServer::new(|| {
            App::new().route(
                "/jsonrpc.js",
                web::post().to(|| async {
                    HttpResponse::Ok().json(json!({ "result": { "players_loop": [
                        { "playerid": "aa:aa", "name": "Kitchen speaker", "connected": 1 },
                        { "playerid": "bb:bb", "name": "Attic speaker", "connected": 1 },
                    ] } }))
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
