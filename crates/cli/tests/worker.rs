//! Exercise real Worker lifetimes and the SQLite handoff, not just new CLI clients.
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    os::unix::process::ExitStatusExt,
    path::Path,
    process::{Child, Command, Stdio},
    sync::mpsc::{self, Receiver},
    thread,
    time::{Duration, Instant},
};
use sundancer_ignition::Store;
use tempfile::tempdir;

const TIMEOUT: Duration = Duration::from_secs(15);

struct Worker {
    child: Child,
    replies: Receiver<String>,
}

impl Worker {
    fn spawn(dir: &Path) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_sundancer"))
            .current_dir(dir)
            .env("SUNDANCER_HOME", dir.join("store"))
            .arg("worker")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let reader = BufReader::new(child.stdout.take().unwrap());
        let (tx, replies) = mpsc::channel();
        thread::spawn(move || {
            for line in reader.lines() {
                if tx.send(line.unwrap()).is_err() {
                    break;
                }
            }
        });
        Self { child, replies }
    }

    fn raw(&mut self, line: &str) -> Value {
        writeln!(self.child.stdin.as_mut().unwrap(), "{line}").unwrap();
        let response = self.replies.recv_timeout(TIMEOUT).expect("Worker response");
        serde_json::from_str(&response).unwrap()
    }

    fn request(&mut self, req: Value) -> Value {
        let response = self.raw(&req.to_string());
        assert_eq!(response["ok"], true, "{req}: {response}");
        response
    }

    fn crash(mut self) {
        self.child.kill().unwrap();
        assert_eq!(self.child.wait().unwrap().signal(), Some(9));
    }

    fn disconnect(mut self) {
        drop(self.child.stdin.take());
        until(|| self.child.try_wait().unwrap().is_some());
        assert!(self.child.wait().unwrap().success());
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn until(mut done: impl FnMut() -> bool) {
    let end = Instant::now() + TIMEOUT;
    while !done() {
        assert!(Instant::now() < end, "timed out waiting for job");
        thread::sleep(Duration::from_millis(40));
    }
}

#[test]
fn worker_sigkill_replay_then_offline_completion_preserves_exit_logs_and_metrics() {
    let temp = tempdir().unwrap();
    let dir = temp.path();
    let start = json!({
        "op":"start","id":"run","timeout":30,"argv":["/bin/sh","-c",r#"
            echo "$$" >> launches
            echo "before $SUNDANCER_JOB_ID"
            echo '{"progress":0.42,"epoch":42,"loss":0.031}' > "$SUNDANCER_PROGRESS_FILE"
            touch ready
            while [ ! -f finish ]; do sleep 0.1; done
            echo '{"progress":1,"epoch":100}' > "$SUNDANCER_PROGRESS_FILE"
            echo "offline output"
            echo "offline diagnostic" >&2
            exit 17
        "#]
    });
    let mut first = Worker::spawn(dir);
    let original = first.request(start.clone())["job"].clone();
    assert_eq!(original["state"], "running");
    until(|| dir.join("ready").is_file());
    first.crash();

    let mut second = Worker::spawn(dir);
    let replay = second.request(start.clone());
    assert_eq!(replay["job"], original);
    let live = &second.request(json!({"op":"status","id":"run"}))["job"];
    assert_eq!(live["pid"], original["pid"]);
    assert_eq!(live["supervisor_pid"], original["supervisor_pid"]);
    assert_eq!(live["progress"]["epoch"], 42);
    assert!(live["cpu_ms"].is_number(), "{live}");
    assert!(live["rss_bytes"].is_number(), "{live}");
    assert_eq!(live["revision"], 2);
    assert!(!live.as_object().unwrap().contains_key("fingerprint"));
    second.crash();

    // No Worker exists while the job finishes. Only the supervisor can wait()
    // on the original process and persist its status.
    fs::write(dir.join("finish"), []).unwrap();
    let store = Store::open(dir.join("store")).unwrap();
    until(|| !store.status("run").unwrap().active());
    drop(store);
    fs::write(dir.join("store/jobs/run/progress.json"), b"broken").unwrap();
    let mut third = Worker::spawn(dir);
    let result = third.request(start);
    let job = &result["job"];
    assert_eq!(job["state"], "failed");
    assert_eq!(job["exit_code"], 17);
    assert_eq!(job["pid"], original["pid"]);
    assert_eq!(job["progress"]["epoch"], 100);
    assert!(job["elapsed_ms"].as_u64().unwrap() > 0);
    assert!(job["cpu_ms"].is_number());
    let stdout = third.request(json!({"op":"logs","id":"run"}));
    assert_eq!(stdout["text"], "before run\noffline output\n");
    let stderr = third.request(json!({"op":"logs","id":"run","stderr":true}));
    assert_eq!(stderr["text"], "offline diagnostic\n");
    let history = third.request(json!({"op":"events","id":"run"}));
    let states = history["events"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| {
            (
                e["revision"].as_u64().unwrap(),
                e["state"].as_str().unwrap(),
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(states, [(1, "starting"), (2, "running"), (3, "failed")]);
    assert_eq!(
        fs::read_to_string(dir.join("launches")).unwrap(),
        format!("{}\n", original["pid"])
    );
    third.disconnect();
}

#[test]
fn bad_requests_do_not_break_framing_or_start_unintended_work() {
    let temp = tempdir().unwrap();
    let mut worker = Worker::spawn(temp.path());
    for bad in [
        "{",
        "{}",
        r#"{"op":"list","extra":1}"#,
        r#"{"op":"start","id":"foo","argv":[]}"#,
        r#"{"op":"start","id":"../foo","argv":["/bin/true"]}"#,
        r#"{"op":"start","id":"foo","argv":["/bin/true"],"timeuot":1}"#,
        r#"{"op":"start","id":"foo","argv":["/bin/true"],"timeout":0}"#,
        r#"{"op":"start","id":"foo","argv":["/bin/true"],"log_bytes":1}"#,
        r#"{"op":"start","id":"foo","argv":["/bin/sh","\u0000"]}"#,
        r#"{"op":"start","argv":["/bin/true"]}"#,
        r#"{"op":"logs","id":"missing","tail_bytes":65537}"#,
        &"z".repeat(80 * 1024),
    ] {
        assert_eq!(worker.raw(bad)["ok"], false);
    }
    assert_eq!(worker.request(json!({"op":"list"}))["jobs"], json!([]));
    worker.disconnect();
}

#[test]
fn graceful_disconnect_and_dropped_reply_can_be_retried_without_reexecution() {
    let temp = tempdir().unwrap();
    let dir = temp.path();
    let request = json!({
        "op":"start", "id":"ack", "timeout":20,
        "argv":["/bin/sh","-c","echo once >> marker; exec /bin/sleep 15"]
    });
    let mut worker = Worker::spawn(dir);
    // Drop the controller's read end before sending a command. A broken pipe
    // can end this session, but the original job must remain independently owned.
    let mut command = Command::new(env!("CARGO_BIN_EXE_sundancer"))
        .current_dir(dir)
        .env("SUNDANCER_HOME", dir.join("store"))
        .arg("worker")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    drop(command.stdout.take());
    writeln!(command.stdin.take().unwrap(), "{request}").unwrap();
    assert!(!command.wait().unwrap().success());
    until(|| dir.join("marker").exists());
    let result = worker.request(request.clone());
    assert_eq!(result["job"]["state"], "running");
    let mut conflict = request.clone();
    conflict["timeout"] = json!(2);
    assert_eq!(worker.raw(&conflict.to_string())["ok"], false);
    worker.disconnect();
    let mut restarted = Worker::spawn(dir);
    assert_eq!(restarted.request(request), result);
    restarted.request(json!({"op":"cancel","id":"ack"}));
    let store = Store::open(dir.join("store")).unwrap();
    until(|| !store.status("ack").unwrap().active());
    assert_eq!(store.status("ack").unwrap().state, "cancelled");
    assert_eq!(fs::read_to_string(dir.join("marker")).unwrap(), "once\n");
    restarted.disconnect();
}
