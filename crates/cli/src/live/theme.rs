//! Live terminal colors. The widgets use one set of semantic colors so cached
//! transcript lines can be recolored, including the spaces after their text.
use crate::ui::{BLUE, DIM, MINT, SUN};
use ratatui::prelude::*;
use std::env;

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
}

impl Mode {
    pub(super) fn parse(name: &str) -> Option<Self> {
        match name {
            "dark" => Some(Self::Dark),
            "light" => Some(Self::Light),
            "mono" => Some(Self::Mono),
            _ => None,
        }
    }
}

#[derive(Default)]
pub(super) struct Theme {
    pub(super) mode: Mode,
    pub(super) indexed: bool,
}

impl Theme {
    pub(super) fn detect() -> Self {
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
                // A passive hint avoids interleaving terminal probe replies with
                // typed commands, pasted invitations or approval keys.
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

    pub(super) fn apply(&self, buffer: &mut Buffer) {
        for cell in &mut buffer.content {
            if self.mode == Mode::Mono {
                if cell.bg == SELECTED {
                    cell.modifier.insert(Modifier::REVERSED);
                }
                cell.fg = Color::Reset;
                cell.bg = Color::Reset;
                continue;
            }
            (cell.fg, cell.bg) = self.colors(cell.fg, cell.bg);
        }
    }

    /// Each role has an explicit foreground and background for both truecolor
    /// and the fixed part of the xterm palette. Avoid theme-dependent slots 0–15.
    fn colors(&self, fg: Color, bg: Color) -> (Color, Color) {
        let pair = |dark, light, dark_index, light_index| match (self.mode, self.indexed) {
            (Mode::Light, true) => Color::Indexed(light_index),
            (Mode::Light, false) => light,
            (_, true) => Color::Indexed(dark_index),
            (_, false) => dark,
        };
        let ink = match (bg, fg) {
            (SELECTED, _) => pair(Color::Rgb(12, 38, 69), Color::Rgb(255, 255, 255), 17, 231),
            (PROMPT, BLUE) => pair(Color::Rgb(184, 220, 255), Color::Rgb(15, 65, 122), 153, 18),
            (_, BLUE) => pair(BLUE, Color::Rgb(18, 75, 139), 117, 18),
            (_, SUN) => pair(SUN, Color::Rgb(134, 56, 0), 215, 88),
            (_, MINT) => pair(MINT, Color::Rgb(0, 93, 67), 121, 22),
            (_, DIM) => pair(Color::Rgb(177, 189, 207), Color::Rgb(67, 80, 101), 250, 238),
            _ => pair(Color::Rgb(237, 241, 248), Color::Rgb(23, 32, 47), 255, 234),
        };
        let paper = match bg {
            PANEL => pair(PANEL, Color::Rgb(232, 238, 246), 235, 254),
            PROMPT => pair(PROMPT, Color::Rgb(204, 224, 248), 238, 153),
            INPUT => pair(INPUT, Color::Rgb(221, 228, 239), 236, 252),
            SELECTED => pair(SELECTED, Color::Rgb(27, 78, 137), 153, 24),
            CAUTION => pair(CAUTION, Color::Rgb(255, 232, 204), 52, 223),
            _ => pair(Color::Rgb(16, 20, 27), Color::Rgb(250, 251, 253), 233, 231),
        };
        (ink, paper)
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
    fn every_text_color_meets_the_contrast_target_on_each_surface() {
        for indexed in [false, true] {
            for mode in [Mode::Dark, Mode::Light] {
                let theme = Theme { mode, indexed };
                let mut min = f64::INFINITY;
                for surface in [Color::Reset, PANEL, PROMPT, INPUT, SELECTED, CAUTION] {
                    for role in [Color::Reset, DIM, BLUE, MINT, SUN] {
                        let (fg, bg) = theme.colors(role, surface);
                        let (a, b) = (luminance(fg), luminance(bg));
                        let ratio = (a.max(b) + 0.05) / (a.min(b) + 0.05);
                        assert!(ratio >= 4.5, "{mode:?} {fg:?} on {bg:?}: {ratio}");
                        min = min.min(ratio);
                    }
                }
                println!("{mode:?}, indexed={indexed}, minimum contrast {min:.3}:1");
            }
        }
    }
}
