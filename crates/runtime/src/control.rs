//! Local control channel between the CLI and this device's own node.
//!
//! Loopback TCP plus a random token in a private file. Only processes that
//! can read `runtime/control.json` (the same user) can use it.
use crate::{
    Refusal,
    consensus::{Assignment, Command, Groups},
    ledger::private_dir,
};
use anyhow::{Context as _, Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    fs::{self, OpenOptions},
    io::Write,
    net::SocketAddr,
    os::unix::fs::OpenOptionsExt,
    path::Path,
    sync::Arc,
    time::Duration,
};
use sundancer_beacon::wire;
use tokio::net::{TcpListener, TcpStream};

const MAX: usize = wire::MAX_FRAME;

#[derive(Serialize, Deserialize)]
struct Ticket {
    port: u16,
    token: String,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    token: String,
    method: String,
    params: Value,
}

fn ticket_path(home: &Path) -> std::path::PathBuf {
    home.join("runtime").join("control.json")
}

pub(crate) async fn bind(home: &Path) -> Result<(TcpListener, String)> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    // Two v4 UUIDs: 244 bits from the OS generator.
    let token = format!(
        "{}{}",
        uuid::Uuid::new_v4().simple(),
        uuid::Uuid::new_v4().simple()
    );
    let dir = home.join("runtime");
    private_dir(&dir)?;
    let tmp = dir.join(format!(".control.{}", std::process::id()));
    let mut file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(&tmp)?;
    file.write_all(&serde_json::to_vec(&Ticket {
        port: listener.local_addr()?.port(),
        token: token.clone(),
    })?)?;
    file.sync_all()?;
    fs::rename(&tmp, ticket_path(home))?;
    Ok((listener, token))
}

pub(crate) async fn serve(listener: TcpListener, token: String, ctx: Arc<crate::Context>) {
    loop {
        let Ok((stream, _)) = listener.accept().await else {
            continue;
        };
        let ctx = ctx.clone();
        let token = token.clone();
        tokio::spawn(async move {
            let _ = connection(stream, &token, ctx).await;
        });
    }
}

async fn connection(mut stream: TcpStream, token: &str, ctx: Arc<crate::Context>) -> Result<()> {
    let req: Request = wire::read(&mut stream, MAX).await?;
    let reply = if req.token != token {
        json!({"error":{"code":"DENIED","message":"wrong control token"}})
    } else {
        let result = if req.method == "worker.status" {
            // Managed lifecycle metadata is strictly local, never part of
            // capabilities returned to a paired peer.
            Ok(
                json!({"endpoint":ctx.dev.id().to_string(),"pid":std::process::id(),
                "version":env!("CARGO_PKG_VERSION"),"nearby_pairing":true}),
            )
        } else if req.method == "event.wait" {
            crate::events::local(ctx, req.params).await
        } else if req.method.starts_with("mission.") {
            handle(&ctx.groups, &req.method, req.params).await
        } else {
            tokio::task::spawn_blocking(move || {
                ctx.control(&ctx.dev.id().to_string(), &req.method, req.params)
            })
            .await?
        };
        match result {
            Ok(v) => json!({"ok": v}),
            Err(e) => {
                let code = e.downcast_ref::<Refusal>().map_or("BUSY", |r| r.0);
                json!({"error":{"code":code,"message":format!("{e:#}")}})
            }
        }
    };
    wire::write(&mut stream, &reply, MAX).await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Member {
    id: String,
    #[serde(default)]
    addrs: Vec<SocketAddr>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Assign {
    mission: String,
    task: String,
    attempt: String,
    device: String,
    grant: String,
    args: Vec<String>,
    #[serde(default)]
    priority: i64,
    #[serde(default)]
    queue: Option<crate::OfflineQueue>,
    wait_ms: u64,
}

async fn handle(groups: &Groups, method: &str, params: Value) -> Result<Value> {
    let field = |k: &str| -> Result<String> {
        params
            .get(k)
            .and_then(Value::as_str)
            .map(str::to_owned)
            .ok_or_else(|| Refusal("INVALID_ARGUMENT").into())
    };
    match method {
        "mission.create" => {
            let members: Vec<Member> =
                crate::params(params.get("members").cloned().unwrap_or_default())?;
            groups
                .create(
                    &field("mission")?,
                    members.into_iter().map(|m| (m.id, m.addrs)).collect(),
                )
                .await
        }
        "mission.assign" => {
            let a: Assign = crate::params(params)?;
            let cmd = Command::Assign(Assignment {
                task: a.task,
                attempt: a.attempt,
                device: a.device,
                grant: a.grant,
                args: a.args,
                priority: a.priority,
                by: groups.me_id(),
                queue: a.queue,
            });
            groups
                .propose(&a.mission, cmd, Duration::from_millis(a.wait_ms), true)
                .await
        }
        "mission.status" => groups.status(&field("mission")?).await,
        "mission.handoff" => groups.handoff(&field("mission")?, &field("to")?).await,
        "mission.list" => Ok(json!(
            groups
                .all()
                .iter()
                .map(|g| g.mission.clone())
                .collect::<Vec<_>>()
        )),
        _ => bail!(Refusal("UNSUPPORTED")),
    }
}

/// Send one request to this device's running node.
pub async fn local(home: &Path, method: &str, params: Value) -> Result<Value> {
    let text = fs::read(ticket_path(home)).context("this device's node is not serving")?;
    let ticket: Ticket = serde_json::from_slice(&text)?;
    let mut stream = TcpStream::connect(("127.0.0.1", ticket.port))
        .await
        .context("this device's node is not serving")?;
    wire::write(
        &mut stream,
        &Request {
            token: ticket.token,
            method: method.to_owned(),
            params,
        },
        MAX,
    )
    .await?;
    let reply: Value = wire::read(&mut stream, MAX).await?;
    if let Some(err) = reply.get("error") {
        let code = err["code"].as_str().unwrap_or("BUSY").to_owned();
        let message = err["message"].as_str().unwrap_or("").to_owned();
        let retryable = matches!(code.as_str(), "BUSY" | "NOT_READY" | "NO_QUORUM");
        return Err(anyhow::Error::new(wire::Failure {
            code: code.clone(),
            message: message.clone(),
            retryable,
        })
        .context(format!("{code}: {message}")));
    }
    Ok(reply["ok"].clone())
}
