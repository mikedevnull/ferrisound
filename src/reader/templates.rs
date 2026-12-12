//! Reader card view model and its htmx partial.

use std::borrow::Cow;

use askama::Template;
use askama_web::WebTemplate;

use crate::{lyrion::Player, routes::Page};

/// A card reader as shown in the UI.
pub struct ReaderView {
    /// Used in links and as the DOM id (`reader-{id}`) for htmx swaps.
    pub id: String,
    pub name: String,
    pub state: ReaderState,
}

/// What the reader is currently doing.
pub enum ReaderState {
    /// Reader is not connected.
    Offline {
        /// Human-readable, already formatted (e.g. "2 min ago").
        last_seen: String,
    },
    /// Connected, no card on the reader.
    Idle,
    /// A known card is on the reader.
    Active {
        title: String,
        subtitle: String,
        image_url: Option<String>,
    },
    /// A card that is not configured yet is on the reader.
    NewCard { uid: String },
}

impl ReaderState {
    pub fn border_class(&self) -> &'static str {
        match self {
            Self::Offline { .. } => "border-error border-dashed",
            Self::Idle => "border-primary/30",
            Self::Active { .. } => "border-primary",
            Self::NewCard { .. } => "border-secondary",
        }
    }

    pub fn status_class(&self) -> &'static str {
        match self {
            Self::Offline { .. } => "status-error",
            Self::Idle => "status-neutral",
            Self::Active { .. } => "status-success",
            Self::NewCard { .. } => "status-warning",
        }
    }

    pub fn title(&self) -> &str {
        match self {
            Self::Offline { .. } => "Offline",
            Self::Idle => "Idle",
            Self::Active { title, .. } => title,
            Self::NewCard { .. } => "New card detected",
        }
    }

    pub fn subtitle(&self) -> Cow<'_, str> {
        match self {
            Self::Offline { last_seen } => format!("Last seen {last_seen}").into(),
            Self::Idle => "Waiting for a card…".into(),
            Self::Active { subtitle, .. } => subtitle.as_str().into(),
            Self::NewCard { uid } => format!("UID {uid}").into(),
        }
    }

    /// Card image; `None` renders the placeholder.
    pub fn image_url(&self) -> Option<&str> {
        match self {
            Self::Active { image_url, .. } => image_url.as_deref(),
            _ => None,
        }
    }
}

/// Full page listing all readers.
#[derive(Template, WebTemplate)]
#[template(path = "reader/index.html")]
pub struct ReaderIndexPage {
    pub(crate) version: &'static str,
    pub(crate) current_page: Page,
    pub(crate) readers: Vec<ReaderView>,
}

/// Form for registering a new reader.
#[derive(Template, WebTemplate)]
#[template(path = "reader/new.html")]
pub struct NewReaderPage {
    pub(crate) version: &'static str,
    pub(crate) current_page: Page,
    /// Players to choose from, sorted by name.
    pub(crate) players: Vec<Player>,
    /// Lyrion could not be queried; `players` is empty.
    pub(crate) lyrion_unavailable: bool,
}

/// htmx partial: a single reader card, swappable via `#reader-{id}`.
#[derive(Template, WebTemplate)]
#[template(path = "reader/_reader.html")]
pub struct ReaderPartial {
    pub reader: ReaderView,
}

/// Placeholder data until readers come from the backend: one per state.
pub fn demo_readers() -> Vec<ReaderView> {
    let reader = |id: &str, name: &str, state| ReaderView {
        id: id.into(),
        name: name.into(),
        state,
    };
    vec![
        reader(
            "7F3A",
            "Kitchen",
            ReaderState::Offline {
                last_seen: "2 min ago".into(),
            },
        ),
        reader("1B2C", "Living room", ReaderState::Idle),
        reader(
            "9D4E",
            "Kids room",
            ReaderState::Active {
                title: "Card title".into(),
                subtitle: "Subtitle".into(),
                image_url: Some("/ferrisound-icon.svg".into()),
            },
        ),
        reader(
            "5A6B",
            "Bedroom",
            ReaderState::NewCard {
                uid: "04:E1:9C:77".into(),
            },
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render(state: ReaderState) -> String {
        ReaderPartial {
            reader: ReaderView {
                id: "AB12".into(),
                name: "Kitchen".into(),
                state,
            },
        }
        .render()
        .unwrap()
    }

    #[test]
    fn offline() {
        let html = render(ReaderState::Offline {
            last_seen: "2 min ago".into(),
        });
        assert!(html.contains("border-error border-dashed"));
        assert!(html.contains("status-error"));
        assert!(html.contains("Offline"));
        assert!(html.contains("Last seen 2 min ago"));
        assert!(!html.contains("<img"));
    }

    #[test]
    fn idle() {
        let html = render(ReaderState::Idle);
        assert!(html.contains("border-primary/30"));
        assert!(html.contains("status-neutral"));
        assert!(html.contains("Waiting for a card…"));
        assert!(!html.contains("<img"));
    }

    #[test]
    fn active_with_image() {
        let html = render(ReaderState::Active {
            title: "Abbey Road".into(),
            subtitle: "The Beatles".into(),
            image_url: Some("/covers/abbey.jpg".into()),
        });
        assert!(html.contains("status-success"));
        assert!(html.contains("Abbey Road"));
        assert!(html.contains("The Beatles"));
        assert!(html.contains(r#"<img src="/covers/abbey.jpg""#));
    }

    #[test]
    fn active_without_image_shows_placeholder() {
        let html = render(ReaderState::Active {
            title: "Abbey Road".into(),
            subtitle: "The Beatles".into(),
            image_url: None,
        });
        assert!(!html.contains("<img"));
        assert!(html.contains("border-dashed"));
    }

    #[test]
    fn new_card() {
        let html = render(ReaderState::NewCard {
            uid: "04:E1:9C:77".into(),
        });
        assert!(html.contains("border-secondary"));
        assert!(html.contains("status-warning"));
        assert!(html.contains("New card detected"));
        assert!(html.contains("UID 04:E1:9C:77"));
    }

    #[test]
    fn id_and_configure_link() {
        let html = render(ReaderState::Idle);
        assert!(html.contains(r#"id="reader-AB12""#));
        assert!(html.contains(r#"href="/readers/AB12/configure""#));
    }

    #[test]
    fn escapes_user_text() {
        let html = render(ReaderState::Active {
            title: "<script>".into(),
            subtitle: "a & b".into(),
            image_url: None,
        });
        assert!(!html.contains("<script>"));
        assert!(!html.contains("a & b"));
    }
}
