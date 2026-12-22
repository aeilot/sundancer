use crate::{
    ledger::private_dir,
    pipeline::{Pipeline, Pipelines, Spec},
    valid_id,
};
use anyhow::{Context, Result, ensure};
use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs::{File, OpenOptions},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    time::Duration,
};
use sundancer_beacon::{Device, now_ms};
use uuid::Uuid;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Turn {
    pub id: String,
    pub mission: String,
    pub agent: String,
    pub allow_agents: bool,
    pub created_ms: i64,
    pub question: String,
    pub answer: String,
    pub state: String,
    pub decision: Value,
    pub usage: Value,
    pub plan: Option<Spec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request_device: Option<String>,
}

/// A private transcript is not a shared mission log. The same mission name
/// on a different controller never grants access to these records.
pub struct Conversation {
    home: PathBuf,
    mission: String,
    db: Connection,
}

/// Local index only. The list contains no prompt or answer excerpts.
#[derive(Debug, Serialize)]
pub struct ThreadSummary {
    pub mission: String,
    pub turns: u64,
    pub pending: u64,
    pub last_ms: i64,
}

impl Conversation {
    fn connection(home: &Path) -> Result<Connection> {
        let dir = home.join("runtime/conversations");
        private_dir(&dir)?;
        let db = Connection::open_with_flags(
            dir.join("index.db"),
            OpenFlags::default() | OpenFlags::SQLITE_OPEN_NOFOLLOW,
        )?;
        db.busy_timeout(Duration::from_secs(5))?;
        db.execute_batch(
            "CREATE TABLE IF NOT EXISTS turns(
            id TEXT PRIMARY KEY, mission TEXT NOT NULL, request_key TEXT NOT NULL,
            state TEXT NOT NULL, body TEXT NOT NULL, UNIQUE(mission,request_key)
        ) STRICT;
        CREATE TABLE IF NOT EXISTS terminal_focus (
            singleton INTEGER PRIMARY KEY CHECK(singleton=1), mission TEXT
        ) STRICT;",
        )?;
        Ok(db)
    }

    pub fn open(home: &Path, mission: &str) -> Result<Self> {
        ensure!(valid_id(mission), "invalid mission");
        let home = home.canonicalize()?;
        let db = Self::connection(&home)?;
        Ok(Self {
            home,
            mission: mission.into(),
            db,
        })
    }

    pub fn list(home: &Path) -> Result<Vec<ThreadSummary>> {
        let db = Self::connection(&home.canonicalize()?)?;
        let mut stmt = db.prepare(
            "SELECT mission, count(*), count(*) FILTER (WHERE state='review'),
                max(json_extract(body, '$.created_ms'))
             FROM turns GROUP BY mission ORDER BY max(rowid) DESC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(ThreadSummary {
                mission: row.get(0)?,
                turns: row.get(1)?,
                pending: row.get(2)?,
                last_ms: row.get(3)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Local UI navigation only. Never restore a draft, a prompt to send or
    /// an approval dialog. Opening the CLI or an MCP session does not move it.
    pub fn focus(home: &Path) -> Result<Option<String>> {
        let db = Self::connection(&home.canonicalize()?)?;
        let last: Option<String> = db
            .query_row(
                "SELECT mission FROM terminal_focus WHERE singleton=1",
                [],
                |r| r.get(0),
            )
            .optional()?
            .flatten();
        Ok(last.filter(|s| valid_id(s)))
    }

    pub fn select(home: &Path, mission: Option<&str>) -> Result<()> {
        ensure!(mission.is_none_or(valid_id), "invalid mission");
        Self::connection(&home.canonicalize()?)?.execute(
            "INSERT INTO terminal_focus VALUES(1,?1)
             ON CONFLICT(singleton) DO UPDATE SET mission=excluded.mission",
            [mission],
        )?;
        Ok(())
    }

    /// Only identifiers. A change on another thread must never expose
    /// prompts, answers or file contents in a passive notification.
    pub fn pending_reviews(home: &Path) -> Result<Vec<(String, String)>> {
        let db = Self::connection(&home.canonicalize()?)?;
        let mut stmt = db.prepare(
            "SELECT mission,id FROM turns WHERE state='review' ORDER BY rowid DESC LIMIT 64",
        )?;
        Ok(stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?)
    }

    /// Even a proposal older than the currently visible turns can be reopened.
    pub fn pending(&self) -> Result<Turn> {
        let row = self.db.query_row(
            "SELECT state, body FROM turns WHERE mission=?1 AND state='review' ORDER BY rowid DESC LIMIT 1",
            [&self.mission],
            |row| Ok((row.get(0)?, row.get(1)?)),
        ).optional()?.context("no pending plan")?;
        Self::decode(row)
    }

    pub(super) fn lease(&self) -> Result<File> {
        let file = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW)
            .open(
                self.home
                    .join("runtime/conversations")
                    .join(format!("{}.lock", self.mission)),
            )?;
        file.try_lock()
            .context("another turn is in progress for this mission")?;
        // Acquiring this lease proves any previous in-flight master has
        // exited. Never repeat its inference, even if its answer was lost.
        self.db.execute(
            "UPDATE turns SET state='interrupted' WHERE mission=?1 AND state='thinking'",
            [&self.mission],
        )?;
        Ok(file)
    }

    pub(super) fn reserve(
        &self,
        agent: &str,
        question: String,
        allow_agents: bool,
        request: Option<&str>,
    ) -> Result<(Turn, String)> {
        let id = format!("c-{}", Uuid::new_v4().simple());
        let key = request.unwrap_or(&id).to_owned();
        let turn = Turn {
            id,
            mission: self.mission.clone(),
            agent: agent.into(),
            allow_agents,
            created_ms: now_ms(),
            question,
            answer: String::new(),
            state: "thinking".into(),
            plan: None,
            request_device: None,
            decision: Value::Null,
            usage: Value::Null,
        };
        self.db.execute(
            "INSERT INTO turns VALUES(?1,?2,?3,?4,?5)",
            params![
                turn.id,
                self.mission,
                key,
                turn.state,
                serde_json::to_string(&turn)?
            ],
        )?;
        Ok((turn, key))
    }

    pub(super) fn finish(&self, turn: &Turn, key: &str) -> Result<()> {
        let changed = self.db.execute(
            "UPDATE turns SET body=?1, state=?2
             WHERE mission=?3 AND id=?4 AND request_key=?5 AND state='thinking'",
            params![
                serde_json::to_string(turn)?,
                turn.state,
                self.mission,
                turn.id,
                key
            ],
        )?;
        ensure!(changed == 1, "turn no longer active");
        Ok(())
    }

    fn decode(row: (String, String)) -> Result<Turn> {
        let mut turn: Turn = serde_json::from_str(&row.1)?;
        turn.state = row.0;
        if turn.state == "interrupted" {
            turn.answer =
                "Master stopped before saving the answer. Check usage before asking again.".into();
        }
        Ok(turn)
    }

    pub(super) fn find(&self, key: &str) -> Result<Option<Turn>> {
        self.db
            .query_row(
                "SELECT state,body FROM turns WHERE mission=?1 AND request_key=?2",
                params![self.mission, key],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?
            .map(Self::decode)
            .transpose()
    }

    pub fn get(&self, id: &str) -> Result<Turn> {
        Self::decode(
            self.db
                .query_row(
                    "SELECT state,body FROM turns WHERE mission=?1 AND id=?2",
                    params![self.mission, id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?
                .context("unknown conversation turn")?,
        )
    }

    /// Record exactly one reviewed script as a local proposal. Retrying
    /// delivery returns the same turn, even after decline or acceptance.
    /// Do not copy source code or the local file path into model context.
    pub async fn reviewed_script(dev: &Device, delivery: &crate::review::Delivery) -> Result<Turn> {
        let offer = &delivery.offer;
        let mission = &offer.mission;
        ensure!(
            delivery.mission_chat
                && delivery.targets.len() == 1
                && offer.max_runs == 1
                && offer.recipe.samples()? == 1,
            "expected a single reviewed script"
        );
        let db = Self::open(dev.home(), mission)?;
        let id = &offer.id;
        let config = crate::matrix::Settings::for_run(dev, id);
        // Revalidate the exact grant (revision, digest, limits and arguments)
        // before adding a proposal, including after an interrupted delivery.
        delivery.preview(dev, config).await?;
        let spec = Spec {
            id: id.clone(),
            mission: mission.clone(),
            parallelism: 1,
            stages: vec![crate::pipeline::Stage {
                id: "script".into(),
                needs: vec![],
                requires: Default::default(),
                targets: vec![crate::pipeline::Target {
                    device: delivery.targets[0].0.clone(),
                    grant: id.clone(),
                    agent: None,
                }],
                args: offer
                    .recipe
                    .params
                    .iter()
                    .map(|(_, v)| v[0].clone())
                    .collect(),
                expect: offer.recipe.outputs.clone(),
                digest: Some(offer.recipe.digest()),
                max_attempts: 1,
                analysis: None,
            }],
        };
        spec.validate(dev)?;
        let _lease = db.lease()?;
        let turn = Turn {
            id: id.clone(),
            mission: mission.clone(),
            agent: "Sundancer".into(),
            allow_agents: false,
            created_ms: now_ms(),
            question: "Request one script run".into(),
            answer: "Grant received. Review the script plan before starting.".into(),
            state: "review".into(),
            plan: Some(spec),
            decision: Value::Null,
            usage: Value::Null,
            request_device: None,
        };
        // The prefix contains a character forbidden in user request keys.
        db.db.execute(
            "INSERT INTO turns VALUES(?1,?2,?3,?4,?5) ON CONFLICT(id) DO NOTHING",
            params![
                id,
                mission,
                format!("review:{id}"),
                turn.state,
                serde_json::to_string(&turn)?
            ],
        )?;
        let saved = db.get(id)?;
        ensure!(
            saved.plan == turn.plan,
            "stored request differs from this script"
        );
        Ok(saved)
    }

    /// The immutable server-side plan is the only plan that can be approved.
    /// Repeating approval returns the same ID for idempotent pipeline launch.
    pub fn decide(&self, id: &str, accept: bool, allow_agents: bool) -> Result<Turn> {
        let turn = self.get(id)?;
        let plan = turn.plan.as_ref().context("this answer has no plan")?;
        ensure!(plan.id == id && plan.mission == self.mission, "wrong plan");
        ensure!(
            !accept || allow_agents || !plan.has_agents(),
            "analysis stages require explicit --allow-agents"
        );
        let state = if accept { "accepted" } else { "declined" };
        self.db.execute(
            "UPDATE turns SET state=?1 WHERE mission=?2 AND id=?3 AND state='review'",
            params![state, self.mission, id],
        )?;
        let current = self.get(id)?;
        ensure!(current.state == state, "plan already decided differently");
        Ok(current)
    }

    pub fn history(&self, limit: usize) -> Result<Vec<Turn>> {
        ensure!((1..=50).contains(&limit), "choose 1–50 turns");
        let mut stmt = self.db.prepare(
            "SELECT state,body FROM turns WHERE mission=?1 ORDER BY rowid DESC LIMIT ?2",
        )?;
        let mut out = Vec::new();
        let mut rows = stmt.query(params![self.mission, limit])?;
        while let Some(r) = rows.next()? {
            out.push(Self::decode((r.get(0)?, r.get(1)?))?);
        }
        out.reverse();
        Ok(out)
    }

    /// Show every accepted branch under its original question, even after
    /// reconnect. Status reads never start a process or contact a provider.
    pub fn timeline(&self, limit: usize) -> Result<Value> {
        let db = Pipelines::open(&self.home)?;
        let mut turns = vec![];
        let mut history = self.history(limit)?;
        if history.iter().any(|t| t.state == "thinking")
            && let Ok(_recovered) = self.lease()
        {
            history = self.history(limit)?;
        }
        for turn in history {
            let mut view = json!(&turn);
            if turn.state == "accepted"
                && let Some(p) = db.lookup(&turn.id)?
            {
                ensure!(Some(&p.spec) == turn.plan.as_ref(), "stored plan mismatch");
                view["progress"] = branches(&p);
                view["controller_active"] = json!(db.running(&turn.id)?);
                view["cancel_requested"] = json!(db.cancelling(&turn.id)?);
            }
            turns.push(view);
        }
        Ok(json!({"mission":self.mission,"turns":turns}))
    }

    pub(super) fn context(&self, labels: &BTreeMap<String, String>) -> Result<Value> {
        let mut prior = vec![];
        for t in self
            .history(7)?
            .into_iter()
            .filter(|t| t.state != "thinking")
        {
            let mut item =
                json!({"question":short(&t.question),"answer":short(&t.answer),"state":t.state});
            if t.state == "accepted" {
                item["pipeline"] = json!(t.id);
            }
            prior.push(item);
        }
        let db = Pipelines::open(&self.home)?;
        let mut progress = vec![];
        let mut truncated = false;
        for item in db.list(Some(&self.mission), 6)? {
            let Some(id) = item["id"].as_str() else {
                continue;
            };
            let mut view = branches(&db.get(id)?);
            for row in view["stages"].as_array_mut().unwrap() {
                let label = row["device"].as_str().and_then(|id| labels.get(id));
                row["device"] = json!(label);
                if let Some(answer) = row["answer"]["summary"].as_str() {
                    row["answer"] = json!(short(answer));
                }
                if let Some(files) = row["artifacts"].as_array_mut() {
                    files.truncate(8);
                }
            }
            if view.to_string().len() > 32 * 1024 {
                view = json!({"id":id,"state":view["state"],"details_omitted":true});
                truncated = true;
            }
            if serde_json::to_vec(&progress)?.len() + view.to_string().len() > 80 * 1024 {
                truncated = true;
                break;
            }
            progress.push(view);
        }
        Ok(
            json!({"mission":self.mission,"recent_conversation":prior,"recent_pipelines":progress,"some_details_omitted":truncated}),
        )
    }
}

fn short(s: &str) -> String {
    let mut out: String = s.chars().take(1000).collect();
    if out.len() < s.len() {
        out.push('…');
    }
    out
}

fn branches(p: &Pipeline) -> Value {
    let mut stages = Vec::with_capacity(p.spec.stages.len());
    for stage in &p.spec.stages {
        let progress = &p.stages[&stage.id];
        let last = progress.attempts.last();
        let mut summary = json!({
            "id": stage.id,
            "state": progress.state,
            "needs": stage.needs,
            "reason": progress.reason,
            "device": last.map(|a| &a.target.device),
            "agent": last.and_then(|a| a.target.agent.as_ref()),
        });
        if progress.state == crate::pipeline::Phase::Succeeded
            && let Some(receipt) = last.and_then(|a| a.receipt.as_ref())
        {
            for field in ["artifacts", "benchmark", "answer"] {
                summary[field] = receipt[field].clone();
            }
        }
        stages.push(summary);
    }
    json!({"id":p.spec.id,"state":p.state,"stages":stages})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pending_plan_outlives_the_history_page_and_is_scoped_to_its_mission() -> Result<()> {
        let home = tempfile::tempdir()?;
        let first = Conversation::open(home.path(), "one")?;
        let second = Conversation::open(home.path(), "two")?;
        let (mut proposal, key) = first.reserve("codex", "question".into(), false, None)?;
        proposal.state = "review".into();
        first.finish(&proposal, &key)?;
        for _ in 0..51 {
            let (mut reply, key) = first.reserve("codex", "progress".into(), false, None)?;
            reply.state = "answered".into();
            first.finish(&reply, &key)?;
        }
        let (mut recent, key) = second.reserve("claude", "private".into(), false, None)?;
        recent.state = "answered".into();
        second.finish(&recent, &key)?;
        let threads = Conversation::list(home.path())?;
        assert_eq!(threads.len(), 2);
        assert_eq!(threads[0].mission, "two");
        assert_eq!(threads[0].pending, 0);
        assert_eq!(threads[1].turns, 52);
        assert_eq!(threads[1].pending, 1);
        assert!(!json!(threads).to_string().contains("private"));
        assert!(!first.history(50)?.iter().any(|t| t.id == proposal.id));
        assert_eq!(first.pending()?.id, proposal.id);
        assert!(second.pending().is_err());
        Ok(())
    }

    #[test]
    fn reading_an_interrupted_turn_never_repeats_it_or_steals_a_live_lease() -> Result<()> {
        let home = tempfile::tempdir()?;
        let first = Conversation::open(home.path(), "work")?;
        let reader = Conversation::open(home.path(), "work")?;
        let other = Conversation::open(home.path(), "other")?;
        let lock = first.lease()?;
        let (turn, _) = first.reserve("codex", "private".into(), false, Some("first"))?;
        assert!(reader.lease().is_err());
        assert_eq!(reader.timeline(1)?["turns"][0]["state"], "thinking");
        assert!(other.get(&turn.id).is_err());
        assert!(other.find("first")?.is_none());
        drop(lock);
        assert_eq!(reader.timeline(1)?["turns"][0]["state"], "interrupted");
        assert_eq!(first.find("first")?.unwrap().id, turn.id);
        assert!(first.decide(&turn.id, true, true).is_err());
        assert_eq!(other.timeline(1)?["turns"], json!([]));
        Ok(())
    }
}
