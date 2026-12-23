//! Release checks are explicit and read-only. Treat the remote response as
//! untrusted. Neither a URL, a command nor release notes come from the feed.
use crate::output;
use anyhow::{Context, Result, ensure};
use clap::Args;
use semver::Version;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{env, io::IsTerminal, path::Path, time::Duration};

const API: &str = "https://api.github.com/repos/aeilot/sundancer/releases/latest";
const RELEASES: &str = "https://github.com/aeilot/sundancer/releases";
const MAX_RESPONSE: usize = 256 * 1024;
const CURRENT: &str = env!("CARGO_PKG_VERSION");

#[derive(Args)]
pub struct Command {
    /// Fetch the latest stable GitHub release. No installation or restart.
    #[arg(long)]
    check: bool,
    /// Print machine-readable fields.
    #[arg(long)]
    json: bool,
}

fn channel(path: &Path) -> (&'static str, &'static str) {
    let Some(bin) = path.parent() else {
        return ("unknown", RELEASES);
    };
    let prefix = bin.parent().unwrap_or(bin);
    if bin.ends_with("node_modules/sundancer/native") {
        if bin.ends_with("lib/node_modules/sundancer/native") {
            return (
                "npm-global",
                "Download and verify the new .tgz from GitHub Releases, then run npm install -g --ignore-scripts ./sundancer-VERSION.tgz with that filename.",
            );
        }
        return (
            "npm-project",
            "Download and verify the new .tgz from GitHub Releases, then run npm install --ignore-scripts ./sundancer-VERSION.tgz with that filename.",
        );
    }
    if path.ends_with("bin/sundancer") {
        if prefix
            .parent()
            .is_some_and(|p| p.ends_with("Cellar/sundancer"))
        {
            return (
                "homebrew",
                "brew update && brew upgrade aeilot/tap/sundancer",
            );
        }
        if prefix.ends_with(".cargo")
            || prefix.join(".crates2.json").is_file()
            || prefix.join(".crates.toml").is_file()
        {
            return ("cargo", "cargo install --locked sundancer-cli");
        }
        if prefix.ends_with("uv/tools/sundancer") || prefix.join("uv-receipt.toml").is_file() {
            return ("uv", "uv tool upgrade sundancer");
        }
        if prefix.ends_with("pipx/venvs/sundancer") || prefix.join("pipx_metadata.json").is_file() {
            return ("pipx", "pipx upgrade sundancer");
        }
        if prefix.join("pyvenv.cfg").is_file() {
            return ("python-venv", "python -m pip install --upgrade sundancer");
        }
    }
    if path == Path::new("/usr/bin/sundancer") {
        return (
            "system",
            "Use your system package manager with a verified release package.",
        );
    }
    ("standalone", RELEASES)
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
}

fn parse(body: &[u8]) -> Result<Version> {
    ensure!(
        body.len() <= MAX_RESPONSE,
        "release metadata exceeds size limit"
    );
    let release: Release = serde_json::from_slice(body).context("invalid release metadata")?;
    let tag = release
        .tag_name
        .strip_prefix('v')
        .context("invalid release tag")?;
    let version = Version::parse(tag).context("invalid release version")?;
    ensure!(
        !release.draft && !release.prerelease && version.pre.is_empty() && version.build.is_empty(),
        "expected a stable release"
    );
    Ok(version)
}

