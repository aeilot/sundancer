//! Semantic colors are mapped after layout so even a cached conversation
//! changes theme in one frame. The highlighted preview never mutates the
//! session choice or the saved workspace default.
mod presets;
mod preview;

use super::{Live, Sheet};
use crate::ui::{BLUE, DIM, MINT, SUN};
use anyhow::{Context, Result, ensure};
use presets::PRESETS;
pub(super) use preview::Appearance;
use ratatui::prelude::*;
use std::{env, fs, io::Write, path::Path};
use tempfile::NamedTempFile;

pub(super) const PANEL: Color = Color::Rgb(28, 36, 48);
pub(super) const PROMPT: Color = Color::Rgb(46, 65, 90);
pub(super) const INPUT: Color = Color::Rgb(43, 51, 64);
pub(super) const SELECTED: Color = Color::Rgb(182, 215, 255);
pub(super) const CAUTION: Color = Color::Rgb(66, 41, 26);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Mode {
    #[default]
    Dark,
    Light,
    Mono,
    Midnight,
    Nord,
    Tokyo,
    Mocha,
    Dracula,
    Gruvbox,
    Forest,
    Latte,
    Solarized,
    Dawn,
}

const PREFERENCE: &str = "terminal-theme";

pub(super) struct Preset {
    pub(super) mode: Mode,
    pub(super) slug: &'static str,
    pub(super) name: &'static str,
    description: &'static str,
    palette: Option<Palette>,
}

impl Mode {
    pub(super) fn parse(name: &str) -> Option<Self> {
        let name = name.trim();
        match name.to_ascii_lowercase().as_str() {
            "catppuccin" | "catppuccin-mocha" => Some(Self::Mocha),
            "catppuccin-latte" => Some(Self::Latte),
            "tokyonight" => Some(Self::Tokyo),
            "solarized" => Some(Self::Solarized),
            "rose-pine" | "dawn" => Some(Self::Dawn),
            "gruvbox-dark" => Some(Self::Gruvbox),
            _ => PRESETS
                .iter()
                .find(|p| p.slug.eq_ignore_ascii_case(name) || p.name.eq_ignore_ascii_case(name))
                .map(|p| p.mode),
        }
    }

