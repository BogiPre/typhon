"""A function for `sys.excepthook` that fails with a chain of its own.
Inside of it, nothing is being handled."""

import sys
from types import TracebackType


def hook(kind: type[BaseException], error: BaseException, tb: TracebackType | None) -> None:
    print("in hook", sys.exception(), sys.exc_info()[0] is None)
    try:
        int("k")
    except ValueError as wrong:
        raise KeyError("own") from wrong


sys.excepthook = hook
raise RuntimeError("outer")
