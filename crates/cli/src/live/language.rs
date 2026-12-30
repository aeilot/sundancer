//! Only trusted interface strings are localized. Paths, source, arguments,
//! IDs, agent text and user input stay unchanged in every language.
use super::{Live, Sheet, picker};
use anyhow::{Context, Result, ensure};
use std::{env, fs, io::Write, path::Path};
use tempfile::NamedTempFile;

const FILE: &str = "terminal-language";
pub(super) use crate::i18n::{Language, current, set};

pub(super) const CHOICES: [Language; 7] = [
    Language::Auto,
    Language::English,
    Language::Chinese,
    Language::Traditional,
    Language::Japanese,
    Language::Korean,
    Language::Spanish,
];

impl Language {
    pub(super) fn code(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::English => "en",
            Self::Chinese => "zh",
            Self::Traditional => "zh-TW",
            Self::Japanese => "ja",
            Self::Korean => "ko",
            Self::Spanish => "es",
        }
    }

    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Auto => ui_text!("Auto / System language"),
            Self::English => "English",
            Self::Chinese => "简体中文",
            Self::Traditional => "繁體中文",
            Self::Japanese => "日本語",
            Self::Korean => "한국어",
            Self::Spanish => "Español",
        }
    }

    fn parse(code: &str) -> Option<Self> {
        let normalized = code
            .trim()
            .split(['.', '@'])
            .next()?
            .to_lowercase()
            .replace('_', "-");
        let mut parts = normalized.split('-');
        match parts.next()? {
            "auto" => Some(Self::Auto),
            "en" | "english" => Some(Self::English),
            "简体中文" => Some(Self::Chinese),
            "繁體中文" => Some(Self::Traditional),
            "zh" => {
                let tags = parts.collect::<Vec<_>>();
                if tags.contains(&"hans") {
                    Some(Self::Chinese)
                } else if tags
                    .iter()
                    .any(|t| matches!(*t, "hant" | "tw" | "hk" | "mo"))
                {
                    Some(Self::Traditional)
                } else {
                    Some(Self::Chinese)
                }
            }
            "ja" | "日本語" => Some(Self::Japanese),
            "ko" | "한국어" => Some(Self::Korean),
            "es" | "español" => Some(Self::Spanish),
            _ => None,
        }
    }

    fn resolve(self, locales: impl IntoIterator<Item = String>) -> Self {
        if self != Self::Auto {
            return self;
        }
        locales
            .into_iter()
            .find(|s| !s.trim().is_empty())
            .and_then(|s| Self::parse(&s))
            .filter(|&l| l != Self::Auto)
            .unwrap_or(Self::English)
    }

    fn activate(self) {
        set(self.resolve(
            ["LC_ALL", "LC_MESSAGES", "LANG"]
                .into_iter()
                .filter_map(|key| env::var(key).ok()),
        ));
    }

    fn saved(home: &Path) -> Option<Self> {
        let path = home.join(FILE);
        let meta = path.symlink_metadata().ok()?;
        if !meta.is_file() || meta.len() > 64 {
            return None;
        }
        Self::parse(&fs::read_to_string(path).ok()?)
    }

    pub(super) fn load(home: &Path) -> Self {
        let lang = env::var("SUNDANCER_LANG")
            .ok()
            .and_then(|s| Self::parse(&s))
            .or_else(|| Self::saved(home))
            .unwrap_or_default();
        lang.activate();
        lang
    }

    fn save(self, home: &Path) -> Result<()> {
        let p = home.join(FILE);
        if let Ok(meta) = p.symlink_metadata() {
            ensure!(
                meta.is_file(),
                ui_text!("Language preference must be a regular file.")
            );
        }
        let mut out = NamedTempFile::new_in(home)?;
        writeln!(out, "{}", self.code())?;
        out.persist(p)?;
        Ok(())
    }
}

impl Live {
    pub(super) fn change_language(&mut self, value: &str) -> Result<()> {
        ensure!(
            self.task.is_none(),
            ui_text!("finish the current request first")
        );
        if value.is_empty() {
            let mut menu = picker::Picker::new("Language / 界面语言");
            for lang in CHOICES {
                let tag = if lang == self.language { "✓" } else { "" };
                menu.add(
                    lang.name(),
                    format!("/language {}", lang.code()),
                    tag,
                    picker::Action::Language(lang),
                );
            }
            self.sheet = Some(Sheet::Picker(menu));
        } else {
            self.set_language(
                Language::parse(value)
                    .context("/language auto | en | zh | zh-TW | ja | ko | es")?,
            )?;
        }
        Ok(())
    }

    pub(super) fn set_language(&mut self, lang: Language) -> Result<()> {
        lang.save(self.dev.home())?;
        self.language = lang;
        lang.activate();
        self.chat = None;
        self.refresh()?;
        self.note(ui_format!("Language saved   ·   {}", lang.name()));
        Ok(())
    }
}

