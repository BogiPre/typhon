"""Branches that ask about Python, the system or a module: only the one that runs is read."""

import os
import sys
import typing
from typing import TYPE_CHECKING


class Shape:
    if sys.version_info >= (3, 12):
        size: int = 1

        def area(self) -> int:
            return self.size * 2
    else:
        def area(self) -> int:
            return unicode(1)

    if sys.version_info.major == 2: sides = long(3)
    if sys.version_info[0] == 3: sides = 4

    if sys.platform == "a system that nobody has":
        def later(self) -> int:
            return nothing_like_this

    def name(self) -> str:
        return "shape"


def in_function() -> int:
    if sys.platform == "a system that nobody has":
        import its_own_module

        return its_own_module.answer
    elif sys.version_info[:2] < (3, 0):
        return unicode(3)
    return 5


def only_other(value: int) -> int:
    if sys.version_info[1:2] == (0,):
        value = unicode(value)
    return value


def after_another_test(value: int) -> str:
    if value > 3:
        return "big"
    elif sys.platform.startswith(("nobody", "has this")):
        return unicode(value)
    elif not typing.TYPE_CHECKING and (3, 8) <= sys.version_info < (4,):
        return "small"
    else:
        return never(value)


def before_another_test(value: int) -> str:
    if sys.version_info < (3,):
        return unicode(value)
    elif value > 3:
        return "big"
    return "small"


# The whole version has more parts than this one, so it comes after it.
if sys.version_info > (3, 15, 3) and "a system" != sys.platform:
    print("later")
if sys.version_info == (3, 15, 3):
    print(never)
if not (sys.version_info.minor >= 15 or sys.implementation.name in ("pypy", "jython")):
    print(never)
if os.name not in ("nt", "posix"):
    print(never)
if "nobody" in sys.platform or sys.implementation.name.startswith("jy"):
    print(never)
else:
    class OnlyHere:
        value = 1

    print(OnlyHere.value)

if TYPE_CHECKING:
    from nowhere import Unknown
else:
    print("runs")

shape = Shape()
print(shape.area(), shape.sides, shape.name(), in_function(), only_other(4))
print(after_another_test(1), after_another_test(4), before_another_test(1), before_another_test(4))

# Not every test like this is settled.
major = 3
if sys.version_info[0] == major:
    print("the same")
if sys.version_info >= (3, 0) and major == 3:
    print("both")
if (sys.version_info.major, sys.version_info.minor) >= (3, 1):
    print("a pair")

try:
    import json
    HAS_JSON = True
except ImportError:
    json = None
    HAS_JSON = False
else:
    print(json.dumps({"a": 1}))
print(HAS_JSON, json.loads("[2]"))

try:
    from collections import Mapping, nothing
except (ImportError, AttributeError):
    from collections.abc import Mapping
print(isinstance({}, Mapping))

try:
    import nowhere_at_all, string
    from nowhere_at_all import something
except ModuleNotFoundError:
    try:
        import nowhere_either
    except Exception:
        class Instead:
            """It stands for what isn't there."""

            def answer(self) -> int:
                return 42
except ImportError:
    print(never)
else:
    print(nowhere_at_all.something)
print(Instead().answer())


def imports_inside() -> str:
    try:
        from nowhere import dumps
    except:
        from json import dumps
    return dumps([1, 2])


print(imports_inside())
