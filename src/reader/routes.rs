use actix_web::{
    CustomizeResponder, Either, Responder,
    http::{
        StatusCode,
        header::{CACHE_CONTROL, HeaderValue},
    },
    web::{self, Data, Form, Path, ServiceConfig},
};
use serde::Deserialize;

use super::{
    repository::{ReaderId, ReaderRepository, SqliteReaderRepository},
    service::ReaderService,
    templates::{NewReaderPage, ReaderCreatedPage, ReaderIndexPage, ReaderPartial, ReaderView},
};
use crate::{
    error::WebError,
    lyrion::{LyrionApi, LyrionClient, PlayerId},
    routes::Page,
};

const MAX_LABEL_CHARS: usize = 64;

/// Fields of the "Add reader" form, as submitted.
#[derive(Debug, Default, Deserialize)]
pub struct NewReaderForm {
    pub label: String,
    /// Missing if no player was chosen: browsers don't submit the placeholder.
    #[serde(default)]
    pub player_id: String,
}

impl NewReaderForm {
    /// The trimmed label and the player, or a message for the user.
    fn validate(&self) -> Result<(&str, PlayerId), &'static str> {
        let label = self.label.trim();
        if label.is_empty() {
            return Err("Enter a name for the reader.");
        }
        if label.chars().count() > MAX_LABEL_CHARS {
            return Err("The name is too long.");
        }
        if self.player_id.is_empty() {
            return Err("Choose the player this reader controls.");
        }
        Ok((label, PlayerId::new(&self.player_id)))
    }
}

/// All readers. Also served as the site's start page.
pub async fn index<R: ReaderRepository>(
    readers: Data<ReaderService<R>>,
) -> Result<ReaderIndexPage, WebError> {
    let readers = readers.list().await?;
    Ok(ReaderIndexPage {
        version: env!("CARGO_PKG_VERSION"),
        current_page: Page::Reader,
        // TODO: use the live state once readers can connect.
        readers: readers.into_iter().map(ReaderView::offline).collect(),
    })
}

/// Form for adding a reader. Still renders if Lyrion is unreachable, with
/// a notice instead of the player list.
async fn new_reader<L: LyrionApi>(lyrion: Data<L>) -> NewReaderPage {
    new_reader_page(lyrion.get_ref(), NewReaderForm::default(), None).await
}

async fn new_reader_page<L: LyrionApi>(
    lyrion: &L,
    form: NewReaderForm,
    error: Option<&'static str>,
) -> NewReaderPage {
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
        form,
        error,
        max_label_chars: MAX_LABEL_CHARS,
    }
}

/// Add a reader and show its token, which can't be retrieved afterwards.
/// Invalid input gets the form back, prefilled and with an error message.
async fn create_reader<L: LyrionApi, R: ReaderRepository>(
    form: Form<NewReaderForm>,
    readers: Data<ReaderService<R>>,
    lyrion: Data<L>,
) -> Result<
    Either<CustomizeResponder<ReaderCreatedPage>, CustomizeResponder<NewReaderPage>>,
    WebError,
> {
    let form = form.into_inner();
    let (label, player_id) = match form.validate() {
        Ok(valid) => valid,
        Err(error) => {
            let page = new_reader_page(lyrion.get_ref(), form, Some(error)).await;
            return Ok(Either::Right(
                page.customize()
                    .with_status(StatusCode::UNPROCESSABLE_ENTITY),
            ));
        }
    };
    let (reader, token) = readers.create(label, &player_id).await?;
    let page = ReaderCreatedPage {
        version: env!("CARGO_PKG_VERSION"),
        current_page: Page::Reader,
        label: reader.label,
        token,
    };
    Ok(Either::Left(
        page.customize()
            .with_status(StatusCode::CREATED)
            // Keep the token out of browser and proxy caches.
            .insert_header((CACHE_CONTROL, HeaderValue::from_static("no-store"))),
    ))
}

/// htmx partial: a single reader card, for swapping into `#reader-{id}`.
async fn reader<R: ReaderRepository>(
    id: Path<String>,
    readers: Data<ReaderService<R>>,
) -> Result<ReaderPartial, WebError> {
    // A malformed id can't belong to any reader.
    let id: ReaderId = id.parse().map_err(|_| WebError::NotFound)?;
    let reader = readers.get(id).await?.ok_or(WebError::NotFound)?;
    Ok(ReaderPartial {
        // TODO: use the live state once readers can connect.
        reader: ReaderView::offline(reader),
    })
}

pub fn init_routes(config: &mut ServiceConfig) {
    config.service(
        web::scope("/readers")
            .route("/", web::get().to(index::<SqliteReaderRepository>))
            .route(
                "/",
                web::post().to(create_reader::<LyrionClient, SqliteReaderRepository>),
            )
            // Before `/{id}`, which would match it too.
            .route("/new", web::get().to(new_reader::<LyrionClient>))
            .route("/{id}", web::get().to(reader::<SqliteReaderRepository>)),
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
    async fn rejected_input_is_kept() {
        let mut lyrion = MockLyrionApi::new();
        lyrion.expect_players().returning(|| {
            Box::pin(ready(Ok(vec![
                player("aa:aa", "Kitchen", true),
                player("bb:bb", "Living room", true),
            ])))
        });
        let form = NewReaderForm {
            label: "\"Den\"".into(),
            player_id: "bb:bb".into(),
        };

        let html = new_reader_page(&lyrion, form, Some("Nope."))
            .await
            .render()
            .unwrap();

        assert!(html.contains("alert-error") && html.contains("Nope."));
        assert!(html.contains(r#"value="&#34;Den&#34;""#), "{html}");
        assert!(html.contains(r#"<option value="bb:bb" selected>"#));
        assert!(html.contains(r#"<option value="aa:aa">"#));
    }

    #[test]
    fn validates_form() {
        let validate = |label: &str, player_id: &str| {
            let form = NewReaderForm {
                label: label.into(),
                player_id: player_id.into(),
            };
            form.validate()
                .map(|(label, player)| (label.to_owned(), player))
        };
        assert_eq!(
            validate(" Kitchen ", "aa:aa"),
            Ok(("Kitchen".into(), PlayerId::new("aa:aa")))
        );
        assert!(validate("  ", "aa:aa").is_err());
        assert!(validate("Kitchen", "").is_err());
        assert!(validate(&"ü".repeat(64), "aa:aa").is_ok());
        assert!(validate(&"ü".repeat(65), "aa:aa").is_err());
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
