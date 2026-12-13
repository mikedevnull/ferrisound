use actix_web::{
    CustomizeResponder, Either, Responder,
    http::StatusCode,
    web::{self, Data, Form, Path, Query, Redirect, ServiceConfig},
};
use serde::Deserialize;

use super::{
    Card, CardId, Cards, Pick, TagUid,
    card::PLACEHOLDER_IMAGES,
    form::{CardForm, MAX_TITLE_CHARS},
    templates::{CardPage, CardsPage, NewCardPage, PickTarget, PickerPage, new_card_picker_url},
};
use crate::{
    error::WebError,
    lyrion::{LyrionApi, LyrionClient, PlaybackRef},
    routes::Page,
};

async fn index(cards: Data<Cards>) -> Result<CardsPage, WebError> {
    Ok(CardsPage {
        version: env!("CARGO_PKG_VERSION"),
        current_page: Page::Cards,
        cards: cards.list().await?,
    })
}

/// The optional `?uid=` of the create flow: the tag to link on save.
#[derive(Debug, Default, Deserialize)]
pub struct UidQuery {
    #[serde(default)]
    uid: String,
}

impl UidQuery {
    fn parse(&self) -> Result<Option<TagUid>, WebError> {
        match self.uid.as_str() {
            "" => Ok(None),
            uid => uid
                .parse()
                .map(Some)
                .map_err(|_| WebError::BadRequest("invalid tag UID")),
        }
    }
}

/// Lyrion's playlists as picks, sorted by name, or `None` if it can't be queried.
async fn playlist_picks<L: LyrionApi>(lyrion: &L) -> Option<Vec<Pick>> {
    // The client already logs the error in its span.
    let playlists = lyrion.playlists().await.ok()?;
    Some(
        playlists
            .into_iter()
            .map(|playlist| Pick {
                playback_ref: PlaybackRef::playlist(playlist.id),
                title: playlist.name,
                subtitle: None,
                image_url: None,
            })
            .collect(),
    )
}

async fn picker_page<L: LyrionApi>(
    lyrion: &L,
    heading: &'static str,
    cancel_url: String,
    retry_url: String,
    target: PickTarget,
) -> PickerPage {
    let picks = playlist_picks(lyrion).await;
    PickerPage {
        version: env!("CARGO_PKG_VERSION"),
        current_page: Page::Cards,
        heading,
        cancel_url,
        retry_url,
        lyrion_unavailable: picks.is_none(),
        picks: picks.unwrap_or_default(),
        target,
    }
}

/// Step 1 of creating a card: choose what it plays.
async fn new_card_picker<L: LyrionApi>(
    query: Query<UidQuery>,
    lyrion: Data<L>,
) -> Result<PickerPage, WebError> {
    let uid = query.parse()?;
    let url = new_card_picker_url(uid.as_ref());
    Ok(picker_page(
        lyrion.get_ref(),
        "New card: choose a playlist",
        "/cards/".into(),
        url,
        PickTarget::NewCard { uid },
    )
    .await)
}

fn new_card_page(form: CardForm, error: Option<&'static str>) -> NewCardPage {
    // An invalid UID is reported on save; until then, the picker drops it.
    let uid = form.validate_uid().ok().flatten();
    NewCardPage {
        version: env!("CARGO_PKG_VERSION"),
        current_page: Page::Cards,
        picker_url: new_card_picker_url(uid.as_ref()),
        form,
        error,
        placeholder: PLACEHOLDER_IMAGES[0],
        max_title_chars: MAX_TITLE_CHARS,
    }
}

/// Step 2 of creating a card: check the values copied from the pick.
async fn new_card_form(form: Query<CardForm>) -> Either<NewCardPage, Redirect> {
    let form = form.into_inner();
    if form.playback_ref.trim().is_empty() {
        // Nothing picked yet.
        let uid = form.validate_uid().ok().flatten();
        return Either::Right(Redirect::to(new_card_picker_url(uid.as_ref())).see_other());
    }
    Either::Left(new_card_page(form, None))
}

/// Create a card and open it. Invalid input gets the form back, prefilled
/// and with an error message.
async fn create_card(
    form: Form<CardForm>,
    cards: Data<Cards>,
) -> Result<Either<Redirect, CustomizeResponder<NewCardPage>>, WebError> {
    let form = form.into_inner();
    let (card, uid) = match form.validate_new() {
        Ok(valid) => valid,
        Err(error) => {
            return Ok(Either::Right(
                new_card_page(form, Some(error))
                    .customize()
                    .with_status(StatusCode::UNPROCESSABLE_ENTITY),
            ));
        }
    };
    let id = cards.create(card, uid.as_ref()).await?;
    Ok(Either::Left(
        Redirect::to(format!("/cards/{id}")).see_other(),
    ))
}

