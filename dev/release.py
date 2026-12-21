"""Check the three release kits and assemble local assets for a GitHub draft."""
import argparse
import hashlib
from pathlib import Path
import re
import shutil
import tarfile

from install import checksum
from package import FILES, ROOT

LABELS = ("macos-arm64", "linux-arm64", "linux-x86_64")


def checked(archive, label):
    expected = checksum(archive.with_name("SHA256SUMS"), archive.name)
    digest = hashlib.sha256(archive.read_bytes()).hexdigest()
    if digest != expected:
        raise ValueError(f"Checksum mismatch for {archive}")
    root = archive.name[:-7] + "/"
    with tarfile.open(archive, "r:gz") as bundle:
        names = sorted(root + name for name in ["sundancer", *FILES])
        if sorted(bundle.getnames()) != names or any(not item.isfile() for item in bundle):
            raise ValueError(f"Unexpected archive contents in {archive}")
        for name, path in FILES.items():
            if bundle.extractfile(root + name).read() != (ROOT / path).read_bytes():
                raise ValueError(f"Stale {path} in {archive}")
        info = bundle.getmember(root + "sundancer")
        if info.mode != 0o755 or not info.size:
            raise ValueError(f"Missing executable in {archive}")
        binary = bundle.extractfile(info).read()
        if label == "macos-arm64":
            matches = binary.startswith(bytes.fromhex("cffaedfe0c000001"))
        else:
            machine = {"linux-arm64": 183, "linux-x86_64": 62}[label]
            matches = binary.startswith(b"\x7fELF\x02\x01") and int.from_bytes(binary[18:20], "little") == machine
        if not matches:
            raise ValueError(f"Wrong executable architecture for {archive}")
        if any(str(path).encode() in binary for path in [Path.home(), ROOT] if path != path.parent):
            raise ValueError(f"Local build paths found in {archive}")
    return digest


def formula(version, sums):
    base = f"https://github.com/aeilot/sundancer/releases/download/v{version}/sundancer-{version}"
    return f'''class Sundancer < Formula
  desc "Distributed agent harness for machines you own"
  homepage "https://github.com/aeilot/sundancer"
  platform = if OS.mac?
    "macos-arm64"
  elsif Hardware::CPU.arm?
    "linux-arm64"
  else
    "linux-x86_64"
  end
  url "{base}-#{{platform}}.tar.gz"
  version "{version}"
  sha256({{
    "macos-arm64"  => "{sums["macos-arm64"]}",
    "linux-arm64"  => "{sums["linux-arm64"]}",
    "linux-x86_64" => "{sums["linux-x86_64"]}",
  }}.fetch(platform))
  license "MIT"

  on_macos do
    depends_on arch: :arm
  end

  def install
    bin.install "sundancer"
    doc.install "README.md", "LICENSE"
    pkgshare.install "examples", "dev"
  end

  test do
    assert_equal "sundancer #{{version}}", shell_output("#{{bin}}/sundancer --version").strip
  end
end
'''


def assemble(src, out, tag):
    if not re.fullmatch(r"v\d+\.\d+\.\d+", tag):
        raise ValueError("Expected a version tag such as v1.2.0")
    version = tag[1:]
    archives = {}
    sums = {}
    for label in LABELS:
        name = f"sundancer-{version}-{label}.tar.gz"
        candidates = list(src.rglob(name))
        if len(candidates) != 1:
            raise ValueError(f"Expected one {name} in {src}")
        archive = candidates[0]
        sums[label] = checked(archive, label)
        archives[archive.name] = archive
    out.mkdir(parents=True, exist_ok=False)
    for name, archive in archives.items():
        shutil.copyfile(archive, out / name)
    shutil.copyfile(ROOT / "dev/install.py", out / "install.py")
    (out / "sundancer.rb").write_text(formula(version, sums), encoding="utf-8")
    assets = sorted(out.iterdir())
    with (out / "SHA256SUMS").open("x", encoding="ascii") as output:
        for asset in assets:
            digest = hashlib.sha256(asset.read_bytes()).hexdigest()
            if asset.name in archives and digest != checksum(
                    archives[asset.name].with_name("SHA256SUMS"), asset.name):
                raise ValueError(f"File changed during assembly: {asset}")
            output.write(f"{digest}  {asset.name}\n")
    print(f"Verified {len(archives)} archives and generated the installer manifest and formula in {out}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--input", type=Path, required=True, help="Kits, each beside its build manifest")
    parser.add_argument("--out", type=Path, required=True, help="New staging directory")
    parser.add_argument("--tag", required=True)
    options = parser.parse_args()
    try:
        assemble(options.input, options.out, options.tag)
    except (OSError, ValueError, tarfile.TarError) as error:
        parser.error(str(error))
