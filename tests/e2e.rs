//! Browser end-to-end tests with playwright-rs.
//!
//! Run with:
//!   cargo run --example install-browsers -- chromium   # once
//!   cargo test --features e2e --test e2e

mod common;

use playwright_rs::{Playwright, expect};

#[tokio::test]
async fn htmx_hello_roundtrip() -> Result<(), Box<dyn std::error::Error>> {
    let app = common::spawn_app().await;

    let pw = Playwright::launch().await?;
    let browser = pw.chromium().launch().await?;
    let page = browser.new_page().await?;

    page.goto(&app.base_url, None).await?;
    expect(page.locator("h1"))
        .to_have_text("RFID jukebox")
        .await?;

    page.locator("#name").fill("Ferris", None).await?;
    page.locator("#say-hello").click(None).await?;

    // htmx swaps the partial into #greeting without a full page load.
    expect(page.locator("#greeting .greeting"))
        .to_have_text("Hello, Ferris!")
        .await?;

    browser.close().await?;
    Ok(())
}
