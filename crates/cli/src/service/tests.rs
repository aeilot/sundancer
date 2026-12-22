use super::*;
use std::{
    os::unix::fs::{PermissionsExt, symlink},
    path::Path,
};

#[test]
fn managers_get_escaped_paths_and_separate_arguments() -> Result<()> {
    let binary = Path::new("/usr/Some & \"value\"%x$/sundancer");
    let home = Path::new("/home/box <one>/work's place%a");
    let plist = Platform::Launchd.render(binary, home, "/bin:/usr/bin")?;
    assert!(plist.contains("Some &amp; &quot;value&quot;"));
    assert!(plist.contains("box &lt;one&gt;/work&apos;s"));
    assert!(!plist.contains("/bin/sh"));
    #[cfg(target_os = "macos")]
    {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("test.plist");
        fs::write(&path, &plist)?;
        assert!(
            std::process::Command::new("/usr/bin/plutil")
                .arg("-lint")
                .arg(&path)
                .status()?
                .success()
        );
    }
    let unit = Platform::Systemd.render(binary, home, "/bin:/usr/bin")?;
    assert!(unit.contains(r#"ExecStart="/usr/Some & \"value\"%%x$$/sundancer" service run"#));
    assert!(unit.contains("WorkingDirectory=/home/box <one>/work's place%%a"));
    for p in [Platform::Launchd, Platform::Systemd] {
        assert!(p.render(Path::new("/bin/x\nbad"), home, "/bin").is_err());
        assert!(p.render(binary, home, "/bin\nbad").is_err());
    }
    Ok(())
}

#[tokio::test]
async fn per_user_install_does_not_touch_custom_definitions() -> Result<()> {
    for platform in [Platform::Launchd, Platform::Systemd] {
        let tmp = tempfile::tempdir()?;
        let home = tmp.path().join("private home");
        fs::create_dir(&home)?;
        let manager = tmp.path().join("manager");
        fs::write(
            &manager,
            r#"#!/bin/sh
set -eu
dir=$(dirname "$0")
echo "$*" >> "$dir/log"
case "$*" in
    print*|*is-active*) test -f "$dir/registered" ;;
    bootstrap*|*"enable --now"*) touch "$dir/registered" ;;
    bootout*|*"disable --now"*) rm "$dir/registered" ;;
    *daemon-reload*) exit 0 ;;
    *) exit 3 ;;
esac
"#,
        )?;
        fs::set_permissions(&manager, fs::Permissions::from_mode(0o700))?;
        let setup = Setup {
            platform,
            manager,
            file: platform.destination(tmp.path(), None)?,
            uid: home.metadata()?.uid(),
            home: home.clone(),
        };
        let body = platform.render(Path::new("/test bin/sundancer"), &home, "/bin")?;
        let registered = tmp.path().join("registered");
        assert_eq!(
            setup.apply(true, true, &body).await?["operation"],
            "install"
        );
        assert!(!setup.file.exists() && !tmp.path().join("log").exists());
        fs::write(home.join(RECORD), b"invalid")?;
        assert!(setup.apply(true, false, &body).await.is_err());
        assert!(!setup.file.exists() && !tmp.path().join("log").exists());
        fs::remove_file(home.join(RECORD))?;
        assert_eq!(
            setup.apply(true, false, &body).await?["definition"],
            "installed"
        );
        assert!(registered.exists());
        setup.apply(true, false, &body).await?;
        assert!(setup.apply(true, false, "unrelated").await.is_err());
        fs::write(&setup.file, b"user definition")?;
        assert!(setup.apply(false, false, "").await.is_err());
        assert!(registered.exists());
        fs::write(&setup.file, &body)?;
        assert_eq!(setup.apply(false, false, "").await?["definition"], "absent");
        assert!(!registered.exists() && !setup.file.exists());
        let external = home.join("external");
        fs::write(&external, b"preserve")?;
        symlink(&external, &setup.file)?;
        assert!(setup.apply(true, false, &body).await.is_err());
        assert!(setup.apply(false, false, "").await.is_err());
        assert_eq!(fs::read(&external)?, b"preserve");
    }
    Ok(())
}
