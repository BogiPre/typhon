"""A function for `sys.excepthook` that fails, for an exception that has another one as its context."""

import sys
from types import TracebackType


def hook(kind: type[BaseException], error: BaseException, tb: TracebackType | None) -> None:
    raise KeyError("own")


sys.excepthook = hook
try:
    int("k")
except ValueError:
    raise RuntimeError("outer")
