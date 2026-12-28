//! Translations of the UI, using Fluent (`locales/<lang>/*.ftl`).
//!
//! Each request picks one language ([`I18n`] is an extractor): the `lang`
//! cookie if it names a supported language, else the browser's
//! `Accept-Language`, else English. Templates get the [`I18n`] as a field and
//! call `{{ i18n.t("message-id") }}`. See `docs/i18n.md`.

use std::{
    borrow::Cow,
    collections::HashMap,
    future::{Ready, ready},
};

use actix_web::{
    FromRequest, HttpRequest, HttpResponse,
    cookie::{Cookie, SameSite, time::Duration},
    dev::Payload,
    http::header::{self, Header, Preference},
    web::{self, Form, ServiceConfig},
};
use askama::filters::{Html, Safe, escape};
use fluent_templates::{LanguageIdentifier, Loader, fluent_bundle::FluentValue, langid};
use serde::Deserialize;

fluent_templates::static_loader! {
    static LOCALES = {
        locales: "./locales",
        fallback_language: "en",
        // No Unicode isolation marks around placeables: they'd end up in the
        // HTML (and in text that tests and users search for).
        customise: |bundle| bundle.set_use_isolating(false),
    };
}

/// The cookie that keeps the language chosen in the UI.
const COOKIE: &str = "lang";

/// The languages the UI is translated into, with their names in that language.
pub const LANGUAGES: &[(&str, &str)] = &[("en", "English"), ("de", "Deutsch")];

/// The id of a message without variables, for code that doesn't know the
/// language. Show it with `i18n.t(msg.0)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Msg(pub &'static str);

/// The language of a request, for looking up messages.
#[derive(Clone, Debug)]
pub struct I18n {
    lang: LanguageIdentifier,
}

impl Default for I18n {
    /// English.
    fn default() -> Self {
        Self {
            lang: langid!("en"),
        }
    }
}

impl I18n {
    /// The supported language `code` (e.g. `de`), if it is one.
    pub fn for_code(code: &str) -> Option<Self> {
        LANGUAGES
            .iter()
            .find(|(supported, _)| supported.eq_ignore_ascii_case(code))
            .map(|(supported, _)| Self {
                lang: supported.parse().expect("supported languages are valid"),
            })
    }

    /// The language of `req`: cookie, then `Accept-Language`, then English.
    pub fn from_request(req: &HttpRequest) -> Self {
        if let Some(i18n) = req.cookie(COOKIE).and_then(|c| Self::for_code(c.value())) {
            return i18n;
        }
        header::AcceptLanguage::parse(req)
            .ok()
            .into_iter()
            .flat_map(|accept| accept.ranked())
            .find_map(|pref| match pref {
                Preference::Specific(tag) => Self::for_code(tag.primary_language()),
                Preference::Any => None,
            })
            .unwrap_or_default()
    }

    /// The language code, e.g. for `<html lang>`.
    pub fn code(&self) -> String {
        self.lang.to_string()
    }

    /// The message `id`.
    pub fn t(&self, id: &str) -> String {
        LOCALES.lookup(&self.lang, id)
    }

    /// The message `id`, with its variables set to `args`.
    pub fn t_args(&self, id: &str, args: &[(&'static str, FluentValue<'_>)]) -> String {
        let args: HashMap<Cow<'static, str>, FluentValue> = args
            .iter()
            .map(|(name, value)| (Cow::Borrowed(*name), value.clone()))
            .collect();
        LOCALES.lookup_with_args(&self.lang, id, &args)
    }

    /// Like [`t_args`](Self::t_args) for a message that contains HTML. Text in
    /// `args` is escaped; the message itself is not.
    pub fn t_html(&self, id: &str, args: &[(&'static str, FluentValue<'_>)]) -> Safe<String> {
        let args: Vec<_> = args
            .iter()
            .map(|(name, value)| {
                let value = match value {
                    FluentValue::String(text) => {
                        let Ok(escaped) = escape(text, Html);
                        escaped.to_string().into()
                    }
                    other => other.clone(),
                };
                (*name, value)
            })
            .collect();
        Safe(self.t_args(id, &args))
    }

    /// The languages to offer, with whether each is the current one.
    pub fn languages(&self) -> impl Iterator<Item = (&'static str, &'static str, bool)> + '_ {
        let current = self.code();
        LANGUAGES
            .iter()
            .map(move |&(code, name)| (code, name, code == current))
    }
}

