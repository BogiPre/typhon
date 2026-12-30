# Later: DistributionFinder MetadataPathFinder PathDistribution Prepared Lookup FastPath Sectioned SimplePath PackageMetadata Distribution.at Distribution.discover Distribution.origin EntryPoint.load distributions(path) distributions(context) Any
# What a program can ask about the packages that were there when it was compiled. The compiler adds
# a function `_kept` with the texts that they brought along.
import csv
import re
import textwrap
from email import message_from_string
from email.message import Message as _Message
from os.path import realpath, relpath
from pathlib import Path
from typing import Any, Iterable, Iterator, Mapping

# What `select` gets for something that nobody has asked for.
_ANY = "\0"

class PackageNotFoundError(ModuleNotFoundError):
    def __init__(self, _package: str) -> None:
        super().__init__(_package)
        self._package = _package

    @property
    def name(self) -> str:
        return self._package

    def __str__(self) -> str:
        return f"No package metadata was found for {self.name}"

class MetadataNotFound(FileNotFoundError): pass

def _sections(text: str) -> Iterator[tuple[str | None, str]]:
    name: str | None = None
    for line in text.splitlines():
        line = line.strip()
        if line.startswith("[") and line.endswith("]"):
            name = line.strip("[]")
        elif line and not line.startswith("#"):
            yield name, line

class EntryPoint:
    def __init__(self, name: str, value: str, group: str) -> None:
        match = re.match(r"([\w.]+)\s*(:\s*([\w.]+)\s*)?((\[.*\])\s*)?$", value)
        if match is None:
            text = "Invalid object reference. See https://packaging.python.org"
            raise ValueError(text + "/en/latest/specifications/entry-points/#data-model", value)
        self.name, self.value, self.group = name, value, group
        self.module: str = match[1]
        self.attr: str | None = match[3]
        extras: str | None = match[5]
        self.extras: list[str] = re.findall(r"\w+", extras or "")
        self.dist: Distribution | None = None

    def matches(
        self, *, name: str = _ANY, value: str = _ANY, group: str = _ANY, module: str = _ANY, attr: str = _ANY,
    ) -> bool:
        return (
            name in (_ANY, self.name) and value in (_ANY, self.value) and group in (_ANY, self.group)
            and module in (_ANY, self.module) and attr in (_ANY, self.attr)
        )

    def _key(self) -> tuple[str, str, str]:
        return self.name, self.value, self.group

    def __lt__(self, other: EntryPoint) -> bool:
        return self._key() < other._key()

    def __eq__(self, other: object) -> bool:
        return isinstance(other, EntryPoint) and self._key() == other._key()

    def __repr__(self) -> str:
        return f"EntryPoint(name={self.name!r}, value={self.value!r}, group={self.group!r})"

    def __hash__(self) -> int:
        return hash(self._key())

class EntryPoints:
    def __init__(self, points: Iterable[EntryPoint] = ()) -> None:
        self._points = tuple(points)

    def __iter__(self) -> Iterator[EntryPoint]:
        return iter(self._points)

    def __len__(self) -> int:
        return len(self._points)

    def __contains__(self, point: EntryPoint) -> bool:
        return point in self._points

    def __eq__(self, other: object) -> bool:
        return isinstance(other, EntryPoints) and self._points == other._points

    def __hash__(self) -> int:
        return hash(self._points)

    def __getitem__(self, name: str) -> EntryPoint:
        for point in self._points:
            if point.name == name:
                return point
        raise KeyError(name)

    def __repr__(self) -> str:
        return f"EntryPoints({self._points!r})"

    def select(
        self, *, name: str = _ANY, value: str = _ANY, group: str = _ANY, module: str = _ANY, attr: str = _ANY,
    ) -> EntryPoints:
        found = [p for p in self if p.matches(name=name, value=value, group=group, module=module, attr=attr)]
        return EntryPoints(found)

    @property
    def names(self) -> set[str]:
        return {point.name for point in self}

    @property
    def groups(self) -> set[str]:
        return {point.group for point in self}

# These can be there more than once.
_SEVERAL = (
    "classifier", "obsoletes-dist", "platform", "project-url", "provides-dist", "provides-extra", "requires-dist",
    "requires-external", "supported-platform", "dynamic",
)

