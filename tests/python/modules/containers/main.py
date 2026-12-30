"""Changes are never lost, whoever makes them."""

import array
import copy
import os
import pickle

import things
from things import CACHE, ROOM, ROWS, SEEN

items = [1, 2, 3]
things.grow(items)
print(items, things.shrink(items, 2) is items, items)
things.turn(names := ["a", "b", "c"])
things.halve(numbers := [1.0, 5.0, -0.0])
print(names, numbers)
outer = [items, []]
print(things.rows(outer), outer, outer[0] is items)
things.turn_rows(some := [[1], [2], [3]], more := [[4]])
print(some, more)
print(things.same_twice(items, items), things.same_twice(items, list(items)), items)
found = {"z": 1}
things.count("b a b", found)
print(found, list(found), things.forget(found, "z") is found, found)
things.nested(lists := {"abc": items, "d": []})
print(lists, lists["abc"] is items)
numbers = {0, 5}
print(things.unite(numbers, [3, 4]) is numbers, sorted(numbers))
room = bytearray(b"xyz")
print(things.fill(room, b"!") is room, room)
try:
    things.fail_late(items)
except ValueError as error:
    print(error, items)
print(things.look([]), things.look(items), things.optional(), things.optional(None), things.optional([1]))
print(things.pairs([("a", [1]), ("b", [])]))

# What compiled code keeps is one thing on both sides.
view = things.cached("n")
things.cached("n")
print(view, view["n"], CACHE == view, dict(view), "n" in view, "x" in view, 3 in view, len(view), view.get("x"))
view["m"] = 5
view.update(k=1)
del view["n"]
print(things.cached("m"), CACHE, view.pop("k"), view.popitem(), view.setdefault("s", 2), view | {"t": 1}, {"t": 1} | view)
view |= {"u": 3}
print(list(view.items()), bool(view), view == {"s": 2, "u": 3}, view != {}, view.copy())
view.clear()
print(things.cached("n"))
for call in [lambda: view["no"], lambda: view.pop("no")]:
    try:
        call()
    except KeyError as error:
        print(type(error).__name__, error)

things.keep([1])
things.keep(list(items))
kept = things.kept()
kept[0].append(2)
kept.append([9])
print(things.kept(), len(kept), kept[-1], kept[0][:], [9] in kept, kept.index([9]))
row = kept[0]
row += [3, 4]
row[0] = 10
row[1:3] = [20, 30, 40]
del row[-1]
row.insert(0, 0)
print(row, things.kept()[0], row == [0, 10, 20, 30, 40], row < [1], row <= [0], row > [], row >= [1], row != row[:])
row.sort(key=lambda item: -item, reverse=False)
print(row, row.pop(), row.pop(0), row.count(20), row * 2, 2 * row, row + [1], [1] + row, sorted(row), list(reversed(row)))
row.reverse()
row.extend(n for n in range(2))
row.remove(0)
del row[::2]
print(row, sum(row), max(row), copy.copy(row), copy.deepcopy(row), pickle.loads(pickle.dumps(row)), row.copy())
row.clear()
print(row, bool(row), kept)
for call in [lambda: row[0], lambda: row.pop(), lambda: row.remove(1), lambda: hash(row), lambda: row.index(3)]:
    try:
        call()
    except (IndexError, ValueError, TypeError) as error:
        print(type(error).__name__)
print(ROWS, ROWS[0], ROWS[1] is ROWS[1])
SEEN.add(3)
SEEN.add(4)
SEEN.discard(3)
SEEN |= {7}
print(sorted(SEEN), 4 in SEEN, "x" in SEEN, len(SEEN), SEEN == {4, 7}, SEEN & {4}, sorted(SEEN | {1}), SEEN - {4}, SEEN.copy())
SEEN.remove(4)
print(SEEN, copy.copy(SEEN), pickle.loads(pickle.dumps(SEEN)), SEEN.isdisjoint({1}), SEEN <= {7, 8})
ROOM.append(100)
ROOM[0] = 65
ROOM += b"!"
print(ROOM, bytes(ROOM), ROOM[1:3], len(ROOM), ROOM == bytearray(b"Abcd!"), ROOM.copy(), things.ROOM is ROOM)

# Memory is shared for the time of a call.
large = array.array("i", range(5000))
things.add_one(memoryview(large))
print(large[:3], large[-1], things.shares(memoryview(large)))
print(things.shares(memoryview(b"ab")), things.shares(memoryview(bytearray(3))), things.shares(memoryview(b"")))
room = bytearray(b"abc")
things.add_one(memoryview(room)[1:])
room.append(0)
print(room)
try:
    things.add_one(memoryview(b"ab"))
except TypeError as error:
    print(error)
view = memoryview(room)
try:
    things.fill(room, b"more")
except BufferError as error:
    print(error, room)
data = bytes(range(256)) * 40
print(things.cut(data, 3), len(things.cut(data, 9000)), things.cut(data, 20000) == data)
for size in (10, 10000):
    part = os.urandom(size)
    whole = things.remembered() + part
    print(things.remember(part), end=" ")
    del part
    data = [bytes(size) for _ in range(10)]
    print(things.remembered() == whole)
