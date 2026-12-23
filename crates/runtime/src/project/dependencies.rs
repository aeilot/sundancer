//! Optional Python dependencies are part of the policy, runner and snapshot.
//! Keep the original runner byte-identical for projects without a lock.
use super::{RUNNER, Suite};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use sundancer_strata::{Entry, Snapshot};

pub const DEPENDENCY_REPORT: &str = "dependencies.json";
const LOCKED_RUNNER: &str = concat!(
    include_str!("../../assets/ci-python.sh"),
    "\n",
    include_str!("../../assets/ci.sh")
);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Dependencies {
    /// A CPython minor or exact patch version. No version ranges or paths.
    pub python: String,
    #[serde(default = "offline")]
    pub offline: bool,
}

fn offline() -> bool {
    true
}

impl Dependencies {
    pub(super) fn validate(&self, suite: &Suite) -> Result<()> {
        let pieces: Vec<_> = self.python.split('.').collect();
        ensure!(
            matches!(pieces.len(), 2 | 3)
                && pieces[0] == "3"
                && pieces[1..]
                    .iter()
                    .all(|s| s.parse::<u8>().is_ok_and(|n| n.to_string() == *s))
                && pieces[1].parse::<u8>()? >= 8,
            "dependencies.python requires a Python version such as 3.12 or 3.12.16"
        );
        ensure!(
            matches!(suite, Suite::Python)
                || matches!(suite, Suite::Command(v) if matches!(v.first().map(String::as_str),Some("python"|"python3"))),
            "locked dependencies require the python suite or a python / python3 command"
        );
        Ok(())
    }

    pub fn matches_python(&self, actual: &str) -> bool {
        let mut parts = actual.split('.');
        let valid = (0..3).all(|_| {
            parts
                .next()
                .is_some_and(|s| s.parse::<u8>().is_ok_and(|n| n.to_string() == s))
        });
        valid
            && parts.next().is_none()
            && (actual == self.python
                || actual
                    .strip_prefix(&self.python)
                    .is_some_and(|suffix| suffix.starts_with('.')))
    }
}

pub(super) fn runner(deps: Option<&Dependencies>) -> &'static str {
    if deps.is_some() {
        LOCKED_RUNNER
    } else {
        RUNNER
    }
}

pub fn lock_digest(snapshot: &Snapshot) -> Result<&str> {
    let Some(Entry::File { digest, .. }) = snapshot.entry("project/uv.lock") else {
        anyhow::bail!("missing project/uv.lock");
    };
    Ok(digest)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn python_pins_and_commands() {
        let mut deps: Dependencies = serde_json::from_str(r#"{"python":"3.12"}"#).unwrap();
        assert!(deps.offline && deps.validate(&Suite::Python).is_ok());
        assert!(deps.matches_python("3.12.10"));
        assert!(!deps.matches_python("3.120.0"));
        assert!(deps.validate(&Suite::Shell).is_err());
        assert!(
            deps.validate(&Suite::Command(vec!["/usr/bin/python".into()]))
                .is_err()
        );
        deps.python = "3.12.3".into();
        assert!(deps.matches_python("3.12.3"));
        assert!(!deps.matches_python("3.12.30"));
        for bad in [
            "3",
            "3.7",
            "3.12a",
            "3.12.1.1",
            "3.011",
            "3.12/../../",
            "--offline",
        ] {
            deps.python = bad.into();
            assert!(deps.validate(&Suite::Python).is_err());
        }
    }
}
