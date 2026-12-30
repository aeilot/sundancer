// Shared helpers: real processes and real QUIC on loopback, one home per device.
#![allow(dead_code)]
use serde_json::Value;
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Output, Stdio},
};

fn shell_path(path: &Path) -> String {
    format!("'{}'", path.display().to_string().replace('\'', "'\\''"))
}

/// Detached tasks survive the controller. End the wait if a failed test
/// removes its temporary directory. The grant timeout also bounds a crash.
pub fn wait_for_gate(gate: &Path, flag: &str) -> String {
    let dir = shell_path(gate);
    format!("while [ ! -e {dir}/\"{flag}\" ]; do [ -d {dir} ] || exit 125; sleep 0.05; done")
}

pub fn gate_script(root: &Path) -> (String, PathBuf, PathBuf) {
    let gate = root.join("gate");
    let log = root.join("started.log");
    fs::create_dir_all(&gate).unwrap();
    let script = root.join("gate.sh");
    fs::write(
        &script,
        format!(
            "echo \"$1\" >> {}\n{}\n",
            shell_path(&log),
            wait_for_gate(&gate, "$1")
        ),
    )
    .unwrap();
    (script.to_str().unwrap().to_owned(), gate, log)
}

pub fn sd(home: &Path, args: &[&str], stdin: Option<&str>) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_sundancer"))
        .env("SUNDANCER_HOME", home)
        // Keep model discovery independent of a live Codex session's cache.
        .env("CODEX_HOME", home.join(".codex"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut pipe = child.stdin.take().unwrap();
    if let Some(text) = stdin {
        pipe.write_all(text.as_bytes()).unwrap();
    }
    drop(pipe);
    child.wait_with_output().unwrap()
}

pub fn ok(home: &Path, args: &[&str]) -> String {
    let out = sd(home, args, None);
    assert!(
        out.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}

pub fn json(home: &Path, args: &[&str]) -> Value {
    serde_json::from_str(&ok(home, args)).unwrap()
}

/// Run and expect a refusal carrying `code`.
pub fn refused(home: &Path, args: &[&str], code: &str) {
    let out = sd(home, args, None);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        !out.status.success() && err.contains(code),
        "{args:?}: {err}"
    );
}

pub struct Device {
    pub home: PathBuf,
    pub id: String,
    serve: Option<Child>,
    pub addr: String,
}

impl Device {
    pub fn new(root: &Path, name: &str) -> Self {
        let home = root.join(name);
        let id = ok(&home, &["node", "id"]);
        Self {
            home,
            id,
            serve: None,
            addr: String::new(),
        }
    }

    pub fn serve(&mut self) {
        self.serve_with(&[]);
    }

    pub fn serve_with(&mut self, extra: &[&str]) {
        self.serve_with_env(extra, &[]);
    }

    pub fn serve_with_env(&mut self, extra: &[&str], env: &[(&str, &Path)]) {
        self.stop();
        // A restarted device keeps its address, as a real machine would.
        let bind = if self.addr.is_empty() {
            "127.0.0.1:0".to_owned()
        } else {
            self.addr.clone()
        };
        let mut child = Command::new(env!("CARGO_BIN_EXE_sundancer"))
            .env("SUNDANCER_HOME", &self.home)
            .env("SUNDANCER_TEST_PARTITION", self.partition())
            .envs(env.iter().copied())
            .args(["node", "serve", "--bind", &bind, "--no-mdns"])
            .args(extra)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .unwrap();
        let mut line = String::new();
        BufReader::new(child.stdout.take().unwrap())
            .read_line(&mut line)
            .unwrap();
        let info: Value = serde_json::from_str(&line).expect(
            "node failed to announce its endpoint, check stderr and local socket permissions",
        );
        assert_eq!(info["endpoint"], self.id.as_str());
        self.addr = info["addresses"][0].as_str().unwrap().to_owned();
        self.serve = Some(child);
    }

    /// Devices listed in this file are unreachable to and from this node.
    pub fn partition(&self) -> PathBuf {
        self.home.with_extension("partition")
    }

    pub fn cut_off(&self, peers: &[&Device]) {
        let ids: Vec<&str> = peers.iter().map(|d| d.id.as_str()).collect();
        std::fs::write(self.partition(), ids.join("\n")).unwrap();
    }

    pub fn stop(&mut self) {
        if let Some(mut child) = self.serve.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    /// `remote --to <peer>` from this device, routed to the peer's listener.
    pub fn remote(&self, peer: &Device, args: &[&str]) -> Vec<String> {
        let mut v: Vec<String> = ["remote", "--to", &peer.id, "--via", &peer.addr, "--no-mdns"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        v.extend(args.iter().map(|s| s.to_string()));
        v
    }

    pub fn join(&self, owner: &Device) {
        let invite = ok(&owner.home, &["fleet", "invite", "--for", &self.id]);
        let out = sd(
            &self.home,
            &["fleet", "join", "--via", &owner.addr, "--no-mdns"],
            Some(&invite),
        );
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        // A consumed invitation cannot be replayed.
        let again = sd(
            &self.home,
            &["fleet", "join", "--via", &owner.addr, "--no-mdns"],
            Some(&invite),
        );
        assert!(!again.status.success());
    }
}

impl Drop for Device {
    fn drop(&mut self) {
        self.stop();
    }
}

pub fn strs(v: &[String]) -> Vec<&str> {
    v.iter().map(String::as_str).collect()
}

pub fn script() -> String {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("assets/squares.sh")
        .canonicalize()
        .unwrap()
        .display()
        .to_string()
}
