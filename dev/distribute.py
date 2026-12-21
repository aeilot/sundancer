"""Repackage a verified Sundancer release without compiling or publishing anything."""
import argparse
import hashlib
import json
from pathlib import Path
import shutil
import struct
import subprocess
import tarfile
import tempfile

from install import checksum
from package import FILES, ROOT
from release import LABELS, assemble

HOME = "https://github.com/aeilot/sundancer"
DESCRIPTION = "Distributed agent harness for machines you own"
TEMPLATES = ROOT / "dev/packaging"
LINUX = {"x86_64": ("amd64", "x86_64"), "arm64": ("arm64", "aarch64")}


def unpack(release, stage, tag):
    # Work from a private verified copy. Do not extract arbitrary tar members.
    kits = stage / "kits"
    assemble(release, kits, tag)
    for path in kits.iterdir():
        if path.read_bytes() != (release / path.name).read_bytes():
            raise ValueError(f"Release differs from the tagged checkout: {path.name}")
    for label in LABELS:
        name = f"sundancer-{tag[1:]}-{label}"
        with tarfile.open(kits / f"{name}.tar.gz") as archive:
            for member in ["sundancer", *FILES]:
                dest = stage / label / member
                dest.parent.mkdir(parents=True, exist_ok=True)
                with archive.extractfile(f"{name}/{member}") as src, dest.open("xb") as out:
                    shutil.copyfileobj(src, out)
                dest.chmod(0o755 if member == "sundancer" else 0o644)


def linux_packages(stage, out, version, nfpm):
    destinations = {
        "sundancer": "/usr/bin/sundancer",
        "LICENSE": "/usr/share/licenses/sundancer/LICENSE",
        "README.md": "/usr/share/doc/sundancer/README.md",
    }
    contents = [
        {"src": key, "dst": destinations.get(key, f"/usr/share/sundancer/{key}"),
         "file_info": {"mode": 0o755 if key == "sundancer" else 0o644}}
        for key in ["sundancer", *FILES]
    ]
    contents.append({"src": "LICENSE", "dst": "/usr/share/doc/sundancer/copyright",
                     "packager": "deb", "file_info": {"mode": 0o644}})
    for cpu, (deb, arch) in LINUX.items():
        root = stage / f"linux-{cpu}"
        config = dict(name="sundancer", version=version, release="1", arch=deb, platform="linux",
                      maintainer="Sundancer contributors <aeilot@users.noreply.github.com>",
                      homepage=HOME, license="MIT", description=DESCRIPTION, contents=contents)
        # JSON also parses as YAML and keeps paths and version strings quoted.
        (root / "nfpm.yaml").write_text(json.dumps(config), encoding="utf-8")
        for kind, name in [
            ("deb", f"sundancer_{version}-1_{deb}.deb"),
            ("rpm", f"sundancer-{version}-1.{arch}.rpm"),
            ("archlinux", f"sundancer-{version}-1-{arch}.pkg.tar.zst"),
        ]:
            subprocess.run([nfpm, "package", "--packager", kind, "--target", out / name],
                           cwd=root, check=True)


def arch_recipe(stage, version):
    recipe = (TEMPLATES / "PKGBUILD.in").read_text().replace("@VERSION@", version)
    for cpu in LINUX:
        digest = checksum(stage / "kits/SHA256SUMS", f"sundancer-{version}-linux-{cpu}.tar.gz")
        recipe = recipe.replace(f"@{cpu.upper()}@", digest)
    return recipe


def npm_package(stage, out, version):
    root = stage / "npm"
    (root / "native").mkdir(parents=True)
    metadata = {
        "name": "sundancer", "version": version, "description": DESCRIPTION,
        "license": "MIT", "homepage": HOME, "repository": {"type": "git", "url": f"git+{HOME}.git"},
        "bin": {"sundancer": "./sundancer.sh"}, "os": ["darwin", "linux"], "cpu": ["arm64", "x64"],
    }
    (root / "package.json").write_text(json.dumps(metadata, indent=2) + "\n")
    shutil.copyfile(TEMPLATES / "sundancer.sh", root / "sundancer.sh")
    (root / "sundancer.sh").chmod(0o755)
    for label in LABELS:
        shutil.copy(stage / label / "sundancer", root / "native" / label)
    for name in ["LICENSE", "README.md"]:
        shutil.copy(stage / "macos-arm64" / name, root / name)
    subprocess.run(["npm", "pack", "--offline", "--ignore-scripts", "--cache", stage / "cache",
                    "--pack-destination", out], cwd=root, check=True)


