"""Slicing takes only initialized entries and shares no buffer with the growing source."""


def pieces(length: int) -> int:
    items: list[int] = []
    for i in range(length):
        items.append(i)
    total = 0
    for start in [-200, -2, 0, 1, length, 300]:
        for stop in [-3, 0, 1, length, 200]:
            copied = items[start:stop]
            copied.append(7)
            total += sum(copied)
    if items:
        items[0] = 2**72
    return total + sum(items[:3])


for n in [0, 1, 2, 3, 4, 7, 8, 15, 16, 63, 64, 127, 128, 129, 250]:
    flags = [i % 3 == 0 for i in range(n)]
    pairs = [(i, i + 1) for i in range(n)]
    print(n, pieces(n), sum(flags[1:-1]), sum(x + y for x, y in pairs[2:]))
