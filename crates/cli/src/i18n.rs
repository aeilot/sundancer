//! The terminal chooses its locale before rendering a trusted UI label.
//! Commands, protocol data, model messages and file contents stay as supplied.
//! A missing label fails compilation, as does a mismatched format argument.
use std::cell::Cell;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Language {
    #[default]
    Auto,
    English,
    Chinese,
    Traditional,
    Japanese,
    Korean,
    Spanish,
}

thread_local! {
    // Background actions get their own copy. CLI and machine output stay in English.
    static CURRENT: Cell<Language> = const {Cell::new(Language::English)};
}

pub(crate) fn current() -> Language {
    CURRENT.get()
}

pub(crate) fn set(language: Language) {
    CURRENT.set(language);
}

macro_rules! by_language {
    ($en:expr,$cn:expr,$tw:expr,$ja:expr,$ko:expr,$es:expr) => {{
        match $crate::i18n::current() {
            $crate::i18n::Language::Auto | $crate::i18n::Language::English => $en,
            $crate::i18n::Language::Chinese => $cn,
            $crate::i18n::Language::Traditional => $tw,
            $crate::i18n::Language::Japanese => $ja,
            $crate::i18n::Language::Korean => $ko,
            $crate::i18n::Language::Spanish => $es,
        }
    }};
}

// Expand only the requested label at each call site. This keeps format!
// fully type checked and avoids parsing a catalog or guessing at runtime.
macro_rules! text_catalog {
    ($( $en:tt => [$cn:literal,$tw:literal,$ja:literal,$ko:literal,$es:literal], )*) => {
        macro_rules! ui_text {
            $( ($en) => { by_language!($en,$cn,$tw,$ja,$ko,$es) }; )*
        }
    }
}

macro_rules! emit_format {
    (($($args:tt)*),$en:literal,$cn:literal,$tw:literal,$ja:literal,$ko:literal,$es:literal) => {
        by_language!(format!($en,$($args)*),format!($cn,$($args)*),
                    format!($tw,$($args)*),format!($ja,$($args)*),
                    format!($ko,$($args)*),format!($es,$($args)*))
    };
}

macro_rules! format_catalog {
    ($( $en:tt => [$cn:literal,$tw:literal,$ja:literal,$ko:literal,$es:literal], )*) => {
        // Review styling uses the same translated prefix as the rendered
        // label. Never infer authorization from these presentation strings.
        macro_rules! ui_template {
            $( ($en) => { by_language!($en,$cn,$tw,$ja,$ko,$es) }; )*
        }
        macro_rules! localized_format {
            $( ($en,$args:tt) => { emit_format!($args,$en,$cn,$tw,$ja,$ko,$es) }; )*
        }
    }
}

// Catalog format strings live outside the caller's scope, so a named field
// like {mission} always takes an explicit argument such as mission = mission.
macro_rules! ui_format {
    ($en:tt $(, $($args:tt)*)?) => { localized_format!($en, ($($($args)*)?)) };
}

include!("i18n/text.rs");
include!("i18n/format.rs");
