"""Which way of running a program gives the same memory and the same cycles each time."""

import ctypes, json, os, sys
from contextlib import contextmanager
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from bench.measure import CASES, OUT, RUST, SMALLEST, TYPHON, Case, computer, memory, once

LIBC = ctypes.CDLL(None, use_errno=True)


@contextmanager
def way(fixed=False, pinned=False, small=False):
    before, cpus = LIBC.personality(0xFFFFFFFF), os.sched_getaffinity(0)
    if fixed and LIBC.personality(before | 0x0040000) < 0:
        sys.exit("no fixed addresses")
    if pinned:
        os.sched_setaffinity(0, {2})
    if small:
        LIBC.prctl(41, 1, 0, 0, 0)
    try:
        yield
    finally:
        LIBC.personality(before)
        os.sched_setaffinity(0, cpus)
        LIBC.prctl(41, 0, 0, 0, 0)


OUT.mkdir(parents=True, exist_ok=True)
cases = [Case(file.stem, folder) for folder in ("large", "small") for file in sorted((CASES / folder).glob("*.py"))]
found = {"computer": computer(), "programs": {}}
MEMORY = {"now": {}, "fixed": {"fixed": True}, "pinned": {"pinned": True}, "both": {"fixed": True, "pinned": True}}
CYCLES = {"now": {}, "fixed": {"fixed": True}, "fixed small": {"fixed": True, "small": True}, "all": {"fixed": True, "small": True, "pinned": True}}
for case in cases:
    ours, rust = (str(OUT / f"{case.name}-{who}") for who in ("typhon", "rust"))
    once([TYPHON, "build", str(case.python), "-o", ours])
    once([*RUST, *SMALLEST, str(case.rust), "-o", rust])
    raw = {"memory": {name: [] for name in MEMORY}, "cycles": {name: [] for name in CYCLES}}
    for _ in range(5):
        for name, options in MEMORY.items():
            with way(**options):
                raw["memory"][name].append(memory([ours])["memory"])
    for _ in range(7):
        for name, options in CYCLES.items():
            with way(**options):
                one, two = once([ours])[1], once([rust])[1]
                raw["cycles"][name].append([one["cycles"], two["cycles"], one["ran"], two["ran"]])
    found["programs"][case.name] = raw
Path(sys.argv[1]).write_text(json.dumps(found))
