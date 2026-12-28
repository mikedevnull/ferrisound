//! Pages of the cards UI.

use askama::Template;
use askama_web::WebTemplate;
use url::form_urlencoded;

use super::{Card, CardId, CardSummary, Pick, TagUid, form::CardForm, on_readers::TagOnReader};
use crate::{
    i18n::{I18n, Msg},
    routes::Page,
};

/// All cards as a grid.
#[derive(Template, WebTemplate)]
#[template(path = "cards/index.html")]
pub struct CardsPage {
    pub(crate) version: &'static str,
    pub(crate) current_page: Page,
    pub(crate) i18n: I18n,
    /// Sorted by title.
    pub(crate) cards: Vec<CardSummary>,
    pub(crate) unknown_tags: Vec<TagOnReader>,
    /// What just happened, e.g. "Card deleted."
    pub(crate) notice: Option<String>,
}

/// htmx partial: the unknown tags on readers right now, offered for new cards.
#[derive(Template, WebTemplate)]
#[template(path = "cards/unknown_tags.html")]
pub struct UnknownTagsPartial {
    pub(crate) i18n: I18n,
    pub unknown_tags: Vec<TagOnReader>,
}

/// Choose a card to link a tag to.
#[derive(Template, WebTemplate)]
#[template(path = "cards/link.html")]
pub struct LinkTagPage {
    pub(crate) version: &'static str,
    pub(crate) current_page: Page,
    pub(crate) i18n: I18n,
    pub(crate) uid: TagUid,
    /// Sorted by title.
    pub(crate) cards: Vec<CardSummary>,
}

/// What choosing an item in the picker does.
pub enum PickTarget {
    /// Open the create form prefilled with the pick, keeping the tag to link.
    NewCard { uid: Option<TagUid> },
    /// Post the pick to the card, replacing what it plays.
    Card(CardId),
}

/// Choose a playlist from Lyrion. Filtered in the browser.
#[derive(Template, WebTemplate)]
#[template(path = "cards/picker.html")]
pub struct PickerPage {
    pub(crate) version: &'static str,
    pub(crate) current_page: Page,
    pub(crate) i18n: I18n,
    pub(crate) heading: Msg,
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
    /// Where to post the pick to, if choosing it submits a form.
    fn post_url(&self) -> Option<String> {
        match &self.target {
            PickTarget::NewCard { .. } => None,
            PickTarget::Card(id) => Some(format!("/cards/{id}/playback")),
        }
    }

    /// Where choosing `pick` leads, if it is a link.
    fn pick_url(&self, pick: &Pick) -> String {
        match &self.target {
            PickTarget::Card(_) => String::new(),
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
    pub(crate) i18n: I18n,
    /// The pick at first, the rejected input after an error.
    pub(crate) form: CardForm,
    /// Why the submitted form was rejected.
    pub(crate) error: Option<Msg>,
    /// The image to show at first.
    pub(crate) preview: String,
    /// Shown while there is no image.
    pub(crate) placeholder: &'static str,
    /// Back to the picker, keeping the tag to link.
    pub(crate) picker_url: String,
    pub(crate) max_title_chars: usize,
}

/// A single card: edit it, change what it plays, link tags, delete it.
#[derive(Template, WebTemplate)]
#[template(path = "cards/edit.html")]
pub struct CardPage {
    pub(crate) version: &'static str,
    pub(crate) current_page: Page,
    pub(crate) i18n: I18n,
    /// The card as stored.
    pub(crate) card: Card,
    /// The stored values at first, the rejected input after an error.
    pub(crate) form: CardForm,
    /// Why the submitted form was rejected.
    pub(crate) error: Option<Msg>,
    /// The image to show at first.
    pub(crate) preview: String,
    /// Shown while there is no image.
    pub(crate) placeholder: &'static str,
    pub(crate) tags: CardTags,
    pub(crate) max_title_chars: usize,
    /// What just happened, e.g. "Changes saved."
    pub(crate) notice: Option<String>,
}

impl CardPage {
    /// The question before deleting the card.
    fn delete_confirmation(&self) -> String {
        let tags = self.tags.linked.len() as i64;
        self.i18n
            .t_args("card-delete-confirm", &[("tags", tags.into())])
    }
}

/// A tag linked to the card.
pub struct LinkedTag {
    pub uid: TagUid,
    /// The label of the reader it is on right now, if any.
    pub reader: Option<String>,
}

/// The tags section of a card's page.
pub struct CardTags {
    pub card_id: CardId,
    /// Ordered by UID.
    pub linked: Vec<LinkedTag>,
    /// Tags on readers right now that aren't linked to this card: unknown, or
    /// linked to another card.
    pub others: Vec<TagOnReader>,
}

impl CardTags {
    pub fn new(card_id: CardId, linked: Vec<TagUid>, on_readers: Vec<TagOnReader>) -> Self {
        let reader_of = |uid: &TagUid| {
            on_readers
                .iter()
                .find(|tag| &tag.uid == uid)
                .map(|tag| tag.reader.clone())
        };
        let linked = linked
            .into_iter()
            .map(|uid| LinkedTag {
                reader: reader_of(&uid),
                uid,
            })
            .collect();
        let others = on_readers
            .into_iter()
            .filter(|tag| tag.owner.as_ref().is_none_or(|owner| owner.id != card_id))
            .collect();
        Self {
            card_id,
            linked,
            others,
        }
    }
}

/// htmx partial: the tags section of a card's page, swappable via `#card-tags`.
#[derive(Template, WebTemplate)]
#[template(path = "cards/tags.html")]
pub struct CardTagsPartial {
    pub(crate) i18n: I18n,
    pub tags: CardTags,
    /// What the request just did, e.g. "Tag 04E1 linked." Replaces the page's
    /// notice; polling leaves it alone.
    pub notice: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cards::Owner;

    fn uid(s: &str) -> TagUid {
        s.parse().unwrap()
    }

    #[test]
    fn card_tags_split_linked_from_other_tags_on_readers() {
        let (this, other) = (CardId::new(), CardId::new());
        let on_reader = |reader: &str, tag: &str, owner: Option<CardId>| TagOnReader {
            reader: reader.into(),
            uid: uid(tag),
            owner: owner.map(|id| Owner {
                id,
                title: "Some card".into(),
            }),
        };
        let tags = CardTags::new(
            this,
            vec![uid("01"), uid("02")],
            vec![
                on_reader("Attic", "03", None),
                on_reader("Den", "04", Some(other)),
                on_reader("Kitchen", "01", Some(this)),
            ],
        );

        let linked: Vec<_> = tags
            .linked
            .iter()
            .map(|t| (t.uid.as_str(), t.reader.as_deref()))
            .collect();
        assert_eq!(linked, [("01", Some("Kitchen")), ("02", None)]);
        let others: Vec<_> = tags.others.iter().map(|t| t.uid.as_str()).collect();
        assert_eq!(others, ["03", "04"]);
    }
}
