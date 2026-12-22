//! Discovery is scoped to /pair. A cursor is an identity (and for incoming
//! requests a connection), never a row number in a changing multicast list.
use super::*;
use sundancer_beacon::{NearbyRequest, PairWindow, Route, discover};

#[derive(Clone, PartialEq, Eq)]
enum Choice {
    Owner(String, bool),
    Request(NearbyRequest),
}

impl Choice {
    fn id(&self) -> &str {
        match self {
            Self::Owner(id, _) => id,
            Self::Request(req) => &req.endpoint,
        }
    }
}

#[derive(Default)]
pub(super) struct Browser {
    window: Option<PairWindow>,
    can_join: bool,
    manual_only: bool,
    requests: Vec<NearbyRequest>,
    routes: Vec<Route>,
    lookup: Option<mpsc::Receiver<Result<Vec<Route>>>>,
    failure: bool,
    selected: Option<Choice>,
    review: bool,
    approving: Option<(String, Instant)>,
}

pub(super) fn connection_error(error: anyhow::Error) -> anyhow::Error {
    let failure = error.downcast_ref::<sundancer_beacon::wire::Failure>();
    let message = match failure.map(|e| e.code.as_str()) {
        Some("DENIED") => ui_text!(
            "Request declined by the owner. No membership changed.",
            "所有者已拒绝申请。设备组成员未变更。"
        ),
        Some("NOT_READY") => {
            ui_text!(
                "The owner is not accepting requests. Open /pair on both devices and keep both windows open.",
                "所有者当前未接受申请。请在两台设备上同时打开 /pair 并保持窗口开启。"
            )
        }
        _ => {
            ui_text!(
                "Pairing connection interrupted. Check that both workers run 1.4+ and reopen /pair, or use M for an invitation.",
                "配对连接中断。请确认两个工作节点都运行 1.4 或更高版本，然后重新打开 /pair，也可按 M 使用邀请。"
            )
        }
    };
    anyhow::anyhow!(message)
}

fn identity(lines: &mut Vec<String>, label: &str, id: &str, width: usize) {
    if label.len() + 3 + id.len() <= width {
        lines.push(format!("{label}   {id}"));
    } else {
        lines.extend([label.to_owned(), id.to_owned()]);
    }
}

impl Browser {
    pub(super) fn new(manual_only: bool) -> Self {
        Self {
            manual_only,
            ..Self::default()
        }
    }

    pub(super) fn reviewing(&self) -> bool {
        self.review
    }

