"""Build the Apple Silicon app with a verified kit CLI and test the final ZIP."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]


def package(cli, out):
    if out.exists():
        raise FileExistsError(f"Choose a new destination: {out}")
    metadata = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--locked", "--no-deps", "--format-version", "1"], cwd=ROOT))
    version, = (p["version"] for p in metadata["packages"] if p["name"] == "sundancer-cli")
    expected = f"sundancer {version}"
    if subprocess.check_output([cli, "--version"], text=True).strip() != expected:
        raise ValueError(f"The native release kit must contain {expected}")
    out.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="sundancer-app-", dir=out.parent) as tmp:
        stage = Path(tmp)
        products = stage / "derived/Build/Products/Release"
        subprocess.run([
            "xcodebuild", "-quiet", "-project", ROOT / "apps/macos/Sundancer.xcodeproj",
            "-scheme", "Sundancer", "-configuration", "Release", "-destination", "generic/platform=macOS",
            "-derivedDataPath", stage / "derived", "ARCHS=arm64", f"SUNDANCER_RELEASE_CLI={cli}", "build"
        ], check=True, cwd=ROOT)
        files = stage / "files"
        files.mkdir()
        archive = files / "Sundancer-macos-arm64.zip"
        subprocess.run(["ditto", "-c", "-k", "--keepParent", products / "Sundancer.app", archive], check=True)
        subprocess.run(["ditto", "-x", "-k", archive, stage / "check"], check=True)
        app = stage / "check/Sundancer.app"
        helper = app / "Contents/Helpers/sundancer"
        subprocess.run(["codesign", "--verify", "--deep", "--strict", app], check=True)
        if helper.read_bytes() != cli.read_bytes():
            raise ValueError("The ZIP contains a different helper from the native release kit")
        for command in ("cluster", "pool", "personal"):
            subprocess.run([helper, command, "--help"], check=True, stdout=subprocess.DEVNULL)
        # Use the extracted helper for both the Swift client and the test worker.
        env = dict(os.environ, SUNDANCER_BIN=str(helper), SUNDANCER_NATIVE_BIN=str(helper))
        subprocess.run([sys.executable, "-B", ROOT / "dev/v1/macos.py"], check=True, env=env, cwd=ROOT)
        digest = hashlib.sha256(archive.read_bytes()).hexdigest()
        (files / "MACOS.sha256").write_text(f"{digest}  {archive.name}\n", encoding="ascii")
        files.rename(out)
        print(f"Verified {archive.name} with the matching {expected} helper.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cli", required=True, type=Path, help="Executable installed from the native kit")
    parser.add_argument("--out", required=True, type=Path)
    args = parser.parse_args()
    if not __debug__:
        parser.error("Enable Python assertions for workflow tests")
    package(args.cli.resolve(strict=True), args.out.resolve())
