//! Cards: what the server stores about something to play.

use time::PrimitiveDateTime;
use uuid::{Uuid, fmt::Hyphenated};

use crate::lyrion::PlaybackRef;

/// Primary key of a card. Stored as hyphenated TEXT so the database stays readable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, sqlx::Type)]
#[sqlx(transparent)]
pub struct CardId(Hyphenated);

impl CardId {
    pub fn new() -> Self {
        Self(Uuid::new_v4().hyphenated())
    }

    pub fn as_uuid(&self) -> &Uuid {
        self.0.as_uuid()
    }
}

impl Default for CardId {
    fn default() -> Self {
        Self::new()
    }
}

impl From<Uuid> for CardId {
    fn from(uuid: Uuid) -> Self {
        Self(uuid.hyphenated())
    }
}

impl std::fmt::Display for CardId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

impl std::str::FromStr for CardId {
    type Err = uuid::Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        s.parse::<Uuid>().map(Self::from)
    }
}

/// Bundled images for cards without one of their own, see `assets/public/`.
pub(crate) const PLACEHOLDER_IMAGES: [&str; 2] =
    ["/card-placeholder-1.webp", "/card-placeholder-2.webp"];

/// The placeholder image for a card without an image. Derived from the id, so
/// a card always shows the same one and a grid of cards doesn't look all alike.
pub fn placeholder_image(id: &CardId) -> &'static str {
    let first_byte = id.as_uuid().as_bytes()[0];
    PLACEHOLDER_IMAGES[usize::from(first_byte) % PLACEHOLDER_IMAGES.len()]
}

/// URL of the card's stored cover, or of its placeholder. The URL changes with
/// the cover, so browsers can cache it for good.
fn image(id: &CardId, cover_version: Option<&str>) -> String {
    match cover_version {
        Some(version) => format!("/cards/{id}/cover?v={version}"),
        None => placeholder_image(id).to_owned(),
    }
}

/// A card: a title, subtitle and image, and what to play.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    pub id: CardId,
    pub title: String,
    pub subtitle: Option<String>,
    /// Where the cover comes from, see [`CoverSource`](super::CoverSource).
    pub image_url: Option<String>,
    /// Version of the stored cover; `None` if there is none.
    pub cover_version: Option<String>,
    /// What to play when one of the card's tags is put on a reader.
    pub playback_ref: PlaybackRef,
    /// UTC; set by the database on insert.
    pub created_at: PrimitiveDateTime,
}

impl Card {
    /// The card's image, or its placeholder.
    pub fn image(&self) -> String {
        image(&self.id, self.cover_version.as_deref())
    }

    /// The card should have a cover, but it couldn't be fetched (yet).
    pub fn cover_missing(&self) -> bool {
        self.image_url.is_some() && self.cover_version.is_none()
    }
}

/// A card as listed, with the number of linked tags.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardSummary {
    pub id: CardId,
    pub title: String,
    pub subtitle: Option<String>,
    /// Version of the stored cover; `None` if there is none.
    pub cover_version: Option<String>,
    pub tag_count: i64,
}

impl CardSummary {
    /// The card's image, or its placeholder.
    pub fn image(&self) -> String {
        image(&self.id, self.cover_version.as_deref())
    }
}

/// The card a tag is linked to, as far as needed to name it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Owner {
    pub id: CardId,
    pub title: String,
}

impl Owner {
    /// The card's page.
    pub fn url(&self) -> String {
        format!("/cards/{}", self.id)
    }
}

/// The values of a card that is about to be created.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewCard {
    pub title: String,
    pub subtitle: Option<String>,
    /// See [`Card::image_url`].
    pub image_url: Option<String>,
    pub playback_ref: PlaybackRef,
}

/// What a picker returns: something from the library to play, with the title,
/// subtitle and image a card copies from it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pick {
    pub playback_ref: PlaybackRef,
    pub title: String,
    pub subtitle: Option<String>,
    /// See [`Card::image_url`].
    pub image_url: Option<String>,
}

impl From<Pick> for NewCard {
    fn from(pick: Pick) -> Self {
        Self {
            title: pick.title,
            subtitle: pick.subtitle,
            image_url: pick.image_url,
            playback_ref: pick.playback_ref,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn id_round_trips_through_text() {
        let id = CardId::new();
        assert_eq!(id.to_string().parse::<CardId>().unwrap(), id);
        assert!("nope".parse::<CardId>().is_err());
    }

    fn id(s: &str) -> CardId {
        s.parse().unwrap()
    }

    #[test]
    fn placeholder_is_derived_from_the_id() {
        let even = id("00000000-0000-4000-8000-000000000001");
        let odd = id("01000000-0000-4000-8000-000000000001");
        assert_eq!(placeholder_image(&even), "/card-placeholder-1.webp");
        assert_eq!(placeholder_image(&odd), "/card-placeholder-2.webp");
        // Only the first byte counts.
        let even_too = id("02ffffff-ffff-4fff-bfff-ffffffffffff");
        assert_eq!(placeholder_image(&even_too), placeholder_image(&even));
    }

    #[test]
    fn image_falls_back_to_the_placeholder() {
        let mut card = CardSummary {
            id: id("01000000-0000-4000-8000-000000000001"),
            title: "Morning Mix".into(),
            subtitle: None,
            cover_version: None,
            tag_count: 0,
        };
        assert_eq!(card.image(), "/card-placeholder-2.webp");
        card.cover_version = Some("1f".into());
        assert_eq!(
            card.image(),
            "/cards/01000000-0000-4000-8000-000000000001/cover?v=1f"
        );
    }
}
