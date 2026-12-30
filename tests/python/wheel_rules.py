"""What `crates/typhon/src/wheel.py` promises. Both CPython and Typhon run this, with its folder in `PYTHONPATH`."""

import os
import struct
import sys
import tarfile
import tempfile
import unittest
from pathlib import Path

import wheel


def linux_program(machine: int, needed: list[str], versions: list[str]) -> bytes:
    """The parts of a program for Linux that say what it needs."""
    texts = b"\0"
    places: dict[str, int] = {}
    for text in needed + versions:
        places[text] = len(texts)
        texts += text.encode() + b"\0"
    dynamic = b"".join(struct.pack("<2Q", 1, places[text]) for text in needed) + struct.pack("<2Q", 0, 0)
    rows = b""
    for index, text in enumerate(versions):
        is_last = index == len(versions) - 1
        # One library for each version, as if every one came from another.
        rows += struct.pack("<2H3I", 1, 1, 0, 16, 0 if is_last else 32)
        rows += struct.pack("<I2H2I", 0, 0, 2 + index, places[text], 0)
    parts = [(3, texts, 0), (6, dynamic, 1), (0x6FFFFFFE, rows, 1)]
    data = b""
    table = struct.pack("<2I4Q2I2Q", 0, 0, 0, 0, 0, 0, 0, 0, 0, 0)
    for kind, part, link in parts:
        table += struct.pack("<2I4Q2I2Q", 0, kind, 0, 0, 64 + len(data), len(part), link, 0, 0, 0)
        data += part
    head = b"\x7fELF\x02\x01\x01" + bytes(9) + struct.pack("<2HI3QI6H", 3, machine, 1, 0, 0, 64 + len(data), 0, 64, 0, 0, 64, 4, 1)
    return head + data + table


def mac_program(machine: int, commands: list[bytes]) -> bytes:
    return struct.pack("<8I", 0xFEEDFACF, machine, 0, 6, len(commands), 0, 0, 0) + b"".join(commands)


