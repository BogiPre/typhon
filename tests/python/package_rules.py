"""What `scripts/packages.py` makes of the archives of a release."""

import hashlib
import json
import subprocess
import sys
import tempfile
import unittest
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent.parent
sys.path[:0] = [str(ROOT / "scripts"), str(ROOT / "crates/typhon/src")]

import packages  # noqa: E402
from wheel_rules import linux_program, mac_program  # noqa: E402

VERSION = next(line for line in (ROOT / "Cargo.toml").read_text().splitlines() if line.startswith("version"))[11:-1]
MAC = mac_program(0x100000C, [b"\x32\0\0\0\x18\0\0\0\1\0\0\0\0\0\x0b\0\0\0\x1b\0\0\0\0\0"])
LINUX = linux_program(0x3E, ["libc.so.6"], ["GLIBC_2.35"])


class Packages(unittest.TestCase):
    def setUp(self) -> None:
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.folder = Path(folder.name)

    def archive(self, target: str, program: bytes) -> str:
        """Adds an archive to the release, and returns its digest."""
        name = f"typhon-{VERSION}-{target}"
        if "windows" in target:
            path = self.folder / f"{name}.zip"
            with zipfile.ZipFile(path, "w") as archive:
                archive.writestr(f"{name}/typhon.exe", program)
                for file in ["README.md", "LICENSE-MIT", "LICENSE-APACHE", "docs/third-party.md"]:
                    archive.write(ROOT / file, f"{name}/{Path(file).name}")
        else:
            (self.folder / "program").write_bytes(program)
            command = ["sh", "scripts/package.sh", str(self.folder / "program"), target, str(self.folder)]
            subprocess.run(command, cwd=ROOT, check=True, capture_output=True)
            path = self.folder / f"{name}.tar.gz"
        return hashlib.sha256(path.read_bytes()).hexdigest()

    def test_all_systems(self) -> None:
        mac = self.archive("aarch64-apple-darwin", MAC)
        linux = self.archive("x86_64-unknown-linux-gnu", LINUX)
        windows = self.archive("x86_64-pc-windows-msvc", b"MZ")
        packages.main(self.folder)
        formula = (self.folder / "homebrew/typhon.rb").read_text()
        self.assertLess(formula.index(mac), formula.index("on_linux"))
        self.assertLess(formula.index("on_linux"), formula.index(linux))
        self.assertNotIn(windows, formula)
        scoop = json.loads((self.folder / "scoop/typhon.json").read_text())
        self.assertEqual(scoop["architecture"]["64bit"]["hash"], windows)
        self.assertIn(windows.upper(), (self.folder / "winget/Liteykin.Typhon.installer.yaml").read_text())
        stem = f"typhon_compiler-{VERSION}"
        self.assertEqual(
            sorted(path.name for path in (self.folder / "pypi").iterdir()),
            [f"{stem}-py3-none-{tag}.whl" for tag in ("macosx_11_0_arm64", "manylinux_2_35_x86_64", "win_amd64")],
        )
        with zipfile.ZipFile(self.folder / f"pypi/{stem}-py3-none-manylinux_2_35_x86_64.whl") as made:
            self.assertEqual(made.read(f"{stem}.data/scripts/typhon"), LINUX)
            self.assertEqual(made.read("typhon_build.py"), (ROOT / "scripts/typhon_build.py").read_bytes())
            self.assertIn(b"Name: typhon-compiler\n", made.read(f"{stem}.dist-info/METADATA"))

    def test_without_windows(self) -> None:
        self.archive("aarch64-apple-darwin", MAC)
        packages.main(self.folder)
        self.assertFalse((self.folder / "scoop").exists())

    def test_without_archives(self) -> None:
        with self.assertRaises(SystemExit):
            packages.main(self.folder)


if __name__ == "__main__":
    unittest.main()
