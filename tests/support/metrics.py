"""Measures Typhon, and draws the pictures with its numbers for the README.

    python3 tests/support/metrics.py target/metrics

Two pictures go into this folder, each for a light and a dark page: `progress` says how much of Python works, and
`quality` how good Typhon is and how that has changed. `metrics.json` has the numbers, the newest last, and
`README.md` says them as text, which is also printed. If the folder has a `metrics.json`, its numbers are the ones
before. `--coverage` is a file with what `coverage.py --json` has printed, and the instructions are from the `speed.json`
that `tests/speed.py --live` leaves in the folder. Without them, there are no such numbers.

A shared computer can't tell how long something takes, so the time to start is from `docs/performance.md`.
"""

import argparse
import json
import platform
import re
import subprocess
import tempfile
from datetime import date
from html import escape
from pathlib import Path
from typing import Any

import count

ROOT = count.ROOT
PAGE = ROOT / "docs" / "performance.md"

type Entry = dict[str, Any]  # `commit`, `date`, `system`, `progress` with what works and all, and `quality`
type Row = tuple[str, str, float | None]  # a name, a number as text, and what to compare

QUALITY = {
    "coverage": ("Rust code that tests reach", "{:.1f} %"),
    "programs": ("Tests that match CPython", "{:,}"),
    "unsafe": ("Blocks of `unsafe` code", "{:,}"),
    "largest": ("Largest file", "{:,} lines"),
    "ran": ("Instructions, Rust is 1", "{:.2f}"),
    "start": ("Compile and run “hello”", "{:.1f} ms"),
    "size": ("A finished “hello”", "{:.1f} KB"),
}
# So many entries stay in `metrics.json`, and make the lines in the picture.
KEPT = 50

# GitHub's own colors for text, on a page that shows through.
COLORS = {
    "light": {"text": "#1f2328", "quiet": "#59636e", "line": "#d1d9e0", "bar": "#257de0", "track": "#cce3fd"},
    "dark": {"text": "#f0f6fc", "quiet": "#9198a1", "line": "#3d444d", "bar": "#338ced", "track": "#1c3a5e"},
}
# On a phone, a picture gets only a little smaller. On a larger screen, two fit next to each other, with a gap.
WIDTH, GAP, FIRST, STEP = 390, 24, 56, 40
SYSTEMS = {"aarch64": "ARM64", "arm64": "ARM64", "Darwin": "macOS"}


def tests(folder: Path) -> int:
    """How many programs the test suite finds in a folder. All files around a `main.py` are one."""
    if (folder / "main.py").exists():
        return 1
    return sum(tests(path) if path.is_dir() else path.suffix == ".py" for path in folder.iterdir())


def unsafe(code: str) -> int:
    return len(re.findall(r"\bunsafe\s*\{", re.sub(r"//.*", "", code)))


def reached(coverage: str) -> float:
    """The percentage of the lines, rounded down, so that 100 means all of them."""
    total = json.loads(coverage)["total"]
    return 1000 * total["covered"] // total["lines"] / 10


def cell(page: str, row: str, column: str) -> str:
    """What the first table with this row and this column has there."""
    header: list[str] = []
    for line in page.splitlines():
        cells = [text.strip() for text in line.strip("|").split("|")]
        if column in cells:
            header = cells
        elif header and cells[0].startswith(row):
            return cells[header.index(column)]
    raise ValueError(f"no table has {row} and {column}")


def quality(coverage: Path | None, speed: Entry | None) -> dict[str, float | None]:
    sources = {path: path.read_text() for kind in ("rs", "py") for path in ROOT.glob(f"crates/*/src/**/*.{kind}")}
    found: dict[str, float | None] = {"coverage": reached(coverage.read_text()) if coverage else None}
    found["programs"] = sum(tests(ROOT / "tests" / kind) for kind in ("programs", "failures"))
    found["unsafe"] = sum(unsafe(code) for path, code in sources.items() if path.suffix == ".rs")
    found["largest"] = max(len(code.splitlines()) for code in sources.values())
    found["ran"] = speed["mean"]["large"]["ran"] if speed else None
    found["start"] = float(cell(PAGE.read_text(), "`hello`", "`typhon run`, with compiling").removesuffix(" ms"))
    with tempfile.TemporaryDirectory() as folder:
        hello = Path(folder) / "hello"
        command = [count.TYPHON, "build", ROOT / "tests/speed/small/hello.py", "-o", hello]
        subprocess.run(command, check=True, stdout=subprocess.DEVNULL)
        found["size"] = hello.stat().st_size / 1000
    return found


def measured(coverage: Path | None, speed: Entry | None) -> Entry:
    command = ["git", "-C", ROOT, "log", "-1", "--abbrev=8", "--format=%h %cs"]
    commit, day = subprocess.run(command, check=True, capture_output=True, text=True).stdout.split()
    return {
        "commit": commit,
        "date": day,
        "system": " ".join(SYSTEMS.get(part, part) for part in (platform.machine(), platform.system())),
        "progress": {part.name: [part.works, part.all] for part in count.parts()},
        "quality": quality(coverage, speed),
    }


def joined(entries: list[Entry], now: Entry) -> list[Entry]:
    """The history with a new commit. The same commit again replaces its numbers. Those of another system go, because
    Python has other modules there, and a program another size."""
    same = [each for each in entries if each.get("system") == now["system"] and each["commit"] != now["commit"]]
    return [*same, now][-KEPT:]


def shown(key: str, value: float | None) -> str:
    return "–" if value is None else QUALITY[key][1].format(value)


