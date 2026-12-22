//! Ship one skill with every binary. Only the agent's own CLI writes its MCP settings.
mod managed;
use crate::agents::{Agent, executable, find};
use crate::output;
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::{
    env,
    ffi::OsStr,
    fs,
    path::{Path, PathBuf},
    process::Stdio,
    time::{Duration, SystemTime},
};
use sundancer_runtime::{pilot::without_api_keys, review::printable};
use tokio::{process::Command, time::timeout};

const SKILL: &[(&str, &str)] = &[
    ("SKILL.md", include_str!("../skills/sundancer/SKILL.md")),
    (
        "references/benchmarks.md",
        include_str!("../skills/sundancer/references/benchmarks.md"),
    ),
    (
        "scripts/throughput.sh",
        include_str!("../assets/throughput.sh"),
    ),
    (
        "scripts/accelerator.py",
        include_str!("../assets/accelerator.py"),
    ),
];

#[derive(clap::Args)]
pub struct Setup {
    agent: Agent,
    /// Register only discovery, status and read tools.
    #[arg(long)]
    read_only: bool,
    /// Enable analysis pipeline stages. Each also requires an explicit agent grant.
    #[arg(long, conflicts_with = "read_only")]
    allow_agents: bool,
    /// Inspect this workspace's user MCP and bundled Skill, without starting a server.
    #[arg(long, conflicts_with_all=["apply","remove","read_only","allow_agents"])]
    status: bool,
    /// Disconnect only this managed installation. Requires --apply to make changes.
    #[arg(long, conflicts_with_all=["read_only","allow_agents"])]
    remove: bool,
    /// Apply the reviewed change. Without it only print a preview.
    #[arg(long)]
    apply: bool,
}

