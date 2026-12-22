use super::*;
use sundancer_runtime::review::{Dispatch, Limits, Recipe};

fn candidates(app: &mut Live, line: &str) -> Vec<String> {
    app.editor.clear();
    type_text(app, line);
    app.editor.options().into_iter().map(|r| r.name).collect()
}

#[test]
fn prose_after_mentions_and_complete_ci_targets_submit_verbatim() -> Result<()> {
    let dir = tempdir()?;
    let mut app = Live::new(Device::open(&dir.path().join("ui"))?)?;
    for line in [
        "/team 让@codex、@claude一起评审",
        "/team Review with @codex, @claude.",
        "检查@local的状态",
        "跑一下 CI @all",
        "run ci @local",
        "/ci @local",
        "/project on @all",
    ] {
        app.editor.clear();
        type_text(&mut app, line);
        assert!(
            matches!(app.editor.key(Enter.into()), Edit::Submit(s) if s == line),
            "{line}"
        );
    }
    candidates(&mut app, "/ci @loc");
    assert!(matches!(app.editor.key(Enter.into()), Edit::None));
    assert_eq!(app.editor.text, "/ci @local ");
    Ok(())
}

fn contains(app: &mut Live, w: u16, needle: &str) -> bool {
    let screen = draw(app, w, 18);
    (0..18).any(|y| row(&screen, y).contains(needle))
}

fn delivery(app: &Live, mission: &str) -> Result<String> {
    let recipe = Recipe {
        language: "sh".into(),
        source: "echo script-not-a-suggestion".into(),
        outputs: vec!["file".into()],
        params: Vec::new(),
        repeats: 1,
        retest: None,
    };
    let dispatched = Dispatch::prepare(
        &app.dev,
        recipe,
        mission.into(),
        vec![app.fleet.local.clone()],
        Limits::new(60, 1),
    )?;
    Ok(dispatched.confirm(&app.dev)?.offer.id)
}

#[test]
fn launch_shows_real_requests_and_keeps_the_selected_identity_across_refreshes() -> Result<()> {
    let dir = tempdir()?;
    let mut app = Live::new(Device::open(&dir.path().join("home"))?)?;
    type_text(&mut app, "/launch");
    assert!(contains(&mut app, 60, "REQUEST_ID"));
    key(&mut app, Enter);
    assert!(contains(&mut app, 88, "No deliveries"));
    assert!(app.editor.options().is_empty() && app.task.is_none());
    let first = delivery(&app, "squares")?;
    let second = delivery(&app, "next")?;
    app.refresh()?;
    assert!(contains(&mut app, 40, &second));
    assert!(contains(&mut app, 100, "squares"));
    assert!(!contains(&mut app, 110, "script-not-a-suggestion"));
    key(&mut app, Down);
    let third = delivery(&app, "newest")?;
    app.refresh()?;
    key(&mut app, Enter);
    assert_eq!(app.editor.text, format!("/launch {first} "));
    assert!(app.sheet.is_none() && app.task.is_none() && app.waiting.is_empty());
    assert_eq!(candidates(&mut app, "/launch newe"), [third]);
    key(&mut app, Tab);
    assert!(app.task.is_none());
    assert_eq!(
        candidates(&mut app, "/launch squares"),
        std::slice::from_ref(&first)
    );
    key(&mut app, Tab);
    assert!(
        matches!(app.editor.key(Enter.into()), Edit::Submit(line) if line == format!("/launch {first}"))
    );
    Ok(())
}

#[test]
fn complete_only_the_active_word_and_leave_pasted_values_and_keys_intact() -> Result<()> {
    let dir = tempdir()?;
    let mut app = Live::new(Device::open(&dir.path().join("home"))?)?;
    assert_eq!(candidates(&mut app, "/language zh"), ["zh", "zh-TW"]);
    key(&mut app, Down);
    key(&mut app, Esc);
    app.refresh()?;
    assert!(!app.editor.open());
    assert_eq!(app.editor.text, "/language zh");
    type_text(&mut app, "-");
    key(&mut app, Tab);
    assert_eq!(app.editor.text, "/language zh-TW ");
    app.editor.clear();
    app.editor.paste("/model claude default")?;
    app.update_arguments(false);
    assert!(
        matches!(app.editor.key(Enter.into()), Edit::Submit(s) if s == "/model claude default")
    );
    app.editor
        .paste("/send x @local --script '中文 path.py' --language=pyth --output result.csv")?;
    key(&mut app, Home);
    for _ in 0.."/send x @local --script '中文 path.py' --language=py"
        .chars()
        .count()
    {
        key(&mut app, Right);
    }
    assert_eq!(app.editor.options()[0].name, "python");
    key(&mut app, Tab);
    assert_eq!(
        app.editor.text,
        "/send x @local --script '中文 path.py' --language=python --output result.csv"
    );
    assert!(app.sheet.is_none() && app.task.is_none());
    Ok(())
}

