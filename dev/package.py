"""Build Sundancer archives and a local installer from the current checkout."""
import argparse
import gzip
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import tarfile
import tempfile

ROOT = Path(__file__).resolve().parents[1]
LINUX = ("x86_64-unknown-linux-musl", "aarch64-unknown-linux-musl")
LABELS = {
    "aarch64-apple-darwin": "macos-arm64",
    "x86_64-apple-darwin": "macos-x86_64",
    "aarch64-unknown-linux-gnu": "linux-arm64-gnu",
    "x86_64-unknown-linux-gnu": "linux-x86_64-gnu",
    "aarch64-unknown-linux-musl": "linux-arm64",
    "x86_64-unknown-linux-musl": "linux-x86_64",
}
# Only these public sources and the Sundancer executable go in the archive.
FILES = {
    "LICENSE": "LICENSE",
    "README.md": "docs/quick-start.md",
    "examples/agent.py": "examples/agent.py",
    "examples/cluster.py": "examples/cluster.py",
    "examples/cluster.sh": "examples/cluster.sh",
    "examples/cluster-check.json": "examples/cluster-check.json",
    "examples/cluster.json": "examples/cluster.json",
    "examples/ci.sh": "examples/ci.sh",
    "examples/ci-python.sh": "examples/ci-python.sh",
    "examples/ci-tests.sh": "examples/ci-tests.sh",
    "examples/daily.py": "examples/daily.py",
    "examples/retrieval.py": "examples/retrieval.py",
    "examples/pipeline.json": "examples/pipeline.json",
    "examples/file-flow.json": "examples/file-flow.json",
    "examples/file-flow.sh": "examples/file-flow.sh",
    "examples/check.sh": "examples/check.sh",
    "examples/squares.sh": "examples/squares.sh",
    "examples/throughput.sh": "examples/throughput.sh",
    "examples/accelerator.py": "examples/accelerator.py",
    "dev/m6/accelerator.py": "dev/m6/accelerator.py",
}


def build_environment():
    env = dict(os.environ, CARGO_PROFILE_RELEASE_STRIP="symbols")
    # Stripping symbols still leaves Rust panic locations in the executable.
    # Use encoded flags so a checkout or home with spaces stays a single path.
    flags = env.get("CARGO_ENCODED_RUSTFLAGS")
    if flags is None:
        flags = "\x1f".join(env.get("RUSTFLAGS", "").split())
    paths = [(Path.home(), "/build/home"), (ROOT, "/build/sundancer")]
    for key in ("CARGO_HOME", "RUSTUP_HOME"):
        if env.get(key):
            paths.append((Path(env[key]).resolve(), f"/build/{key.lower()}"))
    remaps = [f"--remap-path-prefix={path}={label}" for path, label in paths
              if path != path.parent]
    env["CARGO_ENCODED_RUSTFLAGS"] = "\x1f".join(filter(None, [flags, *remaps]))
    return env


def build(target, host):
    env = build_environment()
    cmd = ["cargo", "build", "--locked", "--release", "-p", "sundancer-cli",
           "--bin", "sundancer", "--message-format=json-render-diagnostics"]
    if target != host:
        cmd.extend(["--target", target])
        arch = target.split("-")[0]
        cc = arch + "-linux-musl-gcc"
        key = target.replace("-", "_")
        env.setdefault("CC_" + key, cc)
        env.setdefault("CARGO_TARGET_" + key.upper() + "_LINKER", cc)
    messages = subprocess.check_output(cmd, cwd=ROOT, text=True, env=env).splitlines()
    for message in map(json.loads, messages):
        if message["reason"] == "compiler-artifact" and message["target"]["name"] == "sundancer":
            if message.get("executable"):
                return Path(message["executable"])
    raise SystemExit(f"Cargo did not emit a Sundancer executable for {target}")