def wheel_platforms(label, binary):
    if label == "macos-arm64":
        return ["macosx_11_0_arm64"]
    # Linux kits use static musl, including when installed on glibc. Refuse
    # to label a dynamically linked executable as portable across both.
    elf = binary.read_bytes()
    offset, = struct.unpack_from("<Q", elf, 32)
    size, count = struct.unpack_from("<HH", elf, 54)
    if size != 56 or not count or offset + count * size > len(elf):
        raise ValueError("Invalid ELF program headers")
    for i in range(count):
        kind, _, start, _, _, length = struct.unpack_from("<IIQQQQ", elf, offset + i * size)
        if kind == 3:  # PT_INTERP
            raise ValueError("Unexpected ELF interpreter")
        if kind == 2:  # PT_DYNAMIC can also occur in a static PIE.
            if start + length > len(elf) or length % 16:
                raise ValueError("Invalid ELF dynamic section")
            if any(tag == 1 for tag, _ in struct.iter_unpack("<QQ", elf[start:start + length])):
                raise ValueError("Unexpected shared library dependency")
    arch = LINUX[label.removeprefix("linux-")][1]
    return [f"manylinux_2_17_{arch}", f"musllinux_1_2_{arch}"]


def wheels(stage, out, version):
    name = f"sundancer-{version}"
    for label in LABELS:
        platforms = wheel_platforms(label, stage / label / "sundancer")
        root = stage / "wheels" / label
        info = root / f"{name}.dist-info"
        scripts = root / f"{name}.data/scripts"
        scripts.mkdir(parents=True)
        (info / "licenses").mkdir(parents=True)
        shutil.copy(stage / label / "sundancer", scripts / "sundancer")
        shutil.copy(stage / label / "LICENSE", info / "licenses/LICENSE")
        (info / "METADATA").write_text(
            f"Metadata-Version: 2.4\nName: sundancer\nVersion: {version}\nSummary: {DESCRIPTION}\n"
            f"License-Expression: MIT\nLicense-File: LICENSE\nProject-URL: Repository, {HOME}\n"
            "Description-Content-Type: text/markdown\n\n" + (stage / label / "README.md").read_text(),
            encoding="utf-8")
        (info / "WHEEL").write_text(
            "Wheel-Version: 1.0\nGenerator: sundancer\nRoot-Is-Purelib: false\n"
            + "".join(f"Tag: py3-none-{platform}\n" for platform in platforms))
        subprocess.run(["wheel", "pack", root, "--dest-dir", out], check=True)


def distribute(release, dest, tag, nfpm):
    # A failure leaves no partial set at the requested destination.
    if dest.exists():
        raise ValueError(f"Choose a new output directory: {dest}")
    dest.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=dest.parent) as tmp:
        stage = Path(tmp)
        unpack(release, stage, tag)
        out = stage / "packages"
        out.mkdir()
        linux_packages(stage, out, tag[1:], nfpm)
        (out / "PKGBUILD").write_text(arch_recipe(stage, tag[1:]), encoding="utf-8")
        npm_package(stage, out, tag[1:])
        wheels(stage, out, tag[1:])
        sums = [f"{hashlib.sha256(p.read_bytes()).hexdigest()}  {p.name}\n"
                for p in sorted(out.iterdir())]
        (out / "PACKAGES.sha256").write_text("".join(sums), encoding="ascii")
        out.rename(dest)
        print(f"Prepared {len(sums)} files and PACKAGES.sha256 at {dest}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--input", required=True, type=Path, help="Directory from dev/release.py")
    parser.add_argument("--out", required=True, type=Path, help="New directory for package assets")
    parser.add_argument("--tag", required=True)
    parser.add_argument("--nfpm", default="nfpm", help="Path to the nFPM executable")
    args = parser.parse_args()
    program = shutil.which(args.nfpm)
    if not program:
        parser.error("Install nFPM or supply --nfpm PATH")
    try:
        distribute(args.input.resolve(), args.out.resolve(), args.tag, Path(program).resolve())
    except (ValueError, OSError, subprocess.CalledProcessError, tarfile.TarError) as error:
        parser.error(str(error))
