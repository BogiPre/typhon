"""Makes wheels and source archives of a project. `typhon build --wheel` runs this."""

import base64
import gzip
import hashlib
import io
import os
import re
import struct
import subprocess
import sys
import tarfile
import tempfile
import time
import tomllib
import zipfile
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any, NoReturn

# The oldest macOS that programs for others run on.
OLDEST_MACOS = "11.0"
# What every Linux with a certain glibc has, as PEP 600 lists it.
SYSTEM = r"lib(c|m|dl|rt|util|pthread|resolv|gcc_s|stdc\+\+)\.so\.\d+|ld-linux.*\.so\.\d+"
MACHINES = {0x3E: "x86_64", 0xB7: "aarch64"}


def stop(problem: str) -> NoReturn:
    sys.exit(f"error: {problem}")


@dataclass
class Project:
    """What `pyproject.toml` says."""

    folder: Path
    name: str
    version: str
    table: dict[str, Any]
    settings: dict[str, Any]
    licenses: list[str] = field(default_factory=list)

    @property
    def stem(self) -> str:
        """How file names start."""
        return f"{re.sub(r'[-_.]+', '_', self.name).lower()}-{self.version}"

    def texts(self, key: str) -> list[str]:
        """A list of texts, which can be missing."""
        return texts_in(self.table, key, f"project.{key}")

    def pairs(self, key: str) -> dict[str, str]:
        """A table with texts, which can be missing."""
        return pairs_in(self.table, key, f"project.{key}")


def texts_in(table: dict[str, Any], key: str, shown: str) -> list[str]:
    found = table.get(key, [])
    if not isinstance(found, list):
        stop(f"`{shown}` in pyproject.toml has to be a list of texts")
    texts: list[str] = []
    for text in found:
        if not isinstance(text, str):
            stop(f"`{shown}` in pyproject.toml has to be a list of texts")
        texts.append(text)
    return texts


def pairs_in(table: dict[str, Any], key: str, shown: str) -> dict[str, str]:
    found = table.get(key, {})
    if not isinstance(found, dict):
        stop(f"`{shown}` in pyproject.toml has to be a table")
    pairs: dict[str, str] = {}
    for name, text in found.items():
        if not isinstance(name, str) or not isinstance(text, str):
            stop(f"`{shown}` in pyproject.toml has to be a table with texts")
        pairs[name] = text
    return pairs


def text_in(table: dict[str, Any], key: str, shown: str) -> str:
    text = table.get(key, "")
    if not isinstance(text, str) or "\n" in text:
        stop(f"`{shown}` in pyproject.toml has to be a text in one line")
    return text


def table_in(table: dict[str, Any], key: str) -> dict[str, Any]:
    found = table.get(key, {})
    if not isinstance(found, dict):
        stop(f"`{key}` in pyproject.toml has to be a table")
    result: dict[str, Any] = {}
    for name, value in found.items():
        if isinstance(name, str):
            result[name] = value
    return result


def read_project(folder: Path) -> Project:
    try:
        with open(folder / "pyproject.toml", "rb") as file:
            text = tomllib.load(file)
    except FileNotFoundError:
        stop(f"there is no pyproject.toml in `{folder}`")
    except tomllib.TOMLDecodeError as error:
        stop(f"pyproject.toml: {error}")
    table = table_in(text, "project")
    for key in ("name", "version"):
        if key in texts_in(table, "dynamic", "project.dynamic") or not table.get(key):
            stop(f"`project.{key}` in pyproject.toml is missing, and only you know it")
    name = text_in(table, "name", "project.name")
    if not re.fullmatch(r"[A-Za-z0-9]([A-Za-z0-9._-]*[A-Za-z0-9])?", name):
        stop(f"a project can't have the name `{name}`")
    version = plain_version(text_in(table, "version", "project.version"))
    project = Project(folder, name, version, table, table_in(table_in(text, "tool"), "typhon"))
    patterns = texts_in(table, "license-files", "project.license-files") or ["LICEN[CS]E*", "COPYING*", "NOTICE*"]
    for pattern in patterns:
        found = sorted(path for path in folder.glob(pattern) if path.is_file())
        project.licenses += [path.relative_to(folder).as_posix() for path in found]
    return project


