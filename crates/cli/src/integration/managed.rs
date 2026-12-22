//! Only uninstall files and a registration owned by this installation.
//! Refuse symlinks, unexpected files, user edits and a changed MCP transport.
use super::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use sundancer_runtime::strata::digest_file;

const RECEIPT: &str = ".sundancer-install.json";

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Install {
    agent: String,
    workspace: PathBuf,
    binary: PathBuf,
    args: Vec<String>,
    pub(super) registered: bool,
    files: BTreeMap<String, String>,
}

fn hashes(dir: &Path) -> Result<BTreeMap<String, String>> {
    ensure!(
        dir.symlink_metadata()?.is_dir(),
        ui_text!("Skill destination must be a regular directory")
    );
    for sub in ["scripts", "references"] {
        ensure!(
            dir.join(sub).symlink_metadata()?.is_dir(),
            ui_text!("invalid Skill directory")
        );
    }
    SKILL
        .iter()
        .map(|(name, _)| Ok((name.to_string(), digest_file(&dir.join(name))?.0)))
        .collect()
}

impl Install {
    pub(super) fn record(plan: &Plan, dir: &Path, registered: bool) -> Result<()> {
        let info = Self {
            agent: plan.agent.bin().to_owned(),
            workspace: plan.workspace.clone(),
            binary: plan.server.clone(),
            args: plan.server_args().iter().map(|s| s.to_string()).collect(),
            registered,
            files: hashes(dir)?,
        };
        fs::write(dir.join(RECEIPT), serde_json::to_vec(&info)?)?;
        Ok(())
    }

    pub(super) fn reuse(plan: &Plan) -> Result<Self> {
        let info = Self::load(plan)?;
        ensure!(
            info.binary == plan.server && info.args == plan.server_args(),
            ui_text!("Managed MCP path or access changed. Review removal before reconnecting.")
        );
        Ok(info)
    }

    fn load(plan: &Plan) -> Result<Self> {
        let dir = plan.destination();
        ensure!(
            plan.config.join("skills").symlink_metadata()?.is_dir()
                && dir.symlink_metadata()?.is_dir(),
            ui_text!("Suspicious Skill directory. No files changed.")
        );
        let file = dir.join(RECEIPT);
        let meta = file.symlink_metadata().context(ui_text!(
            "No managed Sundancer Skill. Review your agent settings manually."
        ))?;
        ensure!(
            meta.is_file() && meta.len() < 16384,
            ui_text!("invalid installation receipt")
        );
        let info: Self = serde_json::from_slice(&fs::read(file)?)?;
        ensure!(
            info.agent == plan.agent.bin()
                && info.workspace == plan.workspace
                && info.binary.is_absolute()
                && info
                    .binary
                    .to_str()
                    .is_some_and(|s| s.chars().all(printable))
                && (info.args == ["mcp"]
                    || info.args == ["mcp", "--read-only"]
                    || info.args == ["mcp", "--allow-agents"]),
            ui_text!("Installation belongs to another workspace or agent.")
        );
        ensure!(
            hashes(&dir)? == info.files,
            ui_text!("Installed Skill has edits. Back up your files before removing it manually.")
        );
        let expected: BTreeSet<_> = info
            .files
            .keys()
            .map(PathBuf::from)
            .chain([RECEIPT, "scripts", "references"].map(PathBuf::from))
            .collect();
        for folder in ["", "scripts", "references"] {
            for entry in fs::read_dir(dir.join(folder))? {
                ensure!(
                    expected.contains(&Path::new(folder).join(entry?.file_name())),
                    ui_text!("Extra files found in the Skill. No files changed.")
                );
            }
        }
        Ok(info)
    }

    pub(super) fn review(&self, plan: &Plan) -> (String, Vec<String>, &'static str) {
        let mut lines = vec![
            ui_format!("Managed Skill   {}", plan.destination().display()),
            ui_format!("Workspace   {}", self.workspace.display()),
            ui_format!("Server   {} {}", self.binary.display(), self.args.join(" ")),
        ];
        if self.registered {
            let command = shlex::try_join(plan.removal_command()).unwrap();
            lines.push(format!(
                "{} {command}",
                shlex::try_quote(&plan.program.to_string_lossy()).unwrap()
            ));
        } else {
            lines.push(ui_text!("Keep the independently registered MCP server.").into());
        }
        lines.push(ui_text!("Removes only unchanged managed files. Keeps the agent CLI, login, workers, grants and results.").into());
        (
            ui_format!("Disconnect {}", plan.agent.name()),
            lines,
            ui_text!("Y Remove   Esc Back"),
        )
    }
}

