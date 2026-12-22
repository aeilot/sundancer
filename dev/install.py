"""Install one verified Sundancer archive into PREFIX/bin without touching any workspace."""
import argparse
import hashlib
import os
from pathlib import Path
import platform
import re
import shlex
import shutil
import subprocess
import tarfile
import tempfile


def system_label():
    system = {"Darwin": "macos", "Linux": "linux"}.get(platform.system())
    arch = {"aarch64": "arm64", "arm64": "arm64", "amd64": "x86_64",
            "x86_64": "x86_64"}.get(platform.machine().lower())
    if not system or not arch:
        raise ValueError("No archive for this platform")
    return f"{system}-{arch}"


def checksum(path, name):
    matches = [row.split()[0] for row in path.read_text(encoding="ascii").splitlines()
               if len(row.split()) == 2 and row.split()[1] == name]
    if len(matches) != 1:
        raise ValueError(f"Expected one checksum for {name} in {path}")
    return matches[0]


def stage(archive, digest, label, target):
    abi = "(?:-gnu)?" if label.startswith("linux-") else ""
    match = re.fullmatch(r"sundancer-(\d+\.\d+\.\d+)-" + re.escape(label) + abi + r"\.tar\.gz", archive.name)
    if not match:
        raise ValueError(f"Select the {label} archive for this machine")
    if not re.fullmatch("[0-9a-fA-F]{64}", digest):
        raise ValueError("Expected the archive's 64-character SHA-256")
    # Stage a private copy. A later change to the download cannot change
    # the bytes we open or the executable installed in the destination.
    with tempfile.TemporaryFile() as copy, archive.open("rb") as src:
        sha = hashlib.sha256()
        for block in iter(lambda: src.read(1024 * 1024), b""):
            sha.update(block)
            copy.write(block)
        if sha.hexdigest() != digest.lower():
            raise ValueError("SHA-256 mismatch")
        copy.seek(0)
        name = archive.name[:-7] + "/sundancer"
        with tarfile.open(fileobj=copy, mode="r:gz") as bundle:
            members = [m for m in bundle if m.name == name]
            if len(members) != 1 or not members[0].isfile():
                raise ValueError("Expected a single regular Sundancer executable")
            with bundle.extractfile(members[0]) as binary, target.open("xb") as out:
                shutil.copyfileobj(binary, out)
                out.flush()
                os.fsync(out.fileno())
    target.chmod(0o755)
    version = subprocess.check_output([target, "--version"], text=True, timeout=10).strip()
    if version != "sundancer " + match[1]:
        raise ValueError(f"Unexpected executable version {version!r}")
    return version


def install(archive, prefix, digest, replace=False):
    dest = prefix / "bin" / "sundancer"
    if dest.is_symlink() or (dest.exists() and not dest.is_file()):
        raise ValueError(f"Refusing to replace a link or special file at {dest}")
    if not replace and dest.exists():
        raise ValueError(f"{dest} exists. Use --replace for a reviewed upgrade")
    dest.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix=".sundancer-", dir=dest.parent) as temp:
        target = Path(temp) / "sundancer"
        version = stage(archive, digest, system_label(), target)
        if replace:
            os.replace(target, dest)
        else:
            os.link(target, dest)
    return version, dest


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive", type=Path)
    parser.add_argument("--prefix", type=Path, default=Path.home() / ".local")
    parser.add_argument("--replace", action="store_true",
                        help="Atomically replace the regular file PREFIX/bin/sundancer")
    group = parser.add_mutually_exclusive_group()
    group.add_argument("--sha256", help="Digest from a trusted source")
    group.add_argument("--checksums", type=Path, help="Trusted manifest, defaults to adjacent SHA256SUMS")
    args = parser.parse_args()
    try:
        digest = args.sha256 if args.sha256 is not None else checksum(
            args.checksums or args.archive.with_name("SHA256SUMS"), args.archive.name)
        version, dest = install(args.archive, args.prefix, digest, args.replace)
    except (OSError, ValueError, tarfile.TarError, subprocess.SubprocessError) as error:
        parser.error(str(error))
    print(f"Installed {version} at {dest}")
    if args.replace:
        if tuple(map(int, version.split()[1].split("."))) >= (1, 4, 0):
            binary = shlex.quote(str(dest.absolute()))
            print("Reopen controllers with the new executable. Check the worker in the original workspace.")
            print(f"  {binary} node status")
            print("To replace an idle default background worker, run")
            print(f"  {binary} restart")
            print("Restart custom or foreground workers separately with their original options.")
        else:
            print("Restart workers and controllers before opening the workspace with the new version.")


if __name__ == "__main__":
    main()
