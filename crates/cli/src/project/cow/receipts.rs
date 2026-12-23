//! A verified artifact is still worker input. Check the full edit contract
//! and every before/after digest against the controller's pinned base.
use super::*;

#[derive(Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Identity {
    sha256: String,
    executable: bool,
}

fn identity(version: &Option<TextFile>) -> Option<Identity> {
    version.as_ref().map(|file| Identity {
        sha256: ci::digest(file.text.as_bytes()),
        executable: file.executable,
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EditResult {
    // Null describes a creation or deletion. An omitted field is malformed.
    #[serde(deserialize_with = "Option::deserialize")]
    before: Option<Identity>,
    #[serde(deserialize_with = "Option::deserialize")]
    after: Option<TextFile>,
    #[serde(deserialize_with = "Option::deserialize")]
    digest: Option<Identity>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct GitReceipt {
    base: String,
    tree: String,
    commit: String,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Storage {
    clone: u32,
    copy: u32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Patch {
    schema: u8,
    baseline: String,
    device: String,
    task: String,
    mode: Mode,
    storage: Storage,
    git: Option<GitReceipt>,
    changes: BTreeMap<String, EditResult>,
}

impl Patch {
    fn validate(
        self,
        origin: &Origin,
        base: &Versions,
        alias: &str,
        task: &Value,
        file_count: usize,
    ) -> Result<Versions> {
        ensure!(
            self.schema == 1
                && self.baseline == origin.baseline
                && self.mode == origin.mode
                && self.device == alias
                && task == &self.task,
            "wrong workspace, task or worker in patch"
        );
        ensure!(
            self.git.as_ref().map(|g| &g.base) == origin.git.as_ref().map(|g| &g.base),
            "missing or unexpected worker Git baseline"
        );
        ensure!(
            u64::from(self.storage.clone) + u64::from(self.storage.copy) == file_count as u64,
            "worker file count differs from the approved snapshot"
        );
        let mut changes = Versions::new();
        for (path, change) in self.changes {
            let prior = base
                .get(&path)
                .context("worker returned an undeclared edit")?;
            ensure!(
                change.before == identity(prior)
                    && change.digest == identity(&change.after)
                    && change.after != *prior,
                "edit digest or base mismatch at {path}"
            );
            if let Some(file) = &change.after {
                ensure!(
                    file.text.len() <= MAX_TEXT && !file.text.contains('\0'),
                    "invalid text at {path}"
                );
            }
            changes.insert(path, change.after);
        }
        Ok(changes)
    }
}

pub(super) struct Collected {
    pub base: Versions,
    pub snapshot: Snapshot,
    pub patches: BTreeMap<String, Versions>,
    pub workers: Value,
}

impl Saved {
    pub(super) fn collect(&self, dev: &Device) -> Result<Collected> {
        let origin = &self.session.origin;
        ensure!(!origin.is_test(), "tests do not produce edit sets");
        let mut report = self.verified(dev)?;
        let snapshot = origin.config.policy(origin.baseline.clone()).verify(dev)?;
        let base = prepare::baseline(dev, &snapshot, &origin.edit)?;
        let db = Pipelines::open(dev.home())?;
        let mut patches = BTreeMap::new();
        let run = self.rec.run.as_ref().context("missing edit run")?;
        for (i, target) in self.rec.targets.iter().enumerate() {
            let worker = &mut report["workers"][i];
            let stage = worker["stage"]
                .as_str()
                .context("missing worker stage")?
                .to_owned();
            let artifact = db.artifact(&run.id, &stage, "cow.json")?;
            let text = artifact["content"]
                .as_str()
                .context("expected UTF-8 changes")?;
            let patch: Patch = wire::decode(text.as_bytes()).context("invalid edit response")?;
            worker["storage"] = json!(patch.storage);
            if let Some(git) = &patch.git {
                worker["git"] = json!(git);
            }
            // The CI runner is outside project/ and never materialized.
            let changes = patch.validate(
                origin,
                &base,
                &target.alias,
                &worker["task"],
                snapshot.entries.len() - 1,
            )?;
            if let Some(task) = origin.assignment(&target.request.worker) {
                let artifact = db.artifact(&run.id, &stage, SESSION)?;
                worker["session"] = self.receipt(i, task, &worker["task"], &artifact["content"])?;
            }
            worker["changed"] = json!(changes.keys().collect::<Vec<_>>());
            ensure!(
                patches.insert(target.alias.clone(), changes).is_none(),
                "ambiguous worker alias"
            );
        }
        Ok(Collected {
            base,
            snapshot,
            patches,
            workers: report["workers"].take(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deletion_requires_explicit_nulls() {
        let deletion = json!({"before":{"sha256":"test","executable":false},
            "after":null,"digest":null});
        assert!(serde_json::from_value::<EditResult>(deletion.clone()).is_ok());
        for field in ["before", "after", "digest"] {
            let mut partial = deletion.clone();
            partial.as_object_mut().unwrap().remove(field);
            assert!(serde_json::from_value::<EditResult>(partial).is_err());
        }
    }
}
