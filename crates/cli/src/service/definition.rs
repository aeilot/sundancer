//! Service managers consume argv directly, without a shell. Only the stable
//! executable path, worker home and absolute PATH entries cross login.
use anyhow::{Context, Result, ensure};
use std::{
    env,
    path::{Path, PathBuf},
};

pub(super) const LABEL: &str = "io.github.aeilot.sundancer";
pub(super) const UNIT: &str = "sundancer.service";

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Platform {
    Launchd,
    Systemd,
}

impl Platform {
    pub fn current() -> Self {
        if cfg!(target_os = "macos") {
            Self::Launchd
        } else {
            Self::Systemd
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Launchd => "launchd",
            Self::Systemd => "systemd-user",
        }
    }
    pub fn destination(self, home: &Path, config: Option<PathBuf>) -> Result<PathBuf> {
        let file = match self {
            Self::Launchd => home
                .join("Library/LaunchAgents")
                .join(format!("{LABEL}.plist")),
            Self::Systemd => config
                .unwrap_or_else(|| home.join(".config"))
                .join("systemd/user")
                .join(UNIT),
        };
        ensure!(
            file.is_absolute(),
            "login configuration path must be absolute"
        );
        Ok(file)
    }
    pub fn manager(self) -> &'static str {
        match self {
            Self::Launchd => "/bin/launchctl",
            Self::Systemd => "/usr/bin/systemctl",
        }
    }
    pub fn render(self, exe: &Path, workspace: &Path, path: &str) -> Result<String> {
        let exe = exe.to_str().context("non-UTF-8 binary path")?;
        let home = workspace.to_str().context("non-UTF-8 workspace")?;
        ensure!(
            [exe, home, path]
                .iter()
                .all(|v| !v.is_empty() && !v.chars().any(char::is_control)),
            "invalid login service path"
        );
        Ok(match self {
            Self::Launchd => {
                let exe = xml(exe);
                let home = xml(home);
                let path = xml(path);
                format!(
                    r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key><string>{LABEL}</string>
  <key>ProgramArguments</key><array><string>{exe}</string><string>service</string><string>run</string></array>
  <key>EnvironmentVariables</key><dict>
    <key>SUNDANCER_HOME</key><string>{home}</string>
    <key>PATH</key><string>{path}</string>
  </dict>
  <key>WorkingDirectory</key><string>{home}</string>
  <key>RunAtLoad</key><true/>
  <key>KeepAlive</key><dict><key>SuccessfulExit</key><false/></dict>
  <key>AbandonProcessGroup</key><true/>
  <key>ThrottleInterval</key><integer>15</integer>
  <key>ProcessType</key><string>Background</string>
</dict>
</plist>
"#
                )
            }
            Self::Systemd => {
                let exe = systemd(exe).replace('$', "$$");
                let env_home = systemd(home);
                let path = systemd(path);
                ensure!(
                    home.trim() == home,
                    "workspace path has leading or trailing whitespace"
                );
                let cwd = home.replace('%', "%%");
                ensure!(
                    !cwd.ends_with('\\'),
                    "workspace must not end in a backslash"
                );
                format!(
                    r#"[Unit]
Description=Sundancer user worker and controller recovery
After=network.target

[Service]
Type=exec
ExecStart="{exe}" service run
Environment="SUNDANCER_HOME={env_home}" "PATH={path}"
WorkingDirectory={cwd}
Restart=on-failure
RestartSec=15
KillMode=process
TimeoutStopSec=20
UMask=0077

[Install]
WantedBy=default.target
"#
                )
            }
        })
    }
}

fn xml(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}
fn systemd(text: &str) -> String {
    text.replace('%', "%%")
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
}

pub(super) fn executable() -> Result<PathBuf> {
    let exe = env::current_exe()?.canonicalize()?;
    if let Some(cellar) = exe
        .ancestors()
        .nth(3)
        .filter(|p| p.ends_with("Cellar/sundancer"))
        && let Some(root) = cellar.ancestors().nth(2)
    {
        let stable = root.join("opt/sundancer/bin/sundancer");
        if stable.canonicalize().ok().as_ref() == Some(&exe) {
            return Ok(stable);
        }
    }
    Ok(exe)
}

pub(super) fn search_path() -> Result<String> {
    let input = env::var_os("PATH").unwrap_or_default();
    let mut paths = Vec::new();
    for p in
        env::split_paths(&input).chain(["/usr/local/bin", "/usr/bin", "/bin"].map(PathBuf::from))
    {
        if p.is_absolute() && !paths.contains(&p) {
            paths.push(p);
        }
    }
    env::join_paths(paths)?
        .into_string()
        .ok()
        .context("invalid PATH")
}
