//! A single mission chat spans arbitrarily many pipeline runs. The
//! preview and approval are separate even when the same CLI made the plan.
use super::{Adapter, Answer, Compose, Fleet, Live, Quota, Sheet, Work, now_ms, pipelines};
use crate::{agents, chat};
use anyhow::{Context, Result, ensure};
use std::env;
use sundancer_beacon::Device;
use sundancer_runtime::{
    conversation::{self, Conversation, Mode, Options, Trust, Turn},
    pipeline,
};

#[derive(PartialEq)]
pub(super) struct Consent {
    mission: String,
    agent: String,
    model: Option<String>,
    workspace: Option<String>,
    mode: Mode,
    roster: Vec<(String, String)>,
}

pub(super) struct Ask {
    mission: String,
    agent: String,
    question: String,
    options: Options,
    roster: Vec<(String, String)>,
}

impl Ask {
    pub(super) fn consent(&self) -> Consent {
        Consent {
            mission: self.mission.clone(),
            agent: self.agent.clone(),
            model: self.options.model.clone(),
            workspace: self.options.workspace.as_ref().map(|w| w.mission()),
            mode: self.options.mode,
            roster: self.roster.clone(),
        }
    }
}

pub(super) enum Action {
    Ask(Box<Ask>),
    Review(String, String),
    Approve(String, String),
    Decline(String, String),
}

impl Action {
    pub(super) fn label(&self) -> &'static str {
        match self {
            Self::Ask(..) => ui_text!("Asking the master agent…", "正在询问主 Agent…"),
            Self::Review(..) => ui_text!("Checking grants and devices…", "正在检查授权和设备…"),
            Self::Approve(..) => ui_text!("Starting the reviewed plan…", "正在启动已审阅的计划…"),
            Self::Decline(..) => ui_text!("Closing the plan…", "正在关闭计划…"),
        }
    }
    pub(super) fn hint(&self) -> &'static str {
        match self {
            Self::Ask(..) => ui_text!(
                "Y Send   A This session   Esc Back",
                "Y 发送   A 本次会话   Esc 返回"
            ),
            Self::Approve(..) => ui_text!("Y Start   Esc Keep for later", "Y 启动   Esc 稍后处理"),
            Self::Decline(..) => ui_text!("Y Decline plan   Esc Back", "Y 拒绝计划   Esc 返回"),
            Self::Review(..) => ui_text!("Esc Back", "Esc 返回"),
        }
    }
    pub(super) async fn perform(
        self,
        dev: &Device,
        fleet: &Fleet,
        execution: Option<sundancer_runtime::execution::Target>,
    ) -> Result<Answer> {
        match self {
            Self::Ask(ask) => {
                let Ask {
                    mission,
                    agent,
                    question,
                    options,
                    roster,
                } = *ask;
                ensure!(
                    fleet.members.iter().eq(roster.iter().map(|(k, v)| (k, v))),
                    ui_text!(
                        "The device list changed. Review your message again.",
                        "设备列表已变更，请重新确认消息。"
                    )
                );
                let turn =
                    conversation::submit(dev, &mission, &fleet.members, question, &agent, options)
                        .await?;
                if turn.plan.is_some() || turn.experiment.is_some() {
                    Ok(Answer::Message(
                        ui_text!(
                            "Draft ready   ·   Keep talking, /plan to review or /dismiss",
                            "方案已生成   ·   可继续对话、/plan 审阅或 /dismiss 放弃"
                        )
                        .into(),
                    ))
                } else if let Some(id) = &turn.request_device {
                    Ok(Answer::NeedAccess(mission, id.clone()))
                } else {
                    Ok(Answer::Message(ui_format!(
                        "Master answered   ·   {agent}   ·   no work started",
                        "主 Agent 已回答   ·   {agent}   ·   未启动任务"
                    )))
                }
            }
            Self::Review(mission, id) => {
                review(dev, fleet, chat::pending(dev, &mission, &id)?, execution).await
            }
            Self::Approve(mission, id) => {
                chat::approve(dev, &mission, &id, true)?;
                Ok(Answer::Message(ui_format!(
                    "Plan accepted   ·   /pipeline {id}",
                    "已接受计划   ·   /pipeline {id}"
                )))
            }
            Self::Decline(mission, id) => {
                Conversation::open(dev.home(), &mission)?.decide(&id, false, false)?;
                Ok(Answer::Message(
                    ui_text!(
                        "Plan declined. No work started.",
                        "已拒绝计划。未启动任务。"
                    )
                    .into(),
                ))
            }
        }
    }
}

