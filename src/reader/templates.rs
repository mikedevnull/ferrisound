//! Reader status view model and its htmx partial.

use std::{borrow::Cow, time::Duration};

use askama::Template;
use askama_web::WebTemplate;

use super::{routes::ReaderForm, store::Reader, token::ReaderToken};
use crate::{
    i18n::{I18n, Msg},
    lyrion::Player,
    routes::Page,
};

/// A tag reader as shown in the UI.
pub struct ReaderView {
    /// Used in links and as the DOM id (`reader-{id}`) for htmx swaps.
    pub id: String,
    pub name: String,
    pub state: ReaderState,
}

impl ReaderView {
    pub fn new(reader: Reader, state: ReaderState) -> Self {
        Self {
            id: reader.id.to_string(),
            name: reader.label,
            state,
        }
    }
}

/// How long ago something happened, e.g. "5 min ago". Coarse on purpose:
/// it is only shown for readers that have been offline for over a minute.
fn format_ago(i18n: &I18n, elapsed: Duration) -> String {
    let minutes = elapsed.as_secs() / 60;
    match minutes {
        0 => i18n.t("ago-now"),
        1..60 => i18n.t_args("ago-minutes", &[("minutes", minutes.into())]),
        60..1440 => i18n.t_args("ago-hours", &[("hours", (minutes / 60).into())]),
        _ => i18n.t_args("ago-days", &[("days", (minutes / 1440).into())]),
    }
}

/// What the reader is currently doing.
pub enum ReaderState {
    /// Reader is not connected.
    Offline {
        /// How long ago it last reported; `None` if unknown.
        last_seen: Option<Duration>,
    },
    /// Connected, no tag on the reader.
    Idle,
    /// A tag linked to a card is on the reader.
    Active {
        title: String,
        subtitle: String,
        /// The card's image or its placeholder.
        image_url: String,
        /// The tag on the reader.
        uid: String,
    },
    /// A tag that isn't linked to any card is on the reader.
    UnknownTag { uid: String },
}

