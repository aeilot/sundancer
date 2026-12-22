//! The same allowlist is used for drafting, capability discovery, and
//! review. A peer may choose a language, never a binary or search path.
use super::executable;
use std::{
    env,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Script {
    pub name: &'static str,
    pub suffix: &'static str,
    pub runtime: &'static str,
    pub executable: &'static str,
}

pub const SCRIPTS: [Script; 5] = [
    Script {
        name: "sh",
        suffix: "sh",
        runtime: "sh",
        executable: "/bin/sh",
    },
    Script {
        name: "python",
        suffix: "py",
        runtime: "python",
        executable: "python3",
    },
    Script {
        name: "bash",
        suffix: "bash",
        runtime: "bash",
        executable: "bash",
    },
    Script {
        name: "javascript",
        suffix: "js",
        runtime: "node",
        executable: "node",
    },
    Script {
        name: "ruby",
        suffix: "rb",
        runtime: "ruby",
        executable: "ruby",
    },
];

impl Script {
    pub fn named(name: &str) -> Option<Self> {
        SCRIPTS.into_iter().find(|s| s.name == name)
    }

    pub fn from_path(path: &Path) -> Option<Self> {
        let suffix = path.extension()?.to_str()?;
        SCRIPTS.into_iter().find(|s| s.suffix == suffix)
    }

    /// Preserve virtual environment symlinks. Never look up interpreters in
    /// relative PATH entries, including the implicit current directory.
    pub fn interpreter(self) -> Option<PathBuf> {
        if Path::new(self.executable).is_absolute() {
            return Some(PathBuf::from(self.executable)).filter(|p| executable(p));
        }
        env::split_paths(&env::var_os("PATH")?)
            .map(|dir| dir.join(self.executable))
            .find(|p| executable(p))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_supported_languages_can_pick_a_local_interpreter() {
        for s in SCRIPTS {
            assert_eq!(Script::named(s.name), Some(s));
            assert_eq!(
                Script::from_path(&Path::new("file").with_extension(s.suffix)),
                Some(s)
            );
        }
        for name in ["/bin/bash", "../ruby", "node -e", "", "sh -c"] {
            assert!(Script::named(name).is_none());
        }
        assert!(Script::from_path(Path::new("example.js.txt")).is_none());
    }
}
