//! Exercise the packaged CLI with isolated homes and fixture agent commands.
#![cfg(unix)]

use serde_json::json;
use std::{
    fs,
    os::unix::fs::{PermissionsExt, symlink},
    path::Path,
    process::Command,
};
use tempfile::tempdir;

const BIN: &str = env!("CARGO_BIN_EXE_sundancer");

fn setup(home: &Path, agent: &str) -> Command {
    let tools = home.join("agent tools");
    fs::create_dir_all(&tools).unwrap();
    let cli = tools.join(agent);
    fs::write(
        &cli,
        r#"#!/bin/sh
set -eu
echo called >> "$HOME/calls"
test -z "${OPENAI_API_KEY:-}${CODEX_API_KEY:-}${ANTHROPIC_API_KEY:-}${ANTHROPIC_AUTH_TOKEN:-}"
case "$*" in
  'mcp list --json')
    if test -f "$HOME/servers"; then /bin/cat "$HOME/servers"; else echo '[]'; fi ;;
  'mcp add '*)
    printf '%s\n' "$@" >> "$HOME/add"
    test ! -f "$HOME/fail"
    if test -f "$HOME/no-registration"; then exit 0; fi
    while test "$1" != '--'; do shift; done
    shift
    mode=""
    if test "$#" -gt 2; then mode=",\"$3\""; fi
    transport=$(printf '{"type":"stdio","command":"%s","args":["mcp"%s],"env":{"SUNDANCER_HOME":"%s"}}' "$1" "$mode" "$SUNDANCER_HOME")
    case "$0" in
      */codex) printf '[{"name":"sundancer","enabled":true,"transport":%s}]' "$transport" > "$HOME/servers" ;;
      */claude) printf '{"mcpServers":{"sundancer":%s}}' "$transport" > "$CLAUDE_CONFIG_DIR/.claude.json" ;;
    esac ;;
  'mcp remove sundancer') echo '[]' > "$HOME/servers" ;;
  'mcp remove --scope user sundancer') echo '{}' > "$CLAUDE_CONFIG_DIR/.claude.json" ;;
  *) exit 90 ;;
esac
"#,
    )
    .unwrap();
    fs::set_permissions(&cli, fs::Permissions::from_mode(0o700)).unwrap();
    let mut cmd = Command::new(BIN);
    cmd.env_clear()
        .env("HOME", home)
        .env("PATH", tools)
        .env("SUNDANCER_HOME", home.join("controller home"))
        .env("OPENAI_API_KEY", "fixture")
        .env("CODEX_API_KEY", "fixture")
        .env("ANTHROPIC_API_KEY", "fixture")
        .env("ANTHROPIC_AUTH_TOKEN", "fixture")
        .current_dir(home)
        .args(["setup", agent]);
    cmd
}

fn succeeds(cmd: &mut Command) {
    let out = cmd.output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn fails(cmd: &mut Command) {
    assert!(!cmd.output().unwrap().status.success());
}

fn check_skill(skill: &Path) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    for file in [
        "SKILL.md",
        "references/benchmarks.md",
        "scripts/throughput.sh",
        "scripts/accelerator.py",
    ] {
        let source = match file.strip_prefix("scripts/") {
            Some(script) => root.join("assets").join(script),
            None => root.join("skills/sundancer").join(file),
        };
        assert_eq!(
            fs::read(skill.join(file)).unwrap(),
            fs::read(source).unwrap(),
            "{file}"
        );
    }
}

#[test]
fn preview_is_passive_and_repeating_an_install_keeps_the_same_server() {
    for agent in ["codex", "claude"] {
        let root = tempdir().unwrap();
        let home = root.path().canonicalize().unwrap();
        let mut cmd = setup(&home, agent);
        let config = if agent == "claude" {
            cmd.env("CLAUDE_CONFIG_DIR", home.join("Claude Code"));
            cmd.arg("--read-only");
            home.join("Claude Code")
        } else {
            home.join(".codex")
        };
        succeeds(&mut cmd);
        assert!(!config.exists());
        assert!(!home.join("calls").exists());

        succeeds(cmd.arg("--apply"));
        check_skill(&config.join("skills/sundancer"));
        let workspace = home.join("controller home");
        let binary = fs::canonicalize(BIN).unwrap();
        let binary = binary.to_str().unwrap();
        let mut args = vec!["mcp"];
        let mut command = vec!["mcp", "add"];
        if agent == "claude" {
            command.extend(["--scope", "user", "--transport", "stdio"]);
            args.push("--read-only");
        }
        let assignment = format!("SUNDANCER_HOME={}", workspace.display());
        command.extend(["sundancer", "--env", &assignment, "--", binary]);
        command.extend(&args);
        let check = || {
            let log = fs::read_to_string(home.join("add")).unwrap();
            assert_eq!(log.lines().collect::<Vec<_>>(), command);
        };
        check();

        // Model the configuration reported by the agent after the first add.
        let transport = json!({"type":"stdio", "command":binary, "args":args,
                               "env":{"SUNDANCER_HOME":workspace}});
        if agent == "claude" {
            let config_json = json!({"mcpServers":{"sundancer":transport}});
            fs::write(config.join(".claude.json"), config_json.to_string()).unwrap();
        } else {
            let servers = json!([{"name":"sundancer","enabled":true,"transport":transport}]);
            fs::write(home.join("servers"), servers.to_string()).unwrap();
        }
        succeeds(&mut cmd);
        check();

        // A matching executable is insufficient if the requested access changed.
        let mut changed = setup(&home, agent);
        if agent == "claude" {
            changed.env("CLAUDE_CONFIG_DIR", &config);
        } else {
            changed.arg("--read-only");
        }
        fails(changed.arg("--apply"));
        check();
    }
}