    pub(super) fn preset(self) -> &'static Preset {
        PRESETS
            .iter()
            .find(|p| p.mode == self)
            .expect("registered terminal theme")
    }

    pub(super) fn saved(home: &Path) -> Option<Self> {
        let file = home.join(PREFERENCE);
        let metadata = file.symlink_metadata().ok()?;
        if !metadata.is_file() || metadata.len() > 64 {
            return None;
        }
        Self::parse(&fs::read_to_string(file).ok()?)
    }

    pub(super) fn save(self, home: &Path) -> Result<()> {
        let path = home.join(PREFERENCE);
        if let Ok(meta) = path.symlink_metadata() {
            ensure!(
                meta.is_file(),
                "expected a regular file at {}",
                path.display()
            );
        }
        let mut file = NamedTempFile::new_in(home).context("cannot save the workspace theme")?;
        writeln!(file, "{}", self.preset().slug)?;
        file.persist(&path)
            .with_context(|| format!("cannot save {}", path.display()))?;
        Ok(())
    }

    pub(super) fn reset(home: &Path) -> Result<()> {
        let path = home.join(PREFERENCE);
        match path.symlink_metadata() {
            Ok(meta) => {
                ensure!(
                    meta.is_file(),
                    "expected a regular file at {}",
                    path.display()
                );
                fs::remove_file(&path)
                    .with_context(|| format!("cannot reset {}", path.display()))?;
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(e) => return Err(e.into()),
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Default)]
pub(super) struct Theme {
    pub(super) mode: Mode,
    pub(super) indexed: bool,
}

impl Theme {
    pub(super) fn detect(home: &Path) -> Self {
        let term = env::var("TERM").unwrap_or_default();
        let truecolor = matches!(env::var("COLORTERM").as_deref(), Ok("truecolor" | "24bit"))
            || term.ends_with("-direct");
        let mode = env::var("SUNDANCER_THEME")
            .ok()
            .as_deref()
            .and_then(Mode::parse)
            .unwrap_or_else(|| {
                if term == "dumb" || env::var_os("NO_COLOR").is_some_and(|s| !s.is_empty()) {
                    return Mode::Mono;
                }
                if let Some(saved) = Mode::saved(home) {
                    return saved;
                }
                // A passive hint avoids interleaving terminal probe replies
                // with typed commands, invitations or approval keys.
                let colors = env::var("COLORFGBG").unwrap_or_default();
                let bg = colors.rsplit(';').next().and_then(|n| n.parse::<u8>().ok());
                if matches!(bg, Some(7 | 15 | 231 | 248..=255)) {
                    Mode::Light
                } else {
                    Mode::Dark
                }
            });
        Self {
            mode,
            indexed: term.contains("256color") && !truecolor,
        }
    }

    pub(super) fn apply(self, buffer: &mut Buffer) {
        let colors = self.mode.preset().palette.as_ref();
        for cell in &mut buffer.content {
            if let Some(palette) = colors {
                (cell.fg, cell.bg) = palette.colors(cell.fg, cell.bg, self.indexed);
            } else {
                if cell.bg == SELECTED {
                    cell.modifier.insert(Modifier::REVERSED);
                }
                cell.fg = Color::Reset;
                cell.bg = Color::Reset;
            }
        }
    }
}

struct Swatch {
    rgb: Color,
    indexed: Color,
}

const fn swatch(rgb: u32, index: u8) -> Swatch {
    let [_, r, g, b] = rgb.to_be_bytes();
    Swatch {
        rgb: Color::Rgb(r, g, b),
        indexed: Color::Indexed(index),
    }
}

impl Swatch {
    fn color(&self, indexed: bool) -> Color {
        if indexed { self.indexed } else { self.rgb }
    }
}

struct Palette {
    canvas: Swatch,
    panel: Swatch,
    prompt: Swatch,
    input: Swatch,
    selected: Swatch,
    caution: Swatch,
    text: Swatch,
    muted: Swatch,
    link: Swatch,
    prompt_link: Swatch,
    success: Swatch,
    accent: Swatch,
    on_selected: Swatch,
}

impl Palette {
    fn colors(&self, fg: Color, bg: Color, indexed: bool) -> (Color, Color) {
        let ink = match (bg, fg) {
            (SELECTED, _) => &self.on_selected,
            (PROMPT, BLUE) => &self.prompt_link,
            (_, BLUE) => &self.link,
            (_, SUN) => &self.accent,
            (_, MINT) => &self.success,
            (_, DIM) => &self.muted,
            _ => &self.text,
        };
        let paper = match bg {
            PANEL => &self.panel,
            PROMPT => &self.prompt,
            INPUT => &self.input,
            SELECTED => &self.selected,
            CAUTION => &self.caution,
            _ => &self.canvas,
        };
        (ink.color(indexed), paper.color(indexed))
    }
}

impl Live {
    pub(super) fn display_theme(&self) -> Theme {
        match &self.sheet {
            Some(Sheet::Appearance(menu)) => Theme {
                mode: menu.mode(),
                ..self.theme
            },
            _ => self.theme,
        }
    }

    pub(super) fn change_theme(&mut self, args: &str) -> Result<()> {
        let parse = |name| {
            Mode::parse(name).context(ui_text!(
                "Unknown theme. Use /theme to preview choices.",
                "未知主题。请用 /theme 预览可选项。"
            ))
        };
        match args {
            "" => {
                self.sheet = Some(Sheet::Appearance(Appearance::new(
                    self.theme.mode,
                    self.dev.home(),
                )))
            }
            "reset" => {
                Mode::reset(self.dev.home())?;
                self.theme = Theme::detect(self.dev.home());
                self.theme_notice(ui_format!(
                    "Workspace theme reset. Using {}.",
                    "工作区主题已重置。当前使用 {}。",
                    self.theme.mode.preset().name
                ));
            }
            "save" => self.save_theme(self.theme.mode)?,
            _ => {
                if let Some(name) = args.strip_prefix("save ") {
                    self.save_theme(parse(name)?)?;
                } else {
                    self.theme.mode = parse(args)?;
                }
            }
        }
        Ok(())
    }

    pub(super) fn save_theme(&mut self, mode: Mode) -> Result<()> {
        mode.save(self.dev.home())?;
        self.theme.mode = mode;
        let mut message = ui_format!(
            "Saved {} for this workspace.",
            "此工作区已保存 {}。",
            mode.preset().name
        );
        if Theme::detect(self.dev.home()).mode != mode {
            message.push_str(ui_text!(
                " The environment overrides it at startup.",
                " 启动时会优先使用环境变量。"
            ));
        }
        self.theme_notice(message);
        Ok(())
    }

    fn theme_notice(&mut self, message: String) {
        if self.waiting.is_none() && self.task.is_none() && self.approving.is_none() {
            self.note(message);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn luminance(color: Color) -> f64 {
        let [r, g, b] = match color {
            Color::Rgb(r, g, b) => [r, g, b],
            Color::Indexed(i @ 16..=231) => {
                let levels = [0, 95, 135, 175, 215, 255];
                let n = usize::from(i - 16);
                [levels[n / 36], levels[n / 6 % 6], levels[n % 6]]
            }
            Color::Indexed(i @ 232..=255) => [8 + (i - 232) * 10; 3],
            _ => panic!("color depends on terminal settings: {color:?}"),
        };
        let linear = |channel: u8| {
            let v = f64::from(channel) / 255.0;
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b)
    }

    #[test]
    fn theme_names_round_trip_and_each_surface_has_its_own_color() {
        for preset in PRESETS {
            assert_eq!(Mode::parse(preset.name), Some(preset.mode));
            assert_eq!(Mode::parse(preset.slug), Some(preset.mode));
            assert_eq!(preset.mode.preset().slug, preset.slug);
            let Some(colors) = &preset.palette else {
                assert_eq!(preset.mode, Mode::Mono);
                continue;
            };
            for indexed in [false, true] {
                let mut surfaces = Vec::new();
                for bg in [Color::Reset, PANEL, PROMPT, INPUT, SELECTED, CAUTION] {
                    let (_, paper) = colors.colors(Color::Reset, bg, indexed);
                    assert!(
                        !surfaces.contains(&paper),
                        "duplicate {paper:?} in {}",
                        preset.name
                    );
                    surfaces.push(paper);
                }
            }
        }
        assert_eq!(Mode::parse("Catppuccin-Mocha"), Some(Mode::Mocha));
        assert_eq!(Mode::parse("tokyonight"), Some(Mode::Tokyo));
        assert_eq!(Mode::parse("unknown"), None);
    }

    #[test]
    fn malformed_and_linked_preferences_cannot_break_startup_or_redirect_saves() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let home = dir.path();
        let file = home.join(PREFERENCE);
        fs::write(&file, [0xff; 4])?;
        assert_eq!(Mode::saved(home), None);
        Mode::Nord.save(home)?;
        assert_eq!(Mode::saved(home), Some(Mode::Nord));
        Mode::reset(home)?;
        #[cfg(unix)]
        {
            let other = home.join("other");
            fs::write(&other, "nord")?;
            std::os::unix::fs::symlink(&other, &file)?;
            assert_eq!(Mode::saved(home), None);
            assert!(Mode::Light.save(home).is_err());
            assert!(Mode::reset(home).is_err());
            assert_eq!(fs::read_to_string(other)?, "nord");
        }
        Ok(())
    }

    #[test]
    fn every_text_color_meets_the_contrast_target_on_each_surface() {
        for indexed in [false, true] {
            for preset in PRESETS {
                let Some(palette) = &preset.palette else {
                    continue;
                };
                let mode = preset.mode;
                let mut min = f64::INFINITY;
                for surface in [Color::Reset, PANEL, PROMPT, INPUT, SELECTED, CAUTION] {
                    for role in [Color::Reset, DIM, BLUE, MINT, SUN] {
                        let (fg, bg) = palette.colors(role, surface, indexed);
                        let (a, b) = (luminance(fg), luminance(bg));
                        let ratio = (a.max(b) + 0.05) / (a.min(b) + 0.05);
                        let target = if mode == Mode::Midnight { 7.0 } else { 4.5 };
                        assert!(ratio >= target, "{mode:?} {fg:?} on {bg:?}: {ratio}");
                        min = min.min(ratio);
                    }
                }
                println!("{mode:?}, indexed={indexed}, minimum contrast {min:.3}:1");
            }
        }
    }
}
