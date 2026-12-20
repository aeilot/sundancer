// Shared helpers: real processes and real QUIC on loopback, one home per device.
#![allow(dead_code)]
use serde_json::Value;
use std::{
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Output, Stdio},
};

pub fn sd(home: &Path, args: &[&str], stdin: Option<&str>) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_sundancer"))
        .env("SUNDANCER_HOME", home)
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
        self.stop();
        let mut child = Command::new(env!("CARGO_BIN_EXE_sundancer"))
            .env("SUNDANCER_HOME", &self.home)
            .args(["node", "serve", "--bind", "127.0.0.1:0", "--no-mdns"])
            .args(extra)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let mut line = String::new();
        BufReader::new(child.stdout.take().unwrap())
            .read_line(&mut line)
            .unwrap();
        let info: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(info["endpoint"], self.id.as_str());
        self.addr = info["addresses"][0].as_str().unwrap().to_owned();
        self.serve = Some(child);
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
        .join("../../examples/squares.sh")
        .canonicalize()
        .unwrap()
        .display()
        .to_string()
}
