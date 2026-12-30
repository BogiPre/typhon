"""Exceptions of compiled code are those of Python, with a traceback."""

import json
import traceback

import risky


def show(call, *args):
    try:
        print(call(*args))
    except BaseException as error:
        print(type(error).__name__, repr(error), error.args, vars(error) if not hasattr(error, "reason") else "")
        told(error)


def told(error, how=""):
    places = [f"{place.name}:{place.lineno}" for place in traceback.extract_tb(error.__traceback__)]
    print("   ", how, type(error).__name__, *places[how == "":])
    if error.__cause__ is not None:
        told(error.__cause__, "because of")
    elif error.__context__ is not None:
        told(error.__context__, "after")


show(risky.item, [1], 3)
show(risky.item, [1], 0)
show(risky.deep, 3)
show(risky.wrapped, "x")
show(risky.second, {}, "a")
show(risky.second, {"zero": 0}, "a")
show(risky.opened, "/nothing/here")
show(risky.leave, 3)
show(risky.leave, "bye")
show(risky.noted)
show(risky.sure, -1)
show(risky.parse, "3")
show(risky.by_call)

try:
    risky.check(50)
except risky.TooLarge as error:
    print(error.size, error.reason.code, error, isinstance(error, ValueError), type(error) is risky.TooLarge)
try:
    risky.check(500)
except risky.TooLarge as error:
    print(type(error), error.size, error.reason, error.extra, risky.TooLarge.__doc__)
print(risky.caught(50), risky.caught(5), risky.caught(1000))
print(risky.TooLarge(3), risky.TooLarge(3).size, risky.Missing(1, 2).args)
try:
    risky.several()
except* ValueError as group:
    print([type(error).__name__ for error in group.exceptions], group.exceptions[1].size)
except* KeyError as group:
    print(group, group.exceptions)
try:
    risky.opened("/nothing/here")
except FileNotFoundError as error:
    print(error.errno, error.strerror, error.filename)
try:
    risky.parse("[1, ")
except json.JSONDecodeError as error:
    print(error.pos, error.msg, error.lineno)
try:
    risky.decoded(b"a\xff")
except UnicodeDecodeError as error:
    print(error, error.encoding, error.object, error.start, error.end, error.reason)
try:
    risky.again(0)
except RecursionError as error:
    print(error)
print(risky.item([5], 0))
try:
    risky.wrapped("y")
except LookupError:
    traceback.print_exc(limit=-1)
raise SystemExit(risky.item([0], 0))
