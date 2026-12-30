"""What only compiled code does: it wants exactly the types that are written, and says so."""

import array
import copy
import pickle
import sys

import strict
from strict import Color, Open, Pair, Point


def show(call, *args, **more):
    try:
        print("fine", call(*args, **more))
    except Exception as error:
        print(type(error).__name__ + ":", error)


class Text(str):
    pass


show(strict.number, "1")
show(strict.number, 1.0)
show(strict.number, True)
show(strict.number, None)
show(strict.number, 2**63)
show(strict.number, -(2**63) - 1)
show(strict.real, 1)
show(strict.real, "1")
show(strict.text, b"a")
show(strict.text, Text("a"))
show(strict.text, "\ud800")
show(strict.data, "a")
show(strict.data, bytearray(b"a"))
show(strict.choice, 1.5)
show(strict.choice, ["a"])
show(strict.choice, 2**70)
show(lambda: strict.Sum(1).most)
show(lambda: strict.Sum.most)
show(lambda: strict.Card(1) == strict.Card(1))
show(lambda: strict.Card(1) == 1)
show(strict.items, (1, 2))
show(strict.items, [1, "a"])
show(strict.items, [1, 2**64])
show(strict.table, {"a": [1.0, 2]})
show(strict.table, {1: []})
show(strict.table, {"a": 1})
show(strict.pair, (1, 2))
show(strict.pair, (1,))
show(strict.pair, [1, "a"])
show(strict.named, (1, 2.0))
show(strict.named, Pair("a", 1.0))
show(strict.named, both=Pair(1, 1.0))
show(strict.color, 1)
show(strict.color, Color.RED)
show(strict.point, 1)
show(strict.point, Point.__new__(Point))
show(strict.points, [Point(1.0), None])
show(strict.numbers, {1, "a"})
show(strict.numbers, frozenset())
show(strict.room, b"")
show(strict.rest, 1, 2, "3")
show(strict.rest, a=1)
show(strict.rest, 1, a="b")

p = Point(1.0)
show(Point, 1)
show(p.scale, 2)
show(p.scale, by="2")
show(lambda: p + 1)
show(lambda: 1 + p)
show(lambda: p == 1)
show(setattr, p, "x", "a")
show(setattr, p, "y", 1.0)
show(setattr, Point, "y", 1.0)
show(delattr, p, "x")
show(copy.copy, p)
show(pickle.dumps, p)
show(type, "Below", (Point,), {})
show(type, "Below", (Open,), {})
show(Point.scale, 1, 2.0)
print(p.x, type(p))

# Nothing in compiled code stays behind when only Python has the list.
row = [1]
show(strict.keep, row)
show(strict.keep, list(row))
show(strict.keep, [5])
show(strict.keep_all, [row])
show(strict.keep_all, [[6], [7]])
show(strict.keep_one, {"a": row})
show(strict.keep_one, {"a": [8]})
show(strict.keep_and_return, row)
print(row)

# A `memoryview` can be anything with memory.
data = array.array("h", [1, 2])
show(strict.keep_view, data)
data.append(3)
print(data, strict.kept_view())
show(strict.keep_view, b"ab")
show(strict.keep_view, [1])
show(strict.keep_view, array.array("d", [1.0]))
show(strict.keep_view, memoryview(bytes(4)).cast("B", (2, 2)))
show(strict.keep_view, memoryview(b"abcd")[::2])

print(strict.table_of(1))
view = strict.table_of(2)
show(lambda: view[1])
show(lambda: view[[]])
show(lambda: [] in view)
show(view.__setitem__, 1, 2)
show(view.update, a="b")
show(view.pop, 1)

show(strict.large, 2**40)
show(strict.deep, 0)
show(strict.called)
show(setattr, strict, "calls", 5)
show(setattr, strict, "LIMIT", 5)
show(delattr, strict, "LIMIT")
strict.more = 1
print(strict.calls, strict.LIMIT, strict.more)

empty = []
show(strict.both, [1], ["a"])
show(strict.both, empty, empty)
show(strict.spoil, {}, strict.Moody())


def deeper():
    """Until there is no room left to make an exception."""
    try:
        strict.number("1")
    except TypeError:
        return deeper()


show(deeper)

# After something that isn't supported, nobody knows what the compiled code has.
data = array.array("h", [1])
show(strict.stop, data)
data.append(2)
show(strict.number, 1)
del sys.modules["strict"]
show(__import__, "strict")