class Rules(unittest.TestCase):
    def setUp(self) -> None:
        self.folder = Path(tempfile.mkdtemp())

    def project(self, text: str) -> wheel.Project:
        (self.folder / "pyproject.toml").write_text(text)
        return wheel.read_project(self.folder)

    def refuses(self, problem: str, text: str) -> None:
        with self.assertRaises(SystemExit) as caught:
            project = self.project(text)
            wheel.metadata(project)
            wheel.entry_points(project, True)
            wheel.build_wheels("typhon", project, self.folder)
        self.assertIn(problem, str(caught.exception))

    def test_versions(self) -> None:
        for given, wanted in [
            ("1.0", "1.0"),
            ("v01.2.03", "1.2.3"),
            ("1!2.0", "1!2.0"),
            ("1.0alpha", "1.0a0"),
            ("1.0-beta.2", "1.0b2"),
            ("1.0c3", "1.0rc3"),
            ("1.0.preview_4", "1.0rc4"),
            ("1.0-5", "1.0.post5"),
            ("1.0.rev6", "1.0.post6"),
            ("1.0post", "1.0.post0"),
            ("1.0-DEV", "1.0.dev0"),
            ("1.0a1.post2.dev3+Ubuntu-4_x", "1.0a1.post2.dev3+ubuntu.4.x"),
        ]:
            self.assertEqual(wheel.plain_version(given), wanted)
        for wrong in ["", "one", "1.0-", "1.0+", "1..0", "1.0 1"]:
            with self.assertRaises(SystemExit):
                wheel.plain_version(wrong)

    def test_linux(self) -> None:
        program = linux_program(0x3E, ["libc.so.6", "libm.so.6"], ["GLIBC_2.2.5", "GLIBC_2.34", "GLIBC_2.28"])
        self.assertEqual(wheel.platform_of("a", program), "manylinux_2_34_x86_64")
        program = linux_program(0xB7, ["ld-linux-aarch64.so.1"], ["GCC_3.0"])
        self.assertEqual(wheel.platform_of("a", program), "manylinux_2_17_aarch64")
        for program, problem in [
            (linux_program(0x3E, ["libssl.so.3"], ["GLIBC_2.17"]), "`a` needs `libssl.so.3`, which not every Linux has"),
            (linux_program(0xF3, [], ["GLIBC_2.17"]), "`a` is for a processor"),
            (b"MZ", "`a` is for a system"),
        ]:
            with self.assertRaises(SystemExit) as caught:
                wheel.platform_of("a", program)
            self.assertIn(problem, str(caught.exception))

    def test_macos(self) -> None:
        version = struct.pack("<6I", 0x32, 24, 1, 0x000B0000, 0x001B0000, 0)
        other = struct.pack("<4I", 0x1B, 16, 0, 0)
        self.assertEqual(wheel.platform_of("a", mac_program(0x100000C, [other, version])), "macosx_11_0_arm64")
        self.assertEqual(wheel.platform_of("a", mac_program(0x1000007, [version])), "macosx_11_0_x86_64")
        with self.assertRaises(SystemExit):
            wheel.platform_of("a", mac_program(0x100000C, [other]))
        self.assertEqual(wheel.newest(["macosx_11_0_arm64", "macosx_13_2_arm64", "macosx_12_4_arm64"]), "macosx_13_2_arm64")

    def test_metadata(self) -> None:
        (self.folder / "about.rst").write_text("Title\n=====\n")
        project = self.project(
            """
            [project]
            name = "a-b"
            version = "1"
            license = { text = "Do what\\nyou want" }
            readme = { file = "about.rst", content-type = "text/x-rst" }
            maintainers = [{ name = "One" }, { name = "Two" }]
            dependencies = ["one>=2", "two"]
            """
        )
        self.assertEqual(
            wheel.metadata(project),
            "Metadata-Version: 2.4\nName: a-b\nVersion: 1\nMaintainer: One, Two\nLicense: Do what you want\n"
            "Requires-Dist: one>=2\nRequires-Dist: two\nDescription-Content-Type: text/x-rst\n\nTitle\n=====\n",
        )
        project = self.project('[project]\nname = "a"\nversion = "1"\nreadme = { text = "Short", content-type = "text/plain" }')
        self.assertTrue(wheel.metadata(project).endswith("Description-Content-Type: text/plain\n\nShort"))
        self.assertEqual(wheel.entry_points(project, True), "")
        project = self.project('[project]\nname = "a"\nversion = "1"\n[project.gui-scripts]\nb = "a:b"')
        self.assertEqual(wheel.entry_points(project, True), "[gui_scripts]\nb = a:b\n\n")
        self.assertEqual(wheel.entry_points(project, False), "")

    def test_refusals(self) -> None:
        start = '[project]\nname = "a"\nversion = "1"\n'
        self.refuses("Expected", "[project")
        self.refuses("`project.name` in pyproject.toml is missing", "")
        self.refuses("`project.version` in pyproject.toml is missing", '[project]\nname = "a"\ndynamic = ["version"]')
        self.refuses("`project` in pyproject.toml has to be a table", "project = 1")
        self.refuses("can't have the name `-a`", '[project]\nname = "-a"\nversion = "1"')
        self.refuses("a text in one line", '[project]\nname = "a"\nversion = 1')
        self.refuses("`project.classifiers` in pyproject.toml has to be a list of texts", start + "classifiers = 1")
        self.refuses("`project.dependencies` in pyproject.toml has to be a list of texts", start + "dependencies = [1]")
        self.refuses("`project.urls` in pyproject.toml has to be a table", start + "urls = 1")
        self.refuses("`project.scripts` in pyproject.toml has to be a table with texts", start + "scripts = { a = 1 }")
        self.refuses("`project.authors` in pyproject.toml has to be a list of tables", start + "authors = [1]")
        self.refuses("has to be one line", start + 'classifiers = ["""a\nb"""]')
        self.refuses("names `b`, which isn't there", start + 'readme = "b"')
        self.refuses("there is no `a` in", start)
        self.refuses("names `", start + '[tool.typhon]\npackages = ["b"]')
        self.refuses("has to be true or false", start + "[tool.typhon]\nmodules = 1")
        (self.folder / "a").mkdir()
        self.refuses("is no package, because it has no `__init__.py`", start)
        with self.assertRaises(SystemExit):
            wheel.read_project(self.folder / "nothing")

    def test_places(self) -> None:
        (self.folder / "about.txt").write_text("Short")
        (self.folder / "code.py").write_text("")
        start = '[project]\nname = "a"\nversion = "1"\nreadme = { file = "about.txt" }\n'
        project = self.project(start + '[project.scripts]\nb = "code"\n[tool.typhon]\npackages = ["code.py"]')
        self.assertEqual(wheel.packages(project), [self.folder / "code.py"])
        with tarfile.open(wheel.build_source(project, self.folder)) as archive:
            names = [f"a-1/{name}" for name in ("PKG-INFO", "about.txt", "code.py", "pyproject.toml")]
            self.assertEqual(archive.getnames(), names)
        with self.assertRaises(SystemExit) as caught:
            wheel.build_wheels("typhon", project, self.folder)
        self.assertIn("`b` in pyproject.toml has to name a function, like `code:main`", str(caught.exception))

    def test_files(self) -> None:
        for name in ["b.py", "a.py", "a.pyc", ".hidden", "sub/c.txt", "__pycache__/d.py"]:
            path = self.folder / "code" / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text("")
        found = [path.relative_to(self.folder).as_posix() for path in wheel.files_in(self.folder / "code")]
        self.assertEqual(found, ["code/a.py", "code/b.py", "code/sub/c.txt"])

    def test_time(self) -> None:
        os.environ["SOURCE_DATE_EPOCH"] = "1700000000"
        self.assertEqual(wheel.moment(), 1_700_000_000)
        os.environ["SOURCE_DATE_EPOCH"] = "soon"
        self.assertEqual(wheel.moment(), 0)
        del os.environ["SOURCE_DATE_EPOCH"]


if __name__ == "__main__":
    unittest.main(argv=sys.argv[:1])
