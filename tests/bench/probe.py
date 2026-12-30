"""Raw numbers of every round, for a decision about how to sum them up."""

import json, sys, time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from bench.measure import CASES, OUT, RUST, SMALLEST, TYPHON, Case, computer, events, memory, once

OUT.mkdir(parents=True, exist_ok=True)
names = sys.argv[2:]
cases = [Case(file.stem, folder) for folder in ("large", "small") for file in sorted((CASES / folder).glob("*.py"))]
found = {"computer": computer(), "events": list(events()), "programs": {}}
print(found, flush=True)
spent = {"building": 0.0, "running": 0.0, "memory": 0.0}
for case in cases:
    if names and case.name not in names:
        continue
    files = {"ours": str(OUT / f"{case.name}-typhon"), "rust": str(OUT / f"{case.name}-rust")}
    builds = {
        "ours": [TYPHON, "build", str(case.python), "-o", files["ours"]],
        "rust": [*RUST, *SMALLEST, str(case.rust), "-o", files["rust"]],
    }
    raw = {}
    begin = time.perf_counter()
    raw["building"] = [{who: once(command)[1] for who, command in builds.items()} for _ in range(3)]
    middle = time.perf_counter()
    raw["running"] = [{who: once([file])[1] for who, file in files.items()} for _ in range(15)]
    after = time.perf_counter()
    raw["memory"] = [{who: memory([file]) for who, file in files.items()} for _ in range(2)]
    raw["size"] = {who: Path(file).stat().st_size for who, file in files.items()}
    end = time.perf_counter()
    for name, value in zip(spent, (middle - begin, after - middle, end - after)):
        spent[name] += value
    found["programs"][case.name] = raw
hello = str(CASES / "small" / "hello.py")
found["start"] = [once([TYPHON, "run", hello], is_cold=True)[1] for _ in range(40)]
found["spent"] = spent
print(spent)
Path(sys.argv[1]).write_text(json.dumps(found))
