"""`sys.excepthook` gets what nobody catches, and `sys.exc_info` tells what is being handled."""
import atexit
import sys
import traceback
from sys import exc_info
from types import TracebackType


def first(kind: type[BaseException], value: BaseException, trace: TracebackType | None) -> None:
    print("never called", kind, value)


def last(kind: type[BaseException], error: BaseException, trace: TracebackType | None) -> int:
    print("last:", kind.__name__, error, trace is None, issubclass(kind, LookupError))
    if issubclass(kind, KeyboardInterrupt):
        sys.__excepthook__(kind, error, trace)
    for line in traceback.format_exception(kind, error, trace):
        if not line.startswith("  File"):
            print(line, end="")
    sys.stdout.flush()
    sys.exit(0)


def install() -> None:
    sys.excepthook = last


def parts(text: str) -> None:
    print(sys.exc_info()[1], exc_info()[0] is None)
    try:
        int(text)
    except ValueError as error:
        kind, value, trace = sys.exc_info()
        print(kind is ValueError, value is error, trace is None)
        print(traceback.format_exception_only(kind, value))
        print(traceback.format_exception(kind, value, None))
        print(traceback.format_exception(*sys.exc_info())[-1], end="")
    print(sys.exc_info()[1] is None)


parts("no number" * len(sys.argv))
print(sys.excepthook is sys.__excepthook__)
sys.excepthook = first
print(sys.excepthook is first, sys.excepthook is sys.__excepthook__)
sys.excepthook = sys.__excepthook__
print(sys.excepthook is sys.__excepthook__)
install()
atexit.register(print, "bye")
try:
    print({"a": 1}["b" * len(sys.argv)])
except KeyError as error:
    raise IndexError("nothing there") from error
