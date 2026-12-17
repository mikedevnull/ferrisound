use actix_web::{
    CustomizeResponder, Either, HttpResponse, Responder,
    http::{
        StatusCode,
        header::{CACHE_CONTROL, HeaderValue},
    },
    web::{self, Data, Form, Path, Redirect, ServiceConfig},
};
use std::time::Instant;

use serde::Deserialize;

use super::{
    live::{LiveReaders, LiveState},
    store::{Reader, ReaderId, Readers},
    templates::{
        ConfigureReaderPage, NewReaderPage, ReaderCreatedPage, ReaderIndexPage, ReaderPartial,
        ReaderState, ReaderView,
    },
};
use crate::{
    cards::Cards,
    error::WebError,
    i18n::{I18n, Msg},
    lyrion::{LyrionApi, LyrionClient, Player, PlayerId},
    playback::Playback,
    routes::Page,
};

const MAX_LABEL_CHARS: usize = 64;

/// Fields of the "Add reader" and "Configure reader" forms, as submitted.
#[derive(Debug, Default, Deserialize)]
pub struct ReaderForm {
    pub label: String,
    /// Missing if no player was chosen: browsers submit neither the placeholder
    /// nor a disabled field.
    #[serde(default)]
    pub player_id: String,
}

impl ReaderForm {
    /// The trimmed label, or a message for the user.
    fn validate_label(&self) -> Result<&str, Msg> {
        let label = self.label.trim();
        if label.is_empty() {
            return Err(Msg("reader-name-required"));
        }
        if label.chars().count() > MAX_LABEL_CHARS {
            return Err(Msg("reader-name-too-long"));
        }
        Ok(label)
    }

    /// The trimmed label and the player, or a message for the user.
    fn validate(&self) -> Result<(&str, PlayerId), Msg> {
        let label = self.validate_label()?;
        if self.player_id.is_empty() {
            return Err(Msg("reader-player-required"));
        }
        Ok((label, PlayerId::new(&self.player_id)))
    }
}

/// What to show for a reader, given its last report (if any since the server started).
async fn reader_state(
    live: Option<LiveState>,
    cards: &Cards,
    now: Instant,
) -> Result<ReaderState, WebError> {
    let Some(live) = live else {
        return Ok(ReaderState::Offline { last_seen: None });
    };
    if !live.is_online(now) {
        let elapsed = now.saturating_duration_since(live.last_seen);
        return Ok(ReaderState::Offline {
            last_seen: Some(elapsed),
        });
    }
    let Some(uid) = live.tag else {
        return Ok(ReaderState::Idle);
    };
    Ok(match cards.find_by_uid(&uid).await? {
        Some(card) => ReaderState::Active {
            image_url: card.image(),
            title: card.title,
            subtitle: card.subtitle.unwrap_or_default(),
            uid: uid.to_string(),
        },
        None => ReaderState::UnknownTag {
            uid: uid.to_string(),
        },
    })
}

async fn reader_view(
    reader: Reader,
    live: &LiveReaders,
    cards: &Cards,
    now: Instant,
) -> Result<ReaderView, WebError> {
    let state = reader_state(live.get(reader.id), cards, now).await?;
    Ok(ReaderView::new(reader, state))
}

/// All readers. Also served as the site's start page.
pub async fn index(
    i18n: I18n,
    readers: Data<Readers>,
    live: Data<LiveReaders>,
    cards: Data<Cards>,
) -> Result<ReaderIndexPage, WebError> {
    let now = Instant::now();
    let mut views = Vec::new();
    for reader in readers.list().await? {
        views.push(reader_view(reader, &live, &cards, now).await?);
    }
    Ok(ReaderIndexPage {
        version: env!("CARGO_PKG_VERSION"),
        current_page: Page::Reader,
        i18n,
        readers: views,
    })
}

