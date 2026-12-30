"""Objects of compiled classes, and classes that exist on both sides."""

import inspect
from dataclasses import FrozenInstanceError

import shapes
from shapes import Access, Amount, Color, Counter, Level, Mark, Pair, Point, Quick, Shape, Solid, Square, Table, Version
from shapes import Label, Weight, Word


def show(call):
    try:
        print(call())
    except Exception as error:
        print(type(error).__name__, error)


p = Point(3.0, 4.0)
print(p, p.length(), p + Point(1.0), p == Point(3.0, 4.0), p != Point(3.0), p != 3, p == None, p.tags, -p)
p.tags.append("hi")
p.x = 1.5
print(p, p.tags, p.tags[0], list(p.tags), Point(1.0, tags=["a"]), Point.__match_args__, Point.__doc__, Point.length.__doc__)
show(lambda: hash(p))
show(lambda: Point())
show(lambda: Point(1.0, z=1))
show(lambda: p.nothing)
show(lambda: p < p)
match p:
    case Point(x, y):
        print(x, y)

v = Version(1)
print(v < Version(1, 2), v >= v, hash(v) == hash(Version(1)), v.next(), {v: 1}[Version(1)], v.major, sorted([v.next(), v]))
try:
    v.major = 2
except FrozenInstanceError as error:
    print(error)
try:
    del v.minor
except FrozenInstanceError as error:
    print(error)
print(shapes.newest([v, v.next()]) == Version(1, 1), shapes.newest([]))
m = Mark("a")
print(m == m, m == Mark("a"), len({m, Mark("a")}), m.name)

s = shapes.make_shape(3.0)
print(type(s).__name__, type(s) is Square, s.area(), s.sides, Shape.sides, s.title, len(s), str(s), isinstance(s, Shape))
s.title = "BIG"
print(s.name, Shape.count([s, s]), Shape.count([], start=2), type(Shape.unit()).__name__, Square.unit().area())
print(s.half is s.half, s.half.size, s.parts, Square(1.0, parts=[1]).parts, shapes.areas([s, Square(1.0)]))
print(Shape.title.__doc__, Shape.__doc__, Shape.count.__doc__, issubclass(Square, Shape), Square.__mro__[1] is Shape)
show(lambda: Square(size=1.0).nothing)
show(lambda: Shape("a"))
show(lambda: Shape())
show(Solid)

print([type(shape).__name__ for shape in shapes.tiles()], shapes.tiles()[1].edge, shapes.filled().area())
show(lambda: setattr(shapes.Tile(1.0), "edge", 2.0))
show(lambda: delattr(shapes.Tile(1.0), "edge"))
print([shapes.same(value) for value in [Color.RED, p, Pair(1), 3, None]], shapes.same(p) is p)

# A class can have a value for what its objects have too.
print(Point.y, Counter.step, Counter().step, Counter(4).step, Counter.name, Quick.step, Quick().step, Quick(2).step)
print(Amount.unit, Weight.unit, Weight.lowest, Point.y, Quick.limit, hasattr(Point, "tags"), Weight(1.5), Amount(2.0, places=3), int(Amount(2.5)), +Amount(1.0))
show(lambda: Amount(1.0, text="a"))
show(lambda: Point.x)
show(lambda: Weight.value)
show(lambda: Quick(1).limit)

items = [p, Point(0.0)]
shapes.move(items, 1.0)
print(items, items[0] is p, shapes.ORIGIN, shapes.ORIGIN is shapes.ORIGIN)

print(shapes.paint(Color.RED, Access.READ, Level.LOW, Word.YES), shapes.BEST is Color.GREEN, Color.RED.other, Color("r"))
print(shapes.paint(Color.GREEN, Access(0), Level.HIGH, Word.NO), Color.__doc__, list(Color), Word.NO == "no", Level.LOW + 1)
print(shapes.swap(Pair(3, "xax")), shapes.swap((1, "a") and Pair(1)), Pair(2).both(), Pair._fields, Pair(1) == (1, "x"))
print([shapes.describe(value) for value in [p, Pair(4), Color.RED, 5]])

print(shapes.names([shapes.Tree("a", [shapes.Tree("b"), shapes.Tree("c", [])]), shapes.Tree("d")]))

class Anything:
    def __eq__(self, other):
        return True


# Only a comparison that gives no answer leaves it to the other side.
print(Label("a") == Anything(), Table() == Anything(), Anything() == Table(), Label("a") != Anything(), Label("a") == 1)
print(Label("a") == Label("a"), Label("a") != Label("a"), Label("a") != Label("b"), Label("a") == None, [1, "a"] == [Label("a")])

t = Table()
print(bool(t), t, t == Table(), t != Table(), t == 1)
t["a"] = Table.Row([1, 2])
t["a"].items.append(3)
print(bool(t), "a" in t, t["a"].items, t(), t(3), t(count=2), t * 5, 5 * t, Table() < t, t > Table(), t == Table())
show(lambda: t["b"])
del t["a"]
print("a" in t, list(t.rows), type(t).__name__, Table.Row.__qualname__, Table.__module__)

node = shapes.chain(3)
values = []
while node is not None:
    values.append(node.value)
    node = node.after
print(values)
ring = shapes.chain(2)
ring.after.after = ring
print(ring.after.after is ring, ring.after.after.value)
ring.after = None

print(inspect.isclass(Table), inspect.isclass(vars(Table)["Row"]), callable(Table().__call__))
many = [Point(float(n), tags=[str(n)]) for n in range(1000)]
print(sum(point.x for point in many), sum(len(point.tags[0]) for point in many))