pub(super) fn matches(transport: &Value, binary: &Path, workspace: &Path, args: &Value) -> bool {
    transport["type"] == "stdio"
        && transport["command"] == json!(binary)
        && transport["args"] == *args
        && transport["env"] == json!({"SUNDANCER_HOME":workspace})
        && transport["cwd"].is_null()
        && (transport["env_vars"].is_null() || transport["env_vars"] == json!([]))
        && transport.as_object().is_some_and(|t| {
            t.keys().all(|key| {
                matches!(
                    key.as_str(),
                    "type" | "command" | "args" | "env" | "env_vars" | "cwd"
                )
            })
        })
}

impl Plan {
    pub(crate) fn removal(mut self) -> Result<Self> {
        self.remove = Some(Box::new(Install::load(&self)?));
        Ok(self)
    }

    pub(crate) fn removing(&self) -> bool {
        self.remove.is_some()
    }

    fn removal_command(&self) -> Vec<&'static str> {
        if self.agent == Agent::Codex {
            vec!["mcp", "remove", "sundancer"]
        } else {
            vec!["mcp", "remove", "--scope", "user", "sundancer"]
        }
    }

    pub(super) async fn status(&self) -> Result<Value> {
        let server = self.existing().await?;
        let mode = server
            .as_ref()
            .map(|t| {
                for (args, label) in [
                    (json!(["mcp"]), "full"),
                    (json!(["mcp", "--read-only"]), "read-only"),
                    (
                        json!(["mcp", "--allow-agents"]),
                        ui_text!("full with agent stages"),
                    ),
                ] {
                    if matches(t, &self.server, &self.workspace, &args) {
                        return label;
                    }
                }
                "conflict"
            })
            .unwrap_or("missing");
        let dir = self.destination();
        let info = Install::load(self).ok();
        let managed = info.is_some();
        let consistent = info
            .as_ref()
            .zip(server.as_ref())
            .is_some_and(|(i, t)| matches(t, &i.binary, &i.workspace, &json!(i.args)));
        let skill = if !dir.try_exists()? && !dir.is_symlink() {
            "missing"
        } else if managed
            && SKILL
                .iter()
                .all(|(name, text)| fs::read(dir.join(name)).is_ok_and(|b| b == text.as_bytes()))
        {
            "installed"
        } else {
            "modified or unmanaged"
        };
        Ok(
            json!({"agent":self.agent.bin(),"workspace":self.workspace,"mcp":mode,
            "skill":skill,"skill_path":dir,"managed":managed,"ready":consistent && !matches!(mode,"missing"|"conflict") && skill=="installed"}),
        )
    }

    pub(super) async fn uninstall(&self, info: &Install) -> Result<()> {
        ensure!(
            Install::load(self)? == *info,
            ui_text!("Installation changed during review.")
        );
        if info.registered
            && let Some(t) = self.existing().await?
        {
            ensure!(
                matches(&t, &info.binary, &info.workspace, &json!(info.args)),
                ui_text!("MCP server changed. Keeping both MCP and Skill.")
            );
            let mut cmd = self.command();
            let ok = timeout(
                Duration::from_secs(20),
                cmd.args(self.removal_command()).status(),
            )
            .await??;
            ensure!(
                ok.success(),
                ui_text!("Agent CLI could not remove the user MCP server.")
            );
            ensure!(
                self.existing().await?.is_none(),
                ui_text!("MCP server still present. Keeping the Skill.")
            );
        }
        ensure!(
            Install::load(self)? == *info,
            ui_text!("Skill changed during removal. Keeping files.")
        );
        let dir = self.destination();
        for (name, _) in SKILL {
            fs::remove_file(dir.join(name))?;
        }
        for sub in ["scripts", "references"] {
            fs::remove_dir(dir.join(sub))?;
        }
        fs::remove_file(dir.join(RECEIPT))?;
        fs::remove_dir(dir)?;
        Ok(())
    }
}
