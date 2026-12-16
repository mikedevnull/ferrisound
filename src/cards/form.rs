//! The card form: what it submits and how that is validated.

use serde::Deserialize;

use super::{Card, CoverSource, NewCard, Pick, TagUid};
use crate::lyrion::PlaybackRef;

pub const MAX_TITLE_CHARS: usize = 100;

/// Fields of the card form, as submitted. The create form also carries the
/// pick and the tag to link in hidden fields.
#[derive(Debug, Default, Clone, Deserialize)]
#[serde(default)]
pub struct CardForm {
    pub title: String,
    pub subtitle: String,
    pub image_url: String,
    pub playback_ref: String,
    /// Tag to link on save; empty for none.
    pub uid: String,
}

/// Validated title, subtitle and image.
#[derive(Debug, PartialEq, Eq)]
pub struct Details<'a> {
    pub title: &'a str,
    pub subtitle: Option<&'a str>,
    pub image_url: Option<&'a str>,
}

impl CardForm {
    /// The form prefilled with a stored card, for editing it.
    pub fn from_card(card: &Card) -> Self {
        Self {
            title: card.title.clone(),
            subtitle: card.subtitle.clone().unwrap_or_default(),
            image_url: card.image_url.clone().unwrap_or_default(),
            playback_ref: card.playback_ref.to_string(),
            uid: String::new(),
        }
    }

    /// Title, subtitle and image, or a message for the user.
    pub fn validate_details(&self) -> Result<Details<'_>, &'static str> {
        let title = self.title.trim();
        if title.is_empty() {
            return Err("Enter a title for the card.");
        }
        if title.chars().count() > MAX_TITLE_CHARS {
            return Err("The title is too long.");
        }
        let image_url = non_empty(&self.image_url);
        if image_url.is_some_and(|url| CoverSource::parse(url).is_none()) {
            return Err("The image URL must start with http:// or https://.");
        }
        Ok(Details {
            title,
            subtitle: non_empty(&self.subtitle),
            image_url,
        })
    }

    /// The tag to link, if any, or a message for the user.
    pub fn validate_uid(&self) -> Result<Option<TagUid>, &'static str> {
        match self.uid.trim() {
            "" => Ok(None),
            uid => uid
                .parse()
                .map(Some)
                .map_err(|_| "The tag's UID is invalid."),
        }
    }

    /// Everything needed to create a card, or a message for the user.
    pub fn validate_new(&self) -> Result<(NewCard, Option<TagUid>), &'static str> {
        let details = self.validate_details()?;
        let uid = self.validate_uid()?;
        let playback_ref = self.playback_ref.trim();
        if playback_ref.is_empty() {
            return Err("Choose what the card plays.");
        }
        let card = NewCard {
            title: details.title.to_owned(),
            subtitle: details.subtitle.map(ToOwned::to_owned),
            image_url: details.image_url.map(ToOwned::to_owned),
            playback_ref: PlaybackRef::new(playback_ref),
        };
        Ok((card, uid))
    }

    /// A pick as submitted by the picker, validated like a new card.
    pub fn validate_pick(&self) -> Result<Pick, &'static str> {
        let (card, _) = self.validate_new()?;
        Ok(Pick {
            playback_ref: card.playback_ref,
            title: card.title,
            subtitle: card.subtitle,
            image_url: card.image_url,
        })
    }

    /// The image to preview before its cover is stored: the entered URL if it
    /// would be accepted. The browser can't load Lyrion artwork itself, so
    /// ferrisound passes it on.
    pub fn preview_url(&self) -> Option<String> {
        let image_url = non_empty(&self.image_url)?;
        Some(match CoverSource::parse(image_url)? {
            CoverSource::Url(_) => image_url.to_owned(),
            CoverSource::Lyrion(id) => format!("/cards/artwork/{id}"),
        })
    }
}

fn non_empty(s: &str) -> Option<&str> {
    Some(s.trim()).filter(|s| !s.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn form(title: &str, subtitle: &str, image_url: &str) -> CardForm {
        CardForm {
            title: title.into(),
            subtitle: subtitle.into(),
            image_url: image_url.into(),
            playback_ref: "playlist_id:7".into(),
            uid: String::new(),
        }
    }

    #[test]
    fn trims_and_drops_empty_values() {
        let form = form(" Morning Mix ", "  ", "");
        assert_eq!(
            form.validate_details(),
            Ok(Details {
                title: "Morning Mix",
                subtitle: None,
                image_url: None,
            })
        );
        let form = CardForm {
            subtitle: " Side A ".into(),
            image_url: " https://example.com/mix.jpg ".into(),
            ..form
        };
        let details = form.validate_details().unwrap();
        assert_eq!(details.subtitle, Some("Side A"));
        assert_eq!(details.image_url, Some("https://example.com/mix.jpg"));
    }

    #[test]
    fn title_is_required_and_limited() {
        assert!(form("  ", "", "").validate_details().is_err());
        assert!(form(&"ü".repeat(100), "", "").validate_details().is_ok());
        assert!(form(&"ü".repeat(101), "", "").validate_details().is_err());
    }

    #[test]
    fn image_url_must_be_http_or_lyrion_artwork() {
        for url in ["http://x/a.jpg", "https://x/a.jpg"] {
            assert!(form("T", "", url).validate_details().is_ok(), "{url}");
            assert_eq!(form("T", "", url).preview_url().as_deref(), Some(url));
        }
        for url in [
            "javascript:alert(1)",
            "/a.jpg",
            "a.jpg",
            "ftp://x/a.jpg",
            "data:image/png,",
        ] {
            assert!(form("T", "", url).validate_details().is_err(), "{url}");
            assert_eq!(form("T", "", url).preview_url(), None);
        }
        let lyrion = form("T", "", "lyrion:1a2b3c4d");
        assert!(lyrion.validate_details().is_ok());
        assert_eq!(
            lyrion.preview_url().as_deref(),
            Some("/cards/artwork/1a2b3c4d")
        );
    }

    #[test]
    fn validates_new_card() {
        let (card, uid) = form(" Morning Mix ", "", "").validate_new().unwrap();
        assert_eq!(card.title, "Morning Mix");
        assert_eq!(card.playback_ref, PlaybackRef::new("playlist_id:7"));
        assert_eq!(uid, None);

        let with_uid = CardForm {
            uid: "04:e1".into(),
            ..form("T", "", "")
        };
        assert_eq!(
            with_uid.validate_new().unwrap().1,
            Some("04E1".parse().unwrap())
        );

        let bad_uid = CardForm {
            uid: "nope".into(),
            ..form("T", "", "")
        };
        assert!(bad_uid.validate_new().is_err());

        let no_playback = CardForm {
            playback_ref: " ".into(),
            ..form("T", "", "")
        };
        assert!(no_playback.validate_new().is_err());
    }
}
