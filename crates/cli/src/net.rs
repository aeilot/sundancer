use anyhow::{Context, Result, bail, ensure};
use clap::{Args, Subcommand};
use serde_json::{Value, json};
use std::{
    io::{self, IsTerminal, Read, Write},
    net::SocketAddr,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};
use sundancer_beacon::{Device, Dial, EndpointId, Invitation, Listener, Session};
use sundancer_runtime::{ArgRule, Ledger, NewGrant, Submit, client, terminal};

#[derive(Subcommand)]
pub enum Network {
    /// Inspect this device or serve trusted peers over direct QUIC.
    #[command(subcommand)]
    Node(Node),
    /// Manage a private fleet. Membership alone cannot run a task.
    #[command(subcommand)]
    Fleet(Fleet),
    /// Approve what a paired device may run here. Nothing runs without a grant.
    #[command(subcommand)]
    Grant(GrantCmd),
    /// Contact a paired device using its full EndpointId.
    Remote(Remote),
}

#[derive(Subcommand)]
pub enum GrantCmd {
    /// Allow one device to run one script, with arguments inside the given ranges.
    ///
    /// The script is copied when approved; later edits to the file need a new grant.
    Add {
        /// Device allowed to submit attempts.
        #[arg(long)]
        peer: EndpointId,
        /// Mission the attempts belong to.
        #[arg(long)]
        mission: String,
        /// Script to approve. Its current content is what will run.
        #[arg(long)]
        script: PathBuf,
        /// Absolute path of an interpreter, such as /bin/sh.
        #[arg(long)]
        interpreter: Option<PathBuf>,
        /// One rule per positional argument: `a,b,c` for exact values, `1..5` for integers.
        #[arg(long = "arg")]
        args: Vec<String>,
        /// Per-attempt runtime limit in seconds.
        #[arg(long, value_parser=clap::value_parser!(u64).range(1..))]
        timeout: Option<u64>,
        /// Seconds until the grant expires. Default one day, at most 30 days.
        #[arg(long, default_value_t = 86400)]
        ttl: u64,
        /// Grant identifier to share with the submitting device.
        #[arg(long)]
        id: Option<String>,
    },
    /// List grants on this device, including revoked and expired ones.
    List,
    /// Stop accepting new requests that rely on a grant. Running jobs continue.
    Revoke { id: String },
}

#[derive(Subcommand)]
pub enum Node {
    /// Print this device's persistent public identity.
    Id,
    /// Accept pair requests and authorized tasks in the foreground.
    Serve {
        #[arg(long, default_value = "0.0.0.0:0")]
        bind: SocketAddr,
        /// Disable LAN advertisements.
        #[arg(long)]
        no_mdns: bool,
    },
    /// Look for LAN candidates. A discovery is not a trusted identity.
    Discover {
        #[arg(long,default_value_t=3,value_parser=clap::value_parser!(u64).range(1..=60))]
        seconds: u64,
    },
}

#[derive(Args)]
pub struct Route {
    /// LAN or existing Tailscale IP:port or hostname:port.
    #[arg(long)]
    via: Option<String>,
    /// Skip LAN discovery if no saved route works.
    #[arg(long)]
    no_mdns: bool,
}

impl From<Route> for Dial {
    fn from(route: Route) -> Self {
        Self {
            via: route.via,
            no_mdns: route.no_mdns,
        }
    }
}

#[derive(Subcommand)]
pub enum Fleet {
    /// Issue a single-use invitation. Send it over a trusted private channel.
    Invite {
        /// Pre-approve this exact public identity. Otherwise confirm with fleet approve.
        #[arg(long = "for")]
        target: Option<EndpointId>,
        #[arg(long, default_value_t = 300)]
        ttl: u64,
    },
    /// Read an invitation from stdin or a hidden terminal prompt.
    Join(Route),
    /// List identities waiting for confirmation.
    Pending,
    /// Approve a pending request after checking the other device's ID.
    Approve { id: EndpointId },
    /// Reject a pending request.
    Reject { id: EndpointId },
    /// Show this device's latest verified membership.
    Members,
    /// Remove a member and invalidate outstanding invitations.
    Remove { id: EndpointId },
}

