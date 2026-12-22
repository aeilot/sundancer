//! Only trusted interface strings are localized. Paths, source, arguments,
//! IDs, agent text and user input stay unchanged in either language.
use super::{Live, Sheet, picker};
use anyhow::{Context, Result, ensure};
use std::{env, fs, io::Write, path::Path};
use tempfile::NamedTempFile;

const FILE: &str = "terminal-language";
pub(super) use crate::i18n::{chinese, set};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Language {
    #[default]
    Auto,
    English,
    Chinese,
}

impl Language {
    fn code(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::English => "en",
            Self::Chinese => "zh",
        }
    }
    fn name(self) -> &'static str {
        match self {
            Self::Auto => "Auto / 跟随系统",
            Self::English => "English",
            Self::Chinese => "简体中文",
        }
    }
    fn parse(code: &str) -> Option<Self> {
        match code.trim().to_ascii_lowercase().replace('_', "-").as_str() {
            "auto" => Some(Self::Auto),
            "en" | "english" => Some(Self::English),
            "zh" | "zh-hans" | "zh-cn" | "简体中文" => Some(Self::Chinese),
            _ => None,
        }
    }

    fn resolve(self, locales: impl IntoIterator<Item = String>) -> bool {
        match self {
            Self::English => false,
            Self::Chinese => true,
            Self::Auto => locales
                .into_iter()
                .find(|s| !s.trim().is_empty())
                .is_some_and(|s| {
                    s.trim()
                        .split(['_', '-', '.', '@'])
                        .next()
                        .is_some_and(|v| v.eq_ignore_ascii_case("zh"))
                }),
        }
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
                ui_text!(
                    "Language preference must be a regular file.",
                    "语言偏好设置必须是普通文件。"
                )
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
            ui_text!("finish the current request first", "请先等待当前请求完成")
        );
        if value.is_empty() {
            let mut menu = picker::Picker::new("Language / 界面语言");
            for lang in [Language::Auto, Language::English, Language::Chinese] {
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
            self.set_language(Language::parse(value).context("/language auto | en | zh")?)?;
        }
        Ok(())
    }

    pub(super) fn set_language(&mut self, lang: Language) -> Result<()> {
        lang.save(self.dev.home())?;
        self.language = lang;
        lang.activate();
        self.chat = None;
        self.refresh()?;
        self.note(ui_format!(
            "Language saved   ·   {}",
            "已保存界面语言   ·   {}",
            lang.name()
        ));
        Ok(())
    }
}

/// Only for protocol states. Values used for matching and persistence stay canonical.
pub(super) fn state(s: &str) -> &str {
    if !chinese() {
        return s;
    }
    match s {
        "awaiting approval" => "等待批准",
        "script review" => "待审脚本",
        "active" => "活动中",
        "pending" => "待处理",
        "running" => "运行中",
        "waiting" => "等待中",
        "succeeded" | "completed" => "已完成",
        "failed" => "失败",
        "cancelled" => "已取消",
        "cancelling" => "取消中",
        "blocked" => "受阻",
        "expired" => "已过期",
        "revoked" => "已撤销",
        "queued" => "排队中",
        "starting" => "启动中",
        "skipped" => "已跳过",
        "paused" => "已暂停",
        "online" => "在线",
        "offline" => "离线",
        "unreachable" => "无法连接",
        "unavailable" => "不可用",
        "unknown" => "未知",
        "exhausted" => "已用完",
        "available" => "可用",
        "declined" => "已拒绝",
        "approved" => "已批准",
        "denied" => "未获授权",
        "stopped" => "已停止",
        _ => s,
    }
}

pub(super) fn help() -> &'static str {
    if chinese() {
        include_str!("help.zh-CN.txt")
    } else {
        include_str!("help.txt")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn auto_uses_first_nonempty_locale_and_explicit_choice_wins() {
        let resolve =
            |lang: Language, locales: &[&str]| lang.resolve(locales.iter().map(|s| s.to_string()));
        assert!(resolve(Language::Auto, &["", "zh_CN.UTF-8", "C"]));
        assert!(resolve(Language::Auto, &["zh-Hans"]));
        assert!(!resolve(Language::Auto, &["C", "zh_CN"]));
        assert!(!resolve(Language::English, &["zh_CN"]));
        assert!(resolve(Language::Chinese, &[]));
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
