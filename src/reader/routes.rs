use actix_web::web::{self, Data, Path, ServiceConfig};

use super::templates::{NewReaderPage, ReaderIndexPage, ReaderPartial, demo_readers};
use crate::{
    error::WebError,
    lyrion::{LyrionApi, LyrionClient},
    routes::Page,
};

/// All readers. Also served as the site's start page.
pub async fn index() -> ReaderIndexPage {
    ReaderIndexPage {
        version: env!("CARGO_PKG_VERSION"),
        current_page: Page::Reader,
        readers: demo_readers(),
    }
}

/// Form for adding a reader. Still renders if Lyrion is unreachable, with
/// a notice instead of the player list.
async fn new_reader<L: LyrionApi>(lyrion: Data<L>) -> NewReaderPage {
    // The client already logs the error in its span.
    let (players, lyrion_unavailable) = match lyrion.players().await {
        Ok(mut players) => {
            players.sort_by_cached_key(|player| player.name.to_lowercase());
            (players, false)
        }
        Err(_) => (Vec::new(), true),
    };
    NewReaderPage {
        version: env!("CARGO_PKG_VERSION"),
        current_page: Page::Reader,
        players,
        lyrion_unavailable,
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
            // Before `/{id}`, which would match it too.
            .route("/new", web::get().to(new_reader::<LyrionClient>))
            .route("/{id}", web::get().to(reader)),
    );
}

#[cfg(test)]
mod tests {
    use std::future::ready;

    use askama::Template;

    use super::*;
    use crate::lyrion::{LyrionClientError, MockLyrionApi, Player, PlayerId};

    fn player(id: &str, name: &str, connected: bool) -> Player {
        Player {
            id: PlayerId::new(id),
            name: name.into(),
            model_name: "Squeezelite".into(),
            connected,
            power: true,
            is_playing: false,
        }
    }

    async fn render(lyrion: MockLyrionApi) -> String {
        new_reader(Data::new(lyrion)).await.render().unwrap()
    }

    #[tokio::test]
    async fn lists_players_sorted_by_name() {
        let mut lyrion = MockLyrionApi::new();
        lyrion.expect_players().returning(|| {
            Box::pin(ready(Ok(vec![
                player("aa:aa", "living room", true),
                player("bb:bb", "Kitchen", false),
            ])))
        });

        let html = render(lyrion).await;

        let kitchen = html.find(r#"<option value="bb:bb">Kitchen (offline)</option>"#);
        let living = html.find(r#"<option value="aa:aa">living room</option>"#);
        assert!(kitchen.is_some() && living.is_some(), "{html}");
        assert!(kitchen < living, "sorted case-insensitively");
        assert!(!html.contains("alert"));
        assert!(!html.contains("disabled>Add reader"));
    }

    #[tokio::test]
    async fn unreachable_lyrion_shows_notice_and_disables_form() {
        let mut lyrion = MockLyrionApi::new();
        lyrion
            .expect_players()
            .returning(|| Box::pin(ready(Err(LyrionClientError::MissingResult))));

        let html = render(lyrion).await;

        assert!(html.contains("alert-warning"));
        assert!(html.contains("disabled>Add reader"));
    }

    #[tokio::test]
    async fn no_players_shows_hint() {
        let mut lyrion = MockLyrionApi::new();
        lyrion
            .expect_players()
            .returning(|| Box::pin(ready(Ok(vec![]))));

        let html = render(lyrion).await;

        assert!(html.contains("alert-info"));
        assert!(html.contains("disabled>Add reader"));
    }
}
