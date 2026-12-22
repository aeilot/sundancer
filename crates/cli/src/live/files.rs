//! Receipt-backed results. The entry is fixed at selection time. No path
//! from a model or a peer is used as the destination of a local write.
use super::{
    Answer, Live, Sheet, Work, picker,
    render::{clean, preview},
};
use anyhow::{Context, Result, bail, ensure};
use serde_json::Value;
use std::path::{Path, PathBuf};
use sundancer_beacon::{Device, Dial};
use sundancer_ignition::Store;
use sundancer_runtime::{
    client,
    harness::{Harness, INLINE_LIMIT},
    matrix::Runs,
    pipeline::Pipelines,
    valid_name,
};
use unicode_width::UnicodeWidthStr;

#[derive(Clone)]
enum Origin {
    Task {
        peer: String,
        mission: String,
        task: String,
    },
    Stage {
        id: String,
        stage: String,
    },
    Sample {
        run: String,
        task: String,
    },
}

#[derive(Clone)]
pub(super) struct Entry {
    origin: Origin,
    name: String,
    size: u64,
    digest: String,
}

impl Entry {
    fn label(&self) -> String {
        match &self.origin {
            Origin::Task { mission, task, .. } => format!("{mission} / {task}"),
            Origin::Stage { id, stage } => format!("{id} / {stage}"),
            Origin::Sample { run, task } => format!("{run} / {task}"),
        }
    }

    fn validate(&self) -> Result<()> {
        ensure!(
            valid_name(&self.name)
                && self.digest.len() == 64
                && self.digest.bytes().all(|b| b.is_ascii_hexdigit()),
            ui_text!("invalid output receipt", "输出文件回执无效")
        );
        Ok(())
    }

    async fn read(&self, dev: &Device) -> Result<Option<String>> {
        self.validate()?;
        if self.size > INLINE_LIMIT {
            return Ok(None);
        }
        let data = match &self.origin {
            Origin::Task {
                peer,
                mission,
                task,
            } => {
                let h = Harness::connect(dev, peer, Dial::default()).await?;
                let result = h.read_result(mission, task, &self.name).await;
                h.close().await;
                result?
            }
            Origin::Stage { id, stage } => {
                Pipelines::open(dev.home())?.artifact(id, stage, &self.name)?
            }
            Origin::Sample { run, task } => {
                Runs::open(dev.home())?.result_preview(run, task, &self.name)?
            }
        };
        ensure!(
            data["size"] == self.size && data["digest"] == self.digest,
            ui_text!(
                "result no longer matches this receipt",
                "结果与此回执不再匹配"
            )
        );
        Ok(data["content"]
            .as_str()
            .filter(|_| data["encoding"] == "utf-8")
            .map(String::from))
    }

    fn destination(&self) -> Result<PathBuf> {
        self.validate()?;
        let root = if let Some(path) = std::env::var_os("SUNDANCER_DOWNLOADS") {
            let path = PathBuf::from(path);
            ensure!(
                path.is_absolute(),
                ui_text!(
                    "SUNDANCER_DOWNLOADS must be an absolute directory",
                    "SUNDANCER_DOWNLOADS 必须为绝对目录"
                )
            );
            path
        } else {
            std::env::current_dir()?.join(format!("sundancer-{}", &self.digest[..12]))
        };
        ensure!(
            root.to_str()
                .is_some_and(|s| s.chars().all(sundancer_runtime::review::printable)),
            ui_text!(
                "choose a printable download path",
                "请选择不含控制字符的下载路径"
            )
        );
        Ok(root)
    }

    pub(super) fn confirm(self, app: &mut Live) -> Result<()> {
        let dir = self.destination()?;
        app.scroll = 0;
        app.sheet = Some(Sheet::Confirm(
            ui_text!("Download this result?", "下载此结果吗？").into(),
            vec![
                self.label(),
                ui_format!(
                    "File   {}   ·   {} bytes",
                    "文件   {}   ·   {} 字节",
                    self.name,
                    self.size
                ),
                format!("SHA-256   {}", self.digest),
                ui_format!(
                    "Save to   {}",
                    "保存到   {}",
                    dir.join(&self.name).display()
                ),
                ui_text!(
                    "Verify the bytes before saving. Existing files will not be overwritten.",
                    "保存前会校验文件内容。不会覆盖已有文件。"
                )
                .into(),
            ],
            Work::File(Action::Save(Box::new(self), dir)),
        ));
        Ok(())
    }

