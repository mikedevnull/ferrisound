//! Tag readers: their configuration and tokens, stored in SQLite.

use sqlx::SqlitePool;
use uuid::{Uuid, fmt::Hyphenated};

use super::token::{ReaderToken, TokenHash};
use crate::lyrion::PlayerId;

/// Primary key of a reader. The reader device authenticates with its token; it
/// only learns its id from `GET /api/v1/reader/me`, for display and logs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, sqlx::Type)]
#[sqlx(transparent)]
pub struct ReaderId(Hyphenated);

impl ReaderId {
    pub fn new() -> Self {
        Self(Uuid::new_v4().hyphenated())
    }
}

impl Default for ReaderId {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Display for ReaderId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

impl std::str::FromStr for ReaderId {
    type Err = uuid::Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        s.parse().map(Self)
    }
}

/// A tag reader's configuration as stored in the database.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reader {
    pub id: ReaderId,
    pub label: String,
    /// Lyrion player to play on.
    pub player_id: PlayerId,
}

/// All configured readers, stored in the database.
#[derive(Debug, Clone)]
pub struct Readers {
    pool: SqlitePool,
}

impl Readers {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }

    pub async fn list(&self) -> sqlx::Result<Vec<Reader>> {
        sqlx::query_as!(
            Reader,
            r#"SELECT id AS "id: ReaderId", label, player_id AS "player_id: PlayerId" FROM reader ORDER BY label, id"#
        )
        .fetch_all(&self.pool)
        .await
    }

    pub async fn get(&self, id: ReaderId) -> sqlx::Result<Option<Reader>> {
        sqlx::query_as!(
            Reader,
            r#"SELECT id AS "id: ReaderId", label, player_id AS "player_id: PlayerId" FROM reader WHERE id = ?"#,
            id
        )
        .fetch_optional(&self.pool)
        .await
    }

    /// The reader presenting `token`, if any.
    pub async fn authenticate(&self, token: &str) -> sqlx::Result<Option<Reader>> {
        let hash = TokenHash::of(token);
        sqlx::query_as!(
            Reader,
            r#"SELECT id AS "id: ReaderId", label, player_id AS "player_id: PlayerId" FROM reader WHERE token_hash = ?"#,
            hash
        )
        .fetch_optional(&self.pool)
        .await
    }

    /// Create a reader. The returned token is not stored and cannot be retrieved later.
    pub async fn create(
        &self,
        label: &str,
        player_id: &PlayerId,
    ) -> sqlx::Result<(Reader, ReaderToken)> {
        let id = ReaderId::new();
        let token = ReaderToken::generate();
        let token_hash = token.hash();
        let reader = sqlx::query_as!(
            Reader,
            r#"INSERT INTO reader (id, label, player_id, token_hash) VALUES (?, ?, ?, ?)
               RETURNING id AS "id: ReaderId", label, player_id AS "player_id: PlayerId""#,
            id,
            label,
            player_id,
            token_hash
        )
        .fetch_one(&self.pool)
        .await?;
        Ok((reader, token))
    }

    /// Replace the reader's token; the old one stops working immediately.
    /// Returns `None` if the reader does not exist.
    pub async fn regenerate_token(&self, id: ReaderId) -> sqlx::Result<Option<ReaderToken>> {
        let token = ReaderToken::generate();
        let hash = token.hash();
        let result = sqlx::query!("UPDATE reader SET token_hash = ? WHERE id = ?", hash, id)
            .execute(&self.pool)
            .await?;
        Ok((result.rows_affected() > 0).then_some(token))
    }

    /// Returns `false` if the reader does not exist.
    pub async fn configure(
        &self,
        id: ReaderId,
        label: &str,
        player_id: &PlayerId,
    ) -> sqlx::Result<bool> {
        let result = sqlx::query!(
            "UPDATE reader SET label = ?, player_id = ? WHERE id = ?",
            label,
            player_id,
            id
        )
        .execute(&self.pool)
        .await?;
        Ok(result.rows_affected() > 0)
    }

    /// Returns `false` if the reader did not exist.
    pub async fn delete(&self, id: ReaderId) -> sqlx::Result<bool> {
        let result = sqlx::query!("DELETE FROM reader WHERE id = ?", id)
            .execute(&self.pool)
            .await?;
        Ok(result.rows_affected() > 0)
    }
}

