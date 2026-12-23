use super::*;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::File,
    io::{Read, Write},
};
use sundancer_runtime::{Ledger, strata, valid_id};

const CONFIG: &str = "sundancer.json";

#[derive(Args)]
pub struct Init {
    /// Directory containing the project.
    #[arg(long, default_value = ".")]
    project: PathBuf,
    /// Choose cargo, python or shell instead of detecting a suite.
    #[arg(long,value_parser=["cargo","python","shell"])]
    suite: Option<String>,
    /// Use uv.lock with an installed Python minor or patch version, e.g. 3.12.
    #[arg(long)]
    python: Option<String>,
    /// Allow uv to download locked packages on workers. Default is offline.
    #[arg(long, requires = "python")]
    allow_downloads: bool,
    /// Relative file or directory. Repeat to replace the detected list.
    #[arg(long = "file", value_name = "PATH")]
    files: Vec<String>,
    /// Default devices, for example @local,@arch or @all.
    #[arg(long, value_delimiter = ',', default_value = "@local")]
    on: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(super) struct Config {
    version: u8,
    pub name: String,
    pub on: Vec<String>,
    pub files: Vec<String>,
    pub test: Suite,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dependencies: Option<ci::Dependencies>,
    pub outputs: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_passed: Option<u64>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub checks: BTreeMap<String, Checks>,
    pub timeout_secs: u64,
    pub max_runs: u32,
    pub ttl_secs: u64,
    pub parallelism: usize,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Checks {
    pub required: Vec<String>,
    pub ranges: BTreeMap<String, [f64; 2]>,
    pub samples: BTreeMap<String, usize>,
}

impl Checks {
    fn validate(&self) -> Result<()> {
        let names = self
            .required
            .iter()
            .chain(self.ranges.keys())
            .chain(self.samples.keys());
        ensure!(
            names.clone().count() > 0
                && names.clone().count() <= 64
                && names.into_iter().all(|n| !n.is_empty()
                    && n.len() <= 128
                    && n.chars().all(sundancer_runtime::review::printable)),
            "each output check needs 1–64 printable top-level fields"
        );
        ensure!(
            self.ranges
                .values()
                .all(|[lo, hi]| lo.is_finite() && hi.is_finite() && lo <= hi),
            "result ranges need finite, ordered endpoints"
        );
        Ok(())
    }

    pub fn check(&self, report: &Value) -> Result<()> {
        let fields = report.as_object().context("expected a JSON object")?;
        for key in &self.required {
            ensure!(
                fields.get(key).is_some_and(|v| !v.is_null()),
                "missing required field {key}"
            );
        }
        for (key, [min, max]) in &self.ranges {
            ensure!(
                fields
                    .get(key)
                    .and_then(Value::as_f64)
                    .is_some_and(|n| n >= *min && n <= *max),
                "expected {key} in [{min}, {max}]"
            );
        }
        for (key, expected) in &self.samples {
            ensure!(
                fields
                    .get(key)
                    .and_then(Value::as_array)
                    .is_some_and(|items| items.len() == *expected),
                "expected {expected} samples in {key}"
            );
        }
        Ok(())
    }
}

impl Config {
    pub fn load(dir: &Path) -> Result<Self> {
        let mut data = Vec::new();
        Ledger::open_artifact(&dir.join(CONFIG))
            .context("open sundancer.json as a regular file, run sundancer init to create it")?
            .take(65537)
            .read_to_end(&mut data)?;
        ensure!(data.len() <= 65536, "sundancer.json exceeds 64 KiB");
        let config: Self = wire::decode(&data).context("invalid sundancer.json")?;
        config.validate()?;
        Ok(config)
    }

    /// The project's test as one literal shell command. A client may treat
    /// wildcards, quotes or operators in an allowed command as a wider rule,
    /// so anything but plain words is never allowed in advance.
    pub fn plain_test(&self) -> Option<String> {
        let command = match &self.test {
            Suite::Cargo => "cargo test --locked --offline --workspace".into(),
            Suite::Python => "python3 -B -m unittest discover tests".into(),
            Suite::Shell => "/bin/sh -eu tests/check.sh".into(),
            Suite::Command(argv) => {
                let plain = |c: char| c.is_ascii_alphanumeric() || "_-./:=@%+,".contains(c);
                if !argv.iter().all(|a| a.chars().all(plain)) {
                    return None;
                }
                argv.join(" ")
            }
        };
        Some(command)
    }

    pub fn policy(&self, snapshot: String) -> Policy {
        Policy {
            session: None,
            mission: self.name.clone(),
            snapshot,
            test: self.test.clone(),
            dependencies: self.dependencies.clone(),
            outputs: self.outputs.clone(),
            timeout_secs: self.timeout_secs,
            ttl_secs: self.ttl_secs,
            max_runs: self.max_runs,
        }
    }

    pub fn validate(&self) -> Result<()> {
        ensure!(self.version == 1, "unsupported sundancer.json version");
        ensure!(
            valid_id(&self.name),
            "project name must be 1–64 ASCII letters, numbers, _ or -"
        );
        ensure!(
            (1..=8).contains(&self.parallelism),
            "choose parallelism between 1 and 8"
        );
        ensure!(
            (1..=32).contains(&self.on.len())
                && self
                    .on
                    .iter()
                    .all(|s| s.strip_prefix('@').is_some_and(valid_id))
                && (self.on.len() == 1 || self.on.iter().all(|s| s != "@all")),
            "choose @all alone or one or more @device names"
        );
        let mut names = BTreeSet::new();
        ensure!(
            (1..ci::MAX_FILES).contains(&self.files.len())
                && self
                    .files
                    .iter()
                    .all(|p| strata::valid_path(p) && names.insert(p.to_ascii_lowercase())),
            "choose distinct portable project paths under files"
        );
        self.policy(String::new()).validate_settings()?;
        ensure!(
            self.min_passed
                .is_none_or(|n| n > 0 && matches!(self.test, Suite::Cargo | Suite::Python)),
            "min_passed requires the cargo or python suite and a positive test count"
        );
        for (name, rules) in &self.checks {
            ensure!(
                self.outputs.contains(name),
                "add {name} to outputs before checking its contents"
            );
            rules.validate()?;
        }
        Ok(())
    }
}

impl Init {
    pub fn execute(self, dev: &Device) -> Result<Value> {
        let dir = self
            .project
            .canonicalize()
            .context("cannot open the project directory")?;
        ensure!(
            dir.is_dir() && dir.parent().is_some(),
            "choose a project directory"
        );
        let workspace = sundancer_runtime::conversation::Workspace::open(dev.home(), &dir)?;
        ensure!(
            !dir.starts_with(dev.home().canonicalize()?),
            "choose a project outside the private Sundancer home"
        );
        let detected = if dir.join("Cargo.toml").is_file() {
            "cargo"
        } else if dir.join("tests/check.sh").is_file() {
            "shell"
        } else if dir.join("tests").is_dir() {
            "python"
        } else {
            "shell"
        };
        let (test, mut files, optional) = match self.suite.as_deref().unwrap_or(detected) {
            "cargo" => (
                Suite::Cargo,
                vec!["Cargo.toml", "Cargo.lock"],
                &["build.rs", "src", "tests", "crates", "benches", "examples"][..],
            ),
            "python" => (Suite::Python, vec!["tests"], &["src", "pyproject.toml"][..]),
            _ => (Suite::Shell, vec!["tests/check.sh"], &[][..]),
        };
        files.extend(optional.iter().copied().filter(|s| dir.join(s).exists()));
        let mut files = if self.files.is_empty() {
            files.into_iter().map(String::from).collect()
        } else {
            self.files
        };
        let dependencies = self.python.map(|python| ci::Dependencies {
            python,
            offline: !self.allow_downloads,
        });
        let mut outputs = vec!["ci.json".into()];
        if dependencies.is_some() {
            for path in ["pyproject.toml", "uv.lock"] {
                if !files.iter().any(|s| s == path) {
                    files.push(path.into());
                }
            }
            outputs.push(ci::DEPENDENCY_REPORT.into());
        }
        let name = dir
            .file_name()
            .and_then(|s| s.to_str())
            .filter(|s| valid_id(s) && s.len() <= 61)
            .map(|s| format!("ci-{s}"))
            .unwrap_or_else(|| "ci".to_string());
        let min_passed = matches!(test, Suite::Cargo | Suite::Python).then_some(1);
        let config = Config {
            version: 1,
            name,
            on: self.on,
            files,
            test,
            dependencies,
            outputs,
            min_passed,
            checks: BTreeMap::new(),
            timeout_secs: 600,
            max_runs: 10,
            ttl_secs: 86400,
            parallelism: 2,
        };
        config.validate()?;
        let path = dir.join(CONFIG);
        let mut tmp = tempfile::NamedTempFile::new_in(&dir)?;
        serde_json::to_writer_pretty(&mut tmp, &config)?;
        writeln!(tmp)?;
        tmp.as_file().sync_all()?;
        tmp.persist_noclobber(&path)
            .context("cannot create sundancer.json, existing files are never replaced")?;
        File::open(&dir)?.sync_all()?;
        let remembered = registry::remember(dev, &workspace, &config, &[], false).is_ok();
        let missing = config
            .files
            .iter()
            .filter(|s| !dir.join(s).exists())
            .collect::<Vec<_>>();
        Ok(
            json!({"state":"initialized","remembered":remembered,"path":path,"config":config,"missing":missing,
            "next":"Review the file list and test command in sundancer.json, then run sundancer ci --preview"}),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(test: Value) -> Option<String> {
        let config: Config = serde_json::from_value(json!({
            "version":1,"name":"ci","on":["@local"],"files":["tests"],"test":test,
            "outputs":["ci.json"],"timeout_secs":60,"max_runs":1,"ttl_secs":600,"parallelism":1
        }))
        .unwrap();
        config.plain_test()
    }

    #[test]
    fn only_a_literal_test_command_can_be_allowed_in_advance() {
        assert_eq!(plain(json!("shell")).unwrap(), "/bin/sh -eu tests/check.sh");
        assert_eq!(
            plain(json!({"command":["uv","run","--offline","tests/a_b.py"]})).unwrap(),
            "uv run --offline tests/a_b.py"
        );
        // Each could match, or run, more than the reviewed argument vector.
        for word in [
            "tests/*", "a b", "x)", "$(id)", "`id`", "a;id", "a&&id", "a|id", ">x", "~/x", "a'b",
            "a\\b", "{a,b}", "?", "#", "é",
        ] {
            assert_eq!(plain(json!({"command":["pytest", word]})), None, "{word}");
        }
    }
}
