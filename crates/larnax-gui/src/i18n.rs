//! The interface's languages: Fluent files embedded from `i18n/`, English
//! as the fallback for anything a translation lacks.
//!
//! Text is looked up with `t!("key")` or `t!("key", name = value)`; the
//! key is checked at compile time against `i18n/en-US/larnax.ftl`. The log
//! stays in English (it's what goes into bug reports), as do messages that
//! come from the core.

use std::sync::OnceLock;

use i18n_embed::fluent::{FluentLanguageLoader, fluent_language_loader};
use i18n_embed::{DesktopLanguageRequester, LanguageLoader};
use rust_embed::RustEmbed;
use unic_langid::LanguageIdentifier;

#[derive(RustEmbed)]
#[folder = "i18n"]
struct Localizations;

/// The languages offered in Setup: code and name in that language.
pub const LANGUAGES: &[(&str, &str)] = &[
    ("en-US", "English"),
    ("de", "Deutsch"),
    ("es", "Español"),
    ("fr", "Français"),
    ("it", "Italiano"),
    ("pl", "Polski"),
    ("pt-BR", "Português (Brasil)"),
    ("ru", "Русский"),
];

pub fn loader() -> &'static FluentLanguageLoader {
    static LOADER: OnceLock<FluentLanguageLoader> = OnceLock::new();
    LOADER.get_or_init(|| {
        let loader = fluent_language_loader!();
        loader
            .load_fallback_language(&Localizations)
            .expect("the English strings are built in");
        // No Unicode isolation marks around inserted values: egui would
        // draw them as boxes, and none of these languages run right to left.
        loader.set_use_isolating(false);
        loader
    })
}

/// Switches the interface to `code`, or to the system's language when
/// `None` (falling back to English for languages Larnax doesn't have).
pub fn apply(code: Option<&str>) {
    let requested: Vec<LanguageIdentifier> = match code.and_then(|c| c.parse().ok()) {
        Some(id) => vec![id],
        None => DesktopLanguageRequester::requested_languages(),
    };
    if i18n_embed::select(loader(), &Localizations, &requested).is_err() {
        let _ = i18n_embed::select(
            loader(),
            &Localizations,
            &[loader().fallback_language().clone()],
        );
    }
    // Loading languages makes new bundles, which have isolation marks on
    // again: turn them off for these too.
    loader().set_use_isolating(false);
}

/// Looks up interface text: `t!("key")` or `t!("key", name = value, ...)`.
#[macro_export]
macro_rules! t {
    ($id:literal) => {
        i18n_embed_fl::fl!($crate::i18n::loader(), $id)
    };
    ($id:literal, $($args:tt)*) => {
        i18n_embed_fl::fl!($crate::i18n::loader(), $id, $($args)*)
    };
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use fluent_syntax::ast::{Entry, Expression, InlineExpression, Pattern, PatternElement};

    use super::*;

    /// Each message's variables, by message id.
    fn messages(lang: &str) -> BTreeMap<String, BTreeSet<String>> {
        let file = Localizations::get(&format!("{lang}/larnax.ftl"))
            .unwrap_or_else(|| panic!("{lang}: no larnax.ftl"));
        let text = std::str::from_utf8(&file.data).expect("UTF-8").to_string();
        let resource = fluent_syntax::parser::parse(text.as_str())
            .unwrap_or_else(|(_, errors)| panic!("{lang}: {errors:?}"));
        let mut out = BTreeMap::new();
        for entry in resource.body {
            match entry {
                Entry::Message(m) => {
                    let mut vars = BTreeSet::new();
                    if let Some(p) = &m.value {
                        pattern_vars(p, &mut vars);
                    }
                    assert!(
                        out.insert(m.id.name.to_string(), vars).is_none(),
                        "{lang}: {} twice",
                        m.id.name
                    );
                }
                Entry::Junk { content } => panic!("{lang}: can't read: {content}"),
                _ => {}
            }
        }
        out
    }

    fn pattern_vars(p: &Pattern<&str>, vars: &mut BTreeSet<String>) {
        for el in &p.elements {
            if let PatternElement::Placeable { expression } = el {
                expression_vars(expression, vars);
            }
        }
    }

    fn expression_vars(e: &Expression<&str>, vars: &mut BTreeSet<String>) {
        match e {
            Expression::Select { selector, variants } => {
                inline_vars(selector, vars);
                for v in variants {
                    pattern_vars(&v.value, vars);
                }
            }
            Expression::Inline(i) => inline_vars(i, vars),
        }
    }

    fn inline_vars(i: &InlineExpression<&str>, vars: &mut BTreeSet<String>) {
        match i {
            InlineExpression::VariableReference { id } => {
                vars.insert(id.name.to_string());
            }
            InlineExpression::Placeable { expression } => expression_vars(expression, vars),
            _ => {}
        }
    }

    #[test]
    fn every_language_has_every_message_with_the_same_placeholders() {
        let english = messages("en-US");
        for (code, name) in LANGUAGES.iter().filter(|(c, _)| *c != "en-US") {
            let theirs = messages(code);
            for (id, vars) in &english {
                let got = theirs
                    .get(id)
                    .unwrap_or_else(|| panic!("{name} ({code}): {id} is missing"));
                assert_eq!(got, vars, "{name} ({code}): {id} placeholders differ");
            }
            for id in theirs.keys() {
                assert!(
                    english.contains_key(id),
                    "{name} ({code}): {id} isn't in English"
                );
            }
        }
    }

    #[test]
    fn every_listed_language_loads_and_switches() {
        for (code, _) in LANGUAGES {
            apply(Some(code));
            assert!(!crate::t!("key-copy").is_empty());
        }
        apply(Some("en-US"));
        assert_eq!(crate::t!("key-copy"), "Copy");
        assert_eq!(crate::t!("pane-items", n = 1usize), "1 item");
        assert_eq!(crate::t!("pane-items", n = 3usize), "3 items");
        // No isolation marks around inserted values.
        assert_eq!(crate::t!("pane-marked", n = 2usize), "2 marked");
    }
}
