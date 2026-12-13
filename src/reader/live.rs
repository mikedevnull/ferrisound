//! What readers report: the tag on them and when they were last heard from.
//!
//! Kept in memory only. After a server restart, a reader's state is unknown
//! until it reports again, which it does at least every 30 seconds.

use std::{
    collections::HashMap,
    fmt,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use super::ReaderId;
use crate::cards::TagUid;

/// A reader is shown as offline when it hasn't reported for this long:
/// three missed reports at the protocol's 30 second interval.
pub const OFFLINE_AFTER: Duration = Duration::from_secs(90);

/// The last report of a reader.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiveState {
    /// The tag on the reader, `None` if there is none.
    pub tag: Option<TagUid>,
    pub last_seen: Instant,
}

impl LiveState {
    pub fn is_online(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.last_seen) < OFFLINE_AFTER
    }
}

/// A change of the tag on a reader, worked out from two reports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TagEvent {
    Inserted(TagUid),
    Replaced { old: TagUid, new: TagUid },
    Removed(TagUid),
}

impl fmt::Display for TagEvent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Inserted(uid) => write!(f, "tag {uid} inserted"),
            Self::Replaced { old, new } => write!(f, "tag {old} replaced by {new}"),
            Self::Removed(uid) => write!(f, "tag {uid} removed"),
        }
    }
}

/// The event between the `previous` report (`None` if there was none yet)
/// and the `current` one, if the tag changed.
pub fn tag_event(previous: Option<&Option<TagUid>>, current: &Option<TagUid>) -> Option<TagEvent> {
    // Without a previous report, the reader's state is only remembered.
    let previous = previous?;
    match (previous, current) {
        (None, Some(new)) => Some(TagEvent::Inserted(new.clone())),
        (Some(old), Some(new)) if old != new => Some(TagEvent::Replaced {
            old: old.clone(),
            new: new.clone(),
        }),
        (Some(old), None) => Some(TagEvent::Removed(old.clone())),
        _ => None,
    }
}

/// The live state of all readers that reported since the server started.
#[derive(Debug, Clone, Default)]
pub struct LiveReaders {
    states: Arc<Mutex<HashMap<ReaderId, LiveState>>>,
}

impl LiveReaders {
    pub fn new() -> Self {
        Self::default()
    }

    /// Record a report and return the resulting event, if any.
    pub fn report(&self, id: ReaderId, tag: Option<TagUid>, now: Instant) -> Option<TagEvent> {
        let mut states = self.lock();
        let event = tag_event(states.get(&id).map(|state| &state.tag), &tag);
        states.insert(
            id,
            LiveState {
                tag,
                last_seen: now,
            },
        );
        event
    }

    /// The last report of a reader, `None` if it hasn't reported yet.
    pub fn get(&self, id: ReaderId) -> Option<LiveState> {
        self.lock().get(&id).cloned()
    }

    /// The last reports of all readers that reported since the server started.
    pub fn all(&self) -> Vec<(ReaderId, LiveState)> {
        self.lock()
            .iter()
            .map(|(id, state)| (*id, state.clone()))
            .collect()
    }

    /// Forget a reader, e.g. because it was deleted.
    pub fn remove(&self, id: ReaderId) {
        self.lock().remove(&id);
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<ReaderId, LiveState>> {
        // The map stays consistent even if a holder panicked: every update is a single insert/remove.
        self.states
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn uid(s: &str) -> TagUid {
        s.parse().unwrap()
    }

    /// One test per row of the table in docs/reader-protocol.md.
    #[test]
    fn events_follow_the_protocol_table() {
        let (a, b) = (Some(uid("0A")), Some(uid("0B")));
        // Unknown, the server has just started
        assert_eq!(tag_event(None, &a), None);
        assert_eq!(tag_event(None, &None), None);
        // No tag -> Tag A
        assert_eq!(
            tag_event(Some(&None), &a),
            Some(TagEvent::Inserted(uid("0A")))
        );
        // Tag A -> Tag A
        assert_eq!(tag_event(Some(&a), &a), None);
        // Tag A -> Tag B
        assert_eq!(
            tag_event(Some(&a), &b),
            Some(TagEvent::Replaced {
                old: uid("0A"),
                new: uid("0B")
            })
        );
        // Tag A -> No tag
        assert_eq!(
            tag_event(Some(&a), &None),
            Some(TagEvent::Removed(uid("0A")))
        );
        // No tag -> No tag
        assert_eq!(tag_event(Some(&None), &None), None);
    }

    #[test]
    fn report_compares_with_previous_report_of_the_same_reader() {
        let live = LiveReaders::new();
        let (kitchen, attic) = (ReaderId::new(), ReaderId::new());
        let now = Instant::now();

        assert_eq!(live.report(kitchen, None, now), None);
        assert_eq!(live.report(attic, Some(uid("0B")), now), None);
        assert_eq!(
            live.report(kitchen, Some(uid("0A")), now),
            Some(TagEvent::Inserted(uid("0A")))
        );
        assert_eq!(live.report(attic, Some(uid("0B")), now), None);
        assert_eq!(live.get(kitchen).unwrap().tag, Some(uid("0A")));
    }

    #[test]
    fn removed_reader_starts_over() {
        let live = LiveReaders::new();
        let id = ReaderId::new();
        let now = Instant::now();
        live.report(id, None, now);

        live.remove(id);

        assert_eq!(live.get(id), None);
        assert_eq!(live.report(id, Some(uid("0A")), now), None);
    }

    #[test]
    fn all_returns_every_report() {
        let live = LiveReaders::new();
        let (kitchen, attic) = (ReaderId::new(), ReaderId::new());
        let now = Instant::now();
        assert!(live.all().is_empty());

        live.report(kitchen, Some(uid("0A")), now);
        live.report(attic, None, now);

        let mut all = live.all();
        all.sort_by_key(|(id, _)| *id == attic);
        assert_eq!(all.len(), 2);
        assert_eq!(all[0], (kitchen, live.get(kitchen).unwrap()));
        assert_eq!(all[1].1.tag, None);
    }

    #[test]
    fn offline_after_90_seconds() {
        let now = Instant::now();
        let state = LiveState {
            tag: None,
            last_seen: now,
        };
        assert!(state.is_online(now));
        assert!(state.is_online(now + Duration::from_secs(89)));
        assert!(!state.is_online(now + OFFLINE_AFTER));
    }
}