impl ReaderState {
    pub fn border_class(&self) -> &'static str {
        match self {
            Self::Offline { .. } => "border-error border-dashed",
            Self::Idle => "border-primary/30",
            Self::Active { .. } => "border-primary",
            Self::UnknownTag { .. } => "border-secondary",
        }
    }

    pub fn status_class(&self) -> &'static str {
        match self {
            Self::Offline { .. } => "status-error",
            Self::Idle => "status-neutral",
            Self::Active { .. } => "status-success",
            Self::UnknownTag { .. } => "status-warning",
        }
    }

    pub fn title(&self, i18n: &I18n) -> Cow<'_, str> {
        match self {
            Self::Offline { .. } => i18n.t("reader-offline").into(),
            Self::Idle => i18n.t("reader-idle").into(),
            Self::Active { title, .. } => title.as_str().into(),
            Self::UnknownTag { .. } => i18n.t("unknown-tag").into(),
        }
    }

    pub fn subtitle(&self, i18n: &I18n) -> Cow<'_, str> {
        match self {
            Self::Offline {
                last_seen: Some(last_seen),
            } => {
                let ago = format_ago(i18n, *last_seen);
                i18n.t_args("reader-last-seen", &[("ago", ago.into())])
                    .into()
            }
            Self::Offline { last_seen: None } => i18n.t("reader-not-connected").into(),
            Self::Idle => i18n.t("reader-waiting").into(),
            Self::Active { subtitle, .. } => subtitle.as_str().into(),
            Self::UnknownTag { uid } => i18n
                .t_args("reader-tag-uid", &[("uid", uid.as_str().into())])
                .into(),
        }
    }

    /// Card image; `None` renders an empty slot.
    pub fn image_url(&self) -> Option<&str> {
        match self {
            Self::Active { image_url, .. } => Some(image_url),
            _ => None,
        }
    }

    /// The UID of an unknown tag on the reader, for creating a card for it.
    pub fn unknown_uid(&self) -> Option<&str> {
        match self {
            Self::UnknownTag { uid } => Some(uid),
            _ => None,
        }
    }

    /// The UID of the linked tag on the reader, shown under the card title.
    pub fn active_uid(&self) -> Option<&str> {
        match self {
            Self::Active { uid, .. } => Some(uid),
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
    pub(crate) i18n: I18n,
    pub(crate) readers: Vec<ReaderView>,
}

/// Form for registering a new reader.
#[derive(Template, WebTemplate)]
#[template(path = "reader/new.html")]
pub struct NewReaderPage {
    pub(crate) version: &'static str,
    pub(crate) current_page: Page,
    pub(crate) i18n: I18n,
    /// Players to choose from, sorted by name.
    pub(crate) players: Vec<Player>,
    /// Lyrion could not be queried; `players` is empty.
    pub(crate) lyrion_unavailable: bool,
    /// Values to prefill: empty at first, the rejected input after an error.
    pub(crate) form: ReaderForm,
    /// Why the submitted form was rejected.
    pub(crate) error: Option<Msg>,
    pub(crate) max_label_chars: usize,
}

/// Form for changing or deleting an existing reader.
#[derive(Template, WebTemplate)]
#[template(path = "reader/configure.html")]
pub struct ConfigureReaderPage {
    pub(crate) version: &'static str,
    pub(crate) current_page: Page,
    pub(crate) i18n: I18n,
    /// The reader as currently stored.
    pub(crate) reader: Reader,
    /// Players to choose from, sorted by name.
    pub(crate) players: Vec<Player>,
    /// Lyrion could not be queried; `players` is empty and the player can't be changed.
    pub(crate) lyrion_unavailable: bool,
    /// Values to prefill: the stored ones at first, the rejected input after an error.
    pub(crate) form: ReaderForm,
    /// Why the submitted form was rejected.
    pub(crate) error: Option<Msg>,
    pub(crate) max_label_chars: usize,
}

impl ConfigureReaderPage {
    /// Whether the selected player is among `players`. If not (Lyrion is
    /// unreachable or forgot the player), it needs an option of its own.
    fn selected_player_listed(&self) -> bool {
        self.players
            .iter()
            .any(|player| player.id.as_str() == self.form.player_id)
    }
}

/// Confirmation after adding a reader; the only place its token is ever shown.
#[derive(Template, WebTemplate)]
#[template(path = "reader/created.html")]
pub struct ReaderCreatedPage {
    pub(crate) version: &'static str,
    pub(crate) current_page: Page,
    pub(crate) i18n: I18n,
    pub(crate) label: String,
    pub(crate) token: ReaderToken,
}

/// htmx partial: a single reader's status, swappable via `#reader-{id}`.
#[derive(Template, WebTemplate)]
#[template(path = "reader/_reader.html")]
pub struct ReaderPartial {
    pub(crate) i18n: I18n,
    pub reader: ReaderView,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render(state: ReaderState) -> String {
        ReaderPartial {
            i18n: I18n::default(),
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
            last_seen: Some(Duration::from_secs(125)),
        });
        assert!(html.contains("border-error border-dashed"));
        assert!(html.contains("status-error"));
        assert!(html.contains("Offline"));
        assert!(html.contains("Last seen 2 min ago"));
        assert!(!html.contains("<img"));
    }

    #[test]
    fn offline_without_last_seen() {
        let html = render(ReaderState::Offline { last_seen: None });
        assert!(html.contains("Offline"));
        assert!(html.contains("Not connected"));
        assert!(!html.contains("Last seen"));
    }

    #[test]
    fn idle() {
        let html = render(ReaderState::Idle);
        assert!(html.contains("border-primary/30"));
        assert!(html.contains("status-neutral"));
        assert!(html.contains("Waiting for a tag…"));
        assert!(!html.contains("<img"));
    }

    fn active(image_url: &str) -> ReaderState {
        ReaderState::Active {
            title: "Morning Mix".into(),
            subtitle: "Side A".into(),
            image_url: image_url.into(),
            uid: "04E19C77".into(),
        }
    }

    #[test]
    fn active_shows_card_and_uid() {
        let html = render(active("/covers/mix.jpg"));
        assert!(html.contains("status-success"));
        assert!(html.contains("Morning Mix"));
        assert!(html.contains("Side A"));
        assert!(html.contains("04E19C77"));
        assert!(html.contains(r#"<img src="/covers/mix.jpg""#));
        assert!(!html.contains("border-dashed"));
    }

    #[test]
    fn unknown_tag() {
        let html = render(ReaderState::UnknownTag {
            uid: "04E19C77".into(),
        });
        assert!(html.contains("border-secondary"));
        assert!(html.contains("status-warning"));
        assert!(html.contains("Unknown tag"));
        assert!(html.contains(r#"href="/cards/new?uid=04E19C77""#), "{html}");
        assert!(html.contains("UID 04E19C77"));
    }

    #[test]
    fn formats_ago() {
        let en = I18n::default();
        let min = |m: u64| format_ago(&en, Duration::from_secs(m * 60));
        assert_eq!(min(0), "just now");
        assert_eq!(format_ago(&en, Duration::from_secs(59)), "just now");
        assert_eq!(min(1), "1 min ago");
        assert_eq!(min(59), "59 min ago");
        assert_eq!(min(60), "1 h ago");
        assert_eq!(min(23 * 60 + 59), "23 h ago");
        assert_eq!(min(24 * 60), "1 day ago");
        assert_eq!(min(3 * 24 * 60), "3 days ago");

        let de = I18n::for_code("de").unwrap();
        let min = |m: u64| format_ago(&de, Duration::from_secs(m * 60));
        assert_eq!(min(5), "vor 5 Min.");
        assert_eq!(min(24 * 60), "vor 1 Tag");
        assert_eq!(min(3 * 24 * 60), "vor 3 Tagen");
    }

    #[test]
    fn polls_for_updates() {
        let html = render(ReaderState::Idle);
        assert!(html.contains(r#"hx-get="/readers/AB12/status""#));
        assert!(html.contains(r#"hx-swap="outerHTML""#));
    }

    #[test]
    fn id_and_configure_link() {
        let html = render(ReaderState::Idle);
        assert!(html.contains(r#"id="reader-AB12""#));
        assert!(html.contains(r#"href="/readers/AB12""#));
    }

    #[test]
    fn escapes_user_text() {
        let html = render(ReaderState::Active {
            title: "<script>".into(),
            subtitle: "a & b".into(),
            image_url: "/card-placeholder-1.webp".into(),
            uid: "04".into(),
        });
        assert!(!html.contains("<script>"));
        assert!(!html.contains("a & b"));
    }
}
