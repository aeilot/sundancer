//! A fixed argv is reviewed as data. The worker chooses the absolute executable
//! during review. There is no shell, script generation or late argument binding.
use super::{Recipe, executable, printable};
use anyhow::{Context, Result, ensure};
use std::{env, path::PathBuf};

impl Recipe {
    pub fn command(argv: Vec<String>) -> Result<Self> {
        let recipe = Self {
            language: "command".into(),
            source: serde_json::to_string(&argv)?,
            params: vec![],
            repeats: 1,
            outputs: vec!["stdout.txt".into()],
            retest: None,
        };
        recipe.samples()?;
        Ok(recipe)
    }

    pub(super) fn command_args(&self) -> Result<Vec<String>> {
        let args: Vec<String> = serde_json::from_str(&self.source)?;
        ensure!(
            (1..=64).contains(&args.len())
                && args[0].starts_with(|c: char| c.is_ascii_alphanumeric())
                && args[0]
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_+.".contains(&b))
                && args
                    .iter()
                    .all(|a| a.len() <= 4096 && a.chars().all(printable))
                && serde_json::to_string(&args)? == self.source
                && self.source.len() <= 65536
                && self.params.is_empty()
                && self.repeats == 1
                && self.retest.is_none()
                && self.outputs == ["stdout.txt"],
            "expected one executable name, literal arguments and stdout.txt"
        );
        Ok(args)
    }

    pub(super) fn command_path(&self) -> Result<PathBuf> {
        let args = self.command_args()?;
        env::split_paths(&env::var_os("PATH").unwrap_or_default())
            .filter(|p| p.is_absolute())
            .map(|dir| dir.join(&args[0]))
            .find(|p| executable(p))
            .with_context(|| format!("{} is missing from the worker PATH", args[0]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fixed_arguments_are_data() -> Result<()> {
        for bad in ["", "-v", "/bin/ls", "../ls", "two words", "a\nb"] {
            assert!(Recipe::command(vec![bad.into()]).is_err());
        }
        let mut r = Recipe::command(vec!["printf".into(), "%s".into(), "$HOME && test".into()])?;
        assert_eq!(r.command_args()?[2], "$HOME && test");
        r.params.push(("extra".into(), vec!["x".into()]));
        assert!(r.samples().is_err());
        Ok(())
    }
}
