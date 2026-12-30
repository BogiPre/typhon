"""Numbers, texts, bytes, tuples and unions in both directions, and all ways to pass them."""

import plain
from plain import add, half, kind, shout

print(plain.__name__, plain.__doc__, add.__doc__, add.__name__, half.__doc__)
print(add(1), add(1, 5), add(b=3, a=4), add(a=1), add(*[1], **{"b": 2}))
print(half(3.0), half(1e300, 1e-300), half(float("nan")), half(-0.0, 5.0), half(x=1.0, by=4.0))
print(plain.is_even(4), plain.is_even(-3), plain.either(False), plain.either(False, False), plain.either(b=False, a=True))
print(shout("ab"), shout("ab", 2), shout("ab", end="?"), shout("ä", times=3, end=""), shout("😀\0ß"))
print(plain.flip(b"abc\0\xff"), plain.flip(b""), plain.nothing(), plain.nothing(3), plain.nothing(None))
print(plain.maybe(None), plain.maybe("  "), plain.maybe(" x "))
print([kind(value) for value in [None, True, 1, 1.0, "", b"", [], [1, 2]]])
print(plain.unit(()), repr(plain.shown()), plain.shown(2.0, ",", True), repr(plain.shown.__doc__))
print([plain.one_of(value) for value in [bytearray(b"a"), {1}, [2], None]])
print(plain.swap((1, "a")), plain.row(()), plain.row((1.5, 2.0)), plain.empty())
print(plain.large(3), plain.large(-(2**40)), plain.large(2**62), -(2**63) + 0 == add(-(2**63), 0), add(2**63 - 1, 0))
print(plain.total(), plain.total(1, 2, 3), plain.total(1, start=10), plain.total(*range(100)))
print(plain.named("a"), plain.named("a", b=1, c=2), plain.named(first="x", y=3))
print(plain.made(4), plain.made(4, "n"), plain.made(4, scale=2.0), plain.made(4, "n", 1.0), plain.made(name="z", size=1))
print(plain.lines(3), plain.lines(0), sorted(plain.frozen(frozenset({3, 1}))))

for call in [
    lambda: add(),
    lambda: add(1, 2, 3),
    lambda: add(1, a=1),
    lambda: add(1, c=3),
    lambda: shout(text="a"),
    lambda: shout("a", 1, "?"),
    lambda: shout("a", ende="?"),
    lambda: plain.empty(1),
    lambda: plain.named(),
    lambda: plain.made(),
]:
    try:
        print(call())
    except TypeError as error:
        print(error)

# A list of texts is sorted by a function of the module, and functions can be in other things.
print(sorted(["b", "A", "c"], key=shout), {add: 1}[plain.add], list(map(add, [1, 2])))
print(sum(add(n) for n in range(1000)))