    async fn save(&self, dev: &Device, dir: &Path) -> Result<()> {
        self.validate()?;
        let target = dir.join(&self.name);
        ensure!(
            matches!(target.symlink_metadata(),Err(e) if e.kind()==std::io::ErrorKind::NotFound),
            ui_text!(
                "output already exists or is inaccessible; choose another SUNDANCER_DOWNLOADS directory",
                "文件已存在或不可访问，请更换 SUNDANCER_DOWNLOADS 目录"
            )
        );
        match &self.origin {
            Origin::Task {
                peer,
                mission,
                task,
            } => {
                let h = Harness::connect(dev, peer, Dial::default()).await?;
                let reply = h
                    .save_result(mission, task, &self.name, &self.digest, self.size, dir)
                    .await;
                h.close().await;
                reply?;
            }
            Origin::Stage { id, stage } => {
                let db = Pipelines::open(dev.home())?;
                db.export_checked(id, stage, &self.name, Some(&self.digest), dir)?;
            }
            Origin::Sample { run, task } => {
                Runs::open(dev.home())?.save_result(run, task, &self.name, &self.digest, dir)?;
            }
        }
        Ok(())
    }
}

pub(super) enum Action {
    Open(Box<Entry>),
    Save(Box<Entry>, PathBuf),
}
impl Action {
    pub(super) async fn perform(self, dev: &Device) -> Result<Answer> {
        match self {
            Self::Open(entry) => {
                let text = entry.read(dev).await?;
                Ok(Answer::File(Box::new(View::new(*entry, text))))
            }
            Self::Save(entry, dir) => {
                entry.save(dev, &dir).await?;
                Ok(Answer::Page(
                    ui_text!("Download verified", "下载已校验").into(),
                    vec![
                        dir.join(&entry.name).display().to_string(),
                        format!("SHA-256   {}", entry.digest),
                    ],
                ))
            }
        }
    }
}

struct Table {
    rows: Vec<Vec<String>>,
    count: usize,
    columns: usize,
}

impl Table {
    fn parse(data: &str, delimiter: u8) -> Option<Self> {
        let mut reader = csv::ReaderBuilder::new()
            .has_headers(false)
            .delimiter(delimiter)
            .from_reader(data.as_bytes());
        let mut rows = vec![];
        let mut count = 0;
        let mut columns = 0;
        for record in reader.records() {
            let record = record.ok()?;
            columns = record.len();
            if columns > 128 {
                return None;
            }
            count += 1;
            if count <= 200 {
                rows.push(
                    record
                        .iter()
                        .map(|s| clean(&s.replace(['\r', '\n'], " ↵ ")))
                        .collect(),
                );
            }
        }
        (count > 0).then_some(Self {
            rows,
            count,
            columns,
        })
    }

    fn format(&self, start: usize, width: usize) -> Vec<String> {
        let mut cols = vec![];
        let mut remaining = width;
        for i in start..self.columns {
            let max = self
                .rows
                .iter()
                .map(|r| r[i].width())
                .max()
                .unwrap_or(0)
                .clamp(4, 32);
            if remaining < 4 {
                break;
            }
            let space = max.min(remaining);
            cols.push(space);
            remaining = remaining.saturating_sub(space + 3);
        }
        let mut lines = vec![ui_format!(
            "{} records   ·   columns {}–{} / {}",
            "{} 条记录   ·   第 {}–{} 列，共 {} 列",
            self.count,
            start + 1,
            start + cols.len(),
            self.columns
        )];
        for (index, record) in self.rows.iter().enumerate() {
            let fields: Vec<_> = cols
                .iter()
                .enumerate()
                .map(|(i, &w)| {
                    let mut s = preview(&record[start + i], w);
                    s.push_str(&" ".repeat(w.saturating_sub(s.width())));
                    s
                })
                .collect();
            lines.push(fields.join(" │ "));
            if index == 0 {
                lines.push(
                    cols.iter()
                        .map(|n| "─".repeat(*n))
                        .collect::<Vec<_>>()
                        .join("─┼─"),
                );
            }
        }
        if self.count > self.rows.len() {
            lines.push(
                ui_text!(
                    "Showing the first 200 records. Download for all rows.",
                    "仅显示前 200 条记录。可下载完整文件。"
                )
                .into(),
            );
        }
        lines
    }
}