/// Only for protocol states. Values used for matching and persistence stay canonical.
pub(super) fn state(s: &str) -> &str {
    match s {
        "needs_review" => ui_text!("needs review"),
        "assigned" => ui_text!("assigned"),
        "accepted" => ui_text!("accepted"),
        "refused" => ui_text!("refused"),
        "agent_review" => ui_text!("agent review required"),
        "interrupted" => ui_text!("interrupted"),
        "retry_limit" => ui_text!("retry limit"),
        "backoff" => ui_text!("waiting to retry"),
        "changed" => ui_text!("identity or path changed"),
        "restarted" => ui_text!("restarted"),
        "absent" => ui_text!("not installed"),
        "installed" => ui_text!("installed"),
        "unmanaged" => ui_text!("unmanaged"),
        "planned" => ui_text!("planned"),
        "idle" => ui_text!("idle"),
        "review" => ui_text!("review"),
        "preview" => ui_text!("preview"),
        "invalid" => ui_text!("invalid"),
        "authorize" => ui_text!("authorize"),
        "renew" => ui_text!("renew"),
        "rerun" => ui_text!("rerun"),
        "update_available" => ui_text!("update available"),
        "ahead" => ui_text!("ahead of stable"),
        "ready" => ui_text!("ready"),
        "resume" => ui_text!("resume"),
        "current" => ui_text!("current"),
        "awaiting approval" => ui_text!("awaiting approval"),
        "script review" => ui_text!("script review"),
        "active" => ui_text!("active"),
        "pending" => ui_text!("pending"),
        "running" => ui_text!("running"),
        "waiting" => ui_text!("waiting"),
        "succeeded" => ui_text!("succeeded"),
        "completed" => ui_text!("completed"),
        "failed" => ui_text!("failed"),
        "cancelled" => ui_text!("cancelled"),
        "cancelling" => ui_text!("cancelling"),
        "blocked" => ui_text!("blocked"),
        "expired" => ui_text!("expired"),
        "revoked" => ui_text!("revoked"),
        "queued" => ui_text!("queued"),
        "starting" => ui_text!("starting"),
        "skipped" => ui_text!("skipped"),
        "paused" => ui_text!("paused"),
        "online" => ui_text!("online"),
        "offline" => ui_text!("offline"),
        "unreachable" => ui_text!("unreachable"),
        "unavailable" => ui_text!("unavailable"),
        "unknown" => ui_text!("unknown"),
        "exhausted" => ui_text!("exhausted"),
        "available" => ui_text!("available"),
        "declined" => ui_text!("declined"),
        "approved" => ui_text!("approved"),
        "denied" => ui_text!("denied"),
        "stopped" => ui_text!("stopped"),
        _ => s,
    }
}

pub(super) fn handoffs(count: u64) -> String {
    if count == 1 {
        ui_text!("1 handoff").to_owned()
    } else {
        ui_format!("{} handoffs", count)
    }
}

pub(super) fn help() -> &'static str {
    match current() {
        Language::Auto | Language::English => include_str!("help.txt"),
        Language::Chinese => include_str!("help.zh-CN.txt"),
        Language::Traditional => include_str!("help.zh-TW.txt"),
        Language::Japanese => include_str!("help.ja.txt"),
        Language::Korean => include_str!("help.ko.txt"),
        Language::Spanish => include_str!("help.es.txt"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn auto_uses_first_nonempty_locale_and_explicit_choice_wins() {
        let resolve =
            |lang: Language, locales: &[&str]| lang.resolve(locales.iter().map(|s| s.to_string()));
        use Language::*;
        assert_eq!(resolve(Auto, &["", "zh_CN.UTF-8", "C"]), Chinese);
        assert_eq!(resolve(Auto, &["zh-Hans-TW"]), Chinese);
        assert_eq!(resolve(Auto, &["C", "zh_CN"]), English);
        assert_eq!(resolve(English, &["zh_CN"]), English);
        assert_eq!(resolve(Chinese, &[]), Chinese);
        for (code, locale) in [
            ("zh_TW.UTF-8", Traditional),
            ("zh-Hant", Traditional),
            ("zh-HK", Traditional),
            ("ja_JP.utf8", Japanese),
            ("ko", Korean),
            ("es-MX", Spanish),
            ("fr_FR", English),
        ] {
            assert_eq!(resolve(Auto, &[code]), locale);
        }
        for lang in CHOICES {
            assert_eq!(Language::parse(lang.code()), Some(lang));
        }
    }
    #[test]
    fn save_only_local_regular_preferences() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let target = tmp.path().join("real");
        Language::Chinese.save(tmp.path())?;
        assert_eq!(Language::saved(tmp.path()), Some(Language::Chinese));
        fs::rename(tmp.path().join(FILE), &target)?;
        std::os::unix::fs::symlink(&target, tmp.path().join(FILE))?;
        assert_eq!(Language::saved(tmp.path()), None);
        assert!(Language::English.save(tmp.path()).is_err());
        assert_eq!(fs::read_to_string(target)?, "zh\n");
        Ok(())
    }
}

#[cfg(test)]
mod catalog_tests {
    use super::*;
    #[test]
    fn localization_keeps_the_right_identity_and_limits_in_the_message() {
        let original = current();
        for locale in CHOICES {
            set(locale.resolve(["en".into()]));
            let grant = ui_format!(
                "Granted {} to @{}. Use /grants here to review.",
                "permit-73",
                "arch"
            );
            assert!(
                grant.contains("@arch")
                    && grant.contains("permit-73")
                    && !grant.contains("@permit")
            );
            let ranking = ui_format!("Top {} on @{}   ·   {} repeats per winner", 3, "mac", 25);
            assert!(ranking.contains("@mac") && ranking.contains("25"));
            let direct = ui_format!(
                "Mission {mission}   ·   grant {grant}   ·   task {task}",
                mission = "lab",
                grant = "permit-73",
                task = "task-54"
            );
            for id in ["lab", "permit-73", "task-54"] {
                assert!(direct.contains(id));
            }
            assert_eq!(state("Untrusted message"), "Untrusted message");
        }
        set(original);
    }
}