def rows(entry: Entry) -> list[Row]:
    progress = [(name, f"{works:,} of {of:,}", works) for name, (works, of) in entry["progress"].items()]
    quality = entry["quality"]
    return progress + [(name, shown(key, quality.get(key)), quality.get(key)) for key, (name, _) in QUALITY.items()]


def as_text(entries: list[Entry]) -> str:
    """The newest numbers as a table, with what changed since the ones before."""
    *_, before, now = [{}, *entries]
    old = {name: value for name, _, value in rows(before)} if before else {}
    text = f"Typhon at {now['commit']}, {now['date']}, on {now['system']}"
    text += f", compared with {before['commit']}\n\n" if before else "\n\n"
    text += "| | | Change |\n|---|--:|--:|\n"
    for name, number, value in rows(now):
        is_known = value is not None and old.get(name) is not None
        change = round(value - old[name], 2) if is_known else 0
        text += f"| {name} | {number} | {f'{change:+,g}' if change else ''} |\n"
    return text


def text_at(x: float, y: float, kind: str, text: str) -> str:
    return f'<text x="{x}" y="{y}" class="{kind}">{escape(text.replace("`", ""))}</text>'


def trend(values: list[float], y: float) -> str:
    """A thin line of how a number moved. It is as high as a twentieth of the number, or more, so little stays flat."""
    left, width, height = 222, 64, 14
    middle = (max(values) + min(values)) / 2
    span = max(max(values) - min(values), abs(middle) / 20) or 1
    points = [
        (left + width * place / (len(values) - 1), y - height * (value - middle) / span)
        for place, value in enumerate(values)
    ]
    line = " ".join(f"{x:.1f},{y:.1f}" for x, y in points)
    x, y = points[-1]
    return f'<polyline points="{line}"/><circle cx="{x:.1f}" cy="{y:.1f}" r="2"/>'


def progress_rows(entries: list[Entry]) -> list[str]:
    drawn = []
    for place, (name, (works, of)) in enumerate(entries[-1]["progress"].items()):
        y = FIRST + STEP * place
        parts = [text_at(0, y, "name", name), text_at(WIDTH - 54, y, "of", f"{works:,} of {of:,}")]
        parts.append(text_at(WIDTH, y, "number", f"{100 * works // of} %"))
        parts.append(f'<rect class="track" y="{y + 10}" width="{WIDTH}" height="4" rx="2"/>')
        parts.append(f'<rect class="bar" y="{y + 10}" width="{WIDTH * works / of:.1f}" height="4" rx="2"/>')
        drawn.append("".join(parts))
    return drawn


def quality_rows(entries: list[Entry]) -> list[str]:
    drawn = []
    for place, (key, (name, _)) in enumerate(QUALITY.items()):
        y = FIRST + STEP * place
        parts = [text_at(0, y, "name", name), text_at(WIDTH, y, "number", shown(key, entries[-1]["quality"].get(key)))]
        known = [each for entry in entries if (each := entry["quality"].get(key)) is not None]
        if len(known) > 1:
            parts.append(trend(known, y - 5))
        parts.append(f'<rect class="line" y="{y + 11.5}" width="{WIDTH}" height="1"/>')
        drawn.append("".join(parts))
    return drawn


def picture(title: str, drawn: list[str], note: str, colors: dict[str, str]) -> str:
    width, height = WIDTH + GAP, FIRST + STEP * len(drawn) + 16
    lines = "\n".join([text_at(0, 18, "title", title), *drawn, text_at(0, height - 18, "note", note)])
    return f"""<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {width} {height}"
  width="{width}" height="{height}" role="img">
<title>{title}</title>
<style>
text {{ font: 15px system-ui, -apple-system, "Segoe UI", "Noto Sans", Arial, sans-serif; fill: {colors["text"]} }}
.title {{ font-size: 17px; font-weight: 600 }}
.number {{ font-weight: 600; text-anchor: end }}
.of {{ font-size: 14px; fill: {colors["quiet"]}; text-anchor: end }}
.note {{ font-size: 13px; fill: {colors["quiet"]} }}
.track {{ fill: {colors["track"]} }}
.line {{ fill: {colors["line"]} }}
.bar, circle {{ fill: {colors["bar"]} }}
polyline {{ fill: none; stroke: {colors["quiet"]}; stroke-width: 1.5; stroke-linejoin: round }}
</style>
{lines}
</svg>
"""


def write(folder: Path, entries: list[Entry]) -> None:
    now = entries[-1]
    day = date.fromisoformat(now["date"])
    when = f"Measured on {now['system']} at {now['commit']}, {day.day} {day:%b %Y}"
    for mode, colors in COLORS.items():
        progress = picture("How much of Python works", progress_rows(entries), "Compared with CPython 3.15", colors)
        (folder / f"progress-{mode}.svg").write_text(progress)
        (folder / f"quality-{mode}.svg").write_text(picture("Quality", quality_rows(entries), when, colors))
    (folder / "metrics.json").write_text("[\n" + ",\n".join(map(json.dumps, entries)) + "\n]\n")
    (folder / "README.md").write_text(as_text(entries))


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("folder", type=Path)
    parser.add_argument("--coverage", type=Path, metavar="FILE")
    args = parser.parse_args()
    known = args.folder / "metrics.json"
    before = json.loads(known.read_text()) if known.exists() else []
    speed = args.folder / "speed.json"
    entries = joined(before, measured(args.coverage, json.loads(speed.read_text())[-1] if speed.exists() else None))
    args.folder.mkdir(parents=True, exist_ok=True)
    write(args.folder, entries)
    print(as_text(entries))


if __name__ == "__main__":
    main()
