//! Pages of the cards UI.

use askama::Template;
use askama_web::WebTemplate;
use url::form_urlencoded;

use super::{Card, CardSummary, Pick, TagUid, form::CardForm};
use crate::routes::Page;

/// All cards as a grid.
#[derive(Template, WebTemplate)]
#[template(path = "cards/index.html")]
pub struct CardsPage {
    pub(crate) version: &'static str,
    pub(crate) current_page: Page,
    /// Sorted by title.
    pub(crate) cards: Vec<CardSummary>,
}

/// What choosing an item in the picker does.
pub enum PickTarget {
    /// Open the create form prefilled with the pick, keeping the tag to link.
    NewCard { uid: Option<TagUid> },
}

/// Choose a playlist from Lyrion. Filtered in the browser.
#[derive(Template, WebTemplate)]
#[template(path = "cards/picker.html")]
pub struct PickerPage {
    pub(crate) version: &'static str,
    pub(crate) current_page: Page,
    pub(crate) heading: &'static str,
    /// Where "Cancel" leads.
    pub(crate) cancel_url: String,
    /// This page again, for retrying after Lyrion was unreachable.
    pub(crate) retry_url: String,
    /// Sorted by title.
    pub(crate) picks: Vec<Pick>,
    /// Lyrion could not be queried; `picks` is empty.
    pub(crate) lyrion_unavailable: bool,
    pub(crate) target: PickTarget,
}

impl PickerPage {
    /// Where choosing `pick` leads.
    fn pick_url(&self, pick: &Pick) -> String {
        match &self.target {
            PickTarget::NewCard { uid } => {
                let mut query = form_urlencoded::Serializer::new(String::new());
                query.append_pair("playback_ref", pick.playback_ref.as_str());
                query.append_pair("title", &pick.title);
                if let Some(subtitle) = &pick.subtitle {
                    query.append_pair("subtitle", subtitle);
                }
                if let Some(image_url) = &pick.image_url {
                    query.append_pair("image_url", image_url);
                }
                if let Some(uid) = uid {
                    query.append_pair("uid", uid.as_str());
                }
                format!("/cards/new/form?{}", query.finish())
            }
        }
    }
}

/// The URL of the playlist picker for a new card, keeping the tag to link.
pub fn new_card_picker_url(uid: Option<&TagUid>) -> String {
    match uid {
        Some(uid) => format!("/cards/new?uid={uid}"),
        None => "/cards/new".into(),
    }
}

/// The form for a new card, prefilled from the pick.
#[derive(Template, WebTemplate)]
#[template(path = "cards/new.html")]
pub struct NewCardPage {
    pub(crate) version: &'static str,
    pub(crate) current_page: Page,
    /// The pick at first, the rejected input after an error.
    pub(crate) form: CardForm,
    /// Why the submitted form was rejected.
    pub(crate) error: Option<&'static str>,
    /// Shown while the image URL is empty.
    pub(crate) placeholder: &'static str,
    /// Back to the picker, keeping the tag to link.
    pub(crate) picker_url: String,
    pub(crate) max_title_chars: usize,
}

/// A single card.
#[derive(Template, WebTemplate)]
#[template(path = "cards/show.html")]
pub struct CardPage {
    pub(crate) version: &'static str,
    pub(crate) current_page: Page,
    pub(crate) card: Card,
    /// Linked tags, ordered by UID.
    pub(crate) tags: Vec<TagUid>,
}
