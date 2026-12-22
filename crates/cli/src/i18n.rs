//! Presentation only. Automation and CLI commands keep the default locale.
use std::cell::Cell;

thread_local! {
    // A terminal owns its input/render thread. Each background action uses
    // a fresh current-thread runtime with a copy of this setting.
    static CHINESE: Cell<bool> = const { Cell::new(false) };
}

pub(crate) fn chinese() -> bool {
    CHINESE.get()
}

pub(crate) fn set(chinese: bool) {
    CHINESE.set(chinese);
}

// Both format strings are checked by the compiler. Only format the chosen
// presentation, never translate arbitrary values after interpolation.
macro_rules! ui_text {
    ($en:literal, $zh:literal $(,)?) => {{ if $crate::i18n::chinese() { $zh } else { $en } }};
}
macro_rules! ui_format {
    ($en:literal, $zh:literal $(, $($args:tt)*)?) => {{
        if $crate::i18n::chinese() {
            format!($zh $(, $($args)*)?)
        } else {
            format!($en $(, $($args)*)?)
        }
    }};
}