def plain_version(text: str) -> str:
    """A version in the only form that file names have, as in PEP 440."""
    numbers = r"v?(\d+!)?(\d+(?:\.\d+)*)"
    later = r"(?:[-_.]?(a|b|c|rc|alpha|beta|pre|preview)[-_.]?(\d*))?(?:[-_.]?(?:post|rev|r)[-_.]?(\d*)|-(\d+))?"
    last = r"(?:[-_.]?dev[-_.]?(\d*))?(?:\+([a-z0-9]+(?:[-_.][a-z0-9]+)*))?"
    found = re.fullmatch(numbers + later + last, text.strip().lower())
    if found is None:
        stop(f"`{text}` is no version, see https://packaging.python.org/specifications/version-specifiers")
    letters, count, post, number, dev, local = found[3], found[4], found[5], found[6], found[7], found[8]
    result = (found[1] or "") + ".".join(str(int(part)) for part in (found[2] or "0").split("."))
    if letters is not None:
        short = {"alpha": "a", "beta": "b", "c": "rc", "pre": "rc", "preview": "rc"}.get(letters, letters)
        result += short + str(int(count or "0"))
    if post is not None or number is not None:
        result += f".post{int(post or number or '0')}"
    if dev is not None:
        result += f".dev{int(dev or '0')}"
    return result + (f"+{re.sub('[-_]', '.', local)}" if local else "")


def metadata(project: Project) -> str:
    """The file METADATA of a wheel, which is PKG-INFO in a source archive."""
    table = project.table
    lines = ["Metadata-Version: 2.4", f"Name: {project.name}", f"Version: {project.version}"]

    def add(name: str, text: str) -> None:
        if "\n" in text:
            stop(f"{name} in pyproject.toml has to be one line")
        if text:
            lines.append(f"{name}: {text}")

    add("Summary", text_in(table, "description", "project.description"))
    add("Keywords", ",".join(project.texts("keywords")))
    for key, title in (("authors", "Author"), ("maintainers", "Maintainer")):
        people = table.get(key, [])
        names: list[str] = []
        mails: list[str] = []
        for person in people if isinstance(people, list) else []:
            if not isinstance(person, dict):
                stop(f"`project.{key}` in pyproject.toml has to be a list of tables")
            name, mail = str(person.get("name", "")), str(person.get("email", ""))
            if mail:
                mails.append(f"{name} <{mail}>" if name else mail)
            elif name:
                names.append(name)
        add(title, ", ".join(names))
        add(f"{title}-email", ", ".join(mails))
    given = table.get("license")
    if isinstance(given, str):
        add("License-Expression", given)
    elif isinstance(given, dict) and "text" in given:
        add("License", " ".join(str(given["text"]).split()))
    for path in project.licenses:
        add("License-File", path)
    for text in project.texts("classifiers"):
        add("Classifier", text)
    add("Requires-Python", text_in(table, "requires-python", "project.requires-python"))
    for text in project.texts("dependencies"):
        add("Requires-Dist", text)
    extras = table_in(table, "optional-dependencies")
    for extra in extras:
        add("Provides-Extra", extra)
        for text in texts_in(extras, extra, f"project.optional-dependencies.{extra}"):
            name, mark, rule = text.partition(";")
            rule = f"({rule.strip()}) and " if mark else ""
            add("Requires-Dist", f"{name.strip()}; {rule}extra == '{extra}'")
    for name, address in project.pairs("urls").items():
        add("Project-URL", f"{name}, {address}")
    body, kind = "", ""
    readme = table.get("readme")
    if isinstance(readme, dict):
        kind = str(readme.get("content-type", ""))
        body = str(readme.get("text", ""))
        readme = readme.get("file")
    if isinstance(readme, str):
        if not (project.folder / readme).is_file():
            stop(f"`project.readme` in pyproject.toml names `{readme}`, which isn't there")
        body = (project.folder / readme).read_text(encoding="utf-8")
        kinds = {".md": "text/markdown", ".rst": "text/x-rst", ".txt": "text/plain"}
        kind = kind or kinds.get(Path(readme).suffix.lower(), "text/plain")
    add("Description-Content-Type", kind)
    return "\n".join(lines) + "\n" + (f"\n{body}" if body else "")