impl FromRequest for I18n {
    type Error = std::convert::Infallible;
    type Future = Ready<Result<Self, Self::Error>>;

    fn from_request(req: &HttpRequest, _: &mut Payload) -> Self::Future {
        ready(Ok(Self::from_request(req)))
    }
}

#[derive(Debug, Deserialize)]
struct LanguageForm {
    lang: String,
}

/// Switch the UI language: remember it in a cookie and reload the page the
/// form was on. A plain form post rather than htmx, so the whole page
/// re-renders in the new language.
async fn set_language(req: HttpRequest, form: Form<LanguageForm>) -> HttpResponse {
    let back = back_path(&req);
    let Some(i18n) = I18n::for_code(&form.lang) else {
        return HttpResponse::BadRequest().body("unsupported language");
    };
    let cookie = Cookie::build(COOKIE, i18n.code())
        .path("/")
        .same_site(SameSite::Lax)
        .http_only(true)
        .max_age(Duration::days(365))
        .finish();
    HttpResponse::SeeOther()
        .cookie(cookie)
        .insert_header((header::LOCATION, back))
        .finish()
}

/// Path and query of the `Referer`, so only ever a page of this site.
fn back_path(req: &HttpRequest) -> String {
    req.headers()
        .get(header::REFERER)
        .and_then(|referer| referer.to_str().ok())
        .and_then(|referer| url::Url::parse(referer).ok())
        // `//host/…` would lead to another site.
        .filter(|url| !url.path().starts_with("//"))
        .map(|url| match url.query() {
            Some(query) => format!("{}?{query}", url.path()),
            None => url.path().to_owned(),
        })
        .unwrap_or_else(|| "/".into())
}

pub fn init_routes(config: &mut ServiceConfig) {
    config.route("/language", web::post().to(set_language));
}

#[cfg(test)]
mod checks;

#[cfg(test)]
mod tests {
    use actix_web::test::TestRequest;

    use super::*;

    fn lang_of(req: TestRequest) -> String {
        I18n::from_request(&req.to_http_request()).code()
    }

    #[test]
    fn defaults_to_english() {
        assert_eq!(lang_of(TestRequest::default()), "en");
    }

    #[test]
    fn follows_accept_language_skipping_unsupported() {
        let req = TestRequest::default().insert_header((
            header::ACCEPT_LANGUAGE,
            "fr-CH, fr;q=0.9, de-AT;q=0.8, en;q=0.5",
        ));
        assert_eq!(lang_of(req), "de");
    }

    #[test]
    fn cookie_beats_accept_language() {
        let req = TestRequest::default()
            .insert_header((header::ACCEPT_LANGUAGE, "de"))
            .cookie(Cookie::new(COOKIE, "en"));
        assert_eq!(lang_of(req), "en");
    }

    #[test]
    fn ignores_unsupported_cookie() {
        let req = TestRequest::default()
            .insert_header((header::ACCEPT_LANGUAGE, "de"))
            .cookie(Cookie::new(COOKIE, "xx"));
        assert_eq!(lang_of(req), "de");
    }

    #[test]
    fn plurals() {
        let de = I18n::for_code("de").unwrap();
        let confirm = |n: i64| de.t_args("card-delete-confirm", &[("tags", n.into())]);
        assert_eq!(confirm(0), "Diese Karte löschen?");
        assert_eq!(
            confirm(1),
            "Diese Karte löschen? Die Verknüpfung mit 1 Tag wird aufgehoben."
        );
        assert_eq!(
            confirm(3),
            "Diese Karte löschen? Die Verknüpfung mit 3 Tags wird aufgehoben."
        );
    }

    #[test]
    fn html_messages_escape_their_variables() {
        let html = I18n::default().t_html(
            "unknown-tag-on-reader",
            &[("uid", "04E1".into()), ("reader", "<b>\"Den\"".into())],
        );
        assert_eq!(
            html.to_string(),
            r#"Unknown tag <span class="font-mono">04E1</span> on <strong>&#60;b&#62;&#34;Den&#34;</strong>"#
        );
    }

    #[test]
    fn leads_back_to_this_site_only() {
        let back = |referer: &str| {
            let req = TestRequest::default().insert_header((header::REFERER, referer));
            back_path(&req.to_http_request())
        };
        assert_eq!(back("http://x/cards/?a=b"), "/cards/?a=b");
        assert_eq!(back("http://x//evil.example/"), "/");
        assert_eq!(back("nope"), "/");
    }
}
