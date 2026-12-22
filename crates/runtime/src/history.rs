//! Project a local conversation from saved decisions and run records.
//! No input keystrokes, command history, provider sessions, or raw files
//! enter the follow-up excerpt.
use crate::matrix::Runs;
use anyhow::{Context, Result, ensure};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use sundancer_beacon::now_ms;

#[derive(Serialize, Debug)]
pub struct Entry {
    pub run: String,
    pub created_ms: i64,
    pub kind: String,
    pub agent: Option<String>,
    pub question: Option<String>,
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub details: Option<AnalysisDetails>,
}

/// Only the user-facing fields of a successful analysis. Never include the
/// raw decision, session, prompt context or the contents of a design script.
#[derive(Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct AnalysisDetails {
    pub findings: Vec<String>,
    pub next_steps: Vec<String>,
}

/// Local attribution is deliberately separate from the shareable excerpt.
pub struct Reply {
    pub agent: String,
    pub kind: &'static str,
    pub excerpt: Excerpt,
}

#[derive(Clone, Debug, Serialize)]
pub struct Excerpt {
    pub run: String,
    pub question: String,
    pub summary: String,
}

impl Runs {
    /// Decisions are append-only. A second terminal can add a reply to an open run.
    pub fn conversation_revision(&self, run: &str) -> Result<i64> {
        Ok(self
            .db()
            .query_row("SELECT count(*) FROM analyses WHERE run=?1", [run], |r| {
                r.get(0)
            })?)
    }

