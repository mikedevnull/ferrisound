//! HTTP layer: routes, handlers and templates.

mod assets;
mod error;
mod pages;

use actix_web::web::{ServiceConfig, get};

pub use error::WebError;

pub fn routes(cfg: &mut ServiceConfig) {
    cfg.route("/", get().to(pages::index))
        .route("/hello", get().to(pages::hello))
        .route("/healthz", get().to(pages::healthz))
        .service(assets::scope())
        .configure(assets::public);
}
