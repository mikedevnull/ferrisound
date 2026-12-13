use actix_web::web::{self, ServiceConfig};
use askama::Template;
use askama_web::WebTemplate;

use crate::routes::Page;

#[derive(Template, WebTemplate)]
#[template(path = "tags/index.html")]
pub struct TagsPage {
    version: &'static str,
    current_page: Page,
}

pub async fn index() -> TagsPage {
    TagsPage {
        version: env!("CARGO_PKG_VERSION"),
        current_page: Page::Tag,
    }
}

pub fn init_routes(config: &mut ServiceConfig) {
    config.route("/tags/", web::get().to(index));
}