class Message(_Message):
    def __init__(self, text: str) -> None:
        super().__init__()
        whole = message_from_string(text)
        for name, value in whole.raw_items():
            if value and "\n" + " " * 8 in value:
                value = textwrap.dedent(" " * 8 + value)
            self.set_raw(name, value)
        if body := whole.get_payload():
            self.set_raw("Description", body)
        self.set_payload("")

    def __getitem__(self, name: str) -> Any:
        value = super().__getitem__(name)
        if value is None:
            raise KeyError(name)
        return value

    @property
    def json(self) -> dict[str, Any]:
        found: dict[str, Any] = {}
        for name in self:
            known = name.lower()
            if known == "keywords":
                words: list[str] = re.split(r"\s+", str(self[name]))
                found[known] = words
            else:
                found[known.replace("-", "_")] = self.get_all(name) if known in _SEVERAL else self[name]
        return found

    def __str__(self) -> str:
        shown = [(name, textwrap.indent(str(value), " " * 8, lambda line: True)) for name, value in self.raw_items()]
        return "".join(f"{name}: " + "\n".join(text.lstrip().splitlines()) + "\n" for name, text in shown) + "\n"

class FileHash:
    def __init__(self, spec: str) -> None:
        self.mode, _, self.value = spec.partition("=")

    def __repr__(self) -> str:
        return f"<FileHash mode: {self.mode} value: {self.value}>"

class PackagePath:
    def __init__(self, path: str, dist: Distribution, hash: str = "", size: str = "") -> None:
        self._path = Path(path)
        self.dist = dist
        self.hash = FileHash(hash) if hash else None
        self.size = int(size) if size else None

    def __str__(self) -> str:
        return str(self._path)

    def __fspath__(self) -> str:
        return str(self._path)

    def __repr__(self) -> str:
        return f"PackagePath({str(self._path)!r})"

    def __hash__(self) -> int:
        return hash(self._path)

    def __eq__(self, other: object) -> bool:
        return isinstance(other, PackagePath) and self._path == other._path

    def __lt__(self, other: PackagePath) -> bool:
        return self._path < other._path

    @property
    def name(self) -> str:
        return self._path.name

    @property
    def stem(self) -> str:
        return self._path.stem

    @property
    def suffix(self) -> str:
        return self._path.suffix

    @property
    def suffixes(self) -> list[str]:
        return self._path.suffixes

    @property
    def parts(self) -> tuple[str, ...]:
        return self._path.parts

    def as_posix(self) -> str:
        return self._path.as_posix()

    def is_absolute(self) -> bool:
        return self._path.is_absolute()

    def match(self, path_pattern: str) -> bool:
        return self._path.match(path_pattern)

    def locate(self) -> Path:
        return self.dist.locate_file(self)

    def read_text(self, encoding: str = "utf-8") -> str:
        return self.locate().read_text(encoding)

    def read_binary(self) -> bytes:
        return self.locate().read_bytes()

def _normal(name: str) -> str:
    return re.sub("_+", "_", re.sub("[-.]", "_", name.lower()))

def _condition(section: str) -> str:
    extra, _, markers = section.partition(":")
    if extra and markers:
        markers = f"({markers})"
    conditions = [part for part in (markers, f'extra == "{extra}"' if extra else "") if part]
    return "; " + " and ".join(conditions) if conditions else ""