pub(super) struct View {
    pub entry: Entry,
    text: Option<String>,
    table: Option<Table>,
    pretty: Option<String>,
    pub raw: bool,
    column: usize,
}

impl View {
    fn new(entry: Entry, text: Option<String>) -> Self {
        let suffix = entry
            .name
            .rsplit('.')
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase();
        let (mut table, mut pretty) = (None, None);
        if let Some(t) = &text {
            match suffix.as_str() {
                "csv" | "tsv" => {
                    table = Table::parse(t, if suffix == "csv" { b',' } else { b'\t' })
                }
                "json" => {
                    pretty = serde_json::from_str::<Value>(t)
                        .ok()
                        .and_then(|v| serde_json::to_string_pretty(&v).ok())
                }
                _ => {}
            }
        }
        Self {
            entry,
            text,
            table,
            pretty,
            raw: false,
            column: 0,
        }
    }
    pub(super) fn shift(&mut self, right: bool) {
        if let Some(t) = &self.table {
            self.column = if right {
                (self.column + 1).min(t.columns.saturating_sub(1))
            } else {
                self.column.saturating_sub(1)
            };
        }
    }
    pub(super) fn lines(&self, width: usize) -> (String, Vec<String>, &'static str) {
        let file = &self.entry;
        let mut lines = vec![file.label(), format!("SHA-256   {}", file.digest)];
        let Some(raw) = &self.text else {
            lines.push(if file.size > INLINE_LIMIT {
                ui_format!(
                    "{} bytes   ·   over 128 KiB. Verification runs on download.",
                    "{} 字节   ·   超过 128 KiB。下载时校验。",
                    file.size
                )
            } else {
                ui_format!(
                    "Verified   {} bytes   ·   binary file",
                    "已校验   {} 字节   ·   二进制文件",
                    file.size
                )
            });
            return (
                file.name.clone(),
                lines,
                ui_text!("D Download   Esc Close", "D 下载   Esc 关闭"),
            );
        };
        let mode = if self.raw {
            ui_text!("Raw text", "原文")
        } else if self.table.is_some() {
            ui_text!("Table", "表格")
        } else if self.pretty.is_some() {
            "JSON"
        } else {
            ui_text!("Text", "文本")
        };
        lines.push(ui_format!(
            "Verified   {} bytes   ·   {mode}",
            "已校验   {} 字节   ·   {mode}",
            file.size
        ));
        lines.push(String::new());
        if !self.raw
            && let Some(t) = &self.table
        {
            lines.extend(t.format(self.column, width));
        } else {
            let data = if self.raw {
                raw
            } else {
                self.pretty.as_ref().unwrap_or(raw)
            };
            let mut rows = data.lines();
            lines.extend(
                rows.by_ref()
                    .take(1000)
                    .enumerate()
                    .map(|(i, s)| format!("{:>4}  │  {}", i + 1, preview(s, 2048))),
            );
            if rows.next().is_some() {
                lines.push(
                    ui_text!(
                        "Showing first 1000 lines. Download for the full file.",
                        "仅显示前 1000 行。可下载完整文件。"
                    )
                    .into(),
                );
            }
        }
        let hint = if width < 48 {
            ui_text!("D Save   V Raw   ←→   Esc", "D 保存   V 原文   ←→   Esc")
        } else if self.raw {
            ui_text!(
                "V Formatted   D Download   Esc Close",
                "V 格式化   D 下载   Esc 关闭"
            )
        } else if self.table.is_some() {
            ui_text!(
                "←→ Columns   V Raw   D Download   Esc Close",
                "←→ 切换列   V 原文   D 下载   Esc 关闭"
            )
        } else {
            ui_text!(
                "V Raw   D Download   ↑↓ Scroll   Esc Close",
                "V 原文   D 下载   ↑↓ 滚动   Esc 关闭"
            )
        };
        (file.name.clone(), lines, hint)
    }
}

