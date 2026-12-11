use actix_web::{
    Scope,
    web::{self, Path, ServiceConfig},
};

use super::templates::{ReaderIndexPage, ReaderPartial, demo_readers};
use crate::{error::WebError, routes::Page};

/// All readers. Also served as the site's start page.
pub async fn index() -> ReaderIndexPage {
    ReaderIndexPage {
        version: env!("CARGO_PKG_VERSION"),
        current_page: Page::Reader,
        readers: demo_readers(),
    }
}

/// htmx partial: a single reader card, for swapping into `#reader-{id}`.
async fn reader(id: Path<String>) -> Result<ReaderPartial, WebError> {
    let id = id.into_inner();
    demo_readers()
        .into_iter()
        .find(|r| r.id == id)
        .map(|reader| ReaderPartial { reader })
        .ok_or(WebError::NotFound)
}

pub fn init_routes(config: &mut ServiceConfig) {
    config.service(
        web::scope("/readers")
            .route("/", web::get().to(index))
            .route("/{id}", web::get().to(reader)),
    );
}
