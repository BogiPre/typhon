"""Groups of exceptions, in the pieces that `traceback` gives."""

import sys
import traceback


def fail(text: str) -> None:
    raise ValueError(text)


def group(*texts: str) -> ExceptionGroup:
    errors: list[Exception] = []
    for text in texts:
        try:
            fail(text)
        except ValueError as error:
            error.add_note("a note\non two lines")
            errors.append(error)
    return ExceptionGroup("some", [*errors, ExceptionGroup("in it", [KeyError("k"), TypeError("two\nlines")])])


def show(error: BaseException) -> None:
    print(traceback.format_exception(error))
    for limit in (0, 1, -1, 5):
        print(limit, traceback.format_exception(error, limit=limit))
    print(traceback.format_exception_only(error), traceback.format_exception_only(error, show_group=True))
    print(traceback.format_exception_only(type(error), error), traceback.format_exception_only(type(error), value=error))


try:
    raise group("a", "b")
except ExceptionGroup as error:
    show(error)
    print(traceback.format_exception(error, chain=False))
    print(traceback.format_exception(type(error), error, error.__traceback__))

try:
    try:
        fail("first")
    except ValueError as cause:
        raise group("c") from cause
except ExceptionGroup as error:
    show(error)
    print(traceback.format_exception(error, chain=False))
    traceback.print_exception(error, file=sys.stdout)

print(traceback.format_exception_only(None), traceback.format_exception_only(ValueError("x"), show_group=True))
