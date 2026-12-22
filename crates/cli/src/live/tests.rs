use super::*;
use crate::ui::{BLUE, MINT, SUN};
use ratatui::{Terminal, backend::TestBackend};
use std::fs;
use tempfile::tempdir;

mod completion;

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
fn actions_and_panels_leave_a_draft_and_approvals_alone() -> Result<()> {
    let dir = tempdir()?;
    let mut app = Live::new(Device::open(&dir.path().join("ui"))?)?;
    let visible = |app: &mut Live, w, h, part: &str| {
        let buf = draw(app, w, h);
        (0..h).any(|i| row(&buf, i).contains(part))
    };
    assert!(visible(&mut app, 112, 30, "Mission Control"));
    type_text(&mut app, "draft");
    key(&mut app, Down);
    key(&mut app, Tab);
    assert!(!visible(&mut app, 112, 30, "Mission Control"));
    assert!(visible(&mut app, 50, 18, "› draft"));
    key(&mut app, Tab);
    assert!(visible(&mut app, 50, 18, "Mission Control"));
    assert_eq!(app.editor.text, "draft");
    app.editor.clear();
    key(&mut app, Down);
    for (w, h) in [(40, 14), (76, 23), (112, 34)] {
        assert!(visible(&mut app, w, h, "Actions"));
        key(&mut app, End);
        assert!(visible(&mut app, w, h, "Help"));
        key(&mut app, Home);
    }
    key(&mut app, Esc);
    assert!(app.idle() && app.task.is_none());
    app.current = Some("trial".into());
    key(&mut app, Down);
    key(&mut app, Enter);
    assert!(app.compose == Compose::Analyze);
    type_text(&mut app, "这次结果怎样");
    key(&mut app, BackTab);
    assert!(app.compose == Compose::Chat);
    key(&mut app, BackTab);
    assert!(app.compose == Compose::Plan);
    key(&mut app, BackTab);
    assert!(app.compose == Compose::Analyze);
    assert_eq!(app.editor.text, "这次结果怎样");
    assert!(app.sheet.is_none() && app.task.is_none());
    Ok(())
}

#[test]
fn theme_preview_preserves_the_current_choice_until_accepted() -> Result<()> {
    use ratatui::style::{Color, Modifier};
    use theme::Mode;
    let dir = tempdir()?;
    let mut app = Live::new(Device::open(&dir.path().join("ui"))?)?;
    let find = |b: &ratatui::buffer::Buffer, text: &str| {
        (0..b.area.height)
            .find(|y| row(b, *y).contains(text))
            .unwrap()
    };
    let before = draw(&mut app, 80, 22);
    type_text(&mut app, "/theme");
    key(&mut app, Enter);
    let dark = draw(&mut app, 80, 22);
    let current = find(&dark, "› Dark");
    assert_ne!(dark[(10, current)].bg, dark[(10, current + 1)].bg);
    key(&mut app, Down);
    let light = draw(&mut app, 80, 22);
    assert_ne!(
        light[(10, find(&light, "› Light"))].bg,
        light[(10, current)].bg
    );
    assert_ne!(light[(0, 0)].bg, dark[(0, 0)].bg);
    assert_eq!(app.theme.mode, Mode::Dark);
    key(&mut app, Esc);
    assert_eq!(before, draw(&mut app, 80, 22));
    app.submit("/theme".into())?;
    key(&mut app, Down);
    key(&mut app, Enter);
    assert_eq!(app.theme.mode, Mode::Light);
    assert_eq!(draw(&mut app, 80, 22)[(0, 0)].bg, light[(0, 0)].bg);
    app.submit("/theme".into())?;
    key(&mut app, Down);
    let mono = draw(&mut app, 80, 22);
    let selected = find(&mono, "› Monochrome");
    assert!(mono[(10, selected)].modifier.contains(Modifier::REVERSED));
    assert!(
        mono.content
            .iter()
            .all(|c| c.bg == Color::Reset && c.fg == Color::Reset)
    );
    key(&mut app, Enter);
    assert_eq!(app.theme.mode, Mode::Mono);
    assert!(app.submit("/theme extra".into()).is_err());
    assert_eq!(app.theme.mode, Mode::Mono);
    assert_eq!(Mode::saved(app.dev.home()), None);
    assert!(app.idle() && app.task.is_none());
    Ok(())
}

