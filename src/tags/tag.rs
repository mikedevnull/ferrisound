//! Tags: an RFID tag and what it plays.

use time::PrimitiveDateTime;
use uuid::{Uuid, fmt::Hyphenated};

use super::TagUid;
use crate::lyrion::PlaybackRef;

/// Primary key of a tag. Stored as hyphenated TEXT so the database stays readable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, sqlx::Type)]
#[sqlx(transparent)]
pub struct TagId(Hyphenated);

impl TagId {
    pub fn new() -> Self {
        Self(Uuid::new_v4().hyphenated())
    }

    pub fn as_uuid(&self) -> &Uuid {
        self.0.as_uuid()
    }
}

impl Default for TagId {
    fn default() -> Self {
        Self::new()
    }
}

impl From<Uuid> for TagId {
    fn from(uuid: Uuid) -> Self {
        Self(uuid.hyphenated())
    }
}

impl std::fmt::Display for TagId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

/// A configured tag.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tag {
    pub id: TagId,
    /// RFID tag UID as reported by the reader.
    pub uid: TagUid,
    pub title: String,
    pub subtitle: Option<String>,
    /// Absolute URL or site-relative path to the cover image.
    pub image_url: Option<String>,
    /// What to play when the tag is scanned.
    pub playback_ref: PlaybackRef,
    /// UTC; set by the database on insert.
    pub created_at: PrimitiveDateTime,
}

#[cfg(test)]
mod tests {
    use sqlx::sqlite::SqlitePoolOptions;

    use super::*;

    #[tokio::test]
    async fn decodes_from_row() {
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        sqlx::migrate!("./migrations").run(&pool).await.unwrap();

        let id = TagId::new();
        sqlx::query!(
            "INSERT INTO tag (id, uid, title, playback_ref) VALUES (?, '04E1', 'Abbey Road', 'album_id:42')",
            id
        )
        .execute(&pool)
        .await
        .unwrap();

        let tag = sqlx::query_as!(
            Tag,
            r#"SELECT id AS "id: TagId", uid AS "uid: TagUid", title, subtitle, image_url,
                      playback_ref AS "playback_ref: PlaybackRef",
                      created_at AS "created_at: PrimitiveDateTime"
               FROM tag"#
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(tag.id, id);
        assert_eq!(tag.uid.as_str(), "04E1");
        assert_eq!(tag.title, "Abbey Road");
        assert_eq!(tag.subtitle, None);
        assert_eq!(tag.playback_ref, PlaybackRef::new("album_id:42"));
    }
}