async fn latest() -> Result<Version> {
    // Use the provider already selected by Beacon. reqwest's no-provider
    // feature requires this even for a CLI with no device open.
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    let client = reqwest::Client::builder()
        .https_only(true)
        .redirect(reqwest::redirect::Policy::none())
        .user_agent(concat!("sundancer/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(4))
        .timeout(Duration::from_secs(10))
        .build()?;
    let mut response = client.get(API).send().await?.error_for_status()?;
    ensure!(
        response.status() == reqwest::StatusCode::OK,
        "unexpected release response"
    );
    let mut buf = Vec::new();
    while let Some(part) = response.chunk().await? {
        ensure!(
            part.len() <= MAX_RESPONSE - buf.len(),
            "release metadata exceeds size limit"
        );
        buf.extend_from_slice(&part);
    }
    parse(&buf)
}

pub(crate) async fn report(check: bool) -> Result<Value> {
    use std::cmp::Ordering;
    let executable = env::current_exe()?.canonicalize()?;
    let (channel, guide) = channel(&executable);
    let (state, version) = if check {
        let v = latest().await.context(
            "could not check GitHub releases, run sundancer update for offline instructions",
        )?;
        let state = match Version::parse(CURRENT)?.cmp(&v) {
            Ordering::Less => "update_available",
            Ordering::Equal => "current",
            Ordering::Greater => "ahead",
        };
        (state, Some(v.to_string()))
    } else {
        ("unchecked", None)
    };
    Ok(
        json!({"state":state,"installed":CURRENT,"latest":version,"channel":channel,
        "guidance":guide,"releases":RELEASES}),
    )
}

impl Command {
    pub fn execute(&self) -> Result<()> {
        let data = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?
            .block_on(report(self.check))?;
        if self.json || !std::io::stdout().is_terminal() {
            return Ok(output::json(&data)?);
        }
        let label = output::stdout(output::LABEL);
        println!(
            "{label}Sundancer {CURRENT}{label:#}   ·   {}",
            data["channel"].as_str().unwrap_or_default()
        );
        if let Some(tag) = data["latest"].as_str() {
            println!(
                "GitHub stable   {tag}   ·   {}",
                data["state"].as_str().unwrap_or_default()
            );
        } else {
            println!("Offline. Run sundancer update --check to check GitHub.");
        }
        println!("Before upgrading, finish active tasks and stop controllers and services.");
        println!("{}", data["guidance"].as_str().unwrap_or_default());
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn release_metadata_cannot_supply_commands_or_change_hosts() {
        let body = |tag: &str| {
            serde_json::to_vec(&json!({"tag_name":tag,"draft":false,"prerelease":false,"html_url":"https://example.invalid/"})).unwrap()
        };
        assert!(parse(&body("v1.10.0")).unwrap() > Version::new(1, 9, 1));
        for bad in [
            "v1",
            "v01.1.0",
            "v1.8.0+x",
            "v1.8.0-rc.1",
            "v1.8.0\necho bad",
            "1.2.3",
        ] {
            assert!(parse(&body(bad)).is_err());
        }
        for flag in ["draft", "prerelease"] {
            let mut v: Value = serde_json::from_slice(&body("v2.0.0")).unwrap();
            v[flag] = json!(true);
            assert!(parse(&serde_json::to_vec(&v).unwrap()).is_err());
        }
        assert!(parse(&vec![0; MAX_RESPONSE + 1]).is_err());
    }

    #[test]
    fn recognizes_supported_installation_layouts() {
        for (path, name) in [
            (
                "/opt/homebrew/Cellar/sundancer/1.7.0/bin/sundancer",
                "homebrew",
            ),
            (
                "/mac/lib/node_modules/sundancer/native/macos-arm64",
                "npm-global",
            ),
            (
                "/my project/node_modules/sundancer/native/linux-x86_64",
                "npm-project",
            ),
            ("/me/.local/share/uv/tools/sundancer/bin/sundancer", "uv"),
            (
                "/me/.local/share/pipx/venvs/sundancer/bin/sundancer",
                "pipx",
            ),
            ("/me/.cargo/bin/sundancer", "cargo"),
            ("/usr/bin/sundancer", "system"),
            ("/tmp/Cellar/sundancer/target/debug/sundancer", "standalone"),
        ] {
            let (detected, guide) = channel(Path::new(path));
            assert_eq!(detected, name, "{path}");
            if name.starts_with("npm-") {
                assert!(guide.contains(".tgz") && guide.contains("--ignore-scripts"));
                assert_eq!(guide.contains(" -g "), name == "npm-global");
            }
        }
    }
}
