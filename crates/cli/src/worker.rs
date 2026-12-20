//! Trusted, local session for a controller that owns the Worker's stdio.
//! The Worker can disappear at any time without owning or restarting a job.
use anyhow::{Result, ensure};
use serde::Deserialize;
use serde_json::{Value, json};
use std::io::{BufRead, Read, Write};
use sundancer_ignition::{DEFAULT_LOG_BYTES, Spec, Store};

const MAX_LINE: u64 = 64 * 1024;
const MAX_TAIL: u64 = 64 * 1024;

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum Request {
    Start {
        id: String,
        argv: Vec<String>,
        timeout: Option<u64>,
        log_bytes: Option<u64>,
    },
    List {},
    Status {
        id: String,
    },
    Events {
        id: String,
    },
    Logs {
        id: String,
        #[serde(default)]
        stderr: bool,
        tail_bytes: Option<u64>,
    },
    Cancel {
        id: String,
    },
}

fn dispatch(store: &Store, line: &[u8]) -> Result<Value> {
    let request = serde_json::from_slice(line)?;
    Ok(match request {
        Request::Start {
            id,
            argv,
            timeout,
            log_bytes,
        } => {
            let spec = Spec::new(
                Some(id),
                argv.into_iter().map(Into::into).collect(),
                timeout,
            )?
            .with_log_bytes(log_bytes.unwrap_or(DEFAULT_LOG_BYTES))?;
            json!({"ok":true, "job": crate::jobs::start(store, spec)?})
        }
        Request::List {} => json!({"ok":true, "jobs":store.list()?}),
        Request::Status { id } => json!({"ok":true, "job":store.inspect(&id)?}),
        Request::Events { id } => json!({"ok":true, "events":store.events(&id)?}),
        Request::Cancel { id } => json!({"ok":true, "job":store.cancel(&id)?}),
        Request::Logs {
            id,
            stderr,
            tail_bytes,
        } => {
            let limit = tail_bytes.unwrap_or(MAX_TAIL);
            ensure!(limit <= MAX_TAIL, "tail_bytes must be at most {MAX_TAIL}");
            let mut bytes = Vec::new();
            let skipped = store.log_tail(&id, stderr, Some(limit), &mut bytes)?;
            json!({"ok":true, "text":String::from_utf8_lossy(&bytes), "skipped_bytes":skipped})
        }
    })
}

pub(crate) fn serve(store: &Store, mut input: impl BufRead, mut output: impl Write) -> Result<()> {
    store.reconcile()?;
    let mut line = Vec::new();
    loop {
        line.clear();
        let n = input
            .by_ref()
            .take(MAX_LINE + 1)
            .read_until(b'\n', &mut line)?;
        if n == 0 {
            return Ok(());
        }
        let reply = if n as u64 > MAX_LINE {
            if line.last() != Some(&b'\n') {
                input.skip_until(b'\n')?;
            }
            json!({"ok": false, "error":"request exceeds 64 KiB"})
        } else {
            dispatch(store, &line).unwrap_or_else(|err| json!({"ok":false,"error":err.to_string()}))
        };
        serde_json::to_writer(&mut output, &reply)?;
        output.write_all(b"\n")?;
        output.flush()?;
    }
}
