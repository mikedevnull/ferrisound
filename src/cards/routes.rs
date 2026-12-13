use actix_web::web::{self, Data, ServiceConfig};
use askama::Template;
use askama_web::WebTemplate;

use super::{CardSummary, Cards};
use crate::{error::WebError, routes::Page};

/// All cards as a grid.
#[derive(Template, WebTemplate)]
#[template(path = "cards/index.html")]
pub struct CardsPage {
    version: &'static str,
    current_page: Page,
    /// Sorted by title.
    cards: Vec<CardSummary>,
}

async fn index(cards: Data<Cards>) -> Result<CardsPage, WebError> {
    Ok(CardsPage {
        version: env!("CARGO_PKG_VERSION"),
        current_page: Page::Cards,
        cards: cards.list().await?,
    })
}

pub fn init_routes(config: &mut ServiceConfig) {
    config.service(web::scope("/cards").route("/", web::get().to(index)));
}
