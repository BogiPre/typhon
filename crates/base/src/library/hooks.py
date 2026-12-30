# What `sys` knows about an exception that nobody handles, and what a program does with it.
import sys
from traceback import _format_of_three
from types import TracebackType
from typing import Callable

def ErrorTrace(error: BaseException) -> str: ...
def Handle(error: BaseException) -> None: ...
def Handled(error: BaseException) -> None: ...
def SystemCall(number: int, first: int, second: int) -> int: ...
def SignalCatch(number: int, action: int) -> int: ...
def OsProcess() -> int: ...

type _Hook = Callable[[type[BaseException], BaseException, TracebackType | None], object]

def excepthook(exctype: type[BaseException], value: BaseException, traceback: TracebackType | None, /) -> None:
    sys.stderr.write("".join(_format_of_three(value, traceback)))

_excepthook: _Hook = excepthook

def _set_excepthook(hook: _Hook) -> None:
    global _excepthook
    _excepthook = hook

# The exception that ends the program, and what ends it once that was shown.
_uncaught: BaseException | None = None
_ending: BaseException | None = None

# One of the next two runs at the end of the program, before what `atexit` knows.
def _show_uncaught() -> None:
    error = _let_go()
    if error is not None:
        sys.stderr.write(ErrorTrace(error))

def _run_excepthook() -> None:
    global _ending
    error = _let_go()
    if error is None:
        return
    try:
        _excepthook(type(error), error, error.__traceback__)
    except SystemExit as exit:
        _ending = _without_text(exit)
    except BaseException as wrong:
        own = ErrorTrace(wrong)
        sys.stderr.write(f"Error in sys.excepthook:\n{own}\nOriginal exception was:\n{ErrorTrace(error)}")

# The exception that somebody has to show. For what runs from here on, nobody handles it any more.
def _let_go() -> BaseException | None:
    global _uncaught, _ending
    _uncaught = error = sys.exception()
    if error is None:
        return None
    Handled(error)
    if isinstance(error, SystemExit):
        _ending = _without_text(error)
        return None
    _ending = error if isinstance(error, KeyboardInterrupt) else SystemExit(1)
    return error

# `sys.exit("text")` writes the text before anything else happens.
def _without_text(exit: SystemExit) -> SystemExit:
    if exit._args is not None:
        return exit
    sys.stderr.write(BaseException.__str__(exit) + "\n")
    return SystemExit(1)

def _end_after_hook() -> None:
    if _uncaught is not None:
        Handle(_uncaught)
    if isinstance(_ending, KeyboardInterrupt):
        sys.stdout.flush()
        # Python ends itself with the signal, so whoever started the program sees that.
        SignalCatch(2, 0)
        SystemCall(4, OsProcess(), 2)
        raise SystemExit(130)
    if _ending is not None:
        raise _ending
