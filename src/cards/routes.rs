use std::time::Instant;

use actix_web::{
    CustomizeResponder, Either, HttpRequest, HttpResponse, Responder,
    http::{StatusCode, header},
    web::{self, Data, Form, Path, Query, Redirect, ServiceConfig},
};
use serde::Deserialize;

use super::{
    Card, CardId, Cards, Cover, CoverSource, Covers, Pick, TagUid,
    card::{PLACEHOLDER_IMAGES, placeholder_image},
    form::{CardForm, MAX_TITLE_CHARS},
    notice::{Done, DoneQuery},
    on_readers::{TagOnReader, tags_on_readers},
    templates::{
        CardPage, CardTags, CardTagsPartial, CardsPage, LinkTagPage, NewCardPage, PickTarget,
        PickerPage, UnknownTagsPartial, new_card_picker_url,
    },
};
use crate::{
    assets::is_fresh,
    error::WebError,
    i18n::{I18n, Msg},
    lyrion::{CoverId, LyrionApi, LyrionClient, PlaybackRef},
    reader::{LiveReaders, Readers},
    routes::Page,
};

/// Unknown tags on readers right now.
async fn unknown_tags(
    cards: &Cards,
    readers: &Readers,
    live: &LiveReaders,
) -> Result<Vec<TagOnReader>, WebError> {
    let mut tags = tags_on_readers(readers, live, cards, Instant::now()).await?;
    tags.retain(|tag| tag.owner.is_none());
    Ok(tags)
}

async fn index(
    i18n: I18n,
    query: Query<DoneQuery>,
    cards: Data<Cards>,
    readers: Data<Readers>,
    live: Data<LiveReaders>,
) -> Result<CardsPage, WebError> {
    let notice = match query.done() {
        Some(Done::Deleted) => Some(i18n.t("notice-deleted")),
        _ => None,
    };
    Ok(CardsPage {
        version: env!("CARGO_PKG_VERSION"),
        current_page: Page::Cards,
        i18n,
        notice,
        unknown_tags: unknown_tags(&cards, &readers, &live).await?,
        cards: cards.list().await?,
    })
}

/// htmx partial: the unknown tags banner of the cards page.
async fn show_unknown_tags(
    i18n: I18n,
    cards: Data<Cards>,
    readers: Data<Readers>,
    live: Data<LiveReaders>,
) -> Result<UnknownTagsPartial, WebError> {
    Ok(UnknownTagsPartial {
        i18n,
        unknown_tags: unknown_tags(&cards, &readers, &live).await?,
    })
}

/// Choose an existing card for a tag.
async fn link_tag_page(
    i18n: I18n,
    uid: Path<String>,
    cards: Data<Cards>,
) -> Result<LinkTagPage, WebError> {
    Ok(LinkTagPage {
        version: env!("CARGO_PKG_VERSION"),
        current_page: Page::Cards,
        i18n,
        uid: parse_uid(&uid)?,
        cards: cards.list().await?,
    })
}

#[derive(Debug, Deserialize)]
struct LinkToCardForm {
    card_id: String,
}

