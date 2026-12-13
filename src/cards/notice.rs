//! Feedback after an action: "Card created.", "Changes saved." etc.
//!
//! After a redirect, the outcome travels as `?done=…`. Only the values below
//! mean anything, so the URL can't put arbitrary text on the page.

use serde::Deserialize;

/// What just happened, as named in `?done=`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Done {
    Created,
    Saved,
    PlaylistChanged,
    Linked,
    Deleted,
}

impl Done {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Created => "created",
            Self::Saved => "saved",
            Self::PlaylistChanged => "playlist",
            Self::Linked => "linked",
            Self::Deleted => "deleted",
        }
    }

    fn parse(s: &str) -> Option<Self> {
        [
            Self::Created,
            Self::Saved,
            Self::PlaylistChanged,
            Self::Linked,
            Self::Deleted,
        ]
        .into_iter()
        .find(|done| done.as_str() == s)
    }

    /// `path` with this outcome attached, for a redirect.
    pub fn url(self, path: &str) -> String {
        format!("{path}?done={}", self.as_str())
    }
}

/// The `?done=` of a page. Unknown values are ignored rather than rejected:
/// they only cost the message.
#[derive(Debug, Default, Deserialize)]
pub struct DoneQuery {
    #[serde(default)]
    done: String,
}

impl DoneQuery {
    pub fn done(&self) -> Option<Done> {
        Done::parse(&self.done)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_through_the_query() {
        for done in [
            Done::Created,
            Done::Saved,
            Done::PlaylistChanged,
            Done::Linked,
            Done::Deleted,
        ] {
            let query = DoneQuery {
                done: done.as_str().into(),
            };
            assert_eq!(query.done(), Some(done));
        }
        assert_eq!(DoneQuery::default().done(), None);
        let query = DoneQuery {
            done: "<script>".into(),
        };
        assert_eq!(query.done(), None);
    }

    #[test]
    fn url() {
        assert_eq!(Done::Saved.url("/cards/x"), "/cards/x?done=saved");
    }
}