def packages(project: Project) -> list[Path]:
    """The packages and files with the code of a project."""
    named = texts_in(project.settings, "packages", "tool.typhon.packages")
    if named:
        paths = [project.folder / name for name in named]
        for path in paths:
            if not path.exists():
                stop(f"`tool.typhon.packages` names `{path}`, which isn't there")
        return paths
    name = re.sub(r"[-_.]+", "_", project.name).lower()
    for folder in (project.folder / "src", project.folder):
        for path in (folder / name, folder / f"{name}.py"):
            if path.exists():
                return [path]
    stop(f"there is no `{name}` in `{project.folder}` or its `src`; `packages` in `[tool.typhon]` can name the code")


def files_in(path: Path) -> list[Path]:
    """All files that belong into an archive, in the same order on every computer."""
    if path.is_file():
        return [path]
    found: list[Path] = []
    for inner in sorted(path.iterdir()):
        if inner.name.startswith(".") or inner.name == "__pycache__":
            continue
        if inner.is_dir():
            found += files_in(inner)
        elif inner.suffix not in (".pyc", ".so", ".pyd"):
            found.append(inner)
    return found


def moment() -> int:
    """The time that all files in an archive have, so that it only depends on what is in there."""
    given = os.environ.get("SOURCE_DATE_EPOCH", "")
    return int(given) if given.isdigit() else 0


class Wheel:
    """A wheel that is being written."""

    def __init__(self, path: Path, info: str) -> None:
        self.archive = zipfile.ZipFile(str(path), "w", zipfile.ZIP_DEFLATED)
        self.info = info
        self.rows: list[str] = []
        year, month, day, hour, minute, second, *_ = time.gmtime(max(moment(), 315532800))
        self.date = (year, month, day, hour, minute, second)

    def put(self, name: str, data: bytes, mode: int = 0o644) -> None:
        entry = zipfile.ZipInfo(name, self.date)
        entry.compress_type = zipfile.ZIP_DEFLATED
        entry.create_system = 3
        entry.external_attr = (0o100000 | mode) << 16
        self.archive.writestr(entry, data)
        digest = base64.urlsafe_b64encode(hashlib.sha256(data).digest()).rstrip(b"=").decode()
        shown = f'"{name}"' if "," in name else name
        self.rows.append(f"{shown},sha256={digest},{len(data)}\n")

    def close(self) -> None:
        name = f"{self.info}/RECORD"
        rows = "".join(self.rows) + f"{name},,\n"
        self.rows.clear()
        self.put(name, rows.encode())
        self.archive.close()


def platform_of(name: str, data: bytes) -> str:
    """The platform that a compiled file is for, as wheels call it."""
    if data[:4] == b"\xcf\xfa\xed\xfe":
        return platform_of_apple(name, data)
    if data[:4] == b"\x7fELF" and data[4:6] == b"\x02\x01":
        return platform_of_linux(name, data)
    stop(f"`{name}` is for a system that wheels can't be made for yet")


def platform_of_apple(name: str, data: bytes) -> str:
    machine, _, _, count = struct.unpack_from("<4I", data, 4)
    at = 32
    for _ in range(count):
        command, size = struct.unpack_from("<2I", data, at)
        if command == 0x32:
            _, oldest = struct.unpack_from("<2I", data, at + 8)
            kind = "arm64" if machine == 0x100000C else "x86_64"
            return f"macosx_{oldest >> 16}_{oldest >> 8 & 255}_{kind}"
        at += size
    stop(f"`{name}` doesn't say which macOS it needs")