/// Form for adding a reader. Still renders if Lyrion is unreachable, with
/// a notice instead of the player list.
async fn new_reader<L: LyrionApi>(i18n: I18n, lyrion: Data<L>) -> NewReaderPage {
    new_reader_page(i18n, lyrion.get_ref(), ReaderForm::default(), None).await
}

/// Lyrion's players sorted by name, or `None` if it can't be queried.
async fn sorted_players<L: LyrionApi>(lyrion: &L) -> Option<Vec<Player>> {
    // The client already logs the error in its span.
    let mut players = lyrion.players().await.ok()?;
    players.sort_by_cached_key(|player| player.name.to_lowercase());
    Some(players)
}

async fn new_reader_page<L: LyrionApi>(
    i18n: I18n,
    lyrion: &L,
    form: ReaderForm,
    error: Option<Msg>,
) -> NewReaderPage {
    let players = sorted_players(lyrion).await;
    NewReaderPage {
        version: env!("CARGO_PKG_VERSION"),
        current_page: Page::Reader,
        i18n,
        lyrion_unavailable: players.is_none(),
        players: players.unwrap_or_default(),
        form,
        error,
        max_label_chars: MAX_LABEL_CHARS,
    }
}

/// Add a reader and show its token, which can't be retrieved afterwards.
/// Invalid input gets the form back, prefilled and with an error message.
async fn create_reader<L: LyrionApi>(
    i18n: I18n,
    form: Form<ReaderForm>,
    readers: Data<Readers>,
    lyrion: Data<L>,
) -> Result<
    Either<CustomizeResponder<ReaderCreatedPage>, CustomizeResponder<NewReaderPage>>,
    WebError,