impl Live {
    fn file_list(&mut self, entries: Vec<Entry>, more: Option<(String, u32)>) -> Result<()> {
        if entries.is_empty() {
            self.page(
                ui_text!("Results", "结果"),
                vec![ui_text!("No results collected yet.", "暂未收集到结果。").into()],
            );
        } else {
            let mut menu = picker::Picker::new(ui_text!(
                "Results   /   select to preview",
                "结果   /   选择文件预览"
            ));
            for file in entries {
                file.validate()?;
                menu.add(
                    file.name.clone(),
                    file.label(),
                    ui_format!("{} bytes", "{} 字节", file.size),
                    picker::Action::File(Box::new(file)),
                );
            }
            if let Some((run, offset)) = more {
                menu.add(
                    ui_text!("More results", "更多结果"),
                    ui_text!("See the next 50 files", "查看下 50 个文件"),
                    "→",
                    picker::Action::MoreFiles(run, offset),
                );
            }
            self.sheet = Some(Sheet::Picker(menu));
        }
        Ok(())
    }

    pub(super) fn sample_files(&mut self, run: &str, offset: u32) -> Result<()> {
        let mut page = Runs::open(self.dev.home())?.result_page(run, offset)?;
        let more = (page.len() > 50).then_some((run.to_owned(), offset.saturating_add(50)));
        page.truncate(50);
        let entries = page
            .into_iter()
            .map(|(task, a)| Entry {
                origin: Origin::Sample {
                    run: run.into(),
                    task,
                },
                name: a.name,
                digest: a.digest,
                size: a.size,
            })
            .collect();
        self.file_list(entries, more)
    }

    pub(super) fn task_files(&mut self) -> Result<()> {
        let t = self
            .direct
            .as_ref()
            .context(ui_text!("no direct task selected", "尚未选择任务"))?;
        let origin = Origin::Task {
            peer: t.field("device").into(),
            mission: t.field("mission").into(),
            task: t.field("task").into(),
        };
        let entries = client::artifacts(&t.receipt)?
            .into_iter()
            .map(|a| Entry {
                origin: origin.clone(),
                name: a.name,
                digest: a.digest,
                size: a.size,
            })
            .collect();
        self.file_list(entries, None)
    }

    pub(super) fn stage_files(&mut self, id: &str, selected: Option<(&str, &str)>) -> Result<()> {
        let p = Pipelines::open(self.dev.home())?.get(id)?;
        let mut entries = vec![];
        for (stage, progress) in p.stages {
            if progress.state != sundancer_runtime::pipeline::Phase::Succeeded {
                continue;
            }
            let Some(r) = progress.attempts.last().and_then(|a| a.receipt.as_ref()) else {
                continue;
            };
            if !r["artifacts"].is_array() {
                continue;
            }
            for a in client::artifacts(r)? {
                let file = Entry {
                    origin: Origin::Stage {
                        id: id.into(),
                        stage: stage.clone(),
                    },
                    name: a.name,
                    digest: a.digest,
                    size: a.size,
                };
                if selected == Some((&stage, &file.name)) {
                    return self.dispatch(Work::File(Action::Open(Box::new(file))));
                }
                entries.push(file);
            }
        }
        ensure!(
            selected.is_none(),
            ui_text!("not a collected pipeline output", "未收集到该流水线输出")
        );
        self.file_list(entries, None)
    }

