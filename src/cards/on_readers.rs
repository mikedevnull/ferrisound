//! The tags on readers right now, and which cards they belong to.

use std::{collections::HashMap, time::Instant};

use super::{Cards, Owner, TagUid};
use crate::reader::{LiveReaders, Readers};

/// A tag on an online reader.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TagOnReader {
    /// The reader's label.
    pub reader: String,
    pub uid: TagUid,
    /// The card the tag is linked to; `None` for an unknown tag.
    pub owner: Option<Owner>,
}

/// The tags on online readers, ordered by reader label.
pub async fn tags_on_readers(
    readers: &Readers,
    live: &LiveReaders,
    cards: &Cards,
    now: Instant,
) -> sqlx::Result<Vec<TagOnReader>> {
    let tags: HashMap<_, _> = live
        .all()
        .into_iter()
        .filter(|(_, state)| state.is_online(now))
        .filter_map(|(id, state)| Some((id, state.tag?)))
        .collect();
    if tags.is_empty() {
        return Ok(Vec::new());
    }
    let uids: Vec<_> = tags.values().cloned().collect();
    let owners = cards.owners(&uids).await?;
    // Sorted by label; a reader deleted meanwhile is left out.
    Ok(readers
        .list()
        .await?
        .into_iter()
        .filter_map(|reader| {
            let uid = tags.get(&reader.id)?.clone();
            Some(TagOnReader {
                reader: reader.label,
                owner: owners.get(&uid).cloned(),
                uid,
            })
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use sqlx::sqlite::SqlitePoolOptions;

    use super::*;
    use crate::{
        cards::NewCard,
        lyrion::{PlaybackRef, PlayerId},
    };

    fn uid(s: &str) -> TagUid {
        s.parse().unwrap()
    }

    #[tokio::test]
    async fn lists_tags_on_online_readers_with_their_owners() {
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        sqlx::migrate!("./migrations").run(&pool).await.unwrap();
        let (readers, cards, live) = (
            Readers::new(pool.clone()),
            Cards::new(pool),
            LiveReaders::new(),
        );
        let player = PlayerId::new("aa:bb");
        let now = Instant::now();
        let card = NewCard {
            title: "Morning Mix".into(),
            subtitle: None,
            image_url: None,
            playback_ref: PlaybackRef::playlist(7),
        };
        let mix = cards.create(card, Some(&uid("0A"))).await.unwrap();
        for (label, tag, ago) in [
            ("Kitchen", Some("0A"), 0),
            ("Attic", Some("0B"), 10),
            ("Bedroom", None, 0),
            ("Cellar", Some("0C"), 300),
        ] {
            let (reader, _) = readers.create(label, &player).await.unwrap();
            let at = now - Duration::from_secs(ago);
            live.report(reader.id, tag.map(uid), at);
        }
        readers.create("Den", &player).await.unwrap();

        let tags = tags_on_readers(&readers, &live, &cards, now).await.unwrap();

        assert_eq!(
            tags,
            [
                TagOnReader {
                    reader: "Attic".into(),
                    uid: uid("0B"),
                    owner: None,
                },
                TagOnReader {
                    reader: "Kitchen".into(),
                    uid: uid("0A"),
                    owner: Some(Owner {
                        id: mix,
                        title: "Morning Mix".into(),
                    }),
                },
            ]
        );
    }
}
