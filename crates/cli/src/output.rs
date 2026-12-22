//! Human-facing CLI output. Protocol streams, invitations, IDs and raw logs
//! never pass through this module. Check each output descriptor independently.
use clap::builder::styling::{AnsiColor, Style};
use serde_json::Value;
use std::{
    borrow::Cow,
    env,
    io::{self, IsTerminal, Write},
};
use sundancer_runtime::review::printable;

pub const LABEL: Style = AnsiColor::Cyan.on_default().bold();
pub const OK: Style = AnsiColor::Green.on_default().bold();
pub const WARN: Style = AnsiColor::Yellow.on_default().bold();
pub const ERROR: Style = AnsiColor::Red.on_default().bold();
const NUMBER: Style = AnsiColor::Magenta.on_default();
const PLAIN: Style = Style::new();

fn enabled(stream: &impl IsTerminal) -> bool {
    stream.is_terminal()
        && env::var_os("NO_COLOR").is_none_or(|s| s.is_empty())
        && env::var_os("TERM").is_none_or(|s| s != "dumb")
        && env::var_os("CLICOLOR").is_none_or(|s| s != "0")
}

pub fn stdout(style: Style) -> Style {
    if enabled(&io::stdout()) { style } else { PLAIN }
}

pub fn field(text: &str) -> Cow<'_, str> {
    if io::stdout().is_terminal() {
        visible(text)
    } else {
        Cow::Borrowed(text)
    }
}

pub fn diagnostic(label: &str, detail: &str, style: Style) {
    let err = io::stderr();
    let style = if enabled(&err) { style } else { PLAIN };
    let text = if err.is_terminal() {
        visible(detail)
    } else {
        Cow::Borrowed(detail)
    };
    let _ = writeln!(err.lock(), "{style}{label}{style:#} {text}");
}

// JSON serialization already escapes ASCII controls. C1 and bidi controls
// can still reach the terminal literally. Escape them without changing the
// decoded value. The CLI's own line breaks (e.g. an error chain) are useful.
fn visible(text: &str) -> Cow<'_, str> {
    let unsafe_char = |c| c != '\n' && !printable(c);
    if !text.contains(unsafe_char) {
        return Cow::Borrowed(text);
    }
    let mut result = String::with_capacity(text.len());
    for c in text.chars() {
        if unsafe_char(c) {
            use std::fmt::Write;
            for unit in c.encode_utf16(&mut [0; 2]) {
                write!(result, "\\u{unit:04x}").unwrap();
            }
        } else {
            result.push(c);
        }
    }
    Cow::Owned(result)
}

pub fn state(value: &str) -> Style {
    match value {
        "succeeded" | "approved" | "ready" | "online" | "completed" => OK,
        "running" | "starting" | "active" => LABEL,
        "pending" | "waiting" | "review" | "paused" | "queued" | "stopped" | "unknown"
        | "cancelled" | "offline" => WARN,
        "failed" | "timed_out" | "unresponsive" | "denied" | "rejected" | "declined"
        | "revoked" | "expired" => ERROR,
        _ => PLAIN,
    }
}

fn scalar(key: &str, value: &Value) -> Style {
    match (key, value) {
        (_, Value::Null) => PLAIN.dimmed(),
        ("state" | "status", Value::String(text)) => state(text),
        ("error" | "failure" | "rejected" | "revoked_ms", _) => ERROR,
        ("approved", Value::String(_)) => OK,
        ("next" | "hint" | "scope" | "grant" | "mission", Value::String(_)) => PLAIN.bold(),
        ("available" | "ready_for_review" | "nearby_pairing" | "active", Value::Bool(v)) => {
            if *v {
                OK
            } else {
                WARN
            }
        }
        ("exit_code", Value::Number(code)) => {
            if code.as_i64() == Some(0) {
                OK
            } else {
                ERROR
            }
        }
        ("remaining_runs" | "remaining_calls" | "remaining", Value::Number(n)) => {
            match n.as_u64() {
                Some(0) => ERROR,
                Some(1) => WARN,
                _ => NUMBER,
            }
        }
        (_, Value::Number(_) | Value::Bool(_)) => NUMBER,
        _ => PLAIN,
    }
}

fn quoted(out: &mut impl Write, s: &str) -> io::Result<()> {
    let encoded = serde_json::to_string(s)?;
    out.write_all(visible(&encoded).as_bytes())
}

// Walk values, not their rendered text. An agent's answer containing
// "state": "succeeded" must not look like an actual task status.
fn pretty(out: &mut impl Write, key: &str, value: &Value, indent: usize) -> io::Result<()> {
    match value {
        Value::Object(map) => {
            write!(out, "{{")?;
            for (i, (name, child)) in map.iter().enumerate() {
                line(out, i, indent + 2)?;
                write!(out, "{LABEL}")?;
                quoted(out, name)?;
                write!(out, "{LABEL:#}: ")?;
                pretty(out, name, child, indent + 2)?;
            }
            if !map.is_empty() {
                line(out, 0, indent)?;
            }
            write!(out, "}}")
        }
        Value::Array(list) => {
            write!(out, "[")?;
            for (i, child) in list.iter().enumerate() {
                line(out, i, indent + 2)?;
                pretty(out, "", child, indent + 2)?;
            }
            if !list.is_empty() {
                line(out, 0, indent)?;
            }
            write!(out, "]")
        }
        _ => {
            let style = scalar(key, value);
            write!(out, "{style}")?;
            if let Value::String(text) = value {
                quoted(out, text)?;
            } else {
                write!(out, "{value}")?;
            }
            write!(out, "{style:#}")
        }
    }
}

fn line(out: &mut impl Write, index: usize, indent: usize) -> io::Result<()> {
    if index != 0 {
        write!(out, ",")?;
    }
    write!(out, "\n{:indent$}", "")
}

pub fn json(value: &Value) -> io::Result<()> {
    let stdout = io::stdout();
    if !enabled(&stdout) {
        return writeln!(stdout.lock(), "{value}");
    }
    let mut out = io::BufWriter::new(stdout.lock());
    pretty(&mut out, "", value, 0)?;
    writeln!(out)?;
    out.flush()
}