    pub(super) fn results(&mut self, args: &str) -> Result<()> {
        let words: Vec<_> = args.split_whitespace().collect();
        match words.as_slice() {
            ["task"] => self.task_files(),
            ["run", id] => self.sample_files(id, 0),
            ["pipeline", id] | [id] => self.stage_files(id, None),
            [] if self.thread.is_some() => {
                let mut entries = vec![];
                for p in Pipelines::open(self.dev.home())?.list(self.thread.as_deref(), 20)? {
                    let id = p["id"]
                        .as_str()
                        .context(ui_text!("missing pipeline", "缺少流水线"))?;
                    for a in p["artifacts"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .take(512 - entries.len())
                    {
                        entries.push(Entry {
                            origin: Origin::Stage {
                                id: id.into(),
                                stage: a["stage"]
                                    .as_str()
                                    .context(ui_text!("missing stage", "缺少阶段"))?
                                    .into(),
                            },
                            name: a["name"]
                                .as_str()
                                .context(ui_text!("missing file", "缺少文件"))?
                                .into(),
                            digest: a["digest"]
                                .as_str()
                                .context(ui_text!("missing digest", "缺少摘要"))?
                                .into(),
                            size: a["size"]
                                .as_u64()
                                .context(ui_text!("missing file size", "缺少文件大小"))?,
                        });
                    }
                }
                self.file_list(entries, None)
            }
            [] if self
                .direct
                .as_ref()
                .is_some_and(|t| t.first_output().is_some()) =>
            {
                self.task_files()
            }
            [] if let Some(run) = self.current.clone() => self.sample_files(&run, 0),
            _ => bail!(ui_text!(
                "use /results ID, /results run ID or /results task",
                "用法 /results ID、/results run ID 或 /results task"
            )),
        }
    }

    pub(super) fn logs(&mut self, args: &str) -> Result<()> {
        let words: Vec<_> = args.split_whitespace().collect();
        let (id, stderr) = match words.as_slice() {
            [id] => (*id, false),
            [id, "--stderr"] => (*id, true),
            _ => bail!(ui_text!(
                "use /logs JOB [--stderr], see /jobs",
                "用法 /logs JOB [--stderr]，可在 /jobs 中查看作业"
            )),
        };
        let mut bytes = vec![];
        let skipped =
            Store::open(self.dev.home())?.log_tail(id, stderr, Some(32 * 1024), &mut bytes)?;
        let mut lines = vec![ui_format!(
            "{}   ·   {skipped} earlier bytes omitted",
            "{}   ·   已省略前 {skipped} 字节",
            if stderr { "stderr" } else { "stdout" }
        )];
        lines.extend(String::from_utf8_lossy(&bytes).lines().map(String::from));
        self.page(
            &ui_format!("Local log   /   {id}", "本机日志   /   {id}"),
            lines,
        );
        self.scroll = usize::MAX;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(name: &str) -> Entry {
        Entry {
            origin: Origin::Sample {
                run: "sample".into(),
                task: "row".into(),
            },
            name: name.into(),
            size: 42,
            digest: "a".repeat(64),
        }
    }

    #[test]
    fn csv_keeps_quoted_values_and_limits_rows_and_column_width() {
        let sample = "标签,description,result\n\"one, two\",\"a\nb\",42\n";
        let mut view = View::new(item("table.CSV"), Some(sample.into()));
        let page = view.lines(65).1.join("\n");
        assert!(page.contains("one, two") && page.contains("a ↵ b"));
        for _ in 0..8 {
            view.shift(true);
        }
        let narrow = view.lines(30).1.join("\n");
        assert!(narrow.contains("result") && !narrow.contains("description"));
        view.raw = true;
        assert!(view.lines(30).1.join("\n").contains("\"one, two\""));
        let data = "中文\tone\ttwo\n".repeat(211);
        let table = Table::parse(&data, b'\t').unwrap();
        assert_eq!(table.count, 211);
        assert_eq!(table.rows.len(), 200);
        assert!(
            table
                .format(0, 12)
                .iter()
                .skip(1)
                .take(200)
                .all(|line| line.width() <= 12)
        );
        assert!(Table::parse("a,b\none\n", b',').is_none());
        assert!(Table::parse(&"a,".repeat(128), b',').is_none());
    }

    #[test]
    fn raw_json_stays_available_and_unread_bytes_are_never_claimed_as_verified() {
        let raw = r#"{"k":2,"a":1}"#;
        let mut view = View::new(item("output.json"), Some(raw.into()));
        assert!(view.lines(70).1.join("\n").contains("\"k\": 2"));
        view.raw = true;
        assert!(view.lines(70).1.join("\n").contains(raw));
        let mut file = item("large.bin");
        file.size = INLINE_LIMIT + 1;
        let lines = View::new(file, None).lines(50).1.join("\n");
        assert!(!lines.contains("Verified") && lines.contains("128 KiB"));
        assert!(item("../other").validate().is_err());
    }
}
