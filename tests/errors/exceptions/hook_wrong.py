"""Functions that can't be there for `sys.excepthook`, and what no traceback tells yet."""
import sys
from types import TracebackType


def too_few(kind: type[BaseException], error: BaseException) -> None:
    print(kind, error)


def other_types(kind: int, error: BaseException, trace: TracebackType | None) -> None:
    print(kind, error, trace)


def places(kind: type[BaseException], error: BaseException, trace: TracebackType | None) -> None:
    if trace is not None:
        print(trace.tb_lineno, trace.tb_frame, trace.tb_next)


sys.excepthook = too_few
sys.excepthook = other_types
sys.excepthook = places
sys.excepthook = None