> {
    let form = form.into_inner();
    let (label, player_id) = match form.validate() {
        Ok(valid) => valid,
        Err(error) => {
            let page = new_reader_page(i18n, lyrion.get_ref(), form, Some(error)).await;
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
        i18n,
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

fn parse_id(id: &str) -> Result<ReaderId, WebError> {
    // A malformed id can't belong to any reader.
    id.parse().map_err(|_| WebError::NotFound)
}

async fn find_reader(readers: &Readers, id: &str) -> Result<Reader, WebError> {
    readers.get(parse_id(id)?).await?.ok_or(WebError::NotFound)
}

/// Form for renaming a reader, changing its player, or deleting it.
async fn configure_reader<L: LyrionApi>(
    i18n: I18n,
    id: Path<String>,
    readers: Data<Readers>,
    lyrion: Data<L>,
) -> Result<ConfigureReaderPage, WebError> {
    let reader = find_reader(&readers, &id).await?;
    let form = ReaderForm {
        label: reader.label.clone(),
        player_id: reader.player_id.to_string(),
    };
    Ok(configure_reader_page(i18n, lyrion.get_ref(), reader, form, None).await)
}

async fn configure_reader_page<L: LyrionApi>(
    i18n: I18n,
    lyrion: &L,
    reader: Reader,
    mut form: ReaderForm,
    error: Option<Msg>,
) -> ConfigureReaderPage {
    let players = sorted_players(lyrion).await;
    // Without Lyrion the player can't be changed, so show the one that stays.
    if players.is_none() || form.player_id.is_empty() {
        form.player_id = reader.player_id.to_string();
    }
    ConfigureReaderPage {
        version: env!("CARGO_PKG_VERSION"),
        current_page: Page::Reader,
        i18n,
        reader,
        lyrion_unavailable: players.is_none(),
        players: players.unwrap_or_default(),
        form,
        error,
        max_label_chars: MAX_LABEL_CHARS,
    }
}

/// Save a reader's name and player, then go back to the list. The player is
/// kept if none was submitted, which is the case while Lyrion is unreachable.
async fn update_reader<L: LyrionApi>(
    i18n: I18n,
    id: Path<String>,
    form: Form<ReaderForm>,
    readers: Data<Readers>,
    lyrion: Data<L>,
) -> Result<Either<Redirect, CustomizeResponder<ConfigureReaderPage>>, WebError> {
    let reader = find_reader(&readers, &id).await?;
    let form = form.into_inner();
    let label = match form.validate_label() {
        Ok(label) => label,
        Err(error) => {
            let page =
                configure_reader_page(i18n, lyrion.get_ref(), reader, form, Some(error)).await;
            return Ok(Either::Right(
                page.customize()
                    .with_status(StatusCode::UNPROCESSABLE_ENTITY),
            ));
        }
    };
    let player_id = if form.player_id.is_empty() {
        reader.player_id
    } else {
        PlayerId::new(&form.player_id)
    };
    if !readers.configure(reader.id, label, &player_id).await? {
        return Err(WebError::NotFound);
    }
    Ok(Either::Left(Redirect::to("/readers/").see_other()))
}

/// Delete a reader, then have htmx go back to the list. Succeeds if the reader
/// is already gone, e.g. deleted in another tab.
async fn delete_reader(
    id: Path<String>,
    readers: Data<Readers>,
    live: Data<LiveReaders>,
    playback: Data<Playback>,
) -> Result<HttpResponse, WebError> {
    let id = parse_id(&id)?;
    readers.delete(id).await?;
    live.remove(id);
    playback.forget(id);
    // Not a 303: htmx would follow it and swap the list into the button.
    Ok(HttpResponse::NoContent()
        .insert_header(("HX-Redirect", "/readers/"))
        .finish())
}

/// htmx partial: a single reader's status, for swapping into `#reader-{id}`.
async fn reader_status(
    i18n: I18n,
    id: Path<String>,
    readers: Data<Readers>,
    live: Data<LiveReaders>,
    cards: Data<Cards>,
) -> Result<ReaderPartial, WebError> {
    let reader = find_reader(&readers, &id).await?;
    Ok(ReaderPartial {
        i18n,
        reader: reader_view(reader, &live, &cards, Instant::now()).await?,
    })
}

pub fn init_routes(config: &mut ServiceConfig) {
    config.service(
        web::scope("/readers")
            .route("/", web::get().to(index))
            .route("/", web::post().to(create_reader::<LyrionClient>))
            // Before `/{id}`, which would match it too.
            .route("/new", web::get().to(new_reader::<LyrionClient>))
            .route("/{id}", web::get().to(configure_reader::<LyrionClient>))
            .route("/{id}", web::post().to(update_reader::<LyrionClient>))
            .route("/{id}", web::delete().to(delete_reader))
            .route("/{id}/status", web::get().to(reader_status)),
    );
}

#[cfg(test)]
mod tests {
    use std::future::ready;

    use askama::Template;

    use super::*;
    use crate::{
        cards::NewCard,
        lyrion::{LyrionClientError, MockLyrionApi, PlaybackRef, Player, PlayerId},
    };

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
        new_reader(I18n::default(), Data::new(lyrion))
            .await
            .render()
            .unwrap()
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
        let form = ReaderForm {
            label: "\"Den\"".into(),
            player_id: "bb:bb".into(),
        };

        let html = new_reader_page(
            I18n::default(),
            &lyrion,
            form,
            Some(Msg("reader-name-too-long")),
        )
        .await
        .render()
        .unwrap();

        assert!(html.contains("alert-error") && html.contains("The name is too long."));
        assert!(html.contains(r#"value="&#34;Den&#34;""#), "{html}");
        assert!(html.contains(r#"<option value="bb:bb" selected>"#));
        assert!(html.contains(r#"<option value="aa:aa">"#));
    }

    #[test]
    fn validates_form() {
        let validate = |label: &str, player_id: &str| {
            let form = ReaderForm {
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

    async fn render_configure(
        players: Result<Vec<Player>, LyrionClientError>,
        player_id: &str,
        submitted_player_id: &str,
    ) -> String {
        let mut lyrion = MockLyrionApi::new();
        lyrion
            .expect_players()
            .return_once(|| Box::pin(ready(players)));
        let reader = Reader {
            id: ReaderId::new(),
            label: "Den".into(),
            player_id: PlayerId::new(player_id),
        };
        let form = ReaderForm {
            label: "New name".into(),
            player_id: submitted_player_id.into(),
        };
        configure_reader_page(I18n::default(), &lyrion, reader, form, None)
            .await
            .render()
            .unwrap()
    }

    async fn cards_with_morning_mix() -> Cards {
        let pool = sqlx::sqlite::SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        sqlx::migrate!("./migrations").run(&pool).await.unwrap();
        let cards = Cards::new(pool);
        let card = NewCard {
            title: "Morning Mix".into(),
            subtitle: Some("Side A".into()),
            image_url: None,
            playback_ref: PlaybackRef::new("playlist_id:7"),
        };
        cards
            .create(card, Some(&"04E1".parse().unwrap()))
            .await
            .unwrap();
        cards
    }

    #[tokio::test]
    async fn reader_state_from_live_state() {
        let cards = cards_with_morning_mix().await;
        let now = Instant::now();
        let live = |tag: Option<&str>, ago_secs: u64| {
            Some(LiveState {
                tag: tag.map(|t| t.parse().unwrap()),
                last_seen: now - std::time::Duration::from_secs(ago_secs),
            })
        };
        let state = async |live| reader_state(live, &cards, now).await.unwrap();

        assert!(matches!(
            state(None).await,
            ReaderState::Offline { last_seen: None }
        ));
        assert!(matches!(
            state(live(Some("04E1"), 300)).await,
            ReaderState::Offline { last_seen: Some(s) } if s.as_secs() == 300
        ));
        assert!(matches!(state(live(None, 0)).await, ReaderState::Idle));
        assert!(matches!(
            state(live(Some("04E1"), 10)).await,
            ReaderState::Active { title, subtitle, image_url, uid }
                if title == "Morning Mix" && subtitle == "Side A" && uid == "04E1"
                    && image_url.starts_with("/card-placeholder-")
        ));
        assert!(matches!(
            state(live(Some("FF"), 10)).await,
            ReaderState::UnknownTag { uid } if uid == "FF"
        ));
    }

    #[tokio::test]
    async fn configure_preselects_player() {
        let players = vec![
            player("aa:aa", "Kitchen", true),
            player("bb:bb", "Living room", true),
        ];
        let html = render_configure(Ok(players), "bb:bb", "bb:bb").await;

        assert!(html.contains(r#"value="New name""#), "{html}");
        assert!(html.contains(r#"<option value="bb:bb" selected>Living room</option>"#));
        assert!(html.contains(r#"<option value="aa:aa">Kitchen</option>"#));
        assert!(!html.contains("not known to Lyrion"));
        assert!(!html.contains("disabled"));
        assert!(!html.contains("alert-warning"));
    }

    #[tokio::test]
    async fn configure_keeps_player_lyrion_does_not_list() {
        let players = vec![player("aa:aa", "Kitchen", true)];
        let html = render_configure(Ok(players), "bb:bb", "bb:bb").await;

        assert!(
            html.contains(r#"<option value="bb:bb" selected>bb:bb (not known to Lyrion)</option>"#),
            "{html}"
        );
        assert!(html.contains(r#"<option value="aa:aa">Kitchen</option>"#));
        assert!(!html.contains("disabled"));
    }

    #[tokio::test]
    async fn configure_without_lyrion_only_locks_player() {
        let error = LyrionClientError::MissingResult;
        // A player submitted before Lyrion went away isn't shown as chosen.
        let html = render_configure(Err(error), "bb:bb", "aa:aa").await;

        assert!(html.contains("alert-warning"));
        assert!(
            html.contains(r#"<option value="bb:bb" selected>bb:bb</option>"#),
            "{html}"
        );
        assert_eq!(html.matches("disabled").count(), 1, "only the player");
    }
}
