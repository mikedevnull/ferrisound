//! Checks of the translations themselves, run by `cargo test` (so also in CI).
//!
//! They read `locales/`, `templates/` and `src/` as text. Mistakes there would
//! otherwise only show at runtime: a missing message falls back to English, an
//! unknown id or variable ends up on the page.

use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

use fluent_syntax::ast::{Entry, Expression, InlineExpression, Pattern, PatternElement};

use super::LANGUAGES;

/// What has to be the same in every language.
#[derive(Debug, Default, PartialEq, Eq)]
struct Message {
    variables: BTreeSet<String>,
    /// HTML tags, sorted: the word order may differ.
    html: Vec<String>,
}

#[test]
fn every_message_is_translated() {
    let english = messages("en");
    for (code, _) in LANGUAGES {
        let translated = messages(code);
        let missing: Vec<_> = english
            .keys()
            .filter(|id| !translated.contains_key(*id))
            .collect();
        let extra: Vec<_> = translated
            .keys()
            .filter(|id| !english.contains_key(*id))
            .collect();
        assert!(
            missing.is_empty() && extra.is_empty(),
            "{code}: missing {missing:?}, not in English {extra:?}"
        );
        for (id, message) in &english {
            assert_eq!(
                &translated[id], message,
                "{code}: {id} has other variables or HTML (left) than in English (right)"
            );
        }
    }
}

