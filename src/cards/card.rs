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

/// A card: a title, subtitle and image, and what to play.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    pub id: CardId,
    pub title: String,
    pub subtitle: Option<String>,
    /// Absolute URL or site-relative path to the cover image.
    pub image_url: Option<String>,
    /// What to play when one of the card's tags is put on a reader.
    pub playback_ref: PlaybackRef,
    /// UTC; set by the database on insert.
    pub created_at: PrimitiveDateTime,
}

/// A card as listed, with the number of linked tags.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardSummary {
    pub id: CardId,
    pub title: String,
    pub subtitle: Option<String>,
    pub image_url: Option<String>,
    pub tag_count: i64,
}

/// The card a tag is linked to, as far as needed to name it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Owner {
    pub id: CardId,
    pub title: String,
}

/// The values of a card that is about to be created.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewCard {
    pub title: String,
    pub subtitle: Option<String>,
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
}
