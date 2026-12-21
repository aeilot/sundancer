use super::*;
use crate::ui::{BLUE, MINT, SUN};
use ratatui::{Terminal, backend::TestBackend};
use tempfile::tempdir;

fn key(app: &mut Live, key: event::KeyCode) {
    assert!(!app.key(key.into()).unwrap());
}
fn type_text(app: &mut Live, text: &str) {
    for c in text.chars() {
        key(app, Char(c));
    }
}
fn draw(app: &mut Live, w: u16, h: u16) -> ratatui::buffer::Buffer {
    let mut terminal = Terminal::new(TestBackend::new(w, h)).unwrap();
    terminal.draw(|f| render::draw(f, app)).unwrap();
    terminal.backend().buffer().clone()
}
fn row(b: &ratatui::buffer::Buffer, y: u16) -> String {
    (0..b.area.width).map(|x| b[(x, y)].symbol()).collect()
}

#[test]
fn typing_during_passive_review_never_confirms_or_interrupts_a_command() -> Result<()> {
    let dir = tempdir()?;
    let mut app = Live::new(Device::open(&dir.path().join("ui"))?)?;
    let (tx, rx) = mpsc::channel();
    app.waiting = Some(("p-0".into(), Instant::now()));
    app.task = Some(rx);
    tx.send(Ok(Answer::Page("stale".into(), vec![]))).unwrap();
    type_text(&mut app, "/help");
    assert!(!app.poll()?);
    assert!(app.sheet.is_none());
    key(&mut app, Enter);
    assert!(app.waiting.is_none() && app.task.is_none());
    assert!(!app.poll()?);
    assert!(matches!(&app.sheet, Some(Sheet::Page(title,_)) if title != "stale"));
    key(&mut app, Esc);
    let (tx, rx) = mpsc::channel();
    app.waiting = Some(("p-1".into(), Instant::now()));
    app.task = Some(rx);
    key(&mut app, Esc);
    assert!(tx.send(Ok(Answer::Page("stale".into(), vec![]))).is_err());
    assert!(app.waiting.is_none() && app.task.is_none() && app.sheet.is_none());
    Ok(())
}

#[test]
fn live_popups_anchor_to_the_input_in_compact_and_expanded_views() -> Result<()> {
    let dir = tempdir()?;
    let mut app = Live::new(Device::open(&dir.path().join("ui"))?)?;
    for (w, h) in [(40, 14), (76, 24), (120, 35)] {
        app.expanded = true;
        type_text(&mut app, "/ref");
        let screen = draw(&mut app, w, h);
        assert!(row(&screen, h - 5).contains("/refresh"));
        assert!(row(&screen, h - 3).contains("› /ref"));
        key(&mut app, Esc);
        type_text(&mut app, "比较 @loc");
        let screen = draw(&mut app, w, h);
        assert!(row(&screen, h - 5).contains("@local"));
        key(&mut app, Tab);
        assert_eq!(app.editor.text, "比较 @local ");
        key(&mut app, Backspace);
        assert_eq!(app.editor.text, "比较 ");
        app.editor.clear();
    }
    assert!(app.task.is_none());
    Ok(())
}

#[test]
fn live_references_keep_colors_after_unicode_clipping_and_delete_as_units() -> Result<()> {
    let dir = tempdir()?;
    let mut app = Live::new(Device::open(&dir.path().join("ui"))?)?;
    app.editor.references.push(OptionRow::reference(
        "mission-a",
        "Mission",
        MentionKind::Mission,
    ));
    type_text(&mut app, "实验数据比较分析实验数据比较分析 ");
    for part in ["@loc", "@cod", "@mission-a"] {
        type_text(&mut app, part);
        key(&mut app, Tab);
    }
    for width in [40, 100] {
        let screen = draw(&mut app, width, 20);
        let colors: Vec<_> = (0..width)
            .map(|x| &screen[(x, 17)])
            .filter(|c| c.symbol() == "@")
            .map(|c| c.fg)
            .collect();
        assert_eq!(colors, [BLUE, MINT, SUN]);
    }
    let draft = app.editor.text.clone();
    app.key(KeyEvent::new(Char('k'), KeyModifiers::CONTROL))?;
    key(&mut app, Esc);
    assert_eq!(app.editor.text, draft);
    key(&mut app, Backspace);
    assert!(app.editor.text.ends_with("@codex "));
    key(&mut app, Backspace);
    assert!(app.editor.text.ends_with("@local "));
    key(&mut app, Backspace);
    assert!(app.editor.mentions.is_empty());
    Ok(())
}