#[derive(Args)]
pub struct Remote {
    #[arg(long)]
    to: EndpointId,
    #[command(flatten)]
    route: Route,
    #[command(subcommand)]
    action: Command,
}

#[derive(Args)]
struct AttemptArgs {
    #[arg(long)]
    mission: String,
    #[arg(long)]
    attempt: String,
}

#[derive(Subcommand)]
enum Command {
    /// Check the authenticated session and view its execution boundary.
    Ping,
    /// Submit an attempt under a grant. Repeating the same request is safe.
    Submit {
        #[arg(long)]
        mission: String,
        #[arg(long)]
        task: String,
        #[arg(long)]
        attempt: String,
        #[arg(long)]
        grant: String,
        /// Arguments checked against the grant on the remote device.
        #[arg(last = true)]
        args: Vec<String>,
    },
    /// Show an attempt's state, progress and result files.
    Status(AttemptArgs),
    /// Wait for an attempt to end, reconnecting if the link drops.
    Wait {
        #[command(flatten)]
        attempt: AttemptArgs,
        /// Give up after this many seconds. The remote job keeps running.
        #[arg(long)]
        timeout: Option<u64>,
    },
    /// Ask the remote device to cancel an attempt.
    Cancel(AttemptArgs),
    /// Download an ended attempt's result files, verifying length and digest.
    Fetch {
        #[command(flatten)]
        attempt: AttemptArgs,
        /// Local directory for the files.
        #[arg(long)]
        into: PathBuf,
    },
}

pub fn execute(home: &Path, action: Network) -> Result<()> {
    let dev = Device::open(home)?;
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()?
        .block_on(run(dev, action))
}

async fn run(dev: Device, action: Network) -> Result<()> {
    let value = match action {
        Network::Node(Node::Id) => {
            println!("{}", dev.id());
            return Ok(());
        }
        Network::Node(Node::Serve { bind, no_mdns }) => {
            let listener = Listener::bind(&dev, bind, !no_mdns).await?;
            println!(
                "{}",
                json!({"endpoint":dev.id().to_string(),"addresses":listener.addresses,"mdns":listener.mdns})
            );
            io::stdout().flush()?;
            let launch: sundancer_runtime::Launch = Arc::new(crate::jobs::start_with_env);
            return sundancer_runtime::serve(dev, listener, launch).await;
        }
        Network::Node(Node::Discover { seconds }) => {
            json!(sundancer_beacon::discover(&dev, Duration::from_secs(seconds)).await?)
        }
        Network::Fleet(cmd) => match cmd {
            Fleet::Invite { target, ttl } => {
                println!("{}", dev.invite(target, ttl)?);
                return Ok(());
            }
            Fleet::Join(route) => {
                let text = if io::stdin().is_terminal() {
                    eprintln!("Confirm this ID on the owner device: {}", dev.id());
                    rpassword::prompt_password("Invitation: ")?
                } else {
                    let mut buf = String::new();
                    io::stdin().take(8193).read_to_string(&mut buf)?;
                    ensure!(buf.len() <= 8192, "invalid invitation");
                    buf
                };
                let invitation = Invitation::decode(&text)?;
                json!(Dial::from(route).join(&dev, invitation).await?)
            }
            Fleet::Members => json!(dev.roster()?),
            Fleet::Pending => json!(dev.pending()?),
            Fleet::Approve { id } => {
                dev.approve(id, true)?;
                json!({"approved":id.to_string()})
            }
            Fleet::Reject { id } => {
                dev.approve(id, false)?;
                json!({"rejected":id.to_string()})
            }
            Fleet::Remove { id } => {
                dev.remove(id)?;
                json!(dev.roster()?)
            }
        },
        Network::Grant(cmd) => grant(&dev, cmd)?,
        Network::Remote(Remote { to, route, action }) => {
            let dial = Dial::from(route);
            if let Command::Wait { attempt, timeout } = action {
                wait(&dev, &dial, to, &attempt, timeout).await?
            } else {
                let session = dial.node(&dev, to).await?;
                let result = remote(&session, action).await;
                session.close().await;
                result?
            }
        }
    };
    println!("{value}");
    Ok(())
}

