//! Persistence for tag readers: storage only, no business logic.

use std::future::Future;

use sqlx::SqlitePool;
use uuid::{Uuid, fmt::Hyphenated};

use super::token::TokenHash;
use crate::lyrion::PlayerId;

/// Primary key of a reader. Internal: the reader device itself only knows its token.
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

#[cfg_attr(test, mockall::automock)]
pub trait ReaderRepository {
    fn list(&self) -> impl Future<Output = sqlx::Result<Vec<Reader>>> + Send;
    fn get(&self, id: ReaderId) -> impl Future<Output = sqlx::Result<Option<Reader>>> + Send;
    fn find_by_token_hash(
        &self,
        hash: &TokenHash,
    ) -> impl Future<Output = sqlx::Result<Option<Reader>>> + Send;
    fn insert(
        &self,
        id: ReaderId,
        label: &str,
        player_id: &PlayerId,
        token_hash: &TokenHash,
    ) -> impl Future<Output = sqlx::Result<Reader>> + Send;
    fn set_token_hash(
        &self,
        id: ReaderId,
        hash: &TokenHash,
    ) -> impl Future<Output = sqlx::Result<bool>> + Send;
    fn update_settings(
        &self,
        id: ReaderId,
        label: &str,
        player_id: &PlayerId,
    ) -> impl Future<Output = sqlx::Result<bool>> + Send;
    fn delete(&self, id: ReaderId) -> impl Future<Output = sqlx::Result<bool>> + Send;
}

#[derive(Debug, Clone)]
pub struct SqliteReaderRepository {
    pool: SqlitePool,
}

impl SqliteReaderRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

impl ReaderRepository for SqliteReaderRepository {
    async fn list(&self) -> sqlx::Result<Vec<Reader>> {
        sqlx::query_as!(
            Reader,
            r#"SELECT id AS "id: ReaderId", label, player_id AS "player_id: PlayerId" FROM reader ORDER BY label, id"#
        )
        .fetch_all(&self.pool)
        .await
    }

    async fn get(&self, id: ReaderId) -> sqlx::Result<Option<Reader>> {
        sqlx::query_as!(
            Reader,
            r#"SELECT id AS "id: ReaderId", label, player_id AS "player_id: PlayerId" FROM reader WHERE id = ?"#,
            id
        )
        .fetch_optional(&self.pool)
        .await
    }

    async fn find_by_token_hash(&self, hash: &TokenHash) -> sqlx::Result<Option<Reader>> {
        sqlx::query_as!(
            Reader,
            r#"SELECT id AS "id: ReaderId", label, player_id AS "player_id: PlayerId" FROM reader WHERE token_hash = ?"#,
            hash
        )
        .fetch_optional(&self.pool)
        .await
    }

    async fn insert(
        &self,
        id: ReaderId,
        label: &str,
        player_id: &PlayerId,
        token_hash: &TokenHash,
    ) -> sqlx::Result<Reader> {
        sqlx::query_as!(
            Reader,
            r#"INSERT INTO reader (id, label, player_id, token_hash) VALUES (?, ?, ?, ?)
               RETURNING id AS "id: ReaderId", label, player_id AS "player_id: PlayerId""#,
            id,
            label,
            player_id,
            token_hash
        )
        .fetch_one(&self.pool)
        .await
    }

    async fn set_token_hash(&self, id: ReaderId, hash: &TokenHash) -> sqlx::Result<bool> {
        let result = sqlx::query!("UPDATE reader SET token_hash = ? WHERE id = ?", hash, id)
            .execute(&self.pool)
            .await?;
        Ok(result.rows_affected() > 0)
    }

    async fn update_settings(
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

    async fn delete(&self, id: ReaderId) -> sqlx::Result<bool> {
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

    async fn repo() -> SqliteReaderRepository {
        // One connection: every in-memory SQLite connection is its own database.
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        sqlx::query("PRAGMA foreign_keys = ON")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::migrate!("./migrations").run(&pool).await.unwrap();
        SqliteReaderRepository::new(pool)
    }

    fn player() -> PlayerId {
        PlayerId::new("00:11:22:33:44:55")
    }

    async fn insert(repo: &SqliteReaderRepository, label: &str) -> Reader {
        repo.insert(ReaderId::new(), label, &player(), &TokenHash::of(label))
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn insert_get_and_find_by_token_hash() {
        let repo = repo().await;
        let id = ReaderId::new();
        let reader = repo
            .insert(id, "Kitchen", &player(), &TokenHash::of("t1"))
            .await
            .unwrap();
        assert_eq!(
            reader,
            Reader {
                id,
                label: "Kitchen".into(),
                player_id: player(),
            }
        );
        assert_eq!(repo.get(id).await.unwrap(), Some(reader.clone()));
        assert_eq!(
            repo.find_by_token_hash(&TokenHash::of("t1")).await.unwrap(),
            Some(reader)
        );
        assert_eq!(
            repo.find_by_token_hash(&TokenHash::of("t2")).await.unwrap(),
            None
        );
    }

    #[tokio::test]
    async fn token_hash_is_unique() {
        let repo = repo().await;
        let hash = TokenHash::of("same");
        repo.insert(ReaderId::new(), "A", &player(), &hash)
            .await
            .unwrap();
        assert!(
            repo.insert(ReaderId::new(), "B", &player(), &hash)
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn set_token_hash_replaces_old() {
        let repo = repo().await;
        let reader = insert(&repo, "Kitchen").await;
        assert!(
            repo.set_token_hash(reader.id, &TokenHash::of("new"))
                .await
                .unwrap()
        );
        assert_eq!(
            repo.find_by_token_hash(&TokenHash::of("Kitchen"))
                .await
                .unwrap(),
            None
        );
        assert_eq!(
            repo.find_by_token_hash(&TokenHash::of("new"))
                .await
                .unwrap(),
            Some(reader)
        );
    }

    #[tokio::test]
    async fn missing_reader() {
        let repo = repo().await;
        let id = ReaderId::new();
        assert_eq!(repo.get(id).await.unwrap(), None);
        assert!(!repo.set_token_hash(id, &TokenHash::of("x")).await.unwrap());
        assert!(!repo.update_settings(id, "x", &player()).await.unwrap());
        assert!(!repo.delete(id).await.unwrap());
    }

    #[tokio::test]
    async fn update_settings() {
        let repo = repo().await;
        let reader = insert(&repo, "Kitchen").await;
        assert!(
            repo.update_settings(
                reader.id,
                "Living room",
                &PlayerId::new("aa:bb:cc:dd:ee:ff")
            )
            .await
            .unwrap()
        );
        let reader = repo.get(reader.id).await.unwrap().unwrap();
        assert_eq!(reader.label, "Living room");
        assert_eq!(reader.player_id.as_str(), "aa:bb:cc:dd:ee:ff");
    }

    #[tokio::test]
    async fn list_orders_by_label() {
        let repo = repo().await;
        for label in ["Kitchen", "Attic", "Bedroom"] {
            insert(&repo, label).await;
        }
        let labels: Vec<_> = repo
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
        let repo = repo().await;
        let reader = insert(&repo, "Kitchen").await;
        assert!(repo.delete(reader.id).await.unwrap());
        assert_eq!(repo.get(reader.id).await.unwrap(), None);
    }
}