def platform_of_linux(name: str, data: bytes) -> str:
    """Looks at the symbols that a file needs, like `auditwheel`."""
    (machine,) = struct.unpack_from("<H", data, 18)
    (start,) = struct.unpack_from("<Q", data, 40)
    size, count = struct.unpack_from("<2H", data, 58)
    sections: list[tuple[int, int, int, int]] = []
    for index in range(count):
        _, kind, _, _, at, length, link = struct.unpack_from("<2I4QI", data, start + index * size)
        sections.append((kind, at, length, link))

    def text(section: int, at: int) -> str:
        first = sections[section][1] + at
        return data[first : data.index(b"\0", first)].decode()

    needed: list[str] = []
    newest = (2, 17)
    for kind, at, length, link in sections:
        if kind == 6:
            for place in range(at, at + length, 16):
                tag, value = struct.unpack_from("<2Q", data, place)
                if tag == 1:
                    needed.append(text(link, value))
        elif kind == 0x6FFFFFFE:
            entry, is_last = at, False
            while not is_last:
                _, parts, _, first, following = struct.unpack_from("<2H3I", data, entry)
                part = entry + first
                for _ in range(parts):
                    _, _, _, called, after = struct.unpack_from("<I2H2I", data, part)
                    found = re.fullmatch(r"GLIBC_(\d+)\.(\d+)(?:\.\d+)?", text(link, called))
                    if found is not None:
                        newest = max(newest, (int(found[1]), int(found[2])))
                    part += after
                entry += following
                is_last = following == 0
    for library in needed:
        if not re.fullmatch(SYSTEM, library):
            stop(f"`{name}` needs `{library}`, which not every Linux has")
    if machine not in MACHINES:
        stop(f"`{name}` is for a processor that wheels can't be made for yet")
    return f"manylinux_{newest[0]}_{newest[1]}_{MACHINES[machine]}"


def newest(platforms: list[str]) -> str:
    """The platform where all of these work."""

    def version(platform: str) -> tuple[int, int]:
        _, first, second, *_ = platform.split("_")
        return (int(first), int(second))

    return max(platforms, key=version)


def compile_with(typhon: str, args: list[str], root: Path, start: Path | None = None) -> list[Path]:
    """Runs `typhon build` in the folder `start`, and returns the files that it made."""
    environment = dict(os.environ)
    environment["MACOSX_DEPLOYMENT_TARGET"] = OLDEST_MACOS
    environment["PYTHONPATH"] = str(root)
    done = subprocess.run([typhon, "build", *args], stdout=subprocess.PIPE, cwd=start, env=environment, text=True)
    if done.returncode != 0:
        sys.exit(done.returncode)
    return [Path(line) for line in done.stdout.splitlines()]


# The files of a wheel by their names, with what everybody may do with them.
Files = dict[str, tuple[bytes, int]]


def build_editable(project: Project, output: Path) -> Path:
    """A wheel that only says where the project is, so that changes there count at once."""
    roots = sorted({str(path.parent.resolve()) for path in packages(project)})
    name = f"_{project.stem.replace('.', '_')}.pth"
    return write_wheel(project, output, {name: ("\n".join(roots + [""]).encode(), 0o644)}, [], True)


def build_wheels(typhon: str, project: Project, output: Path) -> list[Path]:
    """The wheel where Python runs the source, and the one with compiled code for this platform."""
    scripts = project.pairs("scripts") | project.pairs("gui-scripts")
    has_modules = project.settings.get("modules", not scripts)
    if not isinstance(has_modules, bool):
        stop("`tool.typhon.modules` in pyproject.toml has to be true or false")
    sources = packages(project)
    files: Files = {}
    for path in sources:
        for file in files_in(path):
            files[file.relative_to(path.parent).as_posix()] = (file.read_bytes(), 0o644)
        if path.is_dir():
            if not (path / "__init__.py").is_file():
                stop(f"`{path}` is no package, because it has no `__init__.py`")
            files.setdefault(f"{path.name}/py.typed", (b"", 0o644))
    compiled = files.copy()
    platforms: list[str] = []
    with tempfile.TemporaryDirectory() as folder:
        # The paths that a program shows start in `code`, and so they are the same on every computer.
        code, made = Path(folder, "code"), Path(folder, "made")
        for name, (data, _) in files.items():
            (code / name).parent.mkdir(parents=True, exist_ok=True)
            (code / name).write_bytes(data)
        if has_modules:
            left = texts_in(project.settings, "except", "tool.typhon.except")
            options = [option for name in left for option in ("--except", name)]
            for path in sources:
                for file in compile_with(typhon, ["--extension", str(path), "-o", str(made), *options], path.parent):
                    data = file.read_bytes()
                    platforms.append(platform_of(file.name, data))
                    compiled[file.relative_to(made).as_posix()] = (data, 0o755)
        for name, place in scripts.items():
            module, _, function = place.replace(" ", "").partition(":")
            if not function:
                stop(f"`{name}` in pyproject.toml has to name a function, like `{module}:main`")
            first = function.split(".")[0]
            text = f"import sys\n\nfrom {module} import {first}\n\nsys.exit({function}())\n"
            (code / "_typhon_command.py").write_text(text)
            (program,) = compile_with(typhon, ["_typhon_command.py", "-o", str(Path(folder, "program"))], code, code)
            data = program.read_bytes()
            platforms.append(platform_of(name, data))
            compiled[f"{project.stem}.data/scripts/{name}"] = (data, 0o755)
    wheels = [write_wheel(project, output, files, [], True)]
    if platforms:
        wheels.append(write_wheel(project, output, compiled, platforms, not scripts))
    return wheels