#[test]
fn pasted_invitation_is_private_and_control_keys_cannot_confirm_or_repeat_exit() -> Result<()> {
    let dir = tempdir()?;
    let mut app = Live::new(Device::open(&dir.path().join("ui"))?)?;
    let other = Device::open(&dir.path().join("other"))?;
    let invitation = other.invite(None, 180)?;
    app.editor.paste(&invitation);
    let draft = draw(&mut app, 100, 25);
    assert!(!row(&draft, 22).contains(&invitation[invitation.len() - 8..]));
    assert!(row(&draft, 22).contains("/join •"));
    key(&mut app, Enter);
    assert!(matches!(app.sheet, Some(Sheet::Confirm(..))));
    let mut press = KeyEvent::new(Char('y'), KeyModifiers::CONTROL);
    app.key(press)?;
    press.modifiers = KeyModifiers::NONE;
    press.kind = KeyEventKind::Repeat;
    app.key(press)?;
    assert!(matches!(app.sheet, Some(Sheet::Confirm(..))) && app.task.is_none());
    key(&mut app, Esc);
    assert!(app.submit(format!("analyze {invitation}")).is_err());
    let exit = KeyEvent::new(Char('c'), KeyModifiers::CONTROL);
    assert!(!app.key(exit)?);
    let mut repeat = exit;
    repeat.kind = KeyEventKind::Repeat;
    assert!(!app.key(repeat)?);
    assert!(row(&draw(&mut app, 34, 10), 0).contains("again"));
    key(&mut app, Esc);
    assert!(!app.key(exit)?);
    assert!(app.key(exit)?);
    Ok(())
}

#[test]
fn remote_planning_needs_explicit_review_and_empty_questions_spend_nothing() -> Result<()> {
    let dir = tempdir()?;
    let mut app = Live::new(Device::open(&dir.path().join("ui"))?)?;
    let id = Device::open(&dir.path().join("peer"))?.id().to_string();
    app.fleet.members.insert(id.clone(), "arch".into());
    let (names, question) = app.agents("@codex @arch/claude @codex compare")?;
    assert_eq!(names, ["codex".to_string(), format!("claude@{id}")]);
    assert_eq!(question, "compare");
    assert!(app.agents("@arch/claude @mission-demo").is_err());
    assert!(app.agents("@codex").is_err());
    assert!(app.agents("@unknown/claude ask").is_err());
    app.editor.references.extend([
        OptionRow::reference("arch/claude", "Remote CLI", MentionKind::Agent),
        OptionRow::reference("mission-demo", "Mission", MentionKind::Mission),
    ]);
    type_text(&mut app, "@arch/cla");
    key(&mut app, Tab);
    type_text(&mut app, "@mission-de");
    key(&mut app, Tab);
    type_text(&mut app, "compare");
    assert_eq!(app.editor.text, "@arch/claude @mission-demo compare");
    key(&mut app, Enter);
    let Some(Sheet::Confirm(_, lines, Work::Goal(_, _))) = app.sheet.as_ref() else {
        panic!("remote planning bypassed confirmation");
    };
    assert!(lines.iter().any(|s| s.contains("Remote planning")));
    assert!(lines.iter().any(|s| s.contains("@arch/claude")));
    assert!(app.task.is_none());
    Ok(())
}

