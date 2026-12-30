"""A function for `sys.excepthook` that ends the program with a number of its own."""

import atexit
import sys
from types import TracebackType


def hook(kind: type[BaseException], error: BaseException, tb: TracebackType | None) -> None:
    print("hook", kind.__name__, error)
    sys.stdout.flush()
    sys.exit(7)


atexit.register(lambda: print("bye"))
sys.excepthook = hook
raise KeyboardInterrupt("x")