#[cfg(test)]
mod tests {
    use sqlx::sqlite::SqlitePoolOptions;

    use super::*;

    async fn readers() -> Readers {
        // One connection: every in-memory SQLite connection is its own database.
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        sqlx::migrate!("./migrations").run(&pool).await.unwrap();
        Readers::new(pool)
    }

    fn player() -> PlayerId {
        PlayerId::new("00:11:22:33:44:55")
    }

    #[tokio::test]
    async fn created_reader_is_found_by_id_and_token() {
        let readers = readers().await;
        let (reader, token) = readers.create("Kitchen", &player()).await.unwrap();
        // A second reader, so that a lookup ignoring its key would be noticed.
        let (other, other_token) = readers.create("Attic", &player()).await.unwrap();

        assert_eq!(reader.label, "Kitchen");
        assert_eq!(reader.player_id, player());
        assert_eq!(
            readers.get(reader.id).await.unwrap().as_ref(),
            Some(&reader)
        );
        assert_eq!(
            readers.authenticate(token.as_str()).await.unwrap(),
            Some(reader)
        );
        assert_eq!(
            readers.authenticate(other_token.as_str()).await.unwrap(),
            Some(other)
        );
        assert_eq!(readers.authenticate("fs_wrong").await.unwrap(), None);
    }

    #[tokio::test]
    async fn only_the_token_hash_is_stored() {
        let readers = readers().await;
        let (_, token) = readers.create("Kitchen", &player()).await.unwrap();
        let stored: TokenHash = sqlx::query_scalar("SELECT token_hash FROM reader")
            .fetch_one(&readers.pool)
            .await
            .unwrap();
        assert_eq!(stored, token.hash());
    }

    #[tokio::test]
    async fn token_hash_is_unique() {
        let readers = readers().await;
        readers.create("A", &player()).await.unwrap();
        readers.create("B", &player()).await.unwrap();
        let result = sqlx::query("UPDATE reader SET token_hash = ?")
            .bind(TokenHash::of("same"))
            .execute(&readers.pool)
            .await;
        assert!(result.is_err());
    }

    #[tokio::test]
    async fn regenerate_token_replaces_old() {
        let readers = readers().await;
        let (reader, old) = readers.create("Kitchen", &player()).await.unwrap();

        let new = readers.regenerate_token(reader.id).await.unwrap().unwrap();

        assert_eq!(readers.authenticate(old.as_str()).await.unwrap(), None);
        assert_eq!(
            readers.authenticate(new.as_str()).await.unwrap(),
            Some(reader)
        );
    }

    #[tokio::test]
    async fn missing_reader() {
        let readers = readers().await;
        let id = ReaderId::new();
        assert_eq!(readers.get(id).await.unwrap(), None);
        assert_eq!(readers.regenerate_token(id).await.unwrap(), None);
        assert!(!readers.configure(id, "x", &player()).await.unwrap());
        assert!(!readers.delete(id).await.unwrap());
    }

    #[tokio::test]
    async fn configure() {
        let readers = readers().await;
        let (reader, _) = readers.create("Kitchen", &player()).await.unwrap();
        let new_player = PlayerId::new("aa:bb:cc:dd:ee:ff");
        assert!(
            readers
                .configure(reader.id, "Living room", &new_player)
                .await
                .unwrap()
        );
        let reader = readers.get(reader.id).await.unwrap().unwrap();
        assert_eq!(reader.label, "Living room");
        assert_eq!(reader.player_id, new_player);
    }

    #[tokio::test]
    async fn list_orders_by_label() {
        let readers = readers().await;
        for label in ["Kitchen", "Attic", "Bedroom"] {
            readers.create(label, &player()).await.unwrap();
        }
        let labels: Vec<_> = readers
            .list()
            .await
            .unwrap()
            .into_iter()
            .map(|r| r.label)
            .collect();
        assert_eq!(labels, ["Attic", "Bedroom", "Kitchen"]);
    }

    #[tokio::test]
    async fn delete_removes_reader() {
        let readers = readers().await;
        let (reader, _) = readers.create("Kitchen", &player()).await.unwrap();
        assert!(readers.delete(reader.id).await.unwrap());
        assert_eq!(readers.get(reader.id).await.unwrap(), None);
    }
}
