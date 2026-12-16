//! What a reader's player does when tags come and go: a linked tag plays its
//! card, removing it pauses, putting the same card back resumes. See
//! `docs/cards.md`.
//!
//! Lyrion is called from one background task, so readers get their answer
//! right away and commands reach Lyrion in the order the events happened.

use std::collections::HashMap;

use tokio::sync::mpsc;
use tracing::Instrument;

use crate::{
    cards::{Card, CardId, Cards, TagUid},
    lyrion::{LyrionApi, LyrionClientError, PlayerId, PlayerMode},
    reader::{Reader, ReaderId, TagEvent},
};

/// What ferrisound last started on a reader. Kept in memory only.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Session {
    /// The tag that started it, or the last tag of the same card put on since.
    uid: TagUid,
    card: CardId,
    player: PlayerId,
}

/// What to do about a tag event.
#[derive(Debug, PartialEq, Eq)]
enum Action<'a> {
    Nothing,
    /// Play `card` from the start.
    Load {
        uid: &'a TagUid,
        card: &'a Card,
    },
    /// `card` is what this reader last started on this player: resume it if
    /// paused, leave it if playing, play it from the start if stopped.
    Continue {
        uid: &'a TagUid,
        card: &'a Card,
    },
    /// Pause what the removed tag started.
    Pause(&'a PlayerId),
}

/// Decide what to do about `event` on a reader playing on `player`. `card` is
/// the card of the tag that is on the reader now, if it is linked.
fn decide<'a>(
    event: &'a TagEvent,
    card: Option<&'a Card>,
    player: &PlayerId,
    session: Option<&'a Session>,
) -> Action<'a> {
    let removed = match (event, card) {
        (TagEvent::Inserted(uid) | TagEvent::Replaced { new: uid, .. }, Some(card)) => {
            let same = session.is_some_and(|s| s.card == card.id && s.player == *player);
            return if same {
                Action::Continue { uid, card }
            } else {
                Action::Load { uid, card }
            };
        }
        (TagEvent::Inserted(_), None) => return Action::Nothing,
        // A tag replaced by an unknown one counts as removed.
        (TagEvent::Replaced { old, .. }, None) => old,
        (TagEvent::Removed(old), _) => old,
    };
    // Only pause what ferrisound started from this tag, on the player it
    // started it on.
    match session {
        Some(session) if session.uid == *removed => Action::Pause(&session.player),
        _ => Action::Nothing,
    }
}

enum Command {
    Event {
        reader: Reader,
        event: TagEvent,
    },
    /// The reader was deleted.
    Forget(ReaderId),
}

/// Handle to the playback task. Cheap to clone; all clones feed the same task.
#[derive(Debug, Clone)]
pub struct Playback {
    commands: mpsc::UnboundedSender<Command>,
}

impl Playback {
    /// Start the playback task. Must be called inside a Tokio runtime.
    pub fn spawn<L>(cards: Cards, lyrion: L) -> Self
    where
        L: LyrionApi + Send + Sync + 'static,
    {
        let (commands, mut receiver) = mpsc::unbounded_channel();
        let mut worker = Worker::new(cards, lyrion);
        tokio::spawn(async move {
            // One command at a time, so a pause never overtakes the load
            // before it, also across readers sharing a player.
            while let Some(command) = receiver.recv().await {
                worker.handle(command).await;
            }
        });
        Self { commands }
    }

    /// Act on a tag event of `reader`, in the background.
    pub fn tag_event(&self, reader: Reader, event: TagEvent) {
        self.send(Command::Event { reader, event });
    }

    /// Forget what was started on a deleted reader.
    pub fn forget(&self, reader: ReaderId) {
        self.send(Command::Forget(reader));
    }

    fn send(&self, command: Command) {
        if self.commands.send(command).is_err() {
            tracing::error!("playback task is gone, ignoring tag event");
        }
    }
}

