# Functions that run when the program ends, the last one first.
import sys
from builtins.hooks import _end_after_hook, _show_uncaught
from typing import Any, Callable

def ErrorTrace(error: BaseException) -> str: ...

class _AtExit:
    def __init__(self, function: object, run: Callable[[], Any]) -> None:
        self.function = function
        self.run = run

_all: list[_AtExit] = []

def register[T](func: Callable[[], T], /) -> Callable[[], T]:
    _all.append(_AtExit(func, func))
    return func

def register[**P, T](func: Callable[P, T], /, *args: P.args, **kwargs: P.kwargs) -> Callable[P, T]:
    _all.append(_AtExit(func, lambda: func(*args, **kwargs)))
    return func

def register[*Ts, T](func: Callable[[*Ts], T], /, *args: *Ts) -> Callable[[*Ts], T]:
    _all.append(_AtExit(func, lambda: func(*args)))
    return func

def unregister(func: object, /) -> None:
    _all[:] = [entry for entry in _all if entry.function != func]

def _clear() -> None:
    _all.clear()

def _ncallbacks() -> int:
    return len(_all)

def _run_exitfuncs() -> None:
    while _all:
        entry = _all.pop()
        try:
            entry.run()
        except BaseException as error:
            print(f"Exception ignored in atexit callback:\n{ErrorTrace(error)}", end="", file=sys.stderr)
