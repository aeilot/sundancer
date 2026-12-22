//! A single mission chat spans arbitrarily many pipeline runs. The
//! preview and approval are separate even when the same CLI made the plan.
use super::{Adapter, Answer, Compose, Fleet, Live, Quota, Sheet, Work, now_ms, pipelines};
use crate::{agents, chat};
use anyhow::{Context, Result, ensure};
use std::env;
use sundancer_beacon::Device;
use sundancer_runtime::{
    conversation::{Conversation, Turn},
    pipeline,
};

pub(super) enum Action {
    Ask(String, String, String),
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
            Self::Ask(..) => ui_text!("Y Ask once   Esc Cancel", "Y 询问一次   Esc 取消"),
            Self::Approve(..) => ui_text!("Y Start   Esc Keep for later", "Y 启动   Esc 稍后处理"),
            Self::Decline(..) => ui_text!("Y Decline plan   Esc Back", "Y 拒绝计划   Esc 返回"),
            Self::Review(..) => ui_text!("Esc Back", "Esc 返回"),
        }
    }
    pub(super) async fn perform(self, dev: &Device, fleet: &Fleet) -> Result<Answer> {
        match self {
            Self::Ask(mission, agent, question) => {
                let turn = chat::ask(dev, &mission, question, &agent, true, None).await?;
                if turn.plan.is_some() {
                    review(dev, fleet, turn).await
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
                review(dev, fleet, chat::pending(dev, &mission, &id)?).await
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

pub(super) async fn review(dev: &Device, fleet: &Fleet, turn: Turn) -> Result<Answer> {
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
        self.compose = Compose::Plan;
        self.expanded = false;
        Ok(())
    }

    pub(super) fn ask_thread(&mut self, question: String) -> Result<()> {
        let mission = self.thread.clone().context(ui_text!(
            "open /chat MISSION first",
            "请先用 /chat MISSION 打开对话"
        ))?;
        let agent = match self.agent {
            1 => "codex".to_string(),
            2 => "claude".to_string(),
            _ => {
                let path = env::var_os("PATH").unwrap_or_default();
                let mut agents = vec![];
                for name in ["codex", "claude"] {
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
        let lines = vec![
            question.clone(),
            String::new(),
            ui_format!("Mission   {mission}   ·   one local {agent} call, may use paid quota.", "项目   {mission}   ·   将在本机调用 {agent} 一次，可能消耗付费额度。"),
            ui_text!("Send recent questions and answers for this mission, device aliases, hardware, grant options and task, matrix and pipeline summaries.", "将发送本项目最近的问答、设备昵称、硬件信息、授权选项以及任务、矩阵和流水线摘要。").into(),
            ui_text!("Summaries may include measurements, file metadata and earlier agents’ conclusions. No raw files or private notes.", "摘要可能包含测量值、文件元数据和其他 Agent 的结论。不会发送原始文件或私密笔记。").into(),
            ui_text!("No work starts now. Review and approve the proposed plan before it runs.", "本次只会提问。你需要再审阅并批准计划，任务才会启动。").into(),
        ];
        self.sheet = Some(Sheet::Confirm(
            ui_text!("Ask the master agent?", "要询问主 Agent 吗？").into(),
            lines,
            Work::Chat(Action::Ask(mission, agent, question)),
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
