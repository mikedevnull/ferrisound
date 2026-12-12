//! Reader business logic. Storage is delegated to a [`ReaderRepository`].

use super::{
    repository::{Reader, ReaderId, ReaderRepository},
    token::{ReaderToken, TokenHash},
};
use crate::lyrion::PlayerId;

#[derive(Debug, Clone)]
pub struct ReaderService<R> {
    repo: R,
}

impl<R: ReaderRepository> ReaderService<R> {
    pub fn new(repo: R) -> Self {
        Self { repo }
    }

    pub async fn list(&self) -> sqlx::Result<Vec<Reader>> {
        self.repo.list().await
    }

    pub async fn get(&self, id: ReaderId) -> sqlx::Result<Option<Reader>> {
        self.repo.get(id).await
    }

    /// Create a reader. The returned token is not stored and cannot be retrieved later.
    pub async fn create(
        &self,
        label: &str,
        player_id: &PlayerId,
    ) -> sqlx::Result<(Reader, ReaderToken)> {
        let token = ReaderToken::generate();
        let reader = self
            .repo
            .insert(ReaderId::new(), label, player_id, &token.hash())
            .await?;
        Ok((reader, token))
    }

    /// The reader presenting `token`, if any.
    pub async fn authenticate(&self, token: &str) -> sqlx::Result<Option<Reader>> {
        self.repo.find_by_token_hash(&TokenHash::of(token)).await
    }

    /// Replace the reader's token; the old one stops working immediately.
    /// Returns `None` if the reader does not exist.
    pub async fn regenerate_token(&self, id: ReaderId) -> sqlx::Result<Option<ReaderToken>> {
        let token = ReaderToken::generate();
        let updated = self.repo.set_token_hash(id, &token.hash()).await?;
        Ok(updated.then_some(token))
    }

    /// Returns `false` if the reader does not exist.
    pub async fn configure(
        &self,
        id: ReaderId,
        label: &str,
        player_id: &PlayerId,
    ) -> sqlx::Result<bool> {
        self.repo.update_settings(id, label, player_id).await
    }

    /// Returns `false` if the reader did not exist.
    pub async fn delete(&self, id: ReaderId) -> sqlx::Result<bool> {
        self.repo.delete(id).await
    }
}

#[cfg(test)]
mod tests {
    use std::{
        future::ready,
        sync::{Arc, Mutex},
    };

    use super::*;
    use crate::reader::repository::MockReaderRepository;

    fn reader(id: ReaderId, label: &str) -> Reader {
        Reader {
            id,
            label: label.into(),
            player_id: PlayerId::new("00:11:22:33:44:55"),
        }
    }

    #[tokio::test]
    async fn create_stores_hash_of_returned_token() {
        let stored = Arc::new(Mutex::new(None));
        let mut repo = MockReaderRepository::new();
        repo.expect_insert()
            .withf(|_, label, player_id, _| label == "Kitchen" && player_id.as_str() == "aa:bb")
            .times(1)
            .returning({
                let stored = stored.clone();
                move |id, label, _, hash| {
                    *stored.lock().unwrap() = Some(hash.clone());
                    Box::pin(ready(Ok(reader(id, label))))
                }
            });

        let (created, token) = ReaderService::new(repo)
            .create("Kitchen", &PlayerId::new("aa:bb"))
            .await
            .unwrap();

        assert_eq!(created.label, "Kitchen");
        assert!(token.as_str().starts_with("fs_"));
        assert_eq!(stored.lock().unwrap().clone(), Some(token.hash()));
    }

    #[tokio::test]
    async fn authenticate_looks_up_hash_of_presented_token() {
        let id = ReaderId::new();
        let mut repo = MockReaderRepository::new();
        repo.expect_find_by_token_hash()
            .withf(|hash| *hash == TokenHash::of("fs_valid"))
            .returning(move |_| Box::pin(ready(Ok(Some(reader(id, "Kitchen"))))));
        repo.expect_find_by_token_hash()
            .returning(|_| Box::pin(ready(Ok(None))));
        let service = ReaderService::new(repo);

        assert_eq!(
            service.authenticate("fs_valid").await.unwrap(),
            Some(reader(id, "Kitchen"))
        );
        assert_eq!(service.authenticate("fs_wrong").await.unwrap(), None);
    }

    #[tokio::test]
    async fn regenerate_token_stores_hash_of_new_token() {
        let id = ReaderId::new();
        let stored = Arc::new(Mutex::new(None));
        let mut repo = MockReaderRepository::new();
        repo.expect_set_token_hash()
            .withf(move |reader_id, _| *reader_id == id)
            .times(1)
            .returning({
                let stored = stored.clone();
                move |_, hash| {
                    *stored.lock().unwrap() = Some(hash.clone());
                    Box::pin(ready(Ok(true)))
                }
            });

        let token = ReaderService::new(repo)
            .regenerate_token(id)
            .await
            .unwrap()
            .unwrap();

        assert_eq!(stored.lock().unwrap().clone(), Some(token.hash()));
    }

    #[tokio::test]
    async fn regenerate_token_for_missing_reader() {
        let mut repo = MockReaderRepository::new();
        repo.expect_set_token_hash()
            .returning(|_, _| Box::pin(ready(Ok(false))));

        assert_eq!(
            ReaderService::new(repo)
                .regenerate_token(ReaderId::new())
                .await
                .unwrap(),
            None
        );
    }
}