#[test]
fn theme_picker_resizes_and_only_saves_an_explicit_choice() -> Result<()> {
    use theme::Mode;
    let dir = tempdir()?;
    let mut app = Live::new(Device::open(&dir.path().join("ui"))?)?;
    app.submit("/theme mocha".into())?;
    app.submit("/theme".into())?;
    key(&mut app, End);
    for (w, h) in [(40, 14), (77, 16), (78, 17), (110, 27)] {
        let buffer = draw(&mut app, w, h);
        for text in [
            "› Rosé Pine Dawn",
            "/theme rose-pine-dawn",
            "3 attempts left",
            "S Save",
            "Esc",
        ] {
            assert!(
                (0..h).any(|i| row(&buffer, i).contains(text)),
                "{w}×{h}: {text}"
            );
        }
    }
    draw(&mut app, 34, 10);
    key(&mut app, Char('s'));
    assert_eq!(Mode::saved(app.dev.home()), None);
    draw(&mut app, 40, 14);
    key(&mut app, Down);
    assert_eq!(app.display_theme().mode, Mode::Dark);
    key(&mut app, Up);
    key(&mut app, Char('s'));
    assert!(app.sheet.is_none());
    assert_eq!(app.theme.mode, Mode::Dawn);
    assert_eq!(Mode::saved(app.dev.home()), Some(Mode::Dawn));
    app.submit("/theme nord".into())?;
    assert_eq!(Mode::saved(app.dev.home()), Some(Mode::Dawn));
    app.submit("/theme save".into())?;
    assert_eq!(Mode::saved(app.dev.home()), Some(Mode::Nord));
    app.submit("/theme save Tokyo Night".into())?;
    assert_eq!(Mode::saved(app.dev.home()), Some(Mode::Tokyo));
    assert!(app.submit("/theme save unknown".into()).is_err());
    assert_eq!(app.theme.mode, Mode::Tokyo);
    assert_eq!(Mode::saved(app.dev.home()), Some(Mode::Tokyo));
    app.submit("/theme reset".into())?;
    app.submit("/theme reset".into())?;
    assert_eq!(Mode::saved(app.dev.home()), None);
    assert!(app.idle() && app.task.is_none());
    Ok(())
}

#[test]
fn program_picker_only_fills_a_reviewable_draft() -> Result<()> {
    let dir = tempdir()?;
    let mut app = Live::new(Device::open(&dir.path().join("ui"))?)?;
    let script = dir.path().join("sample.sh");
    fs::write(&script, "exit 0\n")?;
    let grant = grants::preview(
        &app.dev,
        &app.fleet,
        &format!(
            "lab @local --script '{}' --id squares --interpreter /bin/sh --arg 'one item' --output odd.csv --max-runs 3",
            script.display()
        ),
    )?;
    let mut choice = sundancer_runtime::plan::Choice {
        alias: "local".into(),
        device: app.fleet.local.clone(),
        program: grant.details().into(),
    };
    choice.program.remaining_runs = Some(2);
    let Answer::Picker(picker) = grants::programs(vec![choice.clone()], vec![]) else {
        panic!("missing picker")
    };
    app.sheet = Some(Sheet::Picker(picker));
    let programs = draw(&mut app, 100, 24);
    assert!((0..24).any(|y| row(&programs, y).contains("2/3 attempts")));
    key(&mut app, Enter);
    assert!(matches!(app.sheet, Some(Sheet::Details(_))));
    key(&mut app, Char('t'));
    assert!(app.editor.text.starts_with("/task @local lab squares t-"));
    let fields = shlex::split(&app.editor.text).unwrap();
    assert_eq!(fields.len(), 6);
    assert_eq!(fields[5], "one item");
    assert!(app.task.is_none() && app.sheet.is_none());
    assert!(
        sundancer_runtime::Ledger::open(app.dev.home())?
            .grants()?
            .is_empty()
    );
    choice.program.args = vec![sundancer_runtime::ArgRule::Range(1, 3)];
    let (draft, hint) = grants::task_draft(&app.fleet, &choice)?;
    assert!(draft.ends_with(' ') && hint.contains("1..3"));
    choice.program.remaining_runs = Some(0);
    assert!(grants::task_draft(&app.fleet, &choice).is_err());
    choice.program.remaining_runs = Some(2);
    choice.device = "another device".into();
    assert!(grants::task_draft(&app.fleet, &choice).is_err());
    Ok(())
}

