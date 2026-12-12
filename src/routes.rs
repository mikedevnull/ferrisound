//! Top-level routes: pages, health check, static assets, and the feature modules.

use actix_web::{
    HttpResponse,
    web::{self, Data, ServiceConfig},
};

use crate::{
    assets,
    error::WebError,
    reader::{self, SqliteReaderRepository},
    server::AppState,
    tags,
};

/// Navbar entry to highlight; used by `base.html`.
#[derive(PartialEq)]
pub enum Page {
    Reader,
    Tag,
}

pub async fn healthz(state: Data<AppState>) -> Result<HttpResponse, WebError> {
    sqlx::query("SELECT 1").execute(&state.db).await?;
    Ok(HttpResponse::Ok().body("ok"))
}

pub(crate) fn init_routes(config: &mut ServiceConfig) {
    config
        .route("/", web::get().to(reader::index::<SqliteReaderRepository>))
        .route("/healthz", web::get().to(healthz))
        .service(assets::scope())
        .configure(assets::public)
        .configure(reader::init_routes)
        .configure(tags::init_routes);
}
