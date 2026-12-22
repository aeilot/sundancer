//! Device labels are local conveniences. Always dial and authorize the resolved ID.
use anyhow::{Context, Result, ensure};
use std::{collections::BTreeMap, fs};
use sundancer_beacon::Device;

#[derive(Clone, Default)]
pub(crate) struct Fleet {
    pub(crate) local: String,
    pub(crate) members: BTreeMap<String, String>,
}

impl Fleet {
    pub(crate) fn read(dev: &Device) -> Result<Self> {
        let path = dev.home().join("runtime/names.json");
        let aliases: BTreeMap<String, String> = if path.try_exists()? {
            serde_json::from_slice(&fs::read(path)?)?
        } else {
            BTreeMap::new()
        };
        let local = dev.id().to_string();
        let members = dev
            .roster()?
            .members
            .into_keys()
            .map(|id| {
                let name = aliases.get(&id).cloned().unwrap_or_else(|| {
                    if id == local {
                        "local".into()
                    } else {
                        id[..8].into()
                    }
                });
                (id, name)
            })
            .collect();
        Ok(Self { local, members })
    }
    pub(crate) fn label(&self, id: &str) -> String {
        self.members
            .get(id)
            .cloned()
            .unwrap_or_else(|| id.chars().take(8).collect())
    }
    pub(crate) fn resolve(&self, name: &str) -> Result<String> {
        let name = name.trim_start_matches('@');
        if name == "local" {
            return Ok(self.local.clone());
        }
        let matches: Vec<_> = self
            .members
            .iter()
            .filter(|(id, alias)| {
                alias.as_str() == name || (name.len() >= 8 && id.starts_with(name))
            })
            .collect();
        ensure!(
            matches.len() == 1,
            ui_format!(
                "unknown or ambiguous device @{name}, see /fleet",
                "设备 @{name} 不存在或名称有歧义，请查看 /fleet"
            )
        );
        Ok(matches[0].0.clone())
    }
    pub(crate) fn rename(&self, dev: &Device, args: &str) -> Result<()> {
        let (key, name) = args.split_once(' ').context(ui_text!(
            "use /name @device arch",
            "用法 /name @device arch"
        ))?;
        let id = self.resolve(key)?;
        ensure!(
            sundancer_runtime::valid_id(name)
                && name.len() <= 22
                && !matches!(name, "codex" | "claude" | "local")
                && !name.starts_with("mission-")
                && !self.members.values().any(|s| s == name)
                && (name.len() < 8
                    || !self
                        .members
                        .keys()
                        .any(|other| other != &id && other.starts_with(name))),
            ui_text!("choose a unique short name", "请选择不重复的短名称")
        );
        let mut aliases = self.members.clone();
        aliases.insert(id, name.to_owned());
        let temp = dev
            .home()
            .join(format!("runtime/names-{}.tmp", std::process::id()));
        fs::write(&temp, serde_json::to_vec(&aliases)?)?;
        fs::rename(temp, dev.home().join("runtime/names.json"))?;
        Ok(())
    }
}