class Distribution:
    def __init__(self, path: str, texts: dict[str, str], missing: set[str]) -> None:
        self._path = Path(path)
        self._texts = texts
        self._missing = missing

    def read_text(self, filename: str) -> str | None:
        text = self._texts.get(filename)
        if text is None or not text.startswith("\0"):
            return text
        # The bytes of a file that isn't UTF-8, each as a character.
        return text[1:].encode("latin-1").decode()

    def _text(self) -> str | None:
        # An old package can have a single file instead of a folder.
        return self.read_text("METADATA") or self.read_text("PKG-INFO") or self.read_text("")

    def locate_file(self, path: str | PackagePath) -> Path:
        return self._path.parent / str(path)

    @property
    def metadata(self) -> Message:
        text = self._text()
        if text is None:
            raise MetadataNotFound("No package metadata was found.")
        return Message(text)

    @property
    def name(self) -> str:
        return self.metadata["Name"]

    @property
    def version(self) -> str:
        return self.metadata["Version"]

    @property
    def _normalized_name(self) -> str:
        return _normal(self._path.stem.partition("-")[0])

    @property
    def entry_points(self) -> EntryPoints:
        found: list[EntryPoint] = []
        for group, line in _sections(self.read_text("entry_points.txt") or ""):
            if group is not None:
                name, _, value = line.partition("=")
                point = EntryPoint(name.strip(), value.strip(), group)
                point.dist = self
                found.append(point)
        return EntryPoints(found)

    @property
    def files(self) -> list[PackagePath] | None:
        lines: list[str] = []
        if record := self.read_text("RECORD"):
            lines = record.splitlines()
        elif installed := self.read_text("installed-files.txt"):
            root = realpath(self._path.parent)
            paths = [relpath(realpath(self._path / name), root) for name in installed.splitlines()]
            lines = [f'"{path}"' for path in paths]
        elif (sources := self.read_text("SOURCES.txt")) is not None:
            lines = [f'"{path}"' for path in sources.splitlines()]
        else:
            return None
        rows = [row for row in csv.reader(lines) if row[0] not in self._missing]
        return [PackagePath(row[0], self, *row[1:3]) for row in rows]

    @property
    def requires(self) -> list[str] | None:
        if found := self.metadata.get_all("Requires-Dist"):
            return [str(line) for line in found]
        text = self.read_text("requires.txt")
        if text is None:
            return None
        lines = [(name or "", line) for name, line in _sections(text)]
        return [line + " " * ("@" in line) + _condition(name) for name, line in lines]

    @staticmethod
    def from_name(name: str) -> Distribution:
        if not name:
            raise ValueError("A distribution name is required.")
        found = [dist for dist in _all() if dist._normalized_name == _normal(name)]
        for dist in found:
            if dist._text():
                return dist
        if found:
            return found[0]
        raise PackageNotFoundError(name)

def _all() -> list[Distribution]:
    order: dict[str, list[Distribution]] = {}
    for path, texts, missing in _kept():
        dist = Distribution(path, texts, missing)
        order.setdefault(dist._normalized_name, []).append(dist)
    return [dist for some in order.values() for dist in some]

def distribution(distribution_name: str) -> Distribution:
    return Distribution.from_name(distribution_name)

def distributions(*, name: str | None = None) -> Iterable[Distribution]:
    return iter([dist for dist in _all() if name is None or dist._normalized_name == _normal(name)])

def metadata(distribution_name: str) -> Message:
    return distribution(distribution_name).metadata

def version(distribution_name: str) -> str:
    return distribution(distribution_name).version

def entry_points(
    *, name: str = _ANY, value: str = _ANY, group: str = _ANY, module: str = _ANY, attr: str = _ANY,
) -> EntryPoints:
    first: dict[str, Distribution] = {}
    for dist in _all():
        first.setdefault(dist._normalized_name, dist)
    points = EntryPoints([point for dist in first.values() for point in dist.entry_points])
    return points.select(name=name, value=value, group=group, module=module, attr=attr)

def files(distribution_name: str) -> list[PackagePath] | None:
    return distribution(distribution_name).files

def requires(distribution_name: str) -> list[str] | None:
    return distribution(distribution_name).requires

def _module_of(path: PackagePath) -> str:
    if len(path.parts) > 1:
        return path.parts[0]
    for ending in (".py", ".pyc", ".so", ".pyd"):
        if path.name.endswith(ending):
            return path.name.removesuffix(ending)
    return path.name

def packages_distributions() -> Mapping[str, list[str]]:
    found: dict[str, list[str]] = {}
    for dist in _all():
        declared = (dist.read_text("top_level.txt") or "").split()
        inferred = sorted({_module_of(path) for path in dist.files or []})
        for name in declared or [name for name in inferred if "." not in name]:
            found.setdefault(name, []).append(dist.name)
    return found