impl Setup {
    pub fn execute(self, home: &Path) -> Result<()> {
        let path = env::var_os("PATH").unwrap_or_default();
        let program = find(&path, OsStr::new(self.agent.bin()))
            .with_context(|| format!("Install {} on PATH first.", self.agent.name()))?;
        let mut plan = Plan::new(self.agent, &program, home, self.read_only)?;
        if self.status {
            let status = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()?
                .block_on(plan.status())?;
            output::json(&status)?;
            return Ok(());
        }
        plan.allow_agents = self.allow_agents;
        if self.remove {
            plan = plan.removal()?;
        }
        let (title, lines, _) = plan.review();
        let label = output::stdout(output::LABEL);
        println!("{label}{title}{label:#}");
        for line in lines {
            if let Some((key, value)) = line.split_once("   ") {
                println!("{label}{key}{label:#}   {value}");
            } else {
                println!("{line}");
            }
        }
        if self.apply {
            plan.apply()?;
            let ok = output::stdout(output::OK);
            if self.remove {
                println!(
                    "{ok}Managed installation removed.{ok:#} Restart {}.",
                    self.agent.name()
                );
            } else {
                println!(
                    "{ok}Skill and MCP ready.{ok:#} Start a new {} session.",
                    self.agent.name()
                );
            }
        } else {
            let preview = output::stdout(output::WARN);
            println!(
                "{preview}Preview only.{preview:#} Repeat with --apply to {}.",
                if self.remove { "disconnect" } else { "connect" }
            );
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Plan {
    agent: Agent,
    program: PathBuf,
    target: (PathBuf, u64, SystemTime),
    server: PathBuf,
    workspace: PathBuf,
    user: PathBuf,
    config: PathBuf,
    read_only: bool,
    allow_agents: bool,
    remove: Option<Box<managed::Install>>,
}

impl Plan {
    pub fn new(agent: Agent, program: &Path, home: &Path, read_only: bool) -> Result<Self> {
        ensure!(
            env::var_os(agent.override_key()).is_none(),
            "Unset {} to configure the standard CLI.",
            agent.override_key()
        );
        ensure!(
            executable(program),
            ui_text!("Agent executable unavailable.", "Agent 可执行文件不可用。")
        );
        let meta = fs::metadata(program)?;
        let user = PathBuf::from(
            env::var_os("HOME").context(ui_text!("Set HOME first.", "请先设置 HOME。"))?,
        );
        let (key, default) = match agent {
            Agent::Codex => ("CODEX_HOME", ".codex"),
            Agent::Claude => ("CLAUDE_CONFIG_DIR", ".claude"),
        };
        let config = env::var_os(key)
            .map(PathBuf::from)
            .unwrap_or_else(|| user.join(default));
        let server = env::current_exe()?;
        ensure!(
            !home.as_os_str().is_empty(),
            ui_text!(
                "Set a nonempty SUNDANCER_HOME.",
                "请将 SUNDANCER_HOME 设为非空值。"
            )
        );
        let workspace = std::path::absolute(home)?;
        for path in [&user, &config, &workspace, &server] {
            ensure!(
                path.is_absolute() && path.to_str().is_some_and(|s| s.chars().all(printable)),
                ui_text!(
                    "Use absolute, printable paths for the CLI, agent settings and workspace.",
                    "请为 CLI、Agent 设置和工作区指定不含控制字符的绝对路径。"
                )
            );
        }
        Ok(Self {
            agent,
            program: program.into(),
            target: (program.canonicalize()?, meta.len(), meta.modified()?),
            server,
            workspace,
            user,
            config,
            read_only,
            allow_agents: false,
            remove: None,
        })
    }

    fn destination(&self) -> PathBuf {
        self.config.join("skills/sundancer")
    }

    fn server_args(&self) -> &[&'static str] {
        if self.read_only {
            &["mcp", "--read-only"]
        } else if self.allow_agents {
            &["mcp", "--allow-agents"]
        } else {
            &["mcp"]
        }
    }

    fn registration(&self) -> Vec<String> {
        let mut args = vec!["mcp".into(), "add".into()];
        if self.agent == Agent::Claude {
            args.extend(["--scope", "user", "--transport", "stdio"].map(String::from));
        }
        args.extend([
            "sundancer".into(),
            "--env".into(),
            format!("SUNDANCER_HOME={}", self.workspace.display()),
            "--".into(),
            self.server.display().to_string(),
        ]);
        args.extend(self.server_args().iter().map(|arg| arg.to_string()));
        args
    }

    pub fn review(&self) -> (String, Vec<String>, &'static str) {
        if let Some(info) = &self.remove {
            return info.review(self);
        }
        let mode = if self.read_only {
            ui_text!("read-only", "只读")
        } else if self.allow_agents {
            ui_text!("full with agent stages", "完整权限，含 Agent 阶段")
        } else {
            ui_text!("full", "完整权限")
        };
        let command = shlex::try_join(self.registration().iter().map(String::as_str))
            .expect("paths validated for display");
        (
            ui_format!("Connect {}", "连接 {}", self.agent.name()),
            vec![
                ui_format!(
                    "User Skill   {}",
                    "用户 Skill   {}",
                    self.destination().display()
                ),
                ui_text!(
                    "Includes the CPU and accelerator benchmark scripts.",
                    "包含 CPU 和加速器基准脚本。"
                )
                .into(),
                ui_format!(
                    "User MCP   sundancer ({mode})",
                    "用户 MCP   sundancer（{mode}）"
                ),
                format!(
                    "{} {command}",
                    shlex::try_quote(&self.program.to_string_lossy()).unwrap()
                ),
                if self.read_only {
                    ui_text!(
                        "Can read shared files, tasks and results.",
                        "可以读取共享文件、任务和结果。"
                    )
                    .into()
                } else if self.allow_agents {
                    ui_text!("Can read shares, run or cancel granted work and spend separately granted agent calls.", "可以读取共享数据、运行或取消已授权任务，还可消耗单独授予的 Agent 调用次数。").into()
                } else {
                    ui_text!("Can read shared files and results, start granted work and request cancellation.", "可以读取共享文件和结果，启动已授权任务，并请求取消任务。").into()
                },
                ui_text!(
                    "No new grants, jobs or model calls. Existing conflicts stop setup.",
                    "不会新增授权、启动作业或调用模型。存在配置冲突时会停止安装。"
                )
                .into(),
            ],
            ui_text!("Y Connect   Esc Back", "Y 连接   Esc 返回"),
        )
    }

    pub fn apply(&self) -> Result<()> {
        let mut current = Self::new(self.agent, &self.program, &self.workspace, self.read_only)?;
        current.allow_agents = self.allow_agents;
        if self.removing() {
            current = current.removal()?;
        }
        ensure!(
            current == *self,
            ui_text!(
                "Setup changed. Review the connection again.",
                "设置已变更。请重新审阅连接。"
            )
        );
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        if let Some(info) = &self.remove {
            return rt.block_on(self.uninstall(info));
        }
        let dest = self.destination();
        let skills = self.config.join("skills");
        fs::create_dir_all(&skills)?;
        ensure!(
            skills.symlink_metadata()?.is_dir(),
            ui_text!(
                "Use a regular skills directory.",
                "请选择普通的 skills 目录。"
            )
        );
        let mut allow_new_registration = true;
        let staged = if dest.is_symlink() || dest.try_exists()? {
            ensure!(
                dest.symlink_metadata()?.is_dir(),
                ui_text!(
                    "Skill destination is not a regular directory.",
                    "Skill 目标必须是普通目录。"
                )
            );
            allow_new_registration = managed::Install::reuse(self)?.registered;
            for (file, text) in SKILL {
                let path = dest.join(file);
                ensure!(
                    path.parent().is_some_and(|dir| !dir.is_symlink())
                        && !path.is_symlink()
                        && path.is_file()
                        && fs::read(&path)? == text.as_bytes(),
                    "Existing Skill differs. Back up and move {} before retrying.",
                    dest.display()
                );
            }
            None
        } else {
            // Keep incomplete skills outside the agent's discovery directory.
            let staging = tempfile::tempdir_in(&self.config)?;
            for (file, text) in SKILL {
                let path = staging.path().join(file);
                fs::create_dir_all(path.parent().unwrap())?;
                fs::write(path, text)?;
            }
            Some(staging)
        };

        let registered = rt.block_on(async {
            #[cfg(unix)]
            let _interrupt =
                tokio::signal::unix::signal(tokio::signal::unix::SignalKind::interrupt())?;
            self.register(allow_new_registration).await
        })?;
        if let Some(staging) = staged {
            managed::Install::record(self, staging.path(), registered)?;
            fs::rename(staging.path(), &dest).context(ui_text!(
                "MCP configured but Skill installation failed. Check the destination and retry.",
                "MCP 已配置，但 Skill 安装失败。请检查目标目录后重试。"
            ))?;
        }
        Ok(())
    }

    fn command(&self) -> Command {
        let mut cmd = Command::new(&self.program);
        without_api_keys(&mut cmd)
            .current_dir(&self.user)
            .kill_on_drop(true)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        cmd
    }

    async fn existing(&self) -> Result<Option<Value>> {
        let existing = match self.agent {
            Agent::Codex => {
                // Codex's add can replace an existing server. Check first and fail closed.
                let mut cmd = self.command();
                cmd.args(["mcp", "list", "--json"]).stdout(Stdio::piped());
                let out = timeout(Duration::from_secs(15), cmd.output()).await??;
                ensure!(
                    out.status.success(),
                    ui_text!(
                        "Could not inspect Codex MCP settings.",
                        "无法检查 Codex MCP 设置。"
                    )
                );
                let list: Vec<Value> = serde_json::from_slice(&out.stdout)?;
                list.into_iter()
                    .find(|s| s["name"] == "sundancer")
                    .map(|s| {
                        if s["enabled"] == false
                            || !s["startup_timeout_sec"].is_null()
                            || !s["tool_timeout_sec"].is_null()
                        {
                            Value::Null
                        } else {
                            s["transport"].clone()
                        }
                    })
            }
            Agent::Claude => {
                // 'claude mcp get' can launch an existing server. Only inspect the
                // user entry. Claude's add also refuses duplicate names in this scope.
                let local = self.config.join(".claude.json");
                let file = if env::var_os("CLAUDE_CONFIG_DIR").is_some() || local.try_exists()? {
                    local
                } else {
                    self.user.join(".claude.json")
                };
                if file.try_exists()? {
                    let config: Value = serde_json::from_slice(&fs::read(file)?)?;
                    config["mcpServers"].get("sundancer").cloned()
                } else {
                    None
                }
            }
        };
        Ok(existing)
    }

    async fn register(&self, allow_new_registration: bool) -> Result<bool> {
        if let Some(transport) = self.existing().await? {
            ensure!(
                managed::matches(
                    &transport,
                    &self.server,
                    &self.workspace,
                    &json!(self.server_args())
                ),
                "MCP server 'sundancer' differs or is disabled. Review it in {} first.",
                self.agent.name()
            );
            return Ok(false);
        }
        ensure!(
            allow_new_registration,
            ui_text!(
                "Independent MCP entry disappeared. Disconnect this Skill before adding a managed server.",
                "单独注册的 MCP 条目已消失。请先断开此 Skill，再添加托管服务。"
            )
        );
        let mut cmd = self.command();
        let status = timeout(
            Duration::from_secs(20),
            cmd.args(self.registration()).status(),
        )
        .await??;
        ensure!(
            status.success(),
            "{} could not register sundancer. Check existing MCP settings and CLI version.",
            self.agent.name()
        );
        ensure!(
            self.existing()
                .await?
                .as_ref()
                .is_some_and(|t| managed::matches(
                    t,
                    &self.server,
                    &self.workspace,
                    &json!(self.server_args())
                )),
            ui_text!(
                "The agent did not confirm the requested MCP registration. Check its user settings.",
                "Agent 未确认请求的 MCP 注册。请检查用户设置。"
            )
        );
        Ok(true)
    }
}
