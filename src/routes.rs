//! Top-level routes: pages, health check, static assets, and the feature modules.

use actix_web::{
    HttpResponse,
    web::{self, Data, ServiceConfig},
};

use crate::{api_info, assets, cards, error::WebError, i18n, reader, server::AppState};

/// Navbar entry to highlight; used by `base.html`.
#[derive(PartialEq)]
pub enum Page {
    Reader,
    Cards,
}

pub async fn healthz(state: Data<AppState>) -> Result<HttpResponse, WebError> {
    sqlx::query("SELECT 1").execute(&state.db).await?;
    Ok(HttpResponse::Ok().body("ok"))
}

pub(crate) fn init_routes(config: &mut ServiceConfig) {
    config
        .route("/", web::get().to(reader::index))
        .route("/healthz", web::get().to(healthz))
        .route("/api/info", web::get().to(api_info::api_info))
        .service(assets::scope())
        .configure(assets::public)
        .configure(reader::init_routes)
        .configure(reader::init_api_routes)
        .configure(cards::init_routes)
        .configure(i18n::init_routes);
}
