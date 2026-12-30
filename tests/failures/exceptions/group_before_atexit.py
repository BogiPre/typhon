"""A group that nobody catches comes before what `atexit` runs, where nothing is being handled."""

import atexit
import sys


def end() -> None:
    print("bye", sys.exception(), file=sys.stderr)


atexit.register(end)
raise ExceptionGroup("all", [ValueError("a"), ExceptionGroup("b", [KeyError("c")])])
