"""A function for `sys.excepthook` that fails itself, and what runs after it."""
import atexit
import sys
import traceback
from types import TracebackType


def hook(kind: type[BaseException], error: BaseException, tb: TracebackType | None) -> None:
    traceback.print_exception(kind, error, tb)
    raise KeyError("in the hook")


def install() -> None:
    sys.excepthook = hook


atexit.register(lambda: print("bye", file=sys.stderr))
install()
try:
    int("k")
except ValueError as error:
    raise RuntimeError("outer") from error
