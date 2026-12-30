"""The lines of `traceback`, piece by piece as Python makes them."""
import traceback


def f(n: int) -> None:
    if n == 0:
        raise ValueError("a\nb")
    f(n - 1)


def g() -> None:
    errors: list[Exception] = []
    for n in range(2):
        try:
            f(n)
        except ValueError as error:
            errors.append(error)
    try:
        int("x")
    except ValueError:
        raise ExceptionGroup("two", [*errors, ExceptionGroup("in", [TypeError("b")])])


try:
    g()
except ExceptionGroup as e:
    traceback.print_exception(e)
    for line in traceback.format_exception(e):
        print(repr(line))
    try:
        raise KeyError(3) from e
    except KeyError as other:
        for line in traceback.format_exception(other):
            print(repr(line))
try:
    raise ValueError
except ValueError as e:
    print(traceback.format_exception(e))
print(traceback.format_exception(ValueError("never raised")))


def linked() -> None:
    try:
        int("x")
    except ValueError as e:
        raise TypeError("t\nu") from e


try:
    try:
        linked()
    except TypeError as e:
        raise ExceptionGroup("outer", [e, KeyError("k")])
except ExceptionGroup as e:
    for line in traceback.format_exception(e):
        print(repr(line))


def deep(n: int) -> None:
    if n == 0:
        try:
            linked()
        except TypeError:
            raise OSError("deep")
    deep(n - 1)


for n in (0, 2, 8):
    try:
        deep(n)
    except OSError as e:
        print(traceback.format_exception(e))
        print(traceback.format_exception(e, chain=False))
        if n < 4:
            for limit in (0, 1, 2, -1, -2, 9):
                print(limit, traceback.format_exception(e, limit=limit))
                print(limit, traceback.format_exception(e, limit=limit, chain=False))
try:
    raise ExceptionGroup("g", [ValueError("1")])
except ExceptionGroup as e:
    print(traceback.format_exception(e, chain=False), traceback.format_exception(e, limit=0))
