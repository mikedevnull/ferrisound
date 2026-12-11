//! Browser end-to-end tests with playwright-rs.
//!
//! These check the page frame (scripts load, navigation works) rather than page
//! content, which is covered by `tests/http.rs` and the template unit tests.
//!
//! Run with:
//!   cargo run --example install-browsers -- chromium   # once
//!   cargo test --features e2e --test e2e

mod common;

use playwright_rs::{Playwright, expect, expect_page};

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
    for (label, path) in [("Tags", "/tags/"), ("Readers", "/readers/")] {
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
