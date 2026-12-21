//! Project a local conversation from saved decisions and run records.
//! No input keystrokes, command history, provider sessions, or raw files
//! enter the follow-up excerpt.
use crate::matrix::Runs;
use anyhow::{Context, Result, ensure};
use rusqlite::{OptionalExtension, params};
use serde::Serialize;
use sundancer_beacon::now_ms;

#[derive(Serialize, Debug)]
pub struct Entry {
    pub run: String,
    pub created_ms: i64,
    pub kind: String,
    pub agent: Option<String>,
    pub question: Option<String>,
    pub text: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct Excerpt {
    pub run: String,
    pub question: String,
    pub summary: String,
}

impl Runs {
    pub fn focus(&self) -> Result<(Option<String>, String)> {
        Ok(self.db().query_row(
            "SELECT run,agent FROM workspace_focus WHERE singleton=1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?)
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
        let spec = self.spec(run)?;
        let mut stmt=self.db().prepare(
            "WITH selected AS (
                SELECT id,created_ms,spec FROM runs
                WHERE id=?1 OR (?2 AND json_extract(spec,'$.mission')=?3)
            ), events AS (
                SELECT id AS run, created_ms,'run' AS kind,NULL AS agent,NULL AS question,
                    printf('%d targets, %d repeats',json_array_length(spec,'$.targets'),
                        json_extract(spec,'$.repeats')) AS text
                    FROM selected
                UNION ALL
                SELECT run,created_ms,'note',NULL,NULL,body FROM notes WHERE run IN (SELECT id FROM selected)
                UNION ALL
                SELECT run,created_ms,
                    CASE WHEN id GLOB 'design-*' THEN 'design'
                         WHEN id GLOB 'plan-*' THEN 'plan'
                         ELSE 'analysis' END,
                    agent,question,
                    CASE WHEN status!='completed' THEN status
                        WHEN id GLOB 'plan-*' THEN 'Proposed a matrix for review'
                        ELSE coalesce(json_extract(output,'$.summary'),status) END
                    FROM analyses WHERE run IN (SELECT id FROM selected)
                        AND (id GLOB 'an-*' OR id GLOB 'plan-*' OR id GLOB 'design-*')
            ) SELECT * FROM events ORDER BY created_ms DESC LIMIT 100")?;
        let rows = stmt.query_map(params![run, mission, spec.mission], |r| {
            Ok(Entry {
                run: r.get(0)?,
                created_ms: r.get(1)?,
                kind: r.get(2)?,
                agent: r.get(3)?,
                question: r.get(4)?,
                text: r.get(5)?,
            })
        })?;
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
        let previous: Option<(String, String)> = self
            .db()
            .query_row(
                "SELECT question,json_extract(output,'$.summary') FROM analyses
            WHERE run=?1 AND status='completed' AND (id GLOB 'an-*' OR id GLOB 'design-*')
            ORDER BY created_ms DESC,rowid DESC LIMIT 1",
                [run],
                |r| Ok((r.get(0)?, r.get(1)?)),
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
        Ok(previous.map(|(question, summary)| Excerpt {
            run: run.to_owned(),
            question: visible(question),
            summary: visible(summary),
        }))
    }
}