#[test]
fn refuses_to_replace_custom_skills_or_follow_a_skill_symlink() {
    let home = tempdir().unwrap();
    let config = home.path().join("custom codex");
    let skill = config.join("skills/sundancer");
    fs::create_dir_all(&skill).unwrap();
    fs::write(skill.join("SKILL.md"), "my skill").unwrap();
    let mut cmd = setup(home.path(), "codex");
    cmd.env("CODEX_HOME", &config).arg("--apply");
    fails(&mut cmd);
    assert_eq!(
        fs::read_to_string(skill.join("SKILL.md")).unwrap(),
        "my skill"
    );
    fs::rename(&skill, config.join("saved")).unwrap();
    let other = home.path().join("other");
    fs::create_dir(&other).unwrap();
    symlink(&other, &skill).unwrap();
    fails(&mut cmd);
    assert!(skill.is_symlink());
    assert_eq!(fs::read_dir(other).unwrap().count(), 0);
    assert!(!home.path().join("add").exists());
}

#[test]
fn a_conflicting_server_or_failed_registration_leaves_no_new_skill() {
    let home = tempdir().unwrap();
    let home = home.path();
    let servers = json!([{"name":"sundancer","enabled":true,
                          "transport":{"type":"stdio","command":"/other","args":[]}}]);
    fs::write(home.join("servers"), servers.to_string()).unwrap();
    fails(setup(home, "codex").arg("--apply"));
    assert!(!home.join("add").exists());
    assert!(!home.join(".codex/skills/sundancer").exists());
    fs::write(home.join("fail"), "").unwrap();
    fails(setup(home, "claude").arg("--apply"));
    assert!(home.join("add").exists());
    assert!(!home.join(".claude/skills/sundancer").exists());
}

#[test]
fn must_verify_registration_and_own_the_unchanged_installation_before_removing() {
    let root = tempdir().unwrap();
    let home = root.path().canonicalize().unwrap();
    let skill = home.join(".codex/skills/sundancer");
    let server = home.join("servers");
    let setup_cmd = || setup(&home, "codex");
    let status = || -> serde_json::Value {
        let out = setup_cmd().arg("--status").output().unwrap();
        assert!(out.status.success());
        serde_json::from_slice(&out.stdout).unwrap()
    };
    fs::write(home.join("no-registration"), "").unwrap();
    fails(setup_cmd().arg("--apply"));
    assert!(!skill.exists());
    fs::remove_file(home.join("no-registration")).unwrap();
    succeeds(setup_cmd().args(["--allow-agents", "--apply"]));
    assert_eq!(status()["ready"], true);
    assert_eq!(status()["mcp"], "full with agent stages");
    let original = fs::read(&server).unwrap();
    let remove = ["--remove", "--apply"];
    fails(
        setup_cmd()
            .env("SUNDANCER_HOME", home.join("other"))
            .args(remove),
    );
    fs::write(skill.join("owned-by-user"), "mine").unwrap();
    fails(setup_cmd().args(remove));
    assert_eq!(
        fs::read_to_string(skill.join("owned-by-user")).unwrap(),
        "mine"
    );
    fs::remove_file(skill.join("owned-by-user")).unwrap();
    let source = skill.join("SKILL.md");
    let before = fs::read(&source).unwrap();
    fs::write(&source, "custom").unwrap();
    fails(setup_cmd().args(remove));
    assert_eq!(fs::read(&server).unwrap(), original);
    fs::write(source, before).unwrap();
    let mut changed: serde_json::Value = serde_json::from_slice(&original).unwrap();
    changed[0]["transport"]["args"] = json!(["mcp"]);
    fs::write(&server, changed.to_string()).unwrap();
    assert_eq!(status()["ready"], false);
    fails(setup_cmd().args(remove));
    fs::write(&server, "[]").unwrap();
    fails(setup_cmd().args(["--read-only", "--apply"]));
    assert_eq!(status()["mcp"], "missing");
    succeeds(setup_cmd().args(["--allow-agents", "--apply"]));
    assert_eq!(fs::read(&server).unwrap(), original);
    succeeds(setup_cmd().arg("--remove"));
    assert!(skill.is_dir());
    succeeds(setup_cmd().args(remove));
    assert_eq!(status()["mcp"], "missing");
    assert!(!skill.exists());
    // A pre-existing, identical MCP entry belongs to the user.
    fs::write(&server, &original).unwrap();
    succeeds(setup_cmd().args(["--allow-agents", "--apply"]));
    succeeds(setup_cmd().args(remove));
    assert_eq!(fs::read(server).unwrap(), original);
    assert!(!skill.exists());
}
