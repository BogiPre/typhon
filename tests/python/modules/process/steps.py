"""Things that a whole program does, inside of another one."""

import atexit
import os
import sys

print("the module starts")
_log = open(os.environ["LOG"], "w")


def say(text: str) -> None:
    print("compiled:", text)


def warn(text: str) -> None:
    print(text, file=sys.stderr)


def note(text: str) -> None:
    _log.write(text + "\n")


def arguments() -> list[str]:
    return sys.argv


def at_end(text: str) -> None:
    atexit.register(say, text)


class Ended:
    """Says when it goes away."""

    def __init__(self, name: str) -> None:
        self.name = name

    def __del__(self) -> None:
        print("gone:", self.name)


def lose(name: str) -> int:
    kept = Ended(name)
    raise ValueError(kept.name)


def missing(path: str) -> bool:
    return not os.path.exists(path)


def part(data: bytes) -> None:
    sys.stdout.buffer.write(data)
    sys.stdout.flush()


def count(items: list[int]) -> int:
    return len(items)


def fill(items: list[int]) -> None:
    items.append(1)
    print(len(items), flush=True)
    items.append(2)


def slow(limit: int) -> int:
    return sum(n % 7 for n in range(limit))


def _last() -> None:
    print("the module ends")


atexit.register(_last)