    pub fn focus(&self) -> Result<(Option<String>, String)> {
        Ok(self.db().query_row(
            "SELECT run,agent FROM workspace_focus WHERE singleton=1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?)
    }

    /// Terminal activity for the most recent runs, independent of focus.
    pub fn finished(&self) -> Result<Vec<(String, String, String)>> {
        let mut stmt=self.db().prepare(
            "SELECT json_extract(spec,'$.mission'),id,
                CASE WHEN EXISTS(SELECT 1 FROM run_tasks WHERE run=r.id AND state='failed') THEN 'failed'
                     WHEN EXISTS(SELECT 1 FROM run_tasks WHERE run=r.id AND state='blocked') THEN 'needs_review'
                     ELSE 'succeeded' END
             FROM (SELECT id,spec FROM runs ORDER BY rowid DESC LIMIT 64) AS r
             WHERE EXISTS(SELECT 1 FROM run_tasks WHERE run=r.id)
             AND NOT EXISTS(SELECT 1 FROM run_tasks WHERE run=r.id AND state IN ('pending','active'))")?;
        Ok(stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .collect::<rusqlite::Result<_>>()?)
    }

    pub fn select_run(&self, run: &str) -> Result<()> {
        self.spec(run)?;
        self.db()
            .execute("UPDATE workspace_focus SET run=?1 WHERE singleton=1", [run])?;
        Ok(())
    }

    pub fn select_agent(&self, agent: &str) -> Result<()> {
        self.db().execute(
            "UPDATE workspace_focus SET agent=?1 WHERE singleton=1",
            [agent],
        )?;
        Ok(())
    }

    pub fn note(&self, run: &str, body: &str) -> Result<()> {
        ensure!(
            !body.trim().is_empty()
                && body.len() <= 4096
                && !body.contains("sd1.")
                && !body.chars().any(char::is_control),
            "use 1 to 4096 bytes of plain text without invitations"
        );
        self.db().execute(
            "INSERT INTO notes VALUES(?1,?2,?3)",
            params![run, body, now_ms()],
        )?;
        Ok(())
    }

    /// A bounded local view. The run filter may be expanded to its Mission
    /// explicitly, never to unrelated missions using the same agent.
    pub fn history(&self, run: &str, mission: bool) -> Result<Vec<Entry>> {
        self.local_history(run, mission, false)
    }

    pub fn local_history(&self, run: &str, mission: bool, full: bool) -> Result<Vec<Entry>> {
        self.entries(run, mission, full, false)
    }

    /// Keep private notes off the live screen. Apply the limit after filtering
    /// so a long series of notes cannot displace the last agent response.
    pub fn conversation(&self, run: &str) -> Result<Vec<Entry>> {
        self.entries(run, false, true, true)
    }

    fn entries(
        &self,
        run: &str,
        mission: bool,
        full: bool,
        agents_only: bool,
    ) -> Result<Vec<Entry>> {
        let spec = self.spec(run)?;
        let mut stmt=self.db().prepare(
            "WITH selected AS (
                SELECT id,created_ms,spec FROM runs
                WHERE id=?1 OR (?2 AND json_extract(spec,'$.mission')=?3)
            ), events AS (
                SELECT id AS run, created_ms,'run' AS kind,NULL AS agent,NULL AS question,
                    printf('%d targets, %d repeats',json_array_length(spec,'$.targets'),
                        json_extract(spec,'$.repeats')) AS text,NULL AS status,NULL AS details,0 AS ordinal
                    FROM selected
                UNION ALL
                SELECT run,created_ms,'note',NULL,NULL,body,NULL,NULL,rowid
                    FROM notes WHERE run IN (SELECT id FROM selected)
                UNION ALL
                SELECT run,created_ms,
                    CASE WHEN id GLOB 'design-*' THEN 'design'
                         WHEN id GLOB 'plan-*' THEN 'plan'
                         ELSE 'analysis' END,
                    agent,question,
                    CASE WHEN status!='completed' THEN status
                        WHEN id GLOB 'plan-*' THEN 'Proposed a matrix for review'
                        ELSE coalesce(json_extract(output,'$.summary'),status) END,
                    CASE WHEN ?4 THEN status END,
                    CASE WHEN ?4 AND status='completed' AND id GLOB 'an-*' THEN output END,rowid
                    FROM analyses WHERE run IN (SELECT id FROM selected)
                        AND (id GLOB 'an-*' OR id GLOB 'plan-*' OR id GLOB 'design-*')
            ) SELECT * FROM events WHERE NOT ?5 OR agent IS NOT NULL
              ORDER BY created_ms DESC,ordinal DESC LIMIT 100")?;
        let rows = stmt.query_map(
            params![run, mission, spec.mission, full, agents_only],
            |r| {
                Ok(Entry {
                    run: r.get(0)?,
                    created_ms: r.get(1)?,
                    kind: r.get(2)?,
                    agent: r.get(3)?,
                    question: r.get(4)?,
                    text: r.get(5)?,
                    status: r.get(6)?,
                    details: r
                        .get::<_, Option<String>>(7)?
                        .and_then(|raw| serde_json::from_str(&raw).ok()),
                })
            },
        )?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Return the exact context shown for approval, rather than reading the
    /// latest decision a second time after the user has confirmed.
    pub fn excerpt(&self, run: &str) -> Result<Excerpt> {
        self.spec(run)?;
        self.last_exchange(run)?
            .context("no previous analysis or design for this run, use /analyze")
    }

    pub fn last_exchange(&self, run: &str) -> Result<Option<Excerpt>> {
        Ok(self.last_reply(run)?.map(|reply| reply.excerpt))
    }

    pub fn last_reply(&self, run: &str) -> Result<Option<Reply>> {
        let previous: Option<(String, String, String, bool)> = self
            .db()
            .query_row(
                "SELECT question,json_extract(output,'$.summary'),agent,id GLOB 'an-*' FROM analyses
            WHERE run=?1 AND status='completed' AND (id GLOB 'an-*' OR id GLOB 'design-*')
            ORDER BY created_ms DESC,rowid DESC LIMIT 1",
                [run],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()?;
        // A summary may contain output data. Forward it only after the user
        // reviews the bounded, visible excerpt. Never silently include notes.
        let visible = |s: String| {
            s.chars()
                .take(1000)
                .map(|c| if crate::review::printable(c) { c } else { ' ' })
                .collect()
        };
        Ok(previous.map(|(question, summary, agent, analysis)| Reply {
            agent,
            kind: if analysis { "analysis" } else { "design" },
            excerpt: Excerpt {
                run: run.to_owned(),
                question: visible(question),
                summary: visible(summary),
            },
        }))
    }
}
