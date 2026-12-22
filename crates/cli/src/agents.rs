//! Shared CLI names and passive executable discovery for local agent setup.
use std::{
    env,
    ffi::OsStr,
    fs,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, Eq, PartialEq, clap::ValueEnum)]
pub(crate) enum Agent {
    Codex,
    Claude,
}

impl Agent {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Codex => "Codex",
            Self::Claude => "Claude Code",
        }
    }

    pub(crate) fn bin(self) -> &'static str {
        match self {
            Self::Codex => "codex",
            Self::Claude => "claude",
        }
    }

    pub(crate) fn override_key(self) -> &'static str {
        match self {
            Self::Codex => "SUNDANCER_CODEX_BIN",
            Self::Claude => "SUNDANCER_CLAUDE_BIN",
        }
    }
}

pub(crate) fn executable(path: &Path) -> bool {
    if !path
        .to_str()
        .is_some_and(|text| text.chars().all(sundancer_runtime::review::printable))
    {
        return false;
    }
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if meta.permissions().mode() & 0o111 == 0 {
            return false;
        }
    }
    meta.is_file()
}

// A relative PATH entry could select a program supplied by the current
// project. Never run one as an environment check or package manager.
pub(crate) fn find(path: &OsStr, name: &OsStr) -> Option<PathBuf> {
    let name = Path::new(name);
    if name.is_absolute() {
        return executable(name).then(|| name.to_owned());
    }
    if name.components().count() != 1 {
        return None;
    }
    env::split_paths(path)
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join(name))
        .find(|p| executable(p))
}
