//! Cards and their linked tags, stored in SQLite.

use std::collections::HashMap;

use sqlx::SqlitePool;
use time::PrimitiveDateTime;

use super::{Card, CardId, CardSummary, Cover, NewCard, Owner, Pick, TagUid};
use crate::lyrion::PlaybackRef;

/// All cards, their covers and which tags are linked to them, stored in the
/// database.
#[derive(Debug, Clone)]
pub struct Cards {
    pool: SqlitePool,
}

impl Cards {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }

    /// All cards with their tag counts, ordered by title (case-insensitive).
    pub async fn list(&self) -> sqlx::Result<Vec<CardSummary>> {
        sqlx::query_as!(
            CardSummary,
            r#"SELECT c.id AS "id: CardId", c.title, c.subtitle,
                      v.version AS "cover_version?",
                      COUNT(t.uid) AS "tag_count!: i64"
               FROM card c LEFT JOIN card_tag t ON t.card_id = c.id
                           LEFT JOIN card_cover v ON v.card_id = c.id
               GROUP BY c.id
               ORDER BY c.title COLLATE NOCASE, c.id"#
        )
        .fetch_all(&self.pool)
        .await
    }

    pub async fn get(&self, id: CardId) -> sqlx::Result<Option<Card>> {
        sqlx::query_as!(
            Card,
            r#"SELECT c.id AS "id: CardId", c.title, c.subtitle, c.image_url,
                      v.version AS "cover_version?",
                      c.playback_ref AS "playback_ref: PlaybackRef",
                      c.created_at AS "created_at: PrimitiveDateTime"
               FROM card c LEFT JOIN card_cover v ON v.card_id = c.id
               WHERE c.id = ?"#,
            id
        )
        .fetch_optional(&self.pool)
        .await
    }

    /// The card the tag is linked to, if any.
    pub async fn find_by_uid(&self, uid: &TagUid) -> sqlx::Result<Option<Card>> {
        sqlx::query_as!(
            Card,
            r#"SELECT c.id AS "id: CardId", c.title, c.subtitle, c.image_url,
                      v.version AS "cover_version?",
                      c.playback_ref AS "playback_ref: PlaybackRef",
                      c.created_at AS "created_at: PrimitiveDateTime"
               FROM card c JOIN card_tag t ON t.card_id = c.id
                           LEFT JOIN card_cover v ON v.card_id = c.id
               WHERE t.uid = ?"#,
            uid
        )
        .fetch_optional(&self.pool)
        .await
    }

    /// Create a card and link `link` to it, moving the tag if it belongs to
    /// another card.
    pub async fn create(&self, card: NewCard, link: Option<&TagUid>) -> sqlx::Result<CardId> {
        let id = CardId::new();
        let mut tx = self.pool.begin().await?;
        sqlx::query!(
            "INSERT INTO card (id, title, subtitle, image_url, playback_ref) VALUES (?, ?, ?, ?, ?)",
            id,
            card.title,
            card.subtitle,
            card.image_url,
            card.playback_ref
        )
        .execute(&mut *tx)
        .await?;
        if let Some(uid) = link {
            sqlx::query!(
                "INSERT INTO card_tag (uid, card_id) VALUES (?, ?)
                 ON CONFLICT (uid) DO UPDATE SET card_id = excluded.card_id",
                uid,
                id
            )
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(id)
    }

    /// Changing `image_url` drops the stored cover. Returns `false` if the card
    /// does not exist.
    pub async fn update_details(
        &self,
        id: CardId,
        title: &str,
        subtitle: Option<&str>,
        image_url: Option<&str>,
    ) -> sqlx::Result<bool> {
        let result = sqlx::query!(
            "UPDATE card SET title = ?, subtitle = ?, image_url = ? WHERE id = ?",
            title,
            subtitle,
            image_url,
            id
        )
        .execute(&self.pool)
        .await?;
        Ok(result.rows_affected() > 0)
    }

    /// Play something else. Title, subtitle and image are overwritten with the
    /// pick's, dropping the stored cover if it is a different one. Returns
    /// `false` if the card does not exist.
    pub async fn update_playback(&self, id: CardId, pick: Pick) -> sqlx::Result<bool> {
        let result = sqlx::query!(
            "UPDATE card SET playback_ref = ?, title = ?, subtitle = ?, image_url = ? WHERE id = ?",
            pick.playback_ref,
            pick.title,
            pick.subtitle,
            pick.image_url,
            id
        )
        .execute(&self.pool)
        .await?;
        Ok(result.rows_affected() > 0)
    }

    /// Delete a card and its cover. Its tags become unknown. Returns `false` if the card did
    /// not exist.
    pub async fn delete(&self, id: CardId) -> sqlx::Result<bool> {
        let result = sqlx::query!("DELETE FROM card WHERE id = ?", id)
            .execute(&self.pool)
            .await?;
        Ok(result.rows_affected() > 0)
    }

    /// The stored cover of a card, if any.
    pub async fn cover(&self, id: CardId) -> sqlx::Result<Option<Cover>> {
        sqlx::query_as!(
            Cover,
            "SELECT version, image FROM card_cover WHERE card_id = ?",
            id
        )
        .fetch_optional(&self.pool)
        .await
    }

    /// Store the cover fetched from `source`. Returns `false` if the card was
    /// deleted or has another source by now.
    pub async fn set_cover(&self, id: CardId, source: &str, cover: &Cover) -> sqlx::Result<bool> {
        let result = sqlx::query!(
            "INSERT INTO card_cover (card_id, version, image)
             SELECT id, ?, ? FROM card WHERE id = ? AND image_url = ?
             ON CONFLICT (card_id) DO UPDATE SET version = excluded.version, image = excluded.image",
            cover.version,
            cover.image,
            id,
            source
        )
        .execute(&self.pool)
        .await?;
        Ok(result.rows_affected() > 0)
    }

    /// Cards that should have a cover but don't, with its source.
    pub async fn missing_covers(&self) -> sqlx::Result<Vec<(CardId, String)>> {
        let rows = sqlx::query!(
            r#"SELECT id AS "id: CardId", image_url AS "source!" FROM card
               WHERE image_url IS NOT NULL AND id NOT IN (SELECT card_id FROM card_cover)"#
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(|row| (row.id, row.source)).collect())
    }

    /// The tags linked to a card, ordered by UID.
    pub async fn tags(&self, id: CardId) -> sqlx::Result<Vec<TagUid>> {
        sqlx::query_scalar!(
            r#"SELECT uid AS "uid: TagUid" FROM card_tag WHERE card_id = ? ORDER BY uid"#,
            id
        )
        .fetch_all(&self.pool)
        .await
    }

    /// The cards these tags are linked to. Unknown tags are missing from the map.
    pub async fn owners(&self, uids: &[TagUid]) -> sqlx::Result<HashMap<TagUid, Owner>> {
        if uids.is_empty() {
            return Ok(HashMap::new());
        }
        // One query for any number of tags: SQLite can't bind a list, but it
        // can read one from a JSON array.
        let uids = serde_json::to_string(&uids.iter().map(TagUid::as_str).collect::<Vec<_>>())
            .expect("strings serialize");
        let rows = sqlx::query!(
            r#"SELECT t.uid AS "uid: TagUid", c.id AS "id: CardId", c.title
               FROM card_tag t JOIN card c ON c.id = t.card_id
               WHERE t.uid IN (SELECT value FROM json_each(?))"#,
            uids
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|row| {
                (
                    row.uid,
                    Owner {
                        id: row.id,
                        title: row.title,
                    },
                )
            })
            .collect())
    }

    /// Link a tag to a card, moving it if it belongs to another card. Returns
    /// `false` if the card does not exist.
    pub async fn link(&self, id: CardId, uid: &TagUid) -> sqlx::Result<bool> {
        // `WHERE` keeps SQLite from parsing `ON CONFLICT` as a join constraint.
        let result = sqlx::query!(
            "INSERT INTO card_tag (uid, card_id) SELECT ?, id FROM card WHERE id = ?
             ON CONFLICT (uid) DO UPDATE SET card_id = excluded.card_id",
            uid,
            id
        )
        .execute(&self.pool)
        .await?;
        Ok(result.rows_affected() > 0)
    }

    /// Unlink a tag from a card. Returns `false` if it wasn't linked to it.
    pub async fn unlink(&self, id: CardId, uid: &TagUid) -> sqlx::Result<bool> {
        let result = sqlx::query!(
            "DELETE FROM card_tag WHERE uid = ? AND card_id = ?",
            uid,
            id
        )
        .execute(&self.pool)
        .await?;
        Ok(result.rows_affected() > 0)
    }
}

