//! Copy a pairing invitation on explicit request. Only the helper's stdin
//! receives the credential. Its output must never reach the terminal.
use std::{env, io, process::Stdio, time::Duration};
use tokio::{io::AsyncWriteExt, process::Command, time::timeout};

async fn write(program: &str, args: &[&str], text: &str) -> io::Result<bool> {
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()?;
    child
        .stdin
        .take()
        .expect("piped stdin")
        .write_all(text.as_bytes())
        .await?;
    Ok(child.wait().await?.success())
}

async fn copy(text: &str) -> bool {
    if cfg!(target_os = "macos") {
        return write("pbcopy", &[], text).await.unwrap_or(false);
    }
    if env::var_os("WAYLAND_DISPLAY").is_some()
        && write("wl-copy", &["--type", "text/plain"], text)
            .await
            .unwrap_or(false)
    {
        return true;
    }
    env::var_os("DISPLAY").is_some()
        && (write("xclip", &["-selection", "clipboard"], text)
            .await
            .unwrap_or(false)
            || write("xsel", &["--clipboard", "--input"], text)
                .await
                .unwrap_or(false))
}

pub(super) async fn copy_invitation(text: &str) -> bool {
    timeout(Duration::from_secs(2), copy(text))
        .await
        .unwrap_or(false)
}
