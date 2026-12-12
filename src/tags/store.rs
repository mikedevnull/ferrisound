//! Configured tags, stored in SQLite.

use sqlx::SqlitePool;
use time::PrimitiveDateTime;

use super::{Tag, TagId, TagUid};
use crate::lyrion::PlaybackRef;

/// All configured tags, stored in the database.
#[derive(Debug, Clone)]
pub struct Tags {
    pool: SqlitePool,
}

impl Tags {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }

    /// The tag with this UID, if it is configured.
    pub async fn find_by_uid(&self, uid: &TagUid) -> sqlx::Result<Option<Tag>> {
        sqlx::query_as!(
            Tag,
            r#"SELECT id AS "id: TagId", uid AS "uid: TagUid", title, subtitle, image_url,
                      playback_ref AS "playback_ref: PlaybackRef",
                      created_at AS "created_at: PrimitiveDateTime"
               FROM tag WHERE uid = ?"#,
            uid
        )
        .fetch_optional(&self.pool)
        .await
    }
}

#[cfg(test)]
mod tests {
    use sqlx::sqlite::SqlitePoolOptions;

    use super::*;

    #[tokio::test]
    async fn finds_tag_by_uid() {
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        sqlx::migrate!("./migrations").run(&pool).await.unwrap();
        for (uid, title) in [("04E1", "Abbey Road"), ("04E2", "Revolver")] {
            sqlx::query(
                "INSERT INTO tag (id, uid, title, playback_ref) VALUES (?, ?, ?, 'album_id:42')",
            )
            .bind(TagId::new())
            .bind(uid)
            .bind(title)
            .execute(&pool)
            .await
            .unwrap();
        }
        let tags = Tags::new(pool);

        let tag = tags.find_by_uid(&"04:e1".parse().unwrap()).await.unwrap();
        assert_eq!(tag.map(|t| t.title).as_deref(), Some("Abbey Road"));
        assert_eq!(
            tags.find_by_uid(&"FF".parse().unwrap()).await.unwrap(),
            None
        );
    }
}
