"""Imports in the same line as something else, late ones, and those without a statement."""

if True: from helpers import NAME
if NAME: import helpers; print(helpers.NAME)
import os.path as path; from shapes import (
    square,
    circle as ring,
)
import texts; from numbers_of import ONE, TWO as two
lazy import json
lazy from json import loads as read


def show() -> None:
    from shapes import square as other; import shapes
    print(other(2), shapes.circle(1))


print(NAME, square(3), ring(2), path.basename("a/b"))
print(texts.NAME, ONE, two, __import__("late").NAME, json.dumps(read("[1]")))
show()