#[test]
fn typing_during_passive_review_never_confirms_or_interrupts_a_command() -> Result<()> {
    let dir = tempdir()?;
    let mut app = Live::new(Device::open(&dir.path().join("ui"))?)?;
    let (tx, rx) = mpsc::channel();
    app.waiting.inject("p-0", rx);
    tx.send(Ok(Answer::Page("approval".into(), vec![])))
        .unwrap();
    type_text(&mut app, "/help");
    assert!(!app.poll()?);
    assert!(app.sheet.is_none());
    key(&mut app, Enter);
    assert!(!app.waiting.is_empty() && app.task.is_none());
    assert!(!app.poll()?);
    assert!(matches!(&app.sheet, Some(Sheet::Page(title,_)) if title != "approval"));
    key(&mut app, Esc);
    assert!(app.poll()?);
    assert!(matches!(&app.sheet, Some(Sheet::Page(title,_)) if title == "approval"));
    assert!(app.waiting.is_empty());
    key(&mut app, Esc);
    let (tx, rx) = mpsc::channel();
    app.waiting.inject("p-1", rx);
    key(&mut app, Esc);
    assert!(tx.send(Ok(Answer::Page("stale".into(), vec![]))).is_err());
    assert!(app.waiting.is_empty() && app.task.is_none() && app.sheet.is_none());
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
fn pairing_keeps_copy_feedback_in_the_panel_and_plain_text_free_of_borders() -> Result<()> {
    let dir = tempdir()?;
    let mut app = Live::new(Device::open(&dir.path().join("ui"))?)?;
    let text = app.dev.invite(None, 300)?;
    let deliver = |app: &mut Live, answer| -> Result<()> {
        let (tx, rx) = mpsc::channel();
        app.task = Some(rx);
        tx.send(Ok(answer)).unwrap();
        assert!(app.poll()?);
        Ok(())
    };
    deliver(&mut app, Answer::Invitation(text.clone()))?;
    let visible = |app: &mut Live, needle: &str| {
        let screen = draw(app, 40, 14);
        (0..14).any(|y| row(&screen, y).contains(needle))
    };
    assert!(visible(&mut app, "C Copy invitation"));
    assert!(app.task.is_none());
    let check_selection = |app: &mut Live| {
        for w in [40, 80, 120, 200] {
            let masked = draw(app, w, 32);
            let rows: Vec<_> = (0..32).map(|y| row(&masked, y)).collect();
            let title = rows.iter().find(|r| r.contains("Pair device")).unwrap();
            assert!(title.contains('╭') && title.contains('╮'));
            assert!(title.find('╭').unwrap() >= 2);
            assert!(rows.iter().all(|r| !r.contains("sd1.")));
            key(app, Char('v'));
            let screen = draw(app, w, 32);
            let rows: Vec<_> = (0..32).map(|y| row(&screen, y)).collect();
            let first = rows
                .iter()
                .position(|r| r.trim_start().starts_with("sd1."))
                .unwrap();
            let selected = rows[first..].iter().take_while(|r| !r.trim().is_empty());
            assert!(selected.map(|r| r.trim()).collect::<String>() == text);
            key(app, Char('v'));
        }
    };
    check_selection(&mut app);
    deliver(&mut app, Answer::InvitationCopied(false))?;
    assert!(visible(&mut app, "C Retry copy"));
    check_selection(&mut app);
    deliver(&mut app, Answer::InvitationCopied(true))?;
    app.refresh()?;
    assert!(visible(&mut app, "Copied to clipboard"));
    key(&mut app, Esc);
    deliver(&mut app, Answer::InvitationCopied(true))?;
    assert!(app.sheet.is_none() && app.note.is_empty());
    key(&mut app, Char('c'));
    assert_eq!(app.editor.text, "c");
    Ok(())
}

#[test]
fn arriving_preview_does_not_consume_y_from_the_next_draft() -> Result<()> {
    let dir = tempdir()?;
    let mut app = Live::new(Device::open(&dir.path().join("ui"))?)?;
    let (tx, rx) = mpsc::channel();
    app.task = Some(rx);
    type_text(&mut app, "m");
    tx.send(Ok(Answer::Confirm("Confirm".into(), vec![], Work::Grants)))
        .unwrap();
    assert!(app.poll()?);
    key(&mut app, Char('y'));
    assert_eq!(app.editor.text, "my");
    assert!(app.task.is_none() && app.sheet.is_none());
    app.editor.clear();
    assert!(app.poll()?);
    // A queued key cannot act on the new panel before its first draw.
    key(&mut app, Char('y'));
    assert!(matches!(app.sheet, Some(Sheet::Confirm(..))) && app.task.is_none());
    Ok(())
}

#[test]
fn late_invitation_waits_for_the_draft_and_open_panel() -> Result<()> {
    let dir = tempdir()?;
    let mut app = Live::new(Device::open(&dir.path().join("ui"))?)?;
    let (tx, rx) = mpsc::channel();
    app.task = Some(rx);
    type_text(&mut app, "/do");
    tx.send(Ok(Answer::Invitation(app.dev.invite(None, 300)?)))
        .unwrap();
    assert!(app.poll()?);
    assert!(app.sheet.is_none());
    let screen = draw(&mut app, 100, 24);
    assert!((0..24).all(|y| !row(&screen, y).contains("sd1.")));
    key(&mut app, Char('c'));
    assert_eq!(app.editor.menu.as_deref(), Some("doc"));
    assert!(!app.poll()?);
    key(&mut app, Esc);
    type_text(&mut app, "/help");
    key(&mut app, Enter);
    assert!(!app.poll()?);
    assert!(matches!(app.sheet, Some(Sheet::Page(..))));
    key(&mut app, Esc);
    assert!(app.poll()?);
    assert!(matches!(app.sheet, Some(Sheet::Invitation(_))));
    key(&mut app, Esc);
    assert!(!app.poll()? && app.sheet.is_none());
    Ok(())
}

#[test]
fn pairing_rejects_modified_or_repeated_copy_keys_and_expires_in_place() -> Result<()> {
    let dir = tempdir()?;
    let mut app = Live::new(Device::open(&dir.path().join("ui"))?)?;
    app.sheet = Some(Sheet::Invitation(Pairing {
        text: "sd1.placeholder".into(),
        expires_ms: i64::MAX,
        copy: CopyStatus::Ready,
        revealed: false,
    }));
    for modifier in [
        KeyModifiers::ALT,
        KeyModifiers::CONTROL,
        KeyModifiers::SUPER,
    ] {
        assert!(!app.key(KeyEvent::new(Char('c'), modifier))?);
        assert!(app.task.is_none());
    }
    for kind in [KeyEventKind::Repeat, KeyEventKind::Release] {
        let mut event = KeyEvent::new(Char('C'), KeyModifiers::SHIFT);
        event.kind = kind;
        assert!(!app.key(event)?);
        assert!(app.task.is_none());
    }
    let Some(Sheet::Invitation(pair)) = &mut app.sheet else {
        panic!("pairing closed unexpectedly");
    };
    pair.expires_ms = 0;
    key(&mut app, Char('c'));
    assert!(app.task.is_none());
    let screen = draw(&mut app, 100, 20);
    assert!((0..20).any(|y| row(&screen, y).contains("Invitation expired")));
    assert!((0..20).all(|y| !row(&screen, y).contains("sd1.")));
    key(&mut app, Enter);
    assert!(app.sheet.is_none());
    Ok(())
}

#[test]
fn resize_prompt_prevents_hidden_actions_until_the_screen_recovers() -> Result<()> {
    let dir = tempdir()?;
    let mut app = Live::new(Device::open(&dir.path().join("ui"))?)?;
    app.sheet = Some(Sheet::Invitation(Pairing {
        text: "sd1.placeholder".into(),
        expires_ms: i64::MAX,
        copy: CopyStatus::Ready,
        revealed: false,
    }));
    draw(&mut app, 39, 20);
    key(&mut app, Char('c'));
    assert!(app.task.is_none());
    draw(&mut app, 40, 14);
    key(&mut app, Esc);
    assert!(app.sheet.is_none());
    app.sheet = Some(Sheet::Confirm("Test".into(), vec![], Work::Grants));
    draw(&mut app, 80, 13);
    key(&mut app, Char('y'));
    assert!(app.task.is_none() && matches!(app.sheet, Some(Sheet::Confirm(..))));
    draw(&mut app, 80, 24);
    key(&mut app, Esc);
    type_text(&mut app, "/help");
    draw(&mut app, 34, 10);
    key(&mut app, Enter);
    assert!(app.sheet.is_none());
    draw(&mut app, 40, 14);
    key(&mut app, Enter);
    assert!(matches!(app.sheet, Some(Sheet::Page(..))));
    Ok(())
}

#[test]
fn pasted_invitation_is_private_and_control_keys_cannot_confirm_or_repeat_exit() -> Result<()> {
    let dir = tempdir()?;
    let mut app = Live::new(Device::open(&dir.path().join("ui"))?)?;
    let other = Device::open(&dir.path().join("other"))?;
    let local = app.dev.invite(None, 180)?;
    let error = app.submit(format!("/join {local}")).unwrap_err();
    assert!(error.to_string().contains("belongs to this device"));
    assert!(app.sheet.is_none() && app.task.is_none() && app.editor.retry.is_none());
    let invitation = other.invite(None, 180)?;
    app.editor.paste(&invitation)?;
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
    for line in [
        "/start @local",
        "/start @local @arch",
        "/doctor @local",
        "/tasks @arch",
    ] {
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
    for cmd in ["/grant", "/draft", "/run", "/task", "/cancel"] {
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

#[test]
fn draft_moves_by_grapheme_and_keeps_reference_ranges_in_sync() -> Result<()> {
    let dir = tempdir()?;
    let mut app = Live::new(Device::open(&dir.path().join("ui"))?)?;
    type_text(&mut app, "中文 e\u{301}👩‍💻 @loc");
    key(&mut app, Tab);
    key(&mut app, Home);
    key(&mut app, Right);
    key(&mut app, Delete);
    type_text(&mut app, "间");
    for _ in 0..2 {
        key(&mut app, Right);
    }
    key(&mut app, Delete);
    key(&mut app, Backspace);
    assert_eq!(app.editor.text, "中间  @local ");
    key(&mut app, Home);
    type_text(&mut app, "插入 @cod");
    key(&mut app, Tab);
    let refs: Vec<_> = app
        .editor
        .mentions
        .iter()
        .map(|m| &app.editor.text[m.range.clone()])
        .collect();
    assert_eq!(refs, ["@codex", "@local"]);
    key(&mut app, End);
    key(&mut app, Left);
    key(&mut app, Left);
    key(&mut app, Char('X'));
    assert!(app.editor.text.ends_with("@locaXl "));
    assert_eq!(app.editor.mentions.len(), 1);
    key(&mut app, Home);
    let screen = draw(&mut app, 40, 14);
    // The CJK graphemes occupy two terminal cells each.
    assert_eq!(screen[(4, 11)].symbol(), "插");
    assert_eq!(screen[(6, 11)].symbol(), "入");
    Ok(())
}

#[test]
fn paste_preserves_boundaries_and_never_submits_a_batch() -> Result<()> {
    let mut editor = Editor::default();
    editor.paste("/run demo a=1\r\n--top\t2\n--retest 3")?;
    assert_eq!(editor.text, "/run demo a=1 --top 2 --retest 3");
    let original = editor.text.clone();
    assert!(editor.paste("/start @local\r\n/quit").is_err());
    assert!(editor.paste(&"测".repeat(5500)).is_err());
    assert_eq!(editor.text, original);
    editor.clear();
    editor.paste("前后")?;
    editor.key(Left.into());
    editor.paste("中\n间")?;
    assert_eq!(editor.text, "前中 间后");
    Ok(())
}

#[test]
fn join_shows_an_editable_address_but_never_exposes_the_invitation() -> Result<()> {
    let dir = tempdir()?;
    let mut app = Live::new(Device::open(&dir.path().join("ui"))?)?;
    let invitation = Device::open(&dir.path().join("other"))?.invite(None, 180)?;
    type_text(&mut app, "/join --via 192.0.2.18:7400");
    assert!(app.editor.masked().is_none());
    let wrapped = format!("{}\r\n{}", &invitation[..16], &invitation[16..]);
    app.editor.paste(&wrapped)?;
    for (width, height) in [(40, 14), (76, 24), (120, 34)] {
        let screen = draw(&mut app, width, height);
        let input = row(&screen, height - 3);
        assert!(input.contains("192.0.2.18:7400"));
        assert!(input.contains('•') && !input.contains("sd1."));
        assert!(!input.contains(&invitation[invitation.len() - 8..]));
    }
    key(&mut app, Left);
    key(&mut app, Left);
    key(&mut app, Backspace);
    key(&mut app, Char('1'));
    assert_eq!(
        app.editor.masked().unwrap().0,
        "/join --via 192.0.2.18:7401 ••••••••"
    );
    key(&mut app, Enter);
    assert!(
        matches!(&app.sheet, Some(Sheet::Confirm(_, _, Work::Join(_, Some(via), _))) if via == "192.0.2.18:7401")
    );
    key(&mut app, Esc);
    key(&mut app, Up);
    assert!(app.editor.text.is_empty());
    app.editor.paste("/join --via sd1.invalid")?;
    assert!(!app.editor.masked().unwrap().0.contains("invalid"));
    Ok(())
}

#[test]
fn references_match_the_command_and_argument_position() -> Result<()> {
    let dir = tempdir()?;
    let mut app = Live::new(Device::open(&dir.path().join("ui"))?)?;
    app.editor.references.extend([
        OptionRow::reference("arch", "Linux", MentionKind::Device),
        OptionRow::reference("arch/claude", "Remote", MentionKind::Agent),
        OptionRow::reference("mission-demo", "Experiment", MentionKind::Mission),
    ]);
    for (line, expected) in [
        ("/start @", "local all arch"),
        ("/start @local @", "arch"),
        ("/doctor @", "local all arch"),
        ("/task @", "local arch"),
        ("/tasks @", "local arch"),
        ("/cancel @", "local arch"),
        ("/grant demo @", "local arch"),
        ("/send demo @", "local all arch"),
        ("/route @", "arch"),
        ("/watch @", "mission-demo"),
        ("/history @", "mission-demo"),
        ("/run @", "mission-demo"),
        ("/run demo a=1 @", "local all arch"),
        ("/draft sh @", "codex claude gemini opencode"),
    ] {
        app.editor.clear();
        type_text(&mut app, line);
        let actual: Vec<_> = app
            .editor
            .options()
            .into_iter()
            .map(|row| row.name)
            .collect();
        assert_eq!(actual.join(" "), expected, "{line}");
    }
    app.editor.clear();
    type_text(&mut app, "/doctor @12345678");
    assert!(app.editor.target_ready());
    Ok(())
}

#[test]
fn up_recovers_only_failed_non_private_commands() -> Result<()> {
    let dir = tempdir()?;
    let mut app = Live::new(Device::open(&dir.path().join("ui"))?)?;
    let bad = "/run demo a=\"1..3";
    type_text(&mut app, bad);
    key(&mut app, Enter);
    let timeout = Instant::now() + Duration::from_secs(5);
    while !app.poll()? {
        assert!(Instant::now() < timeout, "validation did not finish");
        thread::sleep(Duration::from_millis(10));
    }
    assert!(app.note.contains("unclosed quote"));
    key(&mut app, Up);
    assert_eq!(app.editor.text, bad);
    key(&mut app, Char('"'));
    assert_eq!(app.editor.text, format!("{bad}\""));
    app.editor.clear();
    assert!(app.submit("/route @missing".into()).is_err());
    key(&mut app, Up);
    assert_eq!(app.editor.text, "/route @missing");
    for line in [
        "/join sd1.invalid",
        "/note private",
        "/run demo sd1.bad",
        "/draft sh private",
        "a private question",
    ] {
        app.editor.clear();
        assert!(editor::retryable(line).is_none());
    }
    assert!(app.submit("/join sd1.invalid".into()).is_err());
    key(&mut app, Up);
    assert!(app.editor.text.is_empty());
    Ok(())
}

#[test]
fn hidden_grant_details_block_confirmation_after_resize() -> Result<()> {
    let root = tempdir()?;
    let mut app = Live::new(Device::open(&root.path().join("ui"))?)?;
    let source = root.path().join("example.sh");
    fs::write(&source, "exit 0\n")?;
    let args = format!(
        "demo @local --script '{}' --interpreter /bin/sh --arg 1..4 --output result --max-runs 1",
        source.display()
    );
    let preview = grants::preview(&app.dev, &app.fleet, &args)?;
    app.sheet = Some(grants::review(&app.fleet, Box::new(preview)));
    draw(&mut app, 120, 34);
    assert!(app.review_end_visible);
    let small = draw(&mut app, 40, 14);
    assert!(!app.review_end_visible);
    assert!((0..14).any(|y| row(&small, y).contains("Read to end")));
    key(&mut app, Char('y'));
    assert!(app.task.is_none() && matches!(app.sheet, Some(Sheet::Confirm(..))));
    key(&mut app, End);
    draw(&mut app, 40, 14);
    assert!(app.review_end_visible);
    key(&mut app, Home);
    draw(&mut app, 40, 14);
    assert!(!app.review_end_visible);
    key(&mut app, Esc);
    assert!(
        sundancer_runtime::Ledger::open(app.dev.home())?
            .grants()?
            .is_empty()
    );
    Ok(())
}

#[test]
fn the_model_menu_keeps_the_draft_and_distinguishes_devices_from_local_models() -> Result<()> {
    let dir = tempdir()?;
    let mut app = Live::new(Device::open(&dir.path().join("home"))?)?;
    type_text(&mut app, "试试 @clau");
    key(&mut app, Right);
    assert!(
        app.editor
            .options()
            .iter()
            .any(|r| r.name == "claude:sonnet")
    );
    key(&mut app, Esc);
    assert_eq!(app.editor.text, "试试 @clau");
    key(&mut app, Enter);
    assert_eq!(app.editor.text, "试试 @claude ");
    app.editor.clear();
    type_text(&mut app, "看看 @openc");
    key(&mut app, Right);
    key(&mut app, Up);
    key(&mut app, Enter);
    assert_eq!(app.editor.text, "看看 @opencode:");
    type_text(&mut app, "test/one @all");
    assert!(app.editor.options().iter().any(|r| r.name == "all"));
    key(&mut app, Enter);
    let (names, goal) = app.agents(&app.editor.text)?;
    assert_eq!(names, ["opencode:test/one"]);
    assert_eq!(goal, "看看 @all");
    assert!(app.agents("@codex: --flags").is_err());
    assert!(app.agents("@claude:opus @claude:haiku ask").is_err());
    assert!(app.agents("@arch/claude:opus ask").is_err());
    assert!(app.agents("@opencode:foo ask").is_err());
    app.editor.clear();
    type_text(&mut app, "text @cla");
    key(&mut app, Right);
    app.editor.paste("ude ")?;
    assert_eq!(app.editor.text, "text @claude ");
    assert!(!app.editor.open());
    app.submit("/model claude".into())?;
    key(&mut app, Up);
    key(&mut app, Enter);
    assert_eq!(app.editor.text, "text @claude ");
    assert!(app.task.is_none());
    Ok(())
}