def notarize(binary, staging, identity, profile):
    # This opt-in path signs only the staged copy. Credentials are read by
    # notarytool from a preconfigured Keychain profile.
    copy = staging / "sundancer"
    shutil.copy2(binary, copy)
    subprocess.run(["codesign", "--force", "--timestamp", "--options", "runtime",
                    "--identifier", "com.aeilot.sundancer", "--sign", identity, copy], check=True)
    subprocess.run(["codesign", "--verify", "--strict", copy], check=True)
    upload = staging / "sundancer.zip"
    subprocess.run(["ditto", "-c", "-k", "--keepParent", copy, upload], check=True)
    response = json.loads(subprocess.check_output([
        "xcrun", "notarytool", "submit", upload, "--keychain-profile", profile,
        "--wait", "--output-format", "json"]))
    if response.get("status") != "Accepted":
        raise SystemExit(f"Notarization failed for submission {response.get('id')}")
    print("Apple accepted submission", response["id"])
    subprocess.run(["spctl", "--assess", "--type", "execute", "--verbose", copy], check=True)
    return copy


def package(out, name, binary):
    path = out / (name + ".tar.gz")
    with path.open("xb") as file, gzip.GzipFile(filename="", mode="wb", fileobj=file,
                                               mtime=0, compresslevel=6) as compressed:
        with tarfile.open(mode="w", fileobj=compressed, format=tarfile.USTAR_FORMAT) as archive:
            for label, source in {"sundancer": binary, **FILES}.items():
                source = ROOT / source
                info = tarfile.TarInfo(name + "/" + label)
                info.mode = 0o755 if label == "sundancer" else 0o644
                info.size = source.stat().st_size
                with source.open("rb") as stream:
                    archive.addfile(info, stream)
    print(path)
    return hashlib.sha256(path.read_bytes()).hexdigest() + "  " + path.name + "\n"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--target", action="append", choices=["native", *LINUX],
                        help="Repeat to include other architectures. Defaults to native.")
    parser.add_argument("--out", type=Path, default=ROOT / "target/packages",
                        help="New directory for the archives and SHA256SUMS")
    parser.add_argument("--signing-identity", help="Developer ID Application identity for the Mac build")
    parser.add_argument("--notary-profile", help="Submit the signed Mac build to Apple with this Keychain profile")
    args = parser.parse_args()
    if args.out.exists():
        parser.error("Choose a new output directory")
    lines = subprocess.check_output(["rustc", "-vV"], text=True).splitlines()
    host, = (line[6:] for line in lines if line.startswith("host: "))
    targets = dict.fromkeys(host if t == "native" else t for t in args.target or ["native"])
    if bool(args.signing_identity) != bool(args.notary_profile):
        parser.error("Provide both --signing-identity and --notary-profile for Apple distribution")
    if args.signing_identity and (host not in targets or not host.endswith("-apple-darwin")):
        parser.error("Apple distribution requires a native macOS build")
    metadata = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--locked", "--no-deps", "--format-version", "1"], cwd=ROOT))
    version, = (p["version"] for p in metadata["packages"] if p["name"] == "sundancer-cli")
    binaries = {t: build(t, host) for t in targets}
    args.out.mkdir(parents=True, exist_ok=False)
    with tempfile.TemporaryDirectory(prefix="sundancer-package-") as tmp:
        if args.signing_identity:
            binaries[host] = notarize(binaries[host], Path(tmp), args.signing_identity, args.notary_profile)
        with (args.out / "SHA256SUMS").open("x", encoding="ascii") as sums:
            for target, binary in binaries.items():
                name = f"sundancer-{version}-{LABELS.get(target, target)}"
                sums.write(package(args.out, name, binary))
            installer = args.out / "install.py"
            shutil.copyfile(ROOT / "dev/install.py", installer)
            sums.write(hashlib.sha256(installer.read_bytes()).hexdigest() + "  install.py\n")


if __name__ == "__main__":
    main()
