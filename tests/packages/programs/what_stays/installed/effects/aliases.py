import os

items: list[int] = []
_all = items
_all.append(3)


class Config:
    debug = False


Config.debug = True

_environ = os.environ
_environ["TYPHON_EFFECT"] = "set"

total = 0
for _number in (1, 2, 3):
    total += _number


def where() -> str:
    return os.environ["TYPHON_EFFECT"]