fn parse_id(id: &str) -> Result<CardId, WebError> {
    // A malformed id can't belong to any card.
    id.parse().map_err(|_| WebError::NotFound)
}

async fn find_card(cards: &Cards, id: &str) -> Result<Card, WebError> {
    cards.get(parse_id(id)?).await?.ok_or(WebError::NotFound)
}

async fn show_card(id: Path<String>, cards: Data<Cards>) -> Result<CardPage, WebError> {
    let card = find_card(&cards, &id).await?;
    let tags = cards.tags(card.id).await?;
    Ok(CardPage {
        version: env!("CARGO_PKG_VERSION"),
        current_page: Page::Cards,
        card,
        tags,
    })
}

pub fn init_routes(config: &mut ServiceConfig) {
    config.route("/cards", web::post().to(create_card)).service(
        web::scope("/cards")
            .route("/", web::get().to(index))
            // Before `/{id}`, which would match them too.
            .route("/new", web::get().to(new_card_picker::<LyrionClient>))
            .route("/new/form", web::get().to(new_card_form))
            .route("/{id}", web::get().to(show_card)),
    );
}

#[cfg(test)]
mod tests {
    use std::future::ready;

    use askama::Template;

    use super::*;
    use crate::lyrion::{LyrionClientError, MockLyrionApi, Playlist};

    async fn render_picker(lyrion: MockLyrionApi, uid: &str) -> String {
        let query = Query(UidQuery { uid: uid.into() });
        new_card_picker(query, Data::new(lyrion))
            .await
            .unwrap()
            .render()
            .unwrap()
    }

    #[tokio::test]
    async fn picker_lists_playlists_in_the_order_lyrion_returns() {
        let mut lyrion = MockLyrionApi::new();
        lyrion.expect_playlists().returning(|| {
            Box::pin(ready(Ok(vec![
                Playlist {
                    id: 3,
                    name: "Bedtime Story 3".into(),
                },
                Playlist {
                    id: 16,
                    name: "Bedtime Story 16".into(),
                },
            ])))
        });

        let html = render_picker(lyrion, "04:e1").await;

        let three = html
            .find("/cards/new/form?playback_ref=playlist_id%3A3&#38;title=Bedtime+Story+3&#38;uid=04E1")
            .unwrap_or_else(|| panic!("{html}"));
        let sixteen = html.find("Bedtime Story 16").unwrap();
        assert!(three < sixteen);
        assert!(!html.contains("alert-warning"));
    }

    #[tokio::test]
    async fn picker_without_lyrion_offers_a_retry() {
        let mut lyrion = MockLyrionApi::new();
        lyrion
            .expect_playlists()
            .returning(|| Box::pin(ready(Err(LyrionClientError::MissingResult))));

        let html = render_picker(lyrion, "04E1").await;

        assert!(html.contains("alert-warning"), "{html}");
        assert!(html.contains(r#"href="/cards/new?uid=04E1""#), "{html}");
    }

    #[tokio::test]
    async fn picker_rejects_an_invalid_uid() {
        let query = Query(UidQuery { uid: "nope".into() });
        let result = new_card_picker(query, Data::new(MockLyrionApi::new())).await;
        assert!(matches!(result, Err(WebError::BadRequest(_))));
    }

    #[test]
    fn form_mentions_the_tag_to_link() {
        let form = CardForm {
            title: "Morning Mix".into(),
            playback_ref: "playlist_id:7".into(),
            uid: "04E1".into(),
            ..CardForm::default()
        };
        let html = new_card_page(form, None).render().unwrap();
        assert!(html.contains("04E1"), "{html}");
        assert!(html.contains("will be linked"), "{html}");
        assert!(html.contains(r#"name="uid" value="04E1""#), "{html}");
        assert!(html.contains(r#"href="/cards/new?uid=04E1""#), "{html}");
    }

    #[test]
    fn rejected_input_is_kept() {
        let form = CardForm {
            title: "\"Mix\"".into(),
            subtitle: "Side A".into(),
            image_url: "nope".into(),
            playback_ref: "playlist_id:7".into(),
            uid: String::new(),
        };
        let html = new_card_page(form, Some("Nope.")).render().unwrap();
        assert!(html.contains("alert-error") && html.contains("Nope."));
        assert!(html.contains(r#"value="&#34;Mix&#34;""#), "{html}");
        assert!(html.contains(r#"value="Side A""#), "{html}");
        assert!(html.contains(r#"value="nope""#), "{html}");
        assert!(!html.contains("will be linked"));
    }
}