def write_wheel(project: Project, output: Path, files: Files, platforms: list[str], has_scripts: bool) -> Path:
    """`has_scripts` says whether the installer has to make the commands."""
    tag = f"py3-none-{newest(platforms)}" if platforms else "py3-none-any"
    path = output / f"{project.stem}-{tag}.whl"
    wheel = Wheel(path, f"{project.stem}.dist-info")
    for name in sorted(files):
        data, mode = files[name]
        wheel.put(name, data, mode)
    for file_name in project.licenses:
        wheel.put(f"{wheel.info}/licenses/{file_name}", (project.folder / file_name).read_bytes())
    wheel.put(f"{wheel.info}/METADATA", metadata(project).encode())
    about = ["Wheel-Version: 1.0", "Generator: typhon", f"Root-Is-Purelib: {'false' if platforms else 'true'}", f"Tag: {tag}"]
    wheel.put(f"{wheel.info}/WHEEL", ("\n".join(about) + "\n").encode())
    points = entry_points(project, has_scripts)
    if points:
        wheel.put(f"{wheel.info}/entry_points.txt", points.encode())
    wheel.close()
    return path


def entry_points(project: Project, has_scripts: bool) -> str:
    groups: dict[str, dict[str, str]] = {}
    if has_scripts:
        groups = {"console_scripts": project.pairs("scripts"), "gui_scripts": project.pairs("gui-scripts")}
    more = table_in(project.table, "entry-points")
    for name in more:
        groups[name] = pairs_in(more, name, f"project.entry-points.{name}")
    text = ""
    for name, points in groups.items():
        if points:
            text += f"[{name}]\n" + "".join(f"{key} = {place}\n" for key, place in points.items()) + "\n"
    return text


def build_source(project: Project, output: Path) -> Path:
    """The archive with the text that a wheel can be made of."""
    files: dict[str, bytes] = {"PKG-INFO": metadata(project).encode()}
    paths = [project.folder / "pyproject.toml", *(project.folder / name for name in project.licenses)]
    readme = project.table.get("readme")
    if isinstance(readme, dict):
        readme = readme.get("file")
    if isinstance(readme, str):
        paths.append(project.folder / readme)
    for path in packages(project):
        paths += files_in(path)
    for path in paths:
        files[path.resolve().relative_to(project.folder.resolve()).as_posix()] = path.read_bytes()
    packed = io.BytesIO()
    with tarfile.open(fileobj=packed, mode="w", format=tarfile.PAX_FORMAT) as archive:
        for name in sorted(files):
            entry = tarfile.TarInfo(f"{project.stem}/{name}")
            entry.size = len(files[name])
            entry.mtime = moment()
            archive.addfile(entry, io.BytesIO(files[name]))
    target = output / f"{project.stem}.tar.gz"
    target.write_bytes(gzip.compress(packed.getvalue(), mtime=moment()))
    return target


def main() -> None:
    _, typhon, kind, folder, target = sys.argv
    project = read_project(Path(folder))
    output = Path(target) if target else project.folder / "dist"
    output.mkdir(parents=True, exist_ok=True)
    if kind == "sdist":
        print(build_source(project, output))
    elif kind == "editable":
        print(build_editable(project, output))
    else:
        for path in build_wheels(typhon, project, output):
            print(path)


if __name__ == "__main__":
    main()