#[test]
fn every_locale_directory_is_a_supported_language() {
    let dirs: BTreeSet<_> = fs::read_dir(project_path("locales"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    let supported: BTreeSet<_> = LANGUAGES
        .iter()
        .map(|(code, _)| (*code).to_owned())
        .collect();
    assert_eq!(dirs, supported);
}

#[test]
fn messages_are_used_as_defined() {
    let english = messages("en");
    let mut unused: BTreeSet<_> = english.keys().cloned().collect();
    let mut problems = Vec::new();
    for dir in ["templates", "src"] {
        for file in files_in(&project_path(dir)) {
            // This module and its parent mention made-up ids.
            if file.starts_with(project_path("src/i18n")) || file.ends_with("src/i18n.rs") {
                continue;
            }
            let source = fs::read_to_string(&file).unwrap();
            for used in uses(&source) {
                let place = format!("{}: {}", file.display(), used.id);
                unused.remove(&used.id);
                let Some(message) = english.get(&used.id) else {
                    problems.push(format!("{place} doesn't exist"));
                    continue;
                };
                if used.variables != message.variables {
                    problems.push(format!(
                        "{place} gets {:?}, but needs {:?}",
                        used.variables, message.variables
                    ));
                }
                if used.html == message.html.is_empty() {
                    problems.push(format!("{place}: use t_html for messages with HTML only"));
                }
            }
        }
    }
    assert!(problems.is_empty(), "{problems:#?}");
    assert!(unused.is_empty(), "unused messages: {unused:?}");
}

#[test]
fn templates_have_no_hard_coded_text() {
    let mut found = Vec::new();
    for file in files_in(&project_path("templates")) {
        for text in hard_coded_text(&fs::read_to_string(&file).unwrap()) {
            found.push(format!("{}: {text}", file.display()));
        }
    }
    assert!(found.is_empty(), "move to locales/: {found:#?}");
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

/// The messages in all `.ftl` files of `lang`. Fails on syntax errors.
fn messages(lang: &str) -> BTreeMap<String, Message> {
    let mut messages = BTreeMap::new();
    for file in files_in(&project_path(&format!("locales/{lang}"))) {
        if file.extension().is_none_or(|ext| ext != "ftl") {
            continue;
        }
        let source = fs::read_to_string(&file).unwrap();
        let resource = fluent_syntax::parser::parse(source.as_str())
            .unwrap_or_else(|(_, errors)| panic!("{}: {errors:?}", file.display()));
        for entry in resource.body {
            if let Entry::Message(entry) = entry {
                let id = entry.id.name;
                let mut message = Message::default();
                let value = entry
                    .value
                    .unwrap_or_else(|| panic!("{lang}: {id} is empty"));
                inspect(&value, &mut message);
                message.html.sort();
                let previous = messages.insert(id.to_owned(), message);
                assert!(previous.is_none(), "{lang}: {id} is defined twice");
            }
        }
    }
    messages
}

/// Collect the variables and HTML tags in `pattern`.
fn inspect(pattern: &Pattern<&str>, message: &mut Message) {
    // A tag can contain a variable, e.g. in `href`.
    let mut text = String::new();
    for element in &pattern.elements {
        match element {
            PatternElement::TextElement { value } => text.push_str(value),
            PatternElement::Placeable { expression } => match expression {
                Expression::Inline(inline) => {
                    text.push_str(&format!("${}", inspect_inline(inline, message)));
                }
                Expression::Select { selector, variants } => {
                    inspect_inline(selector, message);
                    for variant in variants {
                        inspect(&variant.value, message);
                    }
                }
            },
        }
    }
    message.html.extend(
        text.split('<')
            .skip(1)
            .filter_map(|rest| Some(rest.split_once('>')?.0.to_owned())),
    );
}

/// The variable in a placeable. Anything else isn't used so far.
fn inspect_inline(inline: &InlineExpression<&str>, message: &mut Message) -> String {
    let InlineExpression::VariableReference { id } = inline else {
        panic!("teach this check about {inline:?}");
    };
    message.variables.insert(id.name.to_owned());
    id.name.to_owned()
}

/// A message used in a template or Rust code.
#[derive(Debug, PartialEq, Eq)]
struct Use {
    id: String,
    variables: BTreeSet<String>,
    html: bool,
}

/// The messages used in `source`. Only finds ids written as a literal.
fn uses(source: &str) -> Vec<Use> {
    let mut uses = Vec::new();
    for (call, html) in [
        (".t(", false),
        (".t_args(", false),
        (".t_html(", true),
        ("Msg(", false),
    ] {
        for (at, _) in source.match_indices(call) {
            let arguments = source[at + call.len()..].trim_start();
            if !arguments.starts_with('"') {
                continue;
            }
            let mut strings = strings_in_call(arguments).into_iter();
            uses.push(Use {
                id: strings.next().unwrap().1,
                // Each variable is a tuple that starts with its name.
                variables: strings
                    .filter(|(before, _)| *before == '(')
                    .map(|(_, name)| name)
                    .collect(),
                html,
            });
        }
    }
    uses
}

/// The string literals up to the parenthesis that closes the call, each with
/// the last character (not whitespace) before it.
fn strings_in_call(arguments: &str) -> Vec<(char, String)> {
    let mut strings = Vec::new();
    let mut depth = 1;
    let mut before = ' ';
    let mut chars = arguments.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => strings.push((before, chars.by_ref().take_while(|c| *c != '"').collect())),
            '(' => depth += 1,
            ')' => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            break;
        }
        if !c.is_whitespace() {
            before = c;
        }
    }
    strings
}

/// Text in a template that a user would see or hear, but that doesn't come
/// from a message. Doesn't look into scripts.
fn hard_coded_text(template: &str) -> Vec<String> {
    let mut html = template.to_owned();
    for (start, end) in [
        ("{#", "#}"),
        ("{{", "}}"),
        ("{%", "%}"),
        ("<!--", "-->"),
        ("<script", "</script>"),
    ] {
        html = without(&html, start, end);
    }

    let mut texts = Vec::new();
    for part in html.split('<') {
        let (tag, text) = part.split_once('>').unwrap_or(("", part));
        texts.push(text);
        for attribute in [
            "alt",
            "aria-label",
            "data-tip",
            "hx-confirm",
            "placeholder",
            "title",
        ] {
            if let Some((_, rest)) = tag.split_once(&format!(" {attribute}=\"")) {
                texts.push(rest.split('"').next().unwrap());
            }
        }
    }
    texts
        .into_iter()
        .map(str::trim)
        .filter(|text| {
            // The product's name (with its version) and a sample URL.
            let text = text.replace("ferrisound v", "").replace("ferrisound", "");
            text != "https://…" && text.chars().any(char::is_alphabetic)
        })
        .map(ToOwned::to_owned)
        .collect()
}

/// `text` without everything from each `start` to the next `end`.
fn without(text: &str, start: &str, end: &str) -> String {
    let mut parts = text.split(start);
    let mut kept = parts.next().unwrap().to_owned();
    for part in parts {
        kept.push_str(part.split_once(end).map_or("", |(_, rest)| rest));
    }
    kept
}

#[test]
fn finds_uses() {
    let source = concat!(
        r#"{{ i18n.t("a") }} {{ i18n.t_html("b", [("x", f("no").into()), ("y", 1)]) }} "z""#,
        "i18n\n.t_args(\n    \"c\", &[(\"x\", 1)]) Msg(\"d\") i18n.t(error.0)",
    );
    let found: Vec<_> = uses(source)
        .into_iter()
        .map(|used| (used.id, Vec::from_iter(used.variables), used.html))
        .collect();
    let expected = [
        ("a", vec![], false),
        ("c", vec!["x"], false),
        // `f("no")` looks like a variable too. Not worth a parser: it only
        // makes the check fail, never pass.
        ("b", vec!["no", "x", "y"], true),
        ("d", vec![], false),
    ]
    .map(|(id, variables, html)| {
        let variables: Vec<_> = variables.into_iter().map(String::from).collect();
        (id.to_owned(), variables, html)
    });
    assert_eq!(found, expected);
}

#[test]
fn finds_hard_coded_text() {
    let template = concat!(
        r#"{# Note #}<p class="x">{{ i18n.t("a") }} · ferrisound</p>"#,
        r#"<a title="{{ t }}" aria-label="Close">✕</a><b>{% if a %}Yes{% endif %}</b>"#,
        "<script>let no = 1;</script>",
    );
    assert_eq!(hard_coded_text(template), ["Close", "Yes"]);
}