pub(super) async fn review(
    dev: &Device,
    fleet: &Fleet,
    turn: Turn,
    execution: Option<sundancer_runtime::execution::Target>,
) -> Result<Answer> {
    if let Some(draft) = &turn.experiment {
        let dispatch = draft.prepare_on(dev, &turn, execution)?;
        let notes = vec![ui_format!(
            "Drafted by {}   ·   {}",
            "由 {} 起草   ·   {}",
            turn.agent,
            draft.summary
        )];
        return super::share::dispatch_page(fleet, dispatch, notes);
    }
    let plan = turn
        .plan
        .as_ref()
        .context(ui_text!("no proposed plan", "暂无提案"))?;
    let preview = pipeline::preview(dev, plan).await?;
    let mut lines = vec![turn.question, turn.answer, String::new()];
    lines.extend(pipelines::review(plan, &preview, fleet));
    Ok(Answer::Confirm(
        ui_format!(
            "Review master plan   /   {}",
            "审阅主 Agent 计划   /   {}",
            turn.mission
        ),
        lines,
        Work::Chat(Action::Approve(turn.mission, turn.id)),
    ))
}

impl Live {
    pub(super) fn threads(&mut self) -> Result<()> {
        let threads = Conversation::list(self.dev.home())?;
        if threads.is_empty() {
            self.page(
                ui_text!("Mission chats", "项目对话"),
                vec![
                    ui_text!(
                        "Start a conversation with /chat MISSION.",
                        "用 /chat MISSION 开始对话。"
                    )
                    .into(),
                ],
            );
            return Ok(());
        }
        let mut menu = super::picker::Picker::new(ui_text!(
            "Mission chats   /   newest first",
            "项目对话   /   最近更新在前"
        ));
        for t in threads {
            let tag = if t.pending > 0 {
                ui_format!("{} to review", "{} 项待审批", t.pending)
            } else if self.thread.as_ref() == Some(&t.mission) {
                ui_text!("current", "当前").into()
            } else {
                String::new()
            };
            let turns = if t.turns == 1 {
                ui_text!("1 turn", "1 轮对话").into()
            } else {
                ui_format!("{} turns", "{} 轮对话", t.turns)
            };
            menu.add(
                &t.mission,
                turns,
                tag,
                super::picker::Action::Chat(t.mission.clone()),
            );
        }
        self.sheet = Some(Sheet::Picker(menu));
        Ok(())
    }

    pub(super) fn open_thread(&mut self, args: &str) -> Result<()> {
        ensure!(
            self.task.is_none(),
            ui_text!("finish the current request first", "请先等待当前请求完成")
        );
        let mission = if args.is_empty() {
            self.snapshot
                .spec
                .as_ref()
                .map_or("lab", |s| s.mission.as_str())
        } else {
            args
        };
        if mission == "off" {
            self.current = sundancer_runtime::matrix::Runs::open(self.dev.home())?
                .focus()?
                .0;
            Conversation::select(self.dev.home(), None)?;
            self.thread = None;
            self.note(ui_text!(
                "Mission chat closed. Use /chat MISSION to return.",
                "已退出项目对话。输入 /chat MISSION 返回。"
            ));
        } else {
            let mission = mission.trim_start_matches("@mission-").to_owned();
            Conversation::open(self.dev.home(), &mission)?;
            Conversation::select(self.dev.home(), Some(&mission))?;
            self.current = None;
            self.thread = Some(mission);
            self.note(ui_text!(
                "Ask a question or describe work. You review each plan before it runs.",
                "提问或描述要完成的工作。每个计划执行前都需要你确认。"
            ));
        }
        self.chat = None;
        self.compose = Compose::Chat;
        self.consent = None;
        self.expanded = false;
        Ok(())
    }

