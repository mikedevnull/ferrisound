use actix_web::{HttpResponse, web::Data, web::Query};
use askama::Template;
use askama_web::WebTemplate;
use serde::Deserialize;

use super::WebError;
use crate::server::AppState;

#[derive(PartialEq)]
enum Page {
    Reader,
    Tag,
}

#[derive(Template, WebTemplate)]
#[template(path = "index.html")]
pub struct IndexPage {
    version: &'static str,
    current_page: Page,
}

pub async fn index() -> IndexPage {
    IndexPage {
        version: env!("CARGO_PKG_VERSION"),
        current_page: Page::Reader,
    }
}

#[derive(Deserialize)]
pub struct HelloQuery {
    name: Option<String>,
}

/// htmx partial: swapped into the index page.
#[derive(Template, WebTemplate)]
#[template(path = "partials/hello.html")]
pub struct HelloPartial {
    name: String,
}

pub async fn hello(query: Query<HelloQuery>) -> HelloPartial {
    let name = query
        .into_inner()
        .name
        .filter(|n| !n.trim().is_empty())
        .unwrap_or_else(|| "world".into());
    HelloPartial { name }
}

pub async fn healthz(state: Data<AppState>) -> Result<HttpResponse, WebError> {
    sqlx::query("SELECT 1").execute(&state.db).await?;
    Ok(HttpResponse::Ok().body("ok"))
}