#[test]
fn command_specific_options_follow_the_real_parsers() -> Result<()> {
    let dir = tempdir()?;
    let mut app = Live::new(Device::open(&dir.path().join("home"))?)?;
    let send = candidates(&mut app, "/send x @local --draft d-id --");
    for wrong in ["--script", "--draft", "--output", "--language"] {
        assert!(!send.iter().any(|n| n == wrong), "{send:?}");
    }
    let used = candidates(
        &mut app,
        "/grant lab @local --script 'name with spaces.sh' --arg 1..3 --docker-container dev --",
    );
    for wrong in [
        "--script",
        "--draft",
        "--snapshot",
        "--run",
        "--docker-container",
        "--docker-image",
        "--microvm",
        "--peer",
        "--mission",
    ] {
        assert!(!used.iter().any(|n| n == wrong), "{wrong} {used:?}");
    }
    assert!(used.iter().any(|n| n == "--arg"));
    assert_eq!(candidates(&mut app, "/run x --top 3 --")[0], "--retest");
    assert_eq!(
        candidates(&mut app, "/review x --pool default --"),
        ["--interpreter"]
    );
    assert_eq!(candidates(&mut app, "/logs job --st"), ["--stderr"]);
    assert!(candidates(&mut app, "/send x @local --script 'still open --").is_empty());
    assert!(candidates(&mut app, "/grant lab @local --script ").is_empty());
    assert!(contains(&mut app, 40, "PATH"));
    assert!(app.sheet.is_none() && app.task.is_none());
    Ok(())
}

#[test]
fn argument_sources_and_optional_commands_do_not_mutate_preferences_or_permissions() -> Result<()> {
    let dir = tempdir()?;
    let mut app = Live::new(Device::open(&dir.path().join("home"))?)?;
    for (line, value) in [
        ("/draft ", "javascript"),
        ("/model ", "opencode"),
        ("/model codex ", "default"),
        ("/agents allow ", "gemini"),
        ("/theme save ", "dark"),
        ("/language ", "es"),
        ("/pipeline ", "resume"),
        ("/docker ", "image"),
        ("/trust ", "session"),
        ("/grants ", "here"),
        ("/chat ", "off"),
        ("/microvm ", "off"),
        ("/results ", "task"),
        ("/task ", "local"),
        ("/run lab ", "all"),
        ("/tracking ", "off"),
        ("/storage ", "30d"),
        ("/notifications ", "on"),
        ("/recovery ", "off"),
        ("/update ", "check"),
        ("/dashboard ", "approvals"),
        ("/ci ", "review"),
        ("/ci ", "all"),
        ("/ci renew ", "local"),
        ("/team ", "codex"),
        ("/project on ", "all"),
        ("/project on ", "local"),
        ("/project ", "on"),
        ("/join ", "--via"),
    ] {
        let opts = candidates(&mut app, line);
        assert!(opts.iter().any(|v| v == value), "{line}: {opts:?}");
        assert!(app.editor.hint().is_some());
        assert!(matches!(app.editor.key(Enter.into()), Edit::Submit(s) if s == line.trim()));
    }
    for input in [
        "/ci @all ",
        "/ci review ID ",
        "/ci status ",
        "/project on @all ",
        "/project config ",
    ] {
        assert!(candidates(&mut app, input).is_empty(), "{input}");
    }
    assert_eq!(candidates(&mut app, "/device "), ["local"]);
    key(&mut app, Tab);
    assert_eq!(app.editor.text, "/device @local ");
    assert_eq!(app.editor.mentions.len(), 1);
    key(&mut app, Backspace);
    assert_eq!(app.editor.text, "/device ");
    assert!(app.editor.mentions.is_empty());
    app.snapshot.pending.push("a".repeat(64));
    assert_eq!(candidates(&mut app, "/approve "), ["a".repeat(64)]);
    key(&mut app, Tab);
    assert_eq!(
        app.editor.text.trim(),
        format!("/approve {}", "a".repeat(64))
    );
    assert!(app.sheet.is_none() && app.task.is_none() && app.approving.is_none());
    assert!(!app.dev.home().join("terminal-agent").exists());
    assert!(!app.dev.home().join("terminal-theme").exists());
    Ok(())
}

#[test]
fn suggestions_do_not_reveal_private_or_quoted_input() -> Result<()> {
    let dir = tempdir()?;
    let mut app = Live::new(Device::open(&dir.path().join("home"))?)?;
    for line in [
        "/join sd1.private42",
        "/join --via host:123 sd1.private42",
        "/launch sd1.private42",
    ] {
        app.editor.clear();
        app.editor.paste(line)?;
        app.update_arguments(false);
        assert!(app.editor.options().is_empty());
        for w in [40, 60, 110] {
            assert!(!contains(&mut app, w, "private42"));
        }
        assert!(app.task.is_none());
    }
    assert!(candidates(&mut app, "/note private42").is_empty());
    assert!(candidates(&mut app, "/open ").is_empty());
    assert!(candidates(&mut app, "/analyze question ").is_empty());
    Ok(())
}
