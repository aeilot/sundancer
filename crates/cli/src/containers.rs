//! Local execution preferences. Remote requests cannot set Docker targets.
use anyhow::Result;
use sundancer_runtime::execution::{
    Target,
    docker::{self, Kind},
    microvm,
};

#[derive(clap::Args, Default)]
pub struct RuntimeSelection {
    /// Use a local Linux image. Every attempt starts a fresh, offline container.
    #[arg(long, conflicts_with = "docker_container")]
    docker_image: Option<String>,
    /// Execute in this trusted running container with its mounts and network.
    #[arg(long)]
    docker_container: Option<String>,
    /// Experimental BoxLite backend. Use a local, single-platform OCI image directory.
    #[arg(long, value_name = "OCI_DIR", conflicts_with_all = ["docker_image","docker_container"])]
    pub microvm: Option<std::path::PathBuf>,
}

impl RuntimeSelection {
    pub fn resolve(self, fallback: Option<Target>) -> Result<Option<Target>> {
        if let Some(path) = self.microvm {
            return Ok(Some(Target::Microvm(microvm::Target::resolve(&path)?)));
        }
        if let Some(image) = self.docker_image {
            return Ok(Some(Target::Docker(docker::Target::resolve(
                Kind::Image,
                &image,
            )?)));
        }
        if let Some(name) = self.docker_container {
            return Ok(Some(Target::Docker(docker::Target::resolve(
                Kind::Container,
                &name,
            )?)));
        }
        Ok(fallback)
    }
}

pub fn warning(target: Option<&Target>) -> &'static str {
    match target {
        Some(Target::Microvm(_)) => ui_text!(
            "Experimental BoxLite microVM. Fresh Linux guest, offline, 1 vCPU, 256 MiB. Trust the local OCI image."
        ),
        None => ui_text!("Native process with your file and network permissions. No OS sandbox."),
        Some(Target::Docker(docker::Target {
            kind: Kind::Image, ..
        })) => ui_text!(
            "Docker image. Fresh container per attempt, offline, no host mounts, UID 65534."
        ),
        Some(Target::Docker(docker::Target {
            kind: Kind::Container,
            ..
        })) => ui_text!(
            "Running container. Shares its files, mounts, processes and network. Only use a trusted container."
        ),
    }
}

pub fn execution(backend: &str) -> String {
    if backend.starts_with("boxlite/") {
        ui_format!(
            "Execution   {backend}   ·   offline microVM",
            backend = backend,
        )
    } else if backend.starts_with("docker-image/") {
        ui_format!(
            "Execution   {backend}   ·   fresh offline container",
            backend = backend,
        )
    } else if backend.starts_with("docker-container/") {
        ui_format!(
            "Execution   {backend}   ·   shared files and network",
            backend = backend,
        )
    } else {
        ui_format!("Execution   {backend}   ·   no sandbox", backend = backend,)
    }
}
