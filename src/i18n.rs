//! Translations of the UI, using Fluent (`locales/<lang>/*.ftl`).
//!
//! Each request picks one language ([`I18n`] is an extractor): the `lang`
//! cookie if it names a supported language, else the browser's
//! `Accept-Language`, else English. Templates get the [`I18n`] as a field and
//! call `{{ i18n.t("message-id") }}`.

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
mod tests {
    use std::{
        collections::BTreeSet,
        fs,
        path::{Path, PathBuf},
    };

    use actix_web::test::TestRequest;
    use fluent_syntax::ast;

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
    fn every_language_has_the_same_messages() {
        // A message missing in one language falls back to English silently;
        // catch that here instead.
        let english = message_ids("en");
        for (code, _) in LANGUAGES {
            let ids = message_ids(code);
            let missing: Vec<_> = english.difference(&ids).collect();
            let extra: Vec<_> = ids.difference(&english).collect();
            assert!(
                missing.is_empty() && extra.is_empty(),
                "{code}: missing {missing:?}, not in English {extra:?}"
            );
        }
    }

    #[test]
    fn every_locale_directory_is_a_supported_language() {
        let mut dirs: Vec<_> = fs::read_dir(project_path("locales"))
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        dirs.sort();
        let mut supported: Vec<_> = LANGUAGES.iter().map(|(code, _)| *code).collect();
        supported.sort();
        assert_eq!(dirs, supported);
    }

    #[test]
    fn every_message_used_exists() {
        // Only finds ids written literally as the first argument of `t` or
        // `t_args`, in templates and Rust code; a wrong one would render as
        // the bare id. Skips this file, whose docs and tests use made-up ids.
        let english = message_ids("en");
        let mut unknown = Vec::new();
        for dir in ["templates", "src"] {
            for file in files_in(&project_path(dir)) {
                if file.ends_with("src/i18n.rs") {
                    continue;
                }
                let source = fs::read_to_string(&file).unwrap();
                for id in used_message_ids(&source) {
                    if !english.contains(id) {
                        unknown.push(format!("{}: {id}", file.display()));
                    }
                }
            }
        }
        assert!(unknown.is_empty(), "unknown message ids: {unknown:#?}");
    }

    #[test]
    fn finds_used_message_ids() {
        let source = concat!(
            r#"{{ i18n.t("nav-cards") }} x.t_args("card-delete-confirm", &[])"#,
            r#" i18n.t(id) not.t("""#,
        );
        assert_eq!(
            used_message_ids(source),
            ["nav-cards", "card-delete-confirm", ""]
        );
    }

    #[test]
    fn plurals() {
        let de = I18n::for_code("de").unwrap();
        let confirm = |n: i64| de.t_args("card-delete-confirm", &[("tags", n.into())]);
        assert_eq!(confirm(0), "Diese Karte löschen?");
        assert_eq!(
            confirm(1),
            "Diese Karte löschen? 1 verknüpfter Tag wird gelöst."
        );
        assert_eq!(
            confirm(3),
            "Diese Karte löschen? 3 verknüpfte Tags werden gelöst."
        );
    }

    fn project_path(path: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join(path)
    }

    /// All files below `dir`, recursively.
    fn files_in(dir: &Path) -> Vec<PathBuf> {
        let mut files = Vec::new();
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                files.extend(files_in(&path));
            } else {
                files.push(path);
            }
        }
        files
    }

    /// The ids of the messages (not terms) in all `.ftl` files of `lang`.
    /// Fails on syntax errors, which would otherwise only show at runtime.
    fn message_ids(lang: &str) -> BTreeSet<String> {
        let mut ids = BTreeSet::new();
        for file in files_in(&project_path(&format!("locales/{lang}"))) {
            if file.extension().is_none_or(|ext| ext != "ftl") {
                continue;
            }
            let source = fs::read_to_string(&file).unwrap();
            let resource = fluent_syntax::parser::parse(source.as_str())
                .unwrap_or_else(|(_, errors)| panic!("{}: {errors:?}", file.display()));
            for entry in resource.body {
                if let ast::Entry::Message(message) = entry {
                    assert!(
                        ids.insert(message.id.name.to_owned()),
                        "{lang}: {} defined twice",
                        message.id.name
                    );
                }
            }
        }
        ids
    }

    /// The literal ids passed to `t` and `t_args` in `source`.
    fn used_message_ids(source: &str) -> Vec<&str> {
        // Split so this file's source doesn't contain the patterns themselves.
        let patterns = [concat!(".t", "(\""), concat!(".t_args", "(\"")];
        let mut found: Vec<(usize, &str)> = Vec::new();
        for pattern in patterns {
            for (at, _) in source.match_indices(pattern) {
                let rest = &source[at + pattern.len()..];
                let id = &rest[..rest.find('"').unwrap_or(0)];
                found.push((at, id));
            }
        }
        found.sort();
        found.into_iter().map(|(_, id)| id).collect()
    }
}