#[derive(Debug, thiserror::Error)]
enum PlaybackError {
    #[error("database error")]
    Database(#[from] sqlx::Error),
    #[error(transparent)]
    Lyrion(#[from] LyrionClientError),
}

struct Worker<L> {
    cards: Cards,
    lyrion: L,
    sessions: HashMap<ReaderId, Session>,
}

impl<L: LyrionApi> Worker<L> {
    fn new(cards: Cards, lyrion: L) -> Self {
        Self {
            cards,
            lyrion,
            sessions: HashMap::new(),
        }
    }

    async fn handle(&mut self, command: Command) {
        match command {
            Command::Event { reader, event } => {
                let span = tracing::info_span!(
                    "playback", reader = %reader.label, reader_id = %reader.id, %event
                );
                async {
                    if let Err(error) = self.on_event(&reader, &event).await {
                        tracing::warn!(error = %error, "playback failed");
                    }
                }
                .instrument(span)
                .await;
            }
            Command::Forget(id) => {
                self.sessions.remove(&id);
            }
        }
    }

    async fn on_event(&mut self, reader: &Reader, event: &TagEvent) -> Result<(), PlaybackError> {
        let card = match event {
            TagEvent::Inserted(uid) | TagEvent::Replaced { new: uid, .. } => {
                self.cards.find_by_uid(uid).await?
            }
            TagEvent::Removed(_) => None,
        };
        let player = &reader.player_id;
        // A copy: the actions below update the sessions.
        let session = self.sessions.get(&reader.id).cloned();

        match decide(event, card.as_ref(), player, session.as_ref()) {
            Action::Nothing => tracing::info!("nothing to do"),
            Action::Load { uid, card } => {
                self.load(reader.id, uid, card, player).await?;
            }
            Action::Continue { uid, card } => match self.lyrion.mode(player).await? {
                PlayerMode::Play => {
                    tracing::info!(card = %card.title, "already playing");
                    self.started(reader.id, uid, card, player);
                }
                PlayerMode::Pause => {
                    self.lyrion.resume(player).await?;
                    tracing::info!(card = %card.title, "resumed");
                    self.started(reader.id, uid, card, player);
                }
                PlayerMode::Stop => self.load(reader.id, uid, card, player).await?,
            },
            Action::Pause(player) => {
                self.lyrion.pause(player).await?;
                tracing::info!(%player, "paused");
            }
        }
        Ok(())
    }

    async fn load(
        &mut self,
        reader: ReaderId,
        uid: &TagUid,
        card: &Card,
        player: &PlayerId,
    ) -> Result<(), PlaybackError> {
        self.lyrion.play(player, &card.playback_ref).await?;
        tracing::info!(card = %card.title, playback = %card.playback_ref, "playing");
        self.started(reader, uid, card, player);
        Ok(())
    }

    /// Remember a successful start, so a failed one is never resumed.
    fn started(&mut self, reader: ReaderId, uid: &TagUid, card: &Card, player: &PlayerId) {
        self.sessions.insert(
            reader,
            Session {
                uid: uid.clone(),
                card: card.id,
                player: player.clone(),
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use std::future::ready;

    use mockall::{Sequence, predicate::eq};
    use sqlx::sqlite::SqlitePoolOptions;
    use time::PrimitiveDateTime;

    use super::*;
    use crate::{
        cards::NewCard,
        lyrion::{MockLyrionApi, PlaybackRef},
    };

    fn uid(s: &str) -> TagUid {
        s.parse().unwrap()
    }

    fn player(s: &str) -> PlayerId {
        PlayerId::new(s)
    }

    fn card(playlist: u32) -> Card {
        Card {
            cover_version: None,
            id: CardId::new(),
            title: format!("Bedtime Story {playlist}"),
            subtitle: None,
            image_url: None,
            playback_ref: PlaybackRef::playlist(playlist),
            created_at: PrimitiveDateTime::MIN,
        }
    }

    fn session(uid_: &str, card: &Card, player_: &str) -> Session {
        Session {
            uid: uid(uid_),
            card: card.id,
            player: player(player_),
        }
    }

    // ---- decide ----------------------------------------------------------

    #[test]
    fn unknown_tag_does_nothing() {
        let a = card(1);
        let s = session("A1", &a, "p1");
        let p = player("p1");
        for session in [None, Some(&s)] {
            let event = TagEvent::Inserted(uid("FF"));
            assert_eq!(decide(&event, None, &p, session), Action::Nothing);
        }
    }

    #[test]
    fn linked_tag_loads_its_card() {
        let (a, b) = (card(1), card(2));
        let p = player("p1");
        let event = TagEvent::Inserted(uid("A1"));
        let expected = Action::Load {
            uid: &uid("A1"),
            card: &a,
        };
        // Nothing started yet.
        assert_eq!(decide(&event, Some(&a), &p, None), expected);
        // Another card started last.
        let s = session("B1", &b, "p1");
        assert_eq!(decide(&event, Some(&a), &p, Some(&s)), expected);
        // The same card, but on another player (reader reconfigured).
        let s = session("A1", &a, "p0");
        assert_eq!(decide(&event, Some(&a), &p, Some(&s)), expected);
    }

    #[test]
    fn same_card_on_same_player_continues() {
        let a = card(1);
        let p = player("p1");
        let s = session("A1", &a, "p1");
        let event = TagEvent::Inserted(uid("A1"));
        assert_eq!(
            decide(&event, Some(&a), &p, Some(&s)),
            Action::Continue {
                uid: &uid("A1"),
                card: &a
            }
        );
        // Also with another tag of the same card.
        let event = TagEvent::Inserted(uid("A2"));
        assert_eq!(
            decide(&event, Some(&a), &p, Some(&s)),
            Action::Continue {
                uid: &uid("A2"),
                card: &a
            }
        );
    }

    #[test]
    fn removing_the_tag_that_started_it_pauses() {
        let a = card(1);
        let p = player("p1");
        let s = session("A1", &a, "p0");
        let event = TagEvent::Removed(uid("A1"));
        // The player it was started on, even if the reader changed since.
        assert_eq!(
            decide(&event, None, &p, Some(&s)),
            Action::Pause(&player("p0"))
        );
    }

    #[test]
    fn removing_another_tag_does_nothing() {
        let a = card(1);
        let p = player("p1");
        let s = session("A1", &a, "p1");
        let event = TagEvent::Removed(uid("FF"));
        assert_eq!(decide(&event, None, &p, Some(&s)), Action::Nothing);
        let event = TagEvent::Removed(uid("A1"));
        assert_eq!(decide(&event, None, &p, None), Action::Nothing);
    }

    #[test]
    fn replaced_by_a_linked_tag_counts_as_inserted() {
        let (a, b) = (card(1), card(2));
        let p = player("p1");
        let s = session("A1", &a, "p1");
        let event = TagEvent::Replaced {
            old: uid("A1"),
            new: uid("B1"),
        };
        assert_eq!(
            decide(&event, Some(&b), &p, Some(&s)),
            Action::Load {
                uid: &uid("B1"),
                card: &b
            }
        );
        let event = TagEvent::Replaced {
            old: uid("A1"),
            new: uid("A2"),
        };
        assert_eq!(
            decide(&event, Some(&a), &p, Some(&s)),
            Action::Continue {
                uid: &uid("A2"),
                card: &a
            }
        );
    }

    #[test]
    fn replaced_by_an_unknown_tag_counts_as_removed() {
        let a = card(1);
        let p = player("p1");
        let s = session("A1", &a, "p1");
        let event = TagEvent::Replaced {
            old: uid("A1"),
            new: uid("FF"),
        };
        assert_eq!(decide(&event, None, &p, Some(&s)), Action::Pause(&p));
        let event = TagEvent::Replaced {
            old: uid("EE"),
            new: uid("FF"),
        };
        assert_eq!(decide(&event, None, &p, Some(&s)), Action::Nothing);
    }

    // ---- worker ----------------------------------------------------------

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

    /// A card playing playlist 7, linked to tag `A1`.
    async fn cards_with_a_card() -> Cards {
        let cards = cards().await;
        let card = NewCard {
            title: "Bedtime Story 7".into(),
            subtitle: None,
            image_url: None,
            playback_ref: PlaybackRef::playlist(7),
        };
        cards.create(card, Some(&uid("A1"))).await.unwrap();
        cards
    }

    fn reader() -> Reader {
        Reader {
            id: ReaderId::new(),
            label: "Nursery".into(),
            player_id: player("aa:bb"),
        }
    }

    fn event(reader: &Reader, event: TagEvent) -> Command {
        Command::Event {
            reader: reader.clone(),
            event,
        }
    }

    fn expect_play(lyrion: &mut MockLyrionApi, seq: &mut Sequence, result: Result<(), ()>) {
        lyrion
            .expect_play()
            .with(eq(player("aa:bb")), eq(PlaybackRef::playlist(7)))
            .times(1)
            .in_sequence(seq)
            .returning(move |_, _| {
                Box::pin(ready(
                    result.map_err(|()| LyrionClientError::Rpc("nope".into())),
                ))
            });
    }

    fn expect_mode(lyrion: &mut MockLyrionApi, seq: &mut Sequence, mode: PlayerMode) {
        lyrion
            .expect_mode()
            .with(eq(player("aa:bb")))
            .times(1)
            .in_sequence(seq)
            .returning(move |_| Box::pin(ready(Ok(mode))));
    }

    fn expect_pause(lyrion: &mut MockLyrionApi, seq: &mut Sequence) {
        lyrion
            .expect_pause()
            .with(eq(player("aa:bb")))
            .times(1)
            .in_sequence(seq)
            .returning(|_| Box::pin(ready(Ok(()))));
    }

    #[tokio::test]
    async fn plays_pauses_and_resumes() {
        let mut lyrion = MockLyrionApi::new();
        let mut seq = Sequence::new();
        expect_play(&mut lyrion, &mut seq, Ok(()));
        expect_pause(&mut lyrion, &mut seq);
        expect_mode(&mut lyrion, &mut seq, PlayerMode::Pause);
        lyrion
            .expect_resume()
            .with(eq(player("aa:bb")))
            .times(1)
            .in_sequence(&mut seq)
            .returning(|_| Box::pin(ready(Ok(()))));
        let mut worker = Worker::new(cards_with_a_card().await, lyrion);
        let reader = reader();

        worker
            .handle(event(&reader, TagEvent::Inserted(uid("A1"))))
            .await;
        worker
            .handle(event(&reader, TagEvent::Removed(uid("A1"))))
            .await;
        worker
            .handle(event(&reader, TagEvent::Inserted(uid("A1"))))
            .await;
    }

    #[tokio::test]
    async fn stopped_player_plays_the_card_again() {
        let mut lyrion = MockLyrionApi::new();
        let mut seq = Sequence::new();
        expect_play(&mut lyrion, &mut seq, Ok(()));
        expect_pause(&mut lyrion, &mut seq);
        expect_mode(&mut lyrion, &mut seq, PlayerMode::Stop);
        expect_play(&mut lyrion, &mut seq, Ok(()));
        let mut worker = Worker::new(cards_with_a_card().await, lyrion);
        let reader = reader();

        worker
            .handle(event(&reader, TagEvent::Inserted(uid("A1"))))
            .await;
        worker
            .handle(event(&reader, TagEvent::Removed(uid("A1"))))
            .await;
        worker
            .handle(event(&reader, TagEvent::Inserted(uid("A1"))))
            .await;
    }

    #[tokio::test]
    async fn unknown_tag_never_calls_lyrion() {
        // Any call fails the test: no expectations are set.
        let mut worker = Worker::new(cards_with_a_card().await, MockLyrionApi::new());
        let reader = reader();

        worker
            .handle(event(&reader, TagEvent::Inserted(uid("FF"))))
            .await;
        worker
            .handle(event(&reader, TagEvent::Removed(uid("FF"))))
            .await;
    }

    #[tokio::test]
    async fn failed_play_is_not_resumed() {
        let mut lyrion = MockLyrionApi::new();
        let mut seq = Sequence::new();
        expect_play(&mut lyrion, &mut seq, Err(()));
        // No pause on removal, and a plain play (no mode check) next time.
        expect_play(&mut lyrion, &mut seq, Ok(()));
        let mut worker = Worker::new(cards_with_a_card().await, lyrion);
        let reader = reader();

        worker
            .handle(event(&reader, TagEvent::Inserted(uid("A1"))))
            .await;
        worker
            .handle(event(&reader, TagEvent::Removed(uid("A1"))))
            .await;
        worker
            .handle(event(&reader, TagEvent::Inserted(uid("A1"))))
            .await;
    }

    #[tokio::test]
    async fn deleted_reader_starts_over() {
        let mut lyrion = MockLyrionApi::new();
        let mut seq = Sequence::new();
        expect_play(&mut lyrion, &mut seq, Ok(()));
        // Not paused: the session is gone.
        let mut worker = Worker::new(cards_with_a_card().await, lyrion);
        let reader = reader();

        worker
            .handle(event(&reader, TagEvent::Inserted(uid("A1"))))
            .await;
        worker.handle(Command::Forget(reader.id)).await;
        worker
            .handle(event(&reader, TagEvent::Removed(uid("A1"))))
            .await;
    }
}
