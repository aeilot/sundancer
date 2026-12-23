use super::*;

pub(super) fn edit(dev: &Device, args: &Edit) -> Result<Saved> {
    let root = args.project.canonicalize()?;
    let key = History::open(dev, &root)?.key()?.to_owned();
    let config = Config::load(&root)?;
    let default_targets = if args.on.is_empty() {
        registry::selectors(dev, &key)?
    } else {
        None
    };
    let on = default_targets
        .as_deref()
        .or_else(|| (!args.on.is_empty()).then_some(args.on.as_slice()))
        .unwrap_or(&config.on);
    let cmd = args.tool.command(args.mode, Some(&config))?;
    let mut git = args.git;
    let (base, edit, previous) = if let Some(id) = &args.from {
        let parent = Saved::open(dev, id, true)?;
        let origin = &parent.session.origin;
        git |= origin.git.is_some();
        ensure!(
            origin.key == key && origin.root == root && origin.config == config,
            "choose an edit from this same project and configuration"
        );
        let (candidate, anchor) = parent.next_round(dev)?;
        (
            candidate,
            origin.edit.clone(),
            Some(Previous {
                workspace: id.clone(),
                anchor,
            }),
        )
    } else {
        let (snapshot, _) = ci::capture_project(
            dev,
            &root,
            &config.files,
            &config.test,
            config.dependencies.as_ref(),
        )?;
        (snapshot, args.edit.clone(), None)
    };
    let origin = Origin {
        root,
        key,
        config: config.clone(),
        baseline: base.id.clone(),
        edit,
        previous,
        goal: args.tool.goal.clone(),
        mode: args.mode,
        git: None,
        use_delegation: args.use_delegation,
        role: Role::Edit,
    };
    let files = baseline(dev, &base, &origin.edit)?;
    origin.check_root(dev)?;
    if origin.previous.is_none() {
        integration::initial(&origin, &base, &files)?;
    }
    let mut outputs = args.output.clone();
    if args.tool.argv.is_empty() && args.mode == Mode::Central {
        for name in &config.outputs {
            if !matches!(name.as_str(), "ci.json" | ci::DEPENDENCY_REPORT)
                && !outputs.contains(name)
            {
                outputs.push(name.clone());
            }
        }
    }
    wrap(dev, origin, &base, on, cmd, outputs, git)
}

pub(super) fn wrap(
    dev: &Device,
    mut origin: Origin,
    base: &Snapshot,
    on: &[String],
    cmd: Vec<String>,
    outputs: Vec<String>,
    git: bool,
) -> Result<Saved> {
    let mut config = origin.config.clone();
    config.max_runs = 1;
    config.min_passed = None;
    config.outputs = vec!["ci.json".into(), "cow.json".into()];
    if config.dependencies.is_some() {
        config.outputs.push(ci::DEPENDENCY_REPORT.into());
    }
    config.outputs.extend(outputs);
    config
        .checks
        .retain(|name, _| config.outputs.contains(name));
    let mut argv: Vec<String> = ["python3", "-I", "-B", RUNNER].map(String::from).into();
    argv.extend(cmd);
    ensure!(
        argv.len() < 31,
        "use at most 26 command words in a workspace"
    );
    config.test = Suite::Command(argv);
    config.validate()?;
    let files = integration::manifest(base, &Versions::new());
    let history = if git {
        let temp = tempfile::tempdir_in(dev.home())?;
        origin.git = Some(integration::init_git(
            dev,
            &temp.path().join("history.git"),
            base,
            &files,
        )?);
        Some(temp)
    } else {
        None
    };
    let spec = json!({"baseline":base.id,"mode":origin.mode,"edit":origin.edit,"goal":origin.goal,
        "git":origin.git,"files":files});
    let mut additions = Versions::new();
    for (path, text) in [(RUNNER, WORKER.to_string()), (PLAN, spec.to_string())] {
        ensure!(
            !base
                .entries
                .iter()
                .any(|e| e.path().eq_ignore_ascii_case(&format!("project/{path}"))),
            "reserved file in workspace: {path}"
        );
        additions.insert(
            path.to_owned(),
            Some(TextFile {
                text,
                executable: false,
            }),
        );
    }
    let source = ci::revise(
        dev,
        base,
        &additions,
        &config.test,
        config.dependencies.as_ref(),
    )?;
    let saved = Saved::create(dev, origin, config, &source, on)?;
    if let Some(temp) = history {
        fs::rename(
            temp.path().join("history.git"),
            saved.dir.join("history.git"),
        )?;
    }
    Ok(saved)
}

pub(super) fn baseline(dev: &Device, snapshot: &Snapshot, edit: &[String]) -> Result<Versions> {
    ensure!((1..=32).contains(&edit.len()), "choose 1 to 32 edit paths");
    let mut names = BTreeSet::new();
    let mut files = Versions::new();
    let mut total = 0;
    for name in edit {
        ci::check_edit_path(name)?;
        let lower = name.to_ascii_lowercase();
        ensure!(
            !matches!(lower.as_str(), RUNNER | PLAN | "sundancer.json") && names.insert(lower),
            "duplicate or reserved edit path"
        );
        let path = format!("project/{name}");
        let version = match snapshot.entry(&path) {
            Some(Entry::File { executable, .. }) => {
                let text = ci::read_file(dev, snapshot, &path)?;
                total += text.len();
                ensure!(
                    total <= MAX_TEXT && !text.contains('\0'),
                    "choose at most 96 KiB of UTF-8 text"
                );
                Some(TextFile {
                    text,
                    executable: *executable,
                })
            }
            Some(_) => bail!("only project files may be edited"),
            None => {
                let parent = path.rsplit_once('/').unwrap().0;
                ensure!(
                    snapshot
                        .entries
                        .iter()
                        .any(|e| e.path().starts_with(&format!("{parent}/"))),
                    "new files need an existing captured parent directory"
                );
                ensure!(
                    !snapshot.entries.iter().any(|e| {
                        let other = e.path().to_ascii_lowercase();
                        other == path.to_ascii_lowercase()
                            || other.starts_with(&format!("{}/", path.to_ascii_lowercase()))
                    }),
                    "path conflicts with a captured input"
                );
                None
            }
        };
        files.insert(name.clone(), version);
    }
    Ok(files)
}
