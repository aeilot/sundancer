"""Exercise the public curl | sh entry point with offline release fixtures."""
import hashlib
import io
import os
from pathlib import Path
import shutil
import subprocess
import tarfile
import tempfile
import unittest


SCRIPT = (Path(__file__).resolve().parents[2] / "install.sh").read_bytes()
RELEASES = "https://github.com/aeilot/sundancer/releases"


class Installer(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory(prefix="sundancer install ")
        self.addCleanup(tmp.cleanup)
        self.home = Path(tmp.name)
        self.dest = self.home / ".local/bin/sundancer"
        self.tools = self.home / "tools"
        self.tools.mkdir()
        self.env = dict(HOME=str(self.home), PATH=f"{self.tools}:{self.dest.parent}:/usr/bin:/bin",
                        KERNEL="Linux", CPU="x86_64")
        self.tool("uname", 'case "$1" in -s) echo "$KERNEL";; -m) echo "$CPU";; *) exit 1;; esac')
        self.tool("curl", """
test "$1" = -q
test "$2" = --proto
test "$3" = =https
test "$4" = --proto-redir
test "$5" = =https
while [ "$1" != -o ]; do shift; done
printf '%s\\n' "$3" >> "$HOME/requests"
case "$3" in
    */SHA256SUMS) cp "$HOME/sums" "$2" ;;
    *.tar.gz)
        cp "$HOME/bundle" "$2"
        if [ "${LINK_DURING_DOWNLOAD:-}" ]; then
            ln -s "$HOME" "$HOME/.local/bin/sundancer"
        fi
        exit "${CURL_EXIT:-0}" ;;
    *) exit 2 ;;
esac""")

    def tool(self, name, body):
        path = self.tools / name
        path.write_text(f"#!/bin/sh\nset -eu\n{body}\n")
        path.chmod(0o755)

    def kit(self, platform="linux-x86_64", reported="1.7.0"):
        stem = f"sundancer-1.7.0-{platform}"
        data = f'#!/bin/sh\n[ "$1" = --version ] || exit 1\necho "sundancer {reported}"\n'.encode()
        with tarfile.open(self.home / "bundle", "w:gz") as bundle:
            for name in (f"{stem}/sundancer", f"{stem}/README.md"):
                info = tarfile.TarInfo(name)
                info.size = len(data)
                bundle.addfile(info, io.BytesIO(data))
        digest = hashlib.sha256((self.home / "bundle").read_bytes()).hexdigest()
        (self.home / "sums").write_text(f"{digest}  {stem}.tar.gz\n")
        return data

    def invoke(self, *args, error=None):
        p = subprocess.run(["sh", "-s", "--", *args], input=SCRIPT, cwd=self.home,
                           env=self.env, capture_output=True, timeout=10)
        output = (p.stdout + p.stderr).decode()
        if error is None:
            self.assertEqual(p.returncode, 0, output)
        else:
            self.assertNotEqual(p.returncode, 0, output)
            self.assertIn(error, output)
        self.assertFalse(list(self.home.rglob(".sundancer.*")))
        self.assertFalse((self.home / ".profile").exists())
        return output

    def test_latest_uses_one_platform_and_pins_the_archive_download(self):
        for system, cpu, platform in (("Darwin", "arm64", "macos-arm64"),
                                      ("Linux", "x86_64", "linux-x86_64"),
                                      ("Linux", "aarch64", "linux-arm64")):
            with self.subTest(platform=platform):
                self.env.update(KERNEL=system, CPU=cpu)
                binary = self.kit(platform)
                self.assertIn("Run sundancer", self.invoke())
                self.assertEqual(self.dest.read_bytes(), binary)
                self.assertTrue(os.access(self.dest, os.X_OK))
                self.assertEqual(list(self.dest.parent.iterdir()), [self.dest])
                self.assertEqual((self.home / "requests").read_text().splitlines()[-2:], [
                    f"{RELEASES}/latest/download/SHA256SUMS",
                    f"{RELEASES}/download/v1.7.0/sundancer-1.7.0-{platform}.tar.gz",
                ])
                inode = self.dest.stat().st_ino
                self.assertIn("already installed", self.invoke())
                self.assertEqual(self.dest.stat().st_ino, inode)
                self.dest.unlink()

    def test_explicit_version_and_prefix(self):
        binary = self.kit()
        prefix = self.home / "another prefix"
        self.assertIn("PATH", self.invoke("--prefix", prefix, "--version", "v1.7.0"))
        self.assertEqual((prefix / "bin/sundancer").read_bytes(), binary)
        self.assertIn("/download/v1.7.0/SHA256SUMS", (self.home / "requests").read_text())
        self.assertFalse(self.dest.exists())
        self.invoke("--version", "1.6.0", error="Manifest version mismatch")

    def test_refuse_bad_arguments_unsupported_machines_and_links_before_download(self):
        self.invoke("--help")
        self.invoke("--version", "1.7.0/other", error="Expected --version")
        self.invoke("--prefix", "relative", error="absolute")
        self.invoke("--unknown", error="Unknown option")
        self.env.update(KERNEL="Darwin", CPU="x86_64")
        self.invoke(error="Intel Mac")
        self.env.update(KERNEL="Linux", CPU="i686")
        self.invoke(error="Supported platforms")
        self.env.update(CPU="x86_64")
        self.dest.parent.mkdir(parents=True)
        self.dest.symlink_to(self.home / "missing")
        self.invoke("--replace", error="link or special file")
        self.assertTrue(self.dest.is_symlink())
        self.assertFalse((self.home / "requests").exists())

    def test_preserve_other_package_managers(self):
        self.tool("sundancer", 'touch "$HOME/executed"')
        self.invoke("--replace", error="package manager")
        self.assertFalse((self.home / "executed").exists())
        self.assertFalse((self.home / "requests").exists())
        self.assertFalse(self.dest.exists())

    def test_missing_path_has_an_actionable_hint(self):
        self.kit()
        self.env["PATH"] = f"{self.tools}:/usr/bin:/bin"
        self.assertIn('export PATH="$HOME/.local/bin:$PATH"', self.invoke())

    def test_link_created_during_download_is_preserved(self):
        self.kit()
        self.env["LINK_DURING_DOWNLOAD"] = "1"
        self.invoke("--replace", error="link or special file")
        self.assertTrue(self.dest.is_symlink())
        self.assertFalse((self.home / "sundancer").exists())

    def test_partial_pipe_does_not_start_an_install(self):
        partial = SCRIPT.split(b'\ninstall_sundancer "$@"')[0]
        self.assertLess(len(partial), len(SCRIPT))
        subprocess.run(["sh"], input=partial, check=True, env=self.env, cwd=self.home, timeout=5)
        self.assertFalse((self.home / "requests").exists())
        self.assertFalse(self.dest.parent.exists())

    @unittest.skipUnless(os.environ.get("SUNDANCER_INSTALL_KIT"), "requires a native release kit")
    def test_native_release_kit(self):
        # Use the real uname, tar, digest utility and executable on each
        # packaging runner. Only the two HTTP responses are supplied locally.
        kit = Path(os.environ["SUNDANCER_INSTALL_KIT"])
        archive, = kit.glob("sundancer-*.tar.gz")
        (self.tools / "uname").unlink()
        shutil.copyfile(kit / "SHA256SUMS", self.home / "sums")
        shutil.copyfile(archive, self.home / "bundle")
        self.invoke()
        self.assertTrue((self.home / "requests").read_text().endswith("/" + archive.name + "\n"))
        with tarfile.open(archive) as bundle:
            raw = bundle.extractfile(archive.name[:-7] + "/sundancer").read()
        self.assertEqual(raw, self.dest.read_bytes())

    def test_failed_upgrade_preserves_original_file(self):
        self.dest.parent.mkdir(parents=True)
        self.dest.write_text("original")
        self.kit()
        self.invoke(error="--replace")
        self.env["CURL_EXIT"] = "18"
        self.invoke("--replace", error="Could not download")
        del self.env["CURL_EXIT"]
        sums = self.home / "sums"
        original = sums.read_text()
        for content in ("", original * 2, "bad" + original[64:]):
            sums.write_text(content)
            self.invoke("--replace", error="Expected one")
        sums.write_text(original)
        (self.home / "bundle").write_bytes(b"incomplete")
        self.invoke("--replace", error="SHA-256 mismatch")
        self.kit(reported="1.6.0")
        self.invoke("--replace", error="Executable version mismatch")
        self.assertEqual(self.dest.read_text(), "original")
        binary = self.kit()
        self.invoke("--replace")
        self.assertEqual(self.dest.read_bytes(), binary)


if __name__ == "__main__":
    unittest.main()