    fn choices(&self) -> impl Iterator<Item = Choice> + '_ {
        self.requests.iter().cloned().map(Choice::Request).chain(
            self.routes
                .iter()
                .filter(|route| !self.requests.iter().any(|r| r.endpoint == route.endpoint))
                .map(|route| Choice::Owner(route.endpoint.clone(), route.nearby_pairing)),
        )
    }

    fn update(&mut self, fleet: &Fleet, mut routes: Vec<Route>) {
        routes.retain(|r| {
            r.endpoint != fleet.local
                && !fleet.members.contains_key(&r.endpoint)
                && !r.addresses.is_empty()
        });
        routes.sort_by(|a, b| a.endpoint.cmp(&b.endpoint));
        routes.dedup_by(|a, b| a.endpoint == b.endpoint);
        self.routes = routes;
    }

    fn tick(&mut self, dev: &Device, fleet: &Fleet) -> Result<Option<&'static str>> {
        if self.manual_only {
            return Ok(None);
        }
        if let Some((peer, since)) = &self.approving {
            if fleet.members.contains_key(peer) {
                return Ok(Some(ui_text!(
                    "Approved. Device paired. No execution rights granted.",
                    "已批准并完成配对。未授予执行权限。"
                )));
            }
            if since.elapsed() > Duration::from_secs(10) {
                return Ok(Some(ui_text!(
                    "Pairing was interrupted. Check /fleet before retrying.",
                    "配对已中断。重试前请查看 /fleet。"
                )));
            }
            return Ok(None);
        }
        if self.window.is_none() {
            self.can_join = dev.roster()?.revision == 1;
            self.window = Some(dev.open_nearby(300)?);
        }
        self.requests = self.window.as_ref().unwrap().requests()?;
        if !self.review
            && let Some(Choice::Owner(id, _)) = &self.selected
            && let Some(incoming) = self.requests.iter().find(|req| &req.endpoint == id)
        {
            self.selected = Some(Choice::Request(incoming.clone()));
        }
        if let Some(rx) = &self.lookup {
            match rx.try_recv() {
                Ok(Ok(routes)) => {
                    self.failure = false;
                    self.update(fleet, routes);
                }
                Err(mpsc::TryRecvError::Empty) => return Ok(None),
                _ => {
                    self.failure = true;
                    self.routes.clear();
                }
            }
        }
        if self.selected.is_none() {
            let first = self.choices().next();
            self.selected = first;
        }
        let (tx, rx) = mpsc::channel();
        self.lookup = Some(rx);
        let dev = dev.clone();
        thread::spawn(move || {
            let result = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(anyhow::Error::from)
                .and_then(|runtime| runtime.block_on(discover(&dev, Duration::from_secs(2))));
            let _ = tx.send(result);
        });
        Ok(None)
    }

    fn selected_live(&self) -> bool {
        self.choices().any(|c| Some(&c) == self.selected.as_ref())
    }

    pub(super) fn lines(&self, local: &str, width: usize) -> (String, Vec<String>, &'static str) {
        if self.manual_only {
            return (
                ui_text!("Pair device", "配对设备").into(),
                vec![
                    ui_text!(
                        "This worker supports invitations only.",
                        "此工作节点仅支持邀请配对。"
                    )
                    .into(),
                    ui_text!(
                        "Use /restart on this device with Sundancer 1.4+ for nearby pairing.",
                        "请在本机用 Sundancer 1.4 或更高版本执行 /restart，再使用附近配对。"
                    )
                    .into(),
                    ui_text!(
                        "To pair now, send a private invitation to the other device.",
                        "要立即配对，请私下向另一台设备发送邀请。"
                    )
                    .into(),
                ],
                ui_text!(
                    "M View   C Copy invitation   Esc",
                    "M 查看   C 复制邀请   Esc"
                ),
            );
        }
        if let Some((id, _)) = &self.approving {
            return (
                ui_text!("Finishing pairing", "正在完成配对").into(),
                vec![ui_format!("Waiting for {id}", "等待 {id}")],
                ui_text!("Esc Close", "Esc 关闭"),
            );
        }
        if self.review
            && let Some(selected) = &self.selected
        {
            if matches!(selected, Choice::Owner(_, false)) {
                return (
                    ui_text!("Use an invitation", "使用邀请").into(),
                    vec![
                        ui_text!("The other worker did not advertise nearby pairing.", "对方工作节点未声明支持附近配对。").into(),
                        ui_text!("On the owner, open /pair and copy the invitation with C.", "请在所有者设备打开 /pair 并按 C 复制邀请。").into(),
                        ui_text!("Paste it here at an empty prompt. Check both full IDs before approving.", "将邀请粘贴到这里的空输入框中。批准前请核对双方完整 ID。")
                            .into(),
                        ui_text!("For nearby pairing, update and restart both workers with Sundancer 1.4+.", "如要使用附近配对，请将两端更新到 Sundancer 1.4 或更高版本，并重启工作节点。")
                            .into(),
                    ],
                    ui_text!("Esc Back", "Esc 返回"),
                );
            }
            let incoming = matches!(selected, Choice::Request(_));
            let mut lines = vec![
                ui_text!(
                    "Compare both full IDs on the other screen.",
                    "请在另一台设备上核对双方的完整 ID。"
                )
                .into(),
            ];
            identity(&mut lines, ui_text!("Your ID", "你的 ID"), local, width);
            identity(
                &mut lines,
                if incoming {
                    ui_text!("Joining device", "申请加入的设备")
                } else {
                    ui_text!("Fleet owner", "设备组所有者")
                },
                selected.id(),
                width,
            );
            lines.push(
                ui_text!(
                    "Membership only. No execution, files or model access.",
                    "仅加入设备组。不会授予执行、文件或模型访问权限。"
                )
                .into(),
            );
            let hint = if !self.selected_live() {
                lines.push(
                    ui_text!(
                        "Device unavailable. No membership changed.",
                        "设备不可用。设备组成员未变更。"
                    )
                    .into(),
                );
                ui_text!("Esc Back", "Esc 返回")
            } else if incoming {
                ui_text!(
                    "Y Approve   N Reject   Esc Back",
                    "Y 批准   N 拒绝   Esc 返回"
                )
            } else {
                ui_text!("Y Request to join   Esc Back", "Y 申请加入   Esc 返回")
            };
            return (
                if incoming {
                    ui_text!("Review nearby request", "审阅附近设备的申请")
                } else {
                    ui_text!("Join nearby fleet?", "加入附近的设备组吗？")
                }
                .into(),
                lines,
                hint,
            );
        }

        let compact = width < 56;
        let all: Vec<_> = self.choices().collect();
        let index = all.iter().position(|c| Some(c) == self.selected.as_ref());
        let count = if compact { 3 } else { 5 };
        let start = index
            .unwrap_or(0)
            .saturating_sub(count / 2)
            .min(all.len().saturating_sub(count));
        let mut lines = vec![ui_format!(
            "Nearby   ·   {} unpaired",
            "附近设备   ·   {} 台未配对",
            all.len()
        )];
        if !self.requests.is_empty() {
            lines.push(
                ui_text!(
                    "Request received. R to review.",
                    "收到配对申请。按 R 审阅。"
                )
                .into(),
            );
        } else if !self.can_join {
            lines.push(
                ui_text!(
                    "Choose this owner on the device that is joining.",
                    "请在要加入的设备上选择本机作为所有者。"
                )
                .into(),
            );
        } else if !all.is_empty() {
            lines.push(
                ui_text!(
                    "Select the fleet owner to join.",
                    "请选择要加入的设备组所有者。"
                )
                .into(),
            );
        }
        for choice in all.iter().skip(start).take(count) {
            let mark = if Some(choice) == self.selected.as_ref() {
                "›"
            } else {
                " "
            };
            let id = choice.id();
            let label = match choice {
                Choice::Request(_) => ui_text!("Incoming request", "收到申请").to_owned(),
                Choice::Owner(_, false) => ui_text!("Invitation only", "仅限邀请").to_owned(),
                Choice::Owner(_, true) => self
                    .routes
                    .iter()
                    .find(|r| r.endpoint == id)
                    .map(|r| r.addresses[0].ip().to_string())
                    .unwrap_or_default(),
            };
            let row = if compact {
                format!("{mark} {}…{}  {label}", &id[..8], &id[id.len() - 3..])
            } else {
                format!("{mark} {}…{}   {label}", &id[..10], &id[id.len() - 6..])
            };
            lines.push(render::preview(&row, width));
        }
        if index.is_none() && self.selected.is_some() {
            lines.push(
                ui_text!(
                    "Device gone. ↑↓ to reselect.",
                    "设备已离线。按 ↑↓ 重新选择。"
                )
                .into(),
            );
        } else if self.failure {
            lines.push(ui_text!("Multicast unavailable. Use M.", "组播不可用。请按 M。").into());
        } else if all.is_empty() {
            lines
                .push(ui_text!("Looking for devices on your LAN…", "正在局域网内查找设备…").into());
            lines.push(
                ui_text!(
                    "Open /pair on the other device.",
                    "请在另一台设备上打开 /pair。"
                )
                .into(),
            );
        }
        lines.push(if compact {
            ui_text!("M Manual   C Copy invitation", "M 手动   C 复制邀请").into()
        } else {
            ui_text!(
                "M Manual invitation   ·   C Copy invitation",
                "M 手动邀请   ·   C 复制邀请"
            )
            .into()
        });
        lines.push(String::new());
        identity(&mut lines, ui_text!("Your ID", "你的 ID"), local, width);
        let hint = if compact {
            ui_text!("↑↓ Pick   Enter Review   Esc", "↑↓ 选择   Enter 审阅   Esc")
        } else {
            ui_text!(
                "↑↓ Choose   Enter Review   PgDn Your ID   Esc Close",
                "↑↓ 选择   Enter 审阅   PgDn 本机 ID   Esc 关闭"
            )
        };
        (ui_text!("Pair device", "配对设备").into(), lines, hint)
    }
}