#[cfg(test)]
mod tests {
    use sqlx::sqlite::SqlitePoolOptions;

    use super::*;

    async fn cards() -> Cards {
        // One connection: every in-memory SQLite connection is its own database.
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        sqlx::migrate!("./migrations").run(&pool).await.unwrap();
        Cards::new(pool)
    }

    fn uid(s: &str) -> TagUid {
        s.parse().unwrap()
    }

    fn new_card(title: &str) -> NewCard {
        NewCard {
            title: title.into(),
            subtitle: None,
            image_url: None,
            playback_ref: PlaybackRef::new("playlist_id:7"),
        }
    }

    #[tokio::test]
    async fn created_card_is_found_by_id() {
        let cards = cards().await;
        let card = NewCard {
            title: "Morning Mix".into(),
            subtitle: Some("Side A".into()),
            image_url: Some("https://example.com/mix.jpg".into()),
            playback_ref: PlaybackRef::new("playlist_id:7"),
        };

        let id = cards.create(card, None).await.unwrap();
        cards.create(new_card("Other"), None).await.unwrap();

        let card = cards.get(id).await.unwrap().unwrap();
        assert_eq!(card.id, id);
        assert_eq!(card.title, "Morning Mix");
        assert_eq!(card.subtitle.as_deref(), Some("Side A"));
        assert_eq!(
            card.image_url.as_deref(),
            Some("https://example.com/mix.jpg")
        );
        assert_eq!(card.playback_ref, PlaybackRef::new("playlist_id:7"));
        assert!(cards.tags(id).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn create_links_the_tag() {
        let cards = cards().await;
        let id = cards
            .create(new_card("Morning Mix"), Some(&uid("04E1")))
            .await
            .unwrap();

        assert_eq!(cards.tags(id).await.unwrap(), [uid("04E1")]);
        let found = cards.find_by_uid(&uid("04:e1")).await.unwrap();
        assert_eq!(found.map(|c| c.id), Some(id));
        assert_eq!(cards.find_by_uid(&uid("FF")).await.unwrap(), None);
    }

    #[tokio::test]
    async fn create_moves_the_tag_from_another_card() {
        let cards = cards().await;
        let old = cards
            .create(new_card("Old"), Some(&uid("04E1")))
            .await
            .unwrap();

        let new = cards
            .create(new_card("New"), Some(&uid("04E1")))
            .await
            .unwrap();

        assert!(cards.tags(old).await.unwrap().is_empty());
        assert_eq!(cards.tags(new).await.unwrap(), [uid("04E1")]);
    }

    #[tokio::test]
    async fn list_orders_by_title_and_counts_tags() {
        let cards = cards().await;
        let bedtime = cards.create(new_card("bedtime"), None).await.unwrap();
        cards.create(new_card("Zoo songs"), None).await.unwrap();
        cards.create(new_card("Animals"), None).await.unwrap();
        cards.link(bedtime, &uid("01")).await.unwrap();
        cards.link(bedtime, &uid("02")).await.unwrap();

        let list = cards.list().await.unwrap();

        let titles: Vec<_> = list.iter().map(|c| c.title.as_str()).collect();
        assert_eq!(titles, ["Animals", "bedtime", "Zoo songs"]);
        let counts: Vec<_> = list.iter().map(|c| c.tag_count).collect();
        assert_eq!(counts, [0, 2, 0]);
    }

    #[tokio::test]
    async fn update_details() {
        let cards = cards().await;
        let id = cards.create(new_card("Old"), None).await.unwrap();

        assert!(
            cards
                .update_details(id, "New", Some("Sub"), Some("https://example.com/x.jpg"))
                .await
                .unwrap()
        );

        let card = cards.get(id).await.unwrap().unwrap();
        assert_eq!(card.title, "New");
        assert_eq!(card.subtitle.as_deref(), Some("Sub"));
        assert_eq!(card.image_url.as_deref(), Some("https://example.com/x.jpg"));
        assert_eq!(card.playback_ref, PlaybackRef::new("playlist_id:7"));
    }

    #[tokio::test]
    async fn update_playback_overwrites_details() {
        let cards = cards().await;
        let card = NewCard {
            subtitle: Some("Sub".into()),
            image_url: Some("https://example.com/x.jpg".into()),
            ..new_card("Old")
        };
        let id = cards.create(card, None).await.unwrap();
        let pick = Pick {
            playback_ref: PlaybackRef::new("playlist_id:9"),
            title: "Picked".into(),
            subtitle: None,
            image_url: None,
        };

        assert!(cards.update_playback(id, pick).await.unwrap());

        let card = cards.get(id).await.unwrap().unwrap();
        assert_eq!(card.title, "Picked");
        assert_eq!(card.subtitle, None);
        assert_eq!(card.image_url, None);
        assert_eq!(card.playback_ref, PlaybackRef::new("playlist_id:9"));
    }

    #[tokio::test]
    async fn deleting_a_card_unlinks_its_tags() {
        let cards = cards().await;
        let id = cards
            .create(new_card("Morning Mix"), Some(&uid("04E1")))
            .await
            .unwrap();

        assert!(cards.delete(id).await.unwrap());

        assert_eq!(cards.get(id).await.unwrap(), None);
        assert_eq!(cards.find_by_uid(&uid("04E1")).await.unwrap(), None);
        let links: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM card_tag")
            .fetch_one(&cards.pool)
            .await
            .unwrap();
        assert_eq!(links, 0, "foreign keys cascade");
    }

    #[tokio::test]
    async fn link_moves_and_unlink_removes() {
        let cards = cards().await;
        let a = cards.create(new_card("A"), None).await.unwrap();
        let b = cards.create(new_card("B"), None).await.unwrap();

        assert!(cards.link(a, &uid("01")).await.unwrap());
        assert!(cards.link(a, &uid("01")).await.unwrap(), "idempotent");
        assert_eq!(cards.tags(a).await.unwrap(), [uid("01")]);

        assert!(cards.link(b, &uid("01")).await.unwrap());
        assert!(cards.tags(a).await.unwrap().is_empty());
        assert_eq!(cards.tags(b).await.unwrap(), [uid("01")]);

        assert!(!cards.unlink(a, &uid("01")).await.unwrap(), "not a's");
        assert!(cards.unlink(b, &uid("01")).await.unwrap());
        assert!(cards.tags(b).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn owners_of_several_tags() {
        let cards = cards().await;
        let a = cards.create(new_card("A"), None).await.unwrap();
        let b = cards.create(new_card("B"), None).await.unwrap();
        cards.link(a, &uid("01")).await.unwrap();
        cards.link(b, &uid("02")).await.unwrap();

        let owners = cards
            .owners(&[uid("01"), uid("02"), uid("03")])
            .await
            .unwrap();

        assert_eq!(owners.len(), 2);
        assert_eq!(owners[&uid("01")].id, a);
        assert_eq!(owners[&uid("02")].title, "B");
        assert!(cards.owners(&[]).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn cover_lives_as_long_as_its_source() {
        const URL: &str = "https://example.com/a.jpg";
        let cards = cards().await;
        let card = NewCard {
            image_url: Some(URL.into()),
            ..new_card("Mix")
        };
        let id = cards.create(card, None).await.unwrap();
        cards.create(new_card("No cover"), None).await.unwrap();
        let cover = Cover::new(b"image".to_vec());
        assert_eq!(cards.missing_covers().await.unwrap(), [(id, URL.into())]);

        assert!(cards.set_cover(id, URL, &cover).await.unwrap());
        assert!(cards.missing_covers().await.unwrap().is_empty());

        // Editing something else keeps it.
        cards
            .update_details(id, "New", None, Some(URL))
            .await
            .unwrap();
        assert_eq!(cards.cover(id).await.unwrap(), Some(cover.clone()));
        let version = Some(cover.version.clone());
        assert_eq!(cards.get(id).await.unwrap().unwrap().cover_version, version);
        assert_eq!(cards.list().await.unwrap()[0].cover_version, version);

        // Another source, or none, drops it.
        let other = "https://example.com/b.jpg";
        cards
            .update_details(id, "New", None, Some(other))
            .await
            .unwrap();
        assert_eq!(cards.cover(id).await.unwrap(), None);
        // A late result for the old source is ignored.
        assert!(!cards.set_cover(id, URL, &cover).await.unwrap());
        assert!(cards.set_cover(id, other, &cover).await.unwrap());
        cards.update_details(id, "New", None, None).await.unwrap();
        assert_eq!(cards.cover(id).await.unwrap(), None);
    }

    #[tokio::test]
    async fn deleting_a_card_deletes_its_cover() {
        const URL: &str = "https://example.com/a.jpg";
        let cards = cards().await;
        let card = NewCard {
            image_url: Some(URL.into()),
            ..new_card("Mix")
        };
        let id = cards.create(card, None).await.unwrap();
        let cover = Cover::new(b"image".to_vec());
        cards.set_cover(id, URL, &cover).await.unwrap();

        cards.delete(id).await.unwrap();

        assert_eq!(cards.cover(id).await.unwrap(), None);
        assert!(!cards.set_cover(id, URL, &cover).await.unwrap());
    }

    #[tokio::test]
    async fn missing_card() {
        let cards = cards().await;
        let id = CardId::new();
        assert_eq!(cards.get(id).await.unwrap(), None);
        assert!(!cards.update_details(id, "x", None, None).await.unwrap());
        let pick = Pick {
            playback_ref: PlaybackRef::new("playlist_id:1"),
            title: "x".into(),
            subtitle: None,
            image_url: None,
        };
        assert!(!cards.update_playback(id, pick).await.unwrap());
        assert!(!cards.delete(id).await.unwrap());
        assert!(!cards.link(id, &uid("01")).await.unwrap());
        assert!(!cards.unlink(id, &uid("01")).await.unwrap());
        assert!(cards.tags(id).await.unwrap().is_empty());
    }
}