#[test]
fn grant_review_pins_the_peer_and_bytes_and_handles_quoted_local_paths() -> Result<()> {
    use sundancer_runtime::Ledger;
    let root = tempdir()?;
    let dev = Device::open(&root.path().join("worker"))?;
    let ledger = Ledger::open(dev.home())?;
    let fleet = Fleet::read(&dev)?;
    let source = root.path().join("my experiment.sh");
    fs::write(&source, "echo first\n")?;
    let command = format!(
        "foo @local --id run --script '{}' --interpreter /bin/sh --arg 1..4 --output result --max-runs 8",
        source.display()
    );
    let make = || grants::preview(&dev, &fleet, &command);
    let original = make()?;
    assert_eq!(original.details().peer, dev.id().to_string());
    assert_eq!(original.details().max_runs, Some(8));
    assert!(ledger.grants()?.is_empty());
    let copies = || {
        fs::read_dir(dev.home().join("runtime/scripts"))
            .unwrap()
            .count()
    };
    assert_eq!(copies(), 0);
    fs::write(&source, "echo second\n")?;
    assert!(
        ledger
            .approve_grant(&dev, original)
            .unwrap_err()
            .to_string()
            .contains("changed")
    );
    assert!(ledger.grants()?.is_empty());
    assert_eq!(copies(), 0);
    let confirmed = ledger.approve_grant(&dev, make()?)?;
    assert_eq!(copies(), 1);
    assert!(grants::preview(&dev, &fleet, "foo @local --script 'incomplete").is_err());
    assert!(grants::preview(&dev, &fleet, &format!("{command} --peer {}", dev.id())).is_err());
    let Sheet::Confirm(_, _, Work::RevokeGrant(id)) = grants::revoke(&dev, &fleet, &confirmed.id)?
    else {
        panic!("revocation bypassed confirmation")
    };
    assert!(ledger.grant_by_id(&id)?.revoked_ms.is_none());
    assert!(ledger.revoke(&id)?.revoked_ms.is_some());
    Ok(())
}

#[test]
fn a_complete_device_at_the_end_of_a_command_takes_one_enter() -> Result<()> {
    let dir = tempdir()?;
    let mut app = Live::new(Device::open(&dir.path().join("ui"))?)?;
    app.editor
        .references
        .push(OptionRow::reference("arch", "Linux", MentionKind::Device));
    for line in ["/start @local", "/start @local @arch", "/doctor @local"] {
        type_text(&mut app, line);
        assert!(app.editor.target_ready());
        assert!(matches!(app.editor.key(Enter.into()), Edit::Submit(s) if s == line));
        assert!(!app.editor.open() && app.editor.text.is_empty());
    }
    type_text(&mut app, "/start @loc");
    key(&mut app, Enter);
    assert_eq!(app.editor.text, "/start @local ");
    type_text(&mut app, "@arch");
    key(&mut app, Tab);
    assert_eq!(app.editor.text, "/start @local @arch ");
    assert!(app.sheet.is_none() && app.task.is_none());
    Ok(())
}

#[test]
fn exact_commands_and_device_names_beat_longer_prefixes() -> Result<()> {
    let dir = tempdir()?;
    let mut app = Live::new(Device::open(&dir.path().join("ui"))?)?;
    for cmd in ["/grant", "/draft", "/run"] {
        type_text(&mut app, cmd);
        key(&mut app, Enter);
        assert_eq!(app.editor.text, format!("{cmd} "));
        assert!(app.sheet.is_none() && app.task.is_none());
        app.editor.clear();
    }
    app.editor.references.insert(
        0,
        OptionRow::reference("local-lab", "Device", MentionKind::Device),
    );
    type_text(&mut app, "@locAl");
    key(&mut app, Tab);
    assert_eq!(app.editor.text, "@local ");
    Ok(())
}