    pub(super) fn submit_chat(&mut self, input: String, mode: Mode) -> Result<()> {
        ensure!(
            self.task.is_none(),
            ui_text!("finish the current request first", "请先等待当前请求完成")
        );
        let mut missions = input
            .split_whitespace()
            .filter_map(|word| word.strip_prefix("@mission-"));
        let mission = missions
            .next()
            .map(str::to_owned)
            .or_else(|| self.thread.clone())
            .or_else(|| self.snapshot.spec.as_ref().map(|s| s.mission.clone()))
            .unwrap_or_else(|| self.workspace.mission());
        ensure!(
            missions.next().is_none() && sundancer_runtime::valid_id(&mission),
            ui_text!("select one valid mission", "请选择一个有效项目")
        );
        let (names, _) = self.agents(&input)?;
        ensure!(
            !names.iter().any(|n| n.contains('@')),
            ui_text!("design uses local CLIs only", "实验设计仅使用本机 CLI")
        );
        ensure!(
            names.len() <= 1 || !input.split_whitespace().any(super::local_selector),
            ui_text!(
                "Choose one master. Use /agents allow for parallel analysts.",
                "请选择一个主 Agent。用 /agents allow 授权并行分析。"
            )
        );
        let selected = chat::selected(&self.fleet, &input)?;
        let agent = match names.as_slice() {
            [name] => name.clone(),
            _ => {
                let path = env::var_os("PATH").unwrap_or_default();
                let mut agents = vec![];
                for name in &names {
                    let a = Adapter::named(name)?;
                    if agents::find(&path, a.bin.as_os_str()).is_some() {
                        agents.push((a.name, a.pool));
                    }
                }
                Quota::open(self.dev.home())?
                    .rank(&agents, true, now_ms())?
                    .into_iter()
                    .next()
                    .context(ui_text!(
                        "no available local master, check /setup and /usage",
                        "本机没有可用的主 Agent，请查看 /setup 和 /usage"
                    ))?
                    .0
            }
        };
        let adapter = Adapter::selected(self.dev.home(), &agent)?;
        let agent = adapter.name.clone();
        if self.thread.as_ref() != Some(&mission) {
            self.open_thread(&format!("@mission-{mission}"))?;
        }
        self.compose = if mode == Mode::Chat {
            Compose::Chat
        } else {
            Compose::Plan
        };
        let workspace =
            (self.workspace.trust() != Trust::Restricted).then(|| self.workspace.clone());
        let options = Options {
            mode,
            allow_agents: true,
            model: adapter.model,
            workspace,
            selected,
            request: None,
        };
        let ask = Box::new(Ask {
            mission: mission.clone(),
            agent: agent.clone(),
            question: input.clone(),
            options,
            roster: self.fleet.members.clone().into_iter().collect(),
        });
        if self.consent.as_ref() == Some(&ask.consent()) {
            return self.dispatch(Work::Chat(Action::Ask(ask)));
        }
        self.consent = None;
        let model = ask
            .options
            .model
            .as_deref()
            .unwrap_or(ui_text!("CLI default", "CLI 默认模型"));
        let mut lines=vec![
            input, String::new(),
            format!("{}   ·   {mission}   ·   {agent} / {model}",self.compose.label()),
            ui_text!("Send recent mission Q&A, device aliases, hardware, grant options and result summaries. May use paid quota.",
                "将发送本项目近期问答、设备昵称、硬件、可用授权和结果摘要。可能消耗付费额度。").into(),
        ];
        if !ask.options.selected.is_empty() {
            let list = ask
                .options
                .selected
                .iter()
                .map(|id| format!("@{}", self.fleet.label(id)))
                .collect::<Vec<_>>()
                .join("  ");
            lines.push(ui_format!("Selected   {list}", "所选设备   {list}"));
        }
        if let Some(w) = &ask.options.workspace {
            lines.push(ui_format!(
                "Read only   ·   {}",
                "只读访问   ·   {}",
                w.path().display()
            ));
            lines.push(ui_text!("Up to 3 calls per message. The model can request directory listings and file text. No writes or shell.",
                "每条消息最多调用 3 次。模型可请求目录列表和文本内容，不能写入或使用终端。").into());
        } else {
            lines.push(ui_text!("One call per message. Workspace files are private. Use /trust for read access.",
                "每条消息调用一次。工作目录文件不会发送。可用 /trust 开启只读访问。").into());
        }
        lines.push(
            ui_text!(
                "A remembers consent for this chat, mode and model. No work starts.",
                "A 仅对本次会话、模式和模型记住同意。不会启动任务。"
            )
            .into(),
        );
        self.sheet = Some(Sheet::Confirm(
            ui_text!("Ask the master agent?", "要询问主 Agent 吗？").into(),
            lines,
            Work::Chat(Action::Ask(ask)),
        ));
        Ok(())
    }

    pub(super) fn plan_action(&mut self, cmd: &str, args: &str) -> Result<()> {
        let mission = self.thread.clone().context(ui_text!(
            "open /chat MISSION first",
            "请先用 /chat MISSION 打开对话"
        ))?;
        if cmd == "/plan" {
            self.dispatch(Work::Chat(Action::Review(mission, args.into())))?;
        } else {
            let turn = chat::pending(&self.dev, &mission, args)?;
            ensure!(
                turn.state == "review",
                ui_text!("plan already accepted", "计划已接受")
            );
            self.sheet = Some(Sheet::Confirm(
                ui_text!("Decline master plan?", "要拒绝主 Agent 的计划吗？").into(),
                vec![turn.question, turn.id.clone()],
                Work::Chat(Action::Decline(mission, turn.id)),
            ));
        }
        Ok(())
    }
}