fn grant(dev: &Device, cmd: GrantCmd) -> Result<Value> {
    let ledger = Ledger::open(dev.home())?;
    Ok(match cmd {
        GrantCmd::Add {
            peer,
            mission,
            script,
            interpreter,
            args,
            timeout,
            ttl,
            id,
        } => {
            let args = args
                .iter()
                .map(|a| ArgRule::parse(a))
                .collect::<Result<Vec<_>>>()?;
            json!(ledger.grant(
                dev,
                NewGrant {
                    id,
                    peer,
                    mission,
                    script,
                    interpreter,
                    args,
                    timeout_secs: timeout,
                    ttl_secs: ttl,
                }
            )?)
        }
        GrantCmd::List => json!(ledger.grants()?),
        GrantCmd::Revoke { id } => json!(ledger.revoke(&id)?),
    })
}

async fn remote(session: &Session, action: Command) -> Result<Value> {
    Ok(match action {
        Command::Ping => session.call("node.capabilities", json!({})).await?,
        Command::Submit {
            mission,
            task,
            attempt,
            grant,
            args,
        } => {
            let req = Submit {
                mission_id: mission,
                task_id: task,
                attempt_id: attempt,
                grant_id: grant,
                args,
            };
            client::submit(session, &req).await?
        }
        Command::Status(a) => client::status(session, &a.mission, &a.attempt).await?,
        Command::Cancel(a) => client::cancel(session, &a.mission, &a.attempt).await?,
        Command::Fetch { attempt: a, into } => {
            let status = client::status(session, &a.mission, &a.attempt).await?;
            let state = status["state"].as_str().unwrap_or_default();
            ensure!(
                terminal(state),
                "attempt is still {state}, wait for it first"
            );
            let mut saved = Vec::new();
            for artifact in client::artifacts(&status)? {
                let path = client::fetch(session, &a.mission, &artifact, &into).await?;
                saved.push(json!({"name":artifact.name,"path":path,
                    "size":artifact.size,"digest":artifact.digest}));
            }
            json!({"state":state,"files":saved})
        }
        Command::Wait { .. } => unreachable!("handled by wait"),
    })
}

#[derive(Debug)]
struct WaitTimeout;
impl std::fmt::Display for WaitTimeout {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("still running when the wait timed out; the job continues")
    }
}
impl std::error::Error for WaitTimeout {}

/// Poll an attempt until it ends. Losing the link only delays the answer:
/// the remote job keeps running and no request here can start it again.
async fn wait(
    dev: &Device,
    dial: &Dial,
    to: EndpointId,
    a: &AttemptArgs,
    limit: Option<u64>,
) -> Result<Value> {
    let deadline = limit.map(|s| Instant::now() + Duration::from_secs(s));
    let mut backoff = Duration::from_millis(500);
    loop {
        let outcome = async {
            let session = dial.node(dev, to).await?;
            let result = async {
                loop {
                    let status = client::status(&session, &a.mission, &a.attempt).await?;
                    if terminal(status["state"].as_str().unwrap_or_default()) {
                        return Ok::<_, anyhow::Error>(status);
                    }
                    if deadline.is_some_and(|d| Instant::now() >= d) {
                        bail!(WaitTimeout);
                    }
                    tokio::time::sleep(Duration::from_secs(1)).await;
                }
            }
            .await;
            session.close().await;
            result
        }
        .await;
        match outcome {
            Ok(status) => return Ok(status),
            Err(err) => {
                // A refusal from the device is final; only transport errors retry.
                if err
                    .downcast_ref::<sundancer_beacon::wire::Failure>()
                    .is_some_and(|f| !matches!(f.code.as_str(), "BUSY" | "NOT_READY" | "NO_QUORUM"))
                    || err.is::<WaitTimeout>()
                {
                    return Err(err);
                }
                if deadline.is_some_and(|d| Instant::now() >= d) {
                    return Err(err).context("device unreachable until the wait timed out");
                }
                eprintln!("waiting for the device: {err}");
                tokio::time::sleep(backoff).await;
                backoff = (backoff * 2).min(Duration::from_secs(5));
            }
        }
    }
}
