"""Only tests about Python itself are answered before the program runs. Others only look like that."""

import sys
from collections.abc import Iterator

import settings
from settings import TYPE_CHECKING, platform


class System:
    platform = "none"
    version_info = (1, 0)
    name = "none"


def asked(name: str) -> bool:
    print("asked", name)
    return name == "yes"


def with_own_object(os: System, sys: System) -> list[str]:
    found: list[str] = []
    if os.name == "none":
        found.append("name")
    if sys.platform == "none":
        found.append("platform")
    if sys.version_info >= (3, 0):
        found.append("new")
    else:
        found.append("old")
    return found


def with_effects() -> None:
    if asked("yes") and sys.platform == "none":
        print("never")
    elif asked("no") or sys.version_info >= (3, 0):
        print("done")


def numbers(is_first: bool) -> Iterator[int]:
    yield 1
    if sys.version_info < (3, 0):
        yield 2


def nothing_more() -> Iterator[int]:
    if sys.version_info < (3, 0):
        yield 1


count = 1


def changed() -> int:
    if sys.version_info < (3, 0):
        global count
    count = 5
    return count


def texts() -> list[bool]:
    found = [False, False]
    if sys.platform in ("dar" "win", "lin" "ux", "win" "32"):
        found[0] = True
    if "3" in sys.platform or sys.version_info[:2] >= (3, 15):
        found[1] = True
    return found


if settings.TYPE_CHECKING:
    print("settings", settings.platform)
if TYPE_CHECKING:
    print("its name", platform)
if settings.version_info >= (3, 0):
    print("new")
else:
    print("old")
print(with_own_object(System(), System()))
with_effects()
print(list(numbers(True)), list(nothing_more()))
print(changed(), count)
print(texts())