/// Link a tag to the chosen card and open it.
async fn link_tag_to_card(
    uid: Path<String>,
    form: Form<LinkToCardForm>,
    cards: Data<Cards>,
) -> Result<Redirect, WebError> {
    let uid = parse_uid(&uid)?;
    let id = parse_id(&form.card_id)?;
    if !cards.link(id, &uid).await? {
        return Err(WebError::NotFound);
    }
    Ok(Redirect::to(Done::Linked.url(&format!("/cards/{id}"))).see_other())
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

/// An image for a pick that comes without one: the artwork of what it plays.
/// `None` if there is none, or if Lyrion can't be queried.
async fn find_image<L: LyrionApi>(lyrion: &L, playback: &PlaybackRef) -> Option<String> {
    // The client already logs the error in its span.
    let cover = lyrion.find_cover(playback).await.ok()??;
    Some(CoverSource::Lyrion(cover).to_string())
}

async fn picker_page<L: LyrionApi>(
    i18n: I18n,
    lyrion: &L,
    heading: Msg,
    cancel_url: String,
    retry_url: String,
    target: PickTarget,
) -> PickerPage {
    let picks = playlist_picks(lyrion).await;
    PickerPage {
        version: env!("CARGO_PKG_VERSION"),
        current_page: Page::Cards,
        i18n,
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
    i18n: I18n,
    query: Query<UidQuery>,
    lyrion: Data<L>,
) -> Result<PickerPage, WebError> {
    let uid = query.parse()?;
    let url = new_card_picker_url(uid.as_ref());
    Ok(picker_page(
        i18n,
        lyrion.get_ref(),
        Msg("picker-new-card"),
        "/cards/".into(),
        url,
        PickTarget::NewCard { uid },
    )
    .await)
}

fn new_card_page(i18n: I18n, form: CardForm, error: Option<Msg>) -> NewCardPage {
    // An invalid UID is reported on save; until then, the picker drops it.
    let uid = form.validate_uid().ok().flatten();
    NewCardPage {
        version: env!("CARGO_PKG_VERSION"),
        current_page: Page::Cards,
        i18n,
        picker_url: new_card_picker_url(uid.as_ref()),
        preview: form
            .preview_url()
            .unwrap_or_else(|| PLACEHOLDER_IMAGES[0].to_owned()),
        form,
        error,
        placeholder: PLACEHOLDER_IMAGES[0],
        max_title_chars: MAX_TITLE_CHARS,
    }
}

/// Step 2 of creating a card: check the values copied from the pick.
async fn new_card_form<L: LyrionApi>(
    i18n: I18n,
    form: Query<CardForm>,
    lyrion: Data<L>,
) -> Either<NewCardPage, Redirect> {
    let mut form = form.into_inner();
    if form.playback_ref.trim().is_empty() {
        // Nothing picked yet.
        let uid = form.validate_uid().ok().flatten();
        return Either::Right(Redirect::to(new_card_picker_url(uid.as_ref())).see_other());
    }
    if form.image_url.trim().is_empty() {
        let playback = PlaybackRef::new(form.playback_ref.trim());
        form.image_url = find_image(lyrion.get_ref(), &playback)
            .await
            .unwrap_or_default();
    }
    Either::Left(new_card_page(i18n, form, None))
}

/// Create a card and open it. Invalid input gets the form back, prefilled
/// and with an error message.
async fn create_card(
    i18n: I18n,
    form: Form<CardForm>,
    cards: Data<Cards>,
    covers: Data<Covers>,
) -> Result<Either<Redirect, CustomizeResponder<NewCardPage>>, WebError> {
    let form = form.into_inner();
    let (card, uid) = match form.validate_new() {
        Ok(valid) => valid,
        Err(error) => {
            return Ok(Either::Right(
                new_card_page(i18n, form, Some(error))
                    .customize()
                    .with_status(StatusCode::UNPROCESSABLE_ENTITY),
            ));
        }
    };
    let id = cards.create(card, uid.as_ref()).await?;
    covers.fetch_for(id).await?;
    Ok(Either::Left(
        Redirect::to(Done::Created.url(&format!("/cards/{id}"))).see_other(),
    ))
}

fn parse_id(id: &str) -> Result<CardId, WebError> {
    // A malformed id can't belong to any card.
    id.parse().map_err(|_| WebError::NotFound)
}

async fn find_card(cards: &Cards, id: &str) -> Result<Card, WebError> {
    cards.get(parse_id(id)?).await?.ok_or(WebError::NotFound)
}

/// The tags section of a card's page.
async fn card_tags(
    card_id: CardId,
    cards: &Cards,
    readers: &Readers,
    live: &LiveReaders,
) -> Result<CardTags, WebError> {
    let linked = cards.tags(card_id).await?;
    let on_readers = tags_on_readers(readers, live, cards, Instant::now()).await?;
    Ok(CardTags::new(card_id, linked, on_readers))
}

fn card_page(
    i18n: I18n,
    card: Card,
    form: CardForm,
    error: Option<Msg>,
    tags: CardTags,
    notice: Option<String>,
) -> CardPage {
    let placeholder = placeholder_image(&card.id);
    let preview = if form.image_url.trim() == card.image_url.as_deref().unwrap_or_default() {
        card.image()
    } else {
        form.preview_url().unwrap_or_else(|| placeholder.to_owned())
    };
    CardPage {
        version: env!("CARGO_PKG_VERSION"),
        current_page: Page::Cards,
        i18n,
        preview,
        placeholder,
        card,
        form,
        error,
        tags,
        max_title_chars: MAX_TITLE_CHARS,
        notice,
    }
}

/// The message for what just happened to a card.
fn card_notice(i18n: &I18n, done: Done, card: &Card, tags: &CardTags) -> Option<String> {
    Some(match done {
        Done::Created => match tags.linked.as_slice() {
            [tag] => i18n.t_args("notice-created-linked", &[("uid", tag.uid.as_str().into())]),
            _ => i18n.t("notice-created"),
        },
        Done::Saved => i18n.t("notice-saved"),
        Done::PlaylistChanged => i18n.t_args(
            "notice-playlist-changed",
            &[("card", card.title.as_str().into())],
        ),
        Done::Linked => i18n.t("notice-linked"),
        Done::Deleted => return None,
    })
}

/// A card's page: edit it, change what it plays, delete it.
async fn show_card(
    i18n: I18n,
    id: Path<String>,
    query: Query<DoneQuery>,
    cards: Data<Cards>,
    readers: Data<Readers>,
    live: Data<LiveReaders>,
) -> Result<CardPage, WebError> {
    let card = find_card(&cards, &id).await?;
    let form = CardForm::from_card(&card);
    let tags = card_tags(card.id, &cards, &readers, &live).await?;
    let notice = query
        .done()
        .and_then(|done| card_notice(&i18n, done, &card, &tags));
    Ok(card_page(i18n, card, form, None, tags, notice))
}

/// Save a card's title, subtitle and image, then show it again. Invalid input
/// gets the form back, prefilled and with an error message.
async fn update_card(
    i18n: I18n,
    id: Path<String>,
    form: Form<CardForm>,
    cards: Data<Cards>,
    covers: Data<Covers>,
    readers: Data<Readers>,
    live: Data<LiveReaders>,
) -> Result<Either<Redirect, CustomizeResponder<CardPage>>, WebError> {
    let card = find_card(&cards, &id).await?;
    let form = form.into_inner();
    let details = match form.validate_details() {
        Ok(details) => details,
        Err(error) => {
            let tags = card_tags(card.id, &cards, &readers, &live).await?;
            let page = card_page(i18n, card, form, Some(error), tags, None);
            return Ok(Either::Right(
                page.customize()
                    .with_status(StatusCode::UNPROCESSABLE_ENTITY),
            ));
        }
    };
    let updated = cards
        .update_details(card.id, details.title, details.subtitle, details.image_url)
        .await?;
    if !updated {
        return Err(WebError::NotFound);
    }
    covers.fetch_for(card.id).await?;
    Ok(Either::Left(
        Redirect::to(Done::Saved.url(&format!("/cards/{}", card.id))).see_other(),
    ))
}

/// Choose another playlist for a card.
async fn card_picker<L: LyrionApi>(
    i18n: I18n,
    id: Path<String>,
    cards: Data<Cards>,
    lyrion: Data<L>,
) -> Result<PickerPage, WebError> {
    let card = find_card(&cards, &id).await?;
    Ok(picker_page(
        i18n,
        lyrion.get_ref(),
        Msg("picker-change"),
        format!("/cards/{}", card.id),
        format!("/cards/{}/playlist", card.id),
        PickTarget::Card(card.id),
    )
    .await)
}

/// Play the pick instead. Title, subtitle and image are overwritten with
/// the pick's.
async fn update_playback<L: LyrionApi>(
    id: Path<String>,
    form: Form<CardForm>,
    cards: Data<Cards>,
    covers: Data<Covers>,
    lyrion: Data<L>,
) -> Result<Redirect, WebError> {
    let id = parse_id(&id)?;
    // The picker submits these from hidden fields; anything invalid is a bug
    // or a tampered request, not something to correct in a form.
    let mut pick = form
        .validate_pick()
        .map_err(|error| WebError::BadRequest(error.0))?;
    if pick.image_url.is_none() {
        pick.image_url = find_image(lyrion.get_ref(), &pick.playback_ref).await;
    }
    if !cards.update_playback(id, pick).await? {
        return Err(WebError::NotFound);
    }
    covers.fetch_for(id).await?;
    Ok(Redirect::to(Done::PlaylistChanged.url(&format!("/cards/{id}"))).see_other())
}

/// Lyrion artwork, to preview it before a card with it is saved.
async fn show_artwork(id: Path<String>, covers: Data<Covers>) -> Result<HttpResponse, WebError> {
    let id = CoverId::new(&id).ok_or(WebError::NotFound)?;
    let cover = covers.preview(id).await.ok_or(WebError::NotFound)?;
    Ok(HttpResponse::Ok()
        .insert_header((header::CONTENT_TYPE, Cover::CONTENT_TYPE))
        .insert_header((header::CACHE_CONTROL, "private, max-age=3600"))
        .body(cover.image))
}

/// The `?v=` of a cover URL, see [`Card::image`].
#[derive(Debug, Default, Deserialize)]
struct CoverQuery {
    #[serde(default)]
    v: String,
}

/// A card's stored cover. Cards without one have a placeholder elsewhere, so
/// this is a 404 for them.
async fn show_cover(
    req: HttpRequest,
    id: Path<String>,
    query: Query<CoverQuery>,
    cards: Data<Cards>,
) -> Result<HttpResponse, WebError> {
    let cover = cards
        .cover(parse_id(&id)?)
        .await?
        .ok_or(WebError::NotFound)?;
    let etag = format!("\"{}\"", cover.version);
    // A URL with the version never gets another image. Without it (or with an
    // outdated one), the browser has to ask every time.
    let cache_control = if query.v == cover.version {
        "public, max-age=31536000, immutable"
    } else {
        "no-cache"
    };
    let fresh = is_fresh(&req, &etag);
    let mut res = if fresh {
        HttpResponse::NotModified()
    } else {
        HttpResponse::Ok()
    };
    res.insert_header((header::ETAG, etag))
        .insert_header((header::CACHE_CONTROL, cache_control));
    Ok(if fresh {
        res.finish()
    } else {
        res.insert_header((header::CONTENT_TYPE, Cover::CONTENT_TYPE))
            .body(cover.image)
    })
}

/// Delete a card, then have htmx go to the list. Its tags become unknown.
/// Succeeds if the card is already gone, e.g. deleted in another tab.
async fn delete_card(id: Path<String>, cards: Data<Cards>) -> Result<HttpResponse, WebError> {
    cards.delete(parse_id(&id)?).await?;
    // Not a 303: htmx would follow it and swap the list into the button.
    Ok(HttpResponse::NoContent()
        .insert_header(("HX-Redirect", Done::Deleted.url("/cards/")))
        .finish())
}

/// htmx partial: the tags section of a card's page.
async fn show_card_tags(
    i18n: I18n,
    id: Path<String>,
    cards: Data<Cards>,
    readers: Data<Readers>,
    live: Data<LiveReaders>,
) -> Result<CardTagsPartial, WebError> {
    let card = find_card(&cards, &id).await?;
    Ok(CardTagsPartial {
        tags: card_tags(card.id, &cards, &readers, &live).await?,
        notice: None,
        i18n,
    })
}

#[derive(Debug, Deserialize)]
struct LinkForm {
    uid: String,
}

fn parse_uid(uid: &str) -> Result<TagUid, WebError> {
    uid.parse()
        .map_err(|_| WebError::BadRequest("invalid tag UID"))
}

/// Link a tag to the card, moving it from another card if necessary.
/// Responds with the updated tags section.
async fn link_tag(
    i18n: I18n,
    id: Path<String>,
    form: Form<LinkForm>,
    cards: Data<Cards>,
    readers: Data<Readers>,
    live: Data<LiveReaders>,
) -> Result<CardTagsPartial, WebError> {
    let card = find_card(&cards, &id).await?;
    let uid = parse_uid(&form.uid)?;
    let previous = cards.find_by_uid(&uid).await?;
    if !cards.link(card.id, &uid).await? {
        // Deleted meanwhile.
        return Err(WebError::NotFound);
    }
    let notice = match previous {
        None => i18n.t_args("notice-tag-linked", &[("uid", uid.as_str().into())]),
        Some(previous) if previous.id == card.id => {
            i18n.t_args("notice-tag-already-linked", &[("uid", uid.as_str().into())])
        }
        Some(previous) => i18n.t_args(
            "notice-tag-moved",
            &[
                ("uid", uid.as_str().into()),
                ("card", previous.title.into()),
            ],
        ),
    };
    Ok(CardTagsPartial {
        tags: card_tags(card.id, &cards, &readers, &live).await?,
        notice: Some(notice),
        i18n,
    })
}

/// Unlink a tag from the card. Responds with the updated tags section.
/// Succeeds if the tag isn't linked to it (anymore).
async fn unlink_tag(
    i18n: I18n,
    path: Path<(String, String)>,
    cards: Data<Cards>,
    readers: Data<Readers>,
    live: Data<LiveReaders>,
) -> Result<CardTagsPartial, WebError> {
    let (id, uid) = path.into_inner();
    let card = find_card(&cards, &id).await?;
    let uid = parse_uid(&uid)?;
    let unlinked = cards.unlink(card.id, &uid).await?;
    Ok(CardTagsPartial {
        tags: card_tags(card.id, &cards, &readers, &live).await?,
        notice: unlinked
            .then(|| i18n.t_args("notice-tag-unlinked", &[("uid", uid.as_str().into())])),
        i18n,
    })
}

pub fn init_routes(config: &mut ServiceConfig) {
    config
        .route("/cards", web::post().to(create_card))
        // Where switching the language on a rejected new card leads.
        .route("/cards", web::get().to(async || Redirect::to("/cards/")))
        .service(
            web::scope("/cards")
                .route("/", web::get().to(index))
                // Before `/{id}`, which would match them too.
                .route("/new", web::get().to(new_card_picker::<LyrionClient>))
                .route("/new/form", web::get().to(new_card_form::<LyrionClient>))
                .route("/artwork/{id}", web::get().to(show_artwork))
                .route("/unknown-tags", web::get().to(show_unknown_tags))
                .route("/link/{uid}", web::get().to(link_tag_page))
                .route("/link/{uid}", web::post().to(link_tag_to_card))
                .route("/{id}", web::get().to(show_card))
                .route("/{id}", web::post().to(update_card))
                .route("/{id}", web::delete().to(delete_card))
                .route("/{id}/cover", web::get().to(show_cover))
                .route("/{id}/playlist", web::get().to(card_picker::<LyrionClient>))
                .route(
                    "/{id}/playback",
                    web::post().to(update_playback::<LyrionClient>),
                )
                .route("/{id}/tags", web::get().to(show_card_tags))
                .route("/{id}/tags", web::post().to(link_tag))
                .route("/{id}/tags/{uid}", web::delete().to(unlink_tag)),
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
        new_card_picker(I18n::default(), query, Data::new(lyrion))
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
        let result = new_card_picker(I18n::default(), query, Data::new(MockLyrionApi::new())).await;
        assert!(matches!(result, Err(WebError::BadRequest(_))));
    }

    #[tokio::test]
    async fn card_picker_posts_the_pick_to_the_card() {
        let mut lyrion = MockLyrionApi::new();
        lyrion.expect_playlists().returning(|| {
            Box::pin(ready(Ok(vec![Playlist {
                id: 3,
                name: "Bedtime Story 3".into(),
            }])))
        });
        let id = CardId::new();

        let html = picker_page(
            I18n::default(),
            &lyrion,
            Msg("picker-change"),
            String::new(),
            String::new(),
            PickTarget::Card(id),
        )
        .await
        .render()
        .unwrap();

        assert!(
            html.contains(&format!(r#"action="/cards/{id}/playback""#)),
            "{html}"
        );
        assert!(html.contains(r#"name="playback_ref" value="playlist_id:3""#));
        assert!(html.contains(r#"name="title" value="Bedtime Story 3""#));
        assert!(!html.contains("/cards/new/form"));
    }

    #[test]
    fn form_mentions_the_tag_to_link() {
        let form = CardForm {
            title: "Morning Mix".into(),
            playback_ref: "playlist_id:7".into(),
            uid: "04E1".into(),
            ..CardForm::default()
        };
        let html = new_card_page(I18n::default(), form, None).render().unwrap();
        assert!(html.contains("04E1"), "{html}");
        assert!(html.contains("will be linked"), "{html}");
        assert!(html.contains(r#"name="uid" value="04E1""#), "{html}");
        assert!(html.contains(r#"href="/cards/new?uid=04E1""#), "{html}");
    }

    #[tokio::test]
    async fn delete_confirmation_counts_tags() {
        let cards = Cards::new({
            let pool = sqlx::sqlite::SqlitePoolOptions::new()
                .max_connections(1)
                .connect("sqlite::memory:")
                .await
                .unwrap();
            sqlx::migrate!("./migrations").run(&pool).await.unwrap();
            pool
        });
        let card = crate::cards::NewCard {
            title: "Morning Mix".into(),
            subtitle: None,
            image_url: None,
            playback_ref: PlaybackRef::playlist(7),
        };
        let id = cards.create(card, None).await.unwrap();
        let confirmation = async || {
            let card = cards.get(id).await.unwrap().unwrap();
            let form = CardForm::from_card(&card);
            let tags = CardTags::new(id, cards.tags(id).await.unwrap(), vec![]);
            let html = card_page(I18n::default(), card, form, None, tags, None)
                .render()
                .unwrap();
            let (_, rest) = html.split_once("hx-confirm=\"").unwrap();
            rest.split_once('"').unwrap().0.to_owned()
        };

        assert_eq!(confirmation().await, "Delete this card?");
        cards.link(id, &"01".parse().unwrap()).await.unwrap();
        assert_eq!(
            confirmation().await,
            "Delete this card? 1 linked tag will be unlinked."
        );
        cards.link(id, &"02".parse().unwrap()).await.unwrap();
        assert_eq!(
            confirmation().await,
            "Delete this card? 2 linked tags will be unlinked."
        );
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
        let html = new_card_page(I18n::default(), form, Some(Msg("card-title-too-long")))
            .render()
            .unwrap();
        assert!(html.contains("alert-error") && html.contains("The title is too long."));
        assert!(html.contains(r#"value="&#34;Mix&#34;""#), "{html}");
        assert!(html.contains(r#"value="Side A""#), "{html}");
        assert!(html.contains(r#"value="nope""#), "{html}");
        assert!(!html.contains("will be linked"));
    }
}