impl Live {
    pub(super) fn tick_nearby(&mut self) {
        if let Some(Sheet::Nearby(browser)) = &mut self.sheet {
            let result = browser.tick(&self.dev, &self.fleet);
            if matches!(result, Ok(None)) {
                return;
            }
            if let Some((id, _)) = &browser.approving
                && self.fleet.members.contains_key(id)
            {
                let paired = id.clone();
                self.paired(paired);
            }
            self.sheet = None;
            self.scroll = 0;
            match result {
                Ok(Some(message)) => self.note(message),
                Err(e) => self
                    .failed(e.context(ui_text!("Close or reopen /pair", "关闭或重新打开 /pair"))),
                _ => {}
            }
        }
    }

    pub(super) fn nearby_key(
        &mut self,
        mut browser: Box<Browser>,
        key: event::KeyCode,
        pressed: bool,
        reviewed: bool,
    ) -> Result<()> {
        if key == Esc {
            self.scroll = 0;
            if browser.review {
                browser.review = false;
                self.sheet = Some(Sheet::Nearby(browser));
            }
            return Ok(());
        }
        if browser.approving.is_some() {
            self.sheet = Some(Sheet::Nearby(browser));
            return Ok(());
        }
        let live = browser.selected_live();
        if browser.review {
            match key {
                Char(c @ ('y' | 'Y' | 'n' | 'N')) if pressed && reviewed && live => {
                    let approve = c.eq_ignore_ascii_case(&'y');
                    match browser.selected.as_ref().unwrap() {
                        Choice::Request(req) => {
                            browser.window.as_ref().unwrap().decide(req, approve)?;
                            if approve {
                                browser.approving = Some((req.endpoint.clone(), Instant::now()));
                            } else {
                                self.note(ui_text!(
                                    "Request declined. No membership changed.",
                                    "已拒绝申请。设备组成员未变更。"
                                ));
                                return Ok(());
                            }
                        }
                        Choice::Owner(id, true) if approve => {
                            let route = browser
                                .routes
                                .iter()
                                .find(|r| &r.endpoint == id)
                                .unwrap()
                                .clone();
                            let expires = browser.window.as_ref().unwrap().expires_ms;
                            drop(browser);
                            self.dispatch(Work::JoinNearby(
                                route,
                                expires,
                                Arc::new(Notify::new()),
                            ))?;
                            return Ok(());
                        }
                        _ => {}
                    }
                }
                _ => self.scroll_page(key),
            }
        } else {
            match key {
                Char('m' | 'M' | 'c' | 'C') if pressed => {
                    self.dispatch(if matches!(key, Char('c' | 'C')) {
                        Work::CopyNew
                    } else {
                        Work::Invite(None)
                    })?;
                    return Ok(());
                }
                Up | Down => {
                    let all: Vec<_> = browser.choices().collect();
                    if !all.is_empty() {
                        let at = all
                            .iter()
                            .position(|c| Some(c) == browser.selected.as_ref());
                        let next = if key == Up {
                            (at.unwrap_or(0) + all.len() - 1) % all.len()
                        } else {
                            at.map_or(0, |i| (i + 1) % all.len())
                        };
                        browser.selected = Some(all[next].clone());
                        self.scroll = 0;
                    }
                }
                Char('r' | 'R') if pressed && !browser.requests.is_empty() => {
                    if !live || !matches!(browser.selected, Some(Choice::Request(_))) {
                        browser.selected = Some(Choice::Request(browser.requests[0].clone()));
                    }
                    browser.review = true;
                    self.scroll = 0;
                }
                Enter
                    if pressed
                        && live
                        && (browser.can_join
                            || matches!(browser.selected, Some(Choice::Request(_)))) =>
                {
                    browser.review = true;
                    self.scroll = 0;
                }
                _ => self.scroll_page(key),
            }
        }
        self.sheet = Some(Sheet::Nearby(browser));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn legacy_and_closed_peers_never_start_the_wrong_kind_of_join() -> Result<()> {
        let dir = tempdir()?;
        let mut app = Live::new(Device::open(&dir.path().join("local"))?)?;
        let id = Device::open(&dir.path().join("old"))?.id().to_string();
        let mut old = Browser::new(false);
        old.can_join = true;
        let route = Route {
            endpoint: id.clone(),
            addresses: vec!["192.168.1.7:9000".parse()?],
            nearby_pairing: false,
        };
        old.update(&app.fleet, vec![route.clone(), route]);
        old.selected = Some(Choice::Owner(id, false));
        assert_eq!(old.choices().count(), 1);
        let rows = old.lines(&app.fleet.local, 32).1;
        assert!(
            rows.iter()
                .take(6)
                .any(|r| r.starts_with('›') && r.contains("Invitation only"))
        );
        app.nearby_key(Box::new(old), Enter, true, true)?;
        let Some(Sheet::Nearby(browser)) = app.sheet.take() else {
            panic!()
        };
        assert_eq!(browser.lines(&app.fleet.local, 70).0, "Use an invitation");
        app.nearby_key(browser, Char('y'), true, true)?;
        assert!(app.task.is_none() && app.join_wait.is_none());
        let mut unsupported = Browser::new(true);
        unsupported.tick(&app.dev, &app.fleet)?;
        assert!(unsupported.window.is_none() && unsupported.lookup.is_none());
        let interrupted = connection_error(anyhow::anyhow!("closed by peer"));
        assert!(!interrupted.to_string().contains("declined"));
        Ok(())
    }

    #[test]
    fn reorder_removal_and_pairing_cannot_redirect_an_open_confirmation() -> Result<()> {
        let tmp = tempdir()?;
        let mut app = Live::new(Device::open(&tmp.path().join("local"))?)?;
        let mut fleet = app.fleet.clone();
        let route = |id: &str| Route {
            endpoint: id.to_string(),
            addresses: vec!["192.168.0.1:9000".parse().unwrap()],
            nearby_pairing: true,
        };
        let first = "1".repeat(64);
        let second = "2".repeat(64);
        let mut panel = Box::new(Browser {
            selected: Some(Choice::Owner(second.clone(), true)),
            can_join: true,
            review: true,
            ..Default::default()
        });
        panel.update(
            &fleet,
            vec![route(&second), route(&first), route(&fleet.local)],
        );
        assert!(panel.selected_live());
        assert_eq!(panel.routes.len(), 2);
        assert!(
            panel
                .lines(&fleet.local, 85)
                .1
                .iter()
                .any(|s| s.contains(&second))
        );
        panel.update(&fleet, vec![route(&first)]);
        assert!(!panel.selected_live());
        assert_eq!(panel.selected.as_ref().unwrap().id(), second);
        fleet.members.insert(second.clone(), "peer".into());
        panel.update(&fleet, vec![route(&first), route(&second)]);
        assert!(!panel.selected_live());
        app.nearby_key(panel, Char('y'), true, true)?;
        assert!(app.task.is_none());
        assert!(matches!(app.sheet, Some(Sheet::Nearby(_))));
        Ok(())
    }
}
