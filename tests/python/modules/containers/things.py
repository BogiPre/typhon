"""Functions that change what they get, and some that keep it."""

CACHE: dict[str, int] = {}
SEEN: set[int] = set()
ROWS: list[list[int]] = [[1], [2]]
ROOM = bytearray(b"abc")
_kept: list[list[int]] = []


def grow(items: list[int]) -> None:
    items.append(len(items))


def shrink(items: list[int], count: int) -> list[int]:
    del items[:count]
    return items


def turn(items: list[str]) -> None:
    items.reverse()


def halve(items: list[float]) -> None:
    for index, item in enumerate(items):
        items[index] = item / 2


def rows(items: list[list[int]]) -> int:
    for row in items:
        row.append(0)
    items.append([7])
    return len(items)


def turn_rows(items: list[list[int]], more: list[list[int]]) -> None:
    items.reverse()
    more.append(items.pop())


def same_twice(first: list[int], second: list[int]) -> bool:
    first.append(1)
    return len(first) == len(second)


def count(text: str, found: dict[str, int]) -> None:
    for word in text.split():
        found[word] = found.get(word, 0) + 1


def forget(found: dict[str, int], name: str) -> dict[str, int]:
    del found[name]
    return found


def nested(found: dict[str, list[int]]) -> None:
    for name, items in found.items():
        items.append(len(name))
    found["new"] = []


def unite(items: set[int], more: list[int]) -> set[int]:
    items.update(more)
    items.discard(0)
    return items


def fill(room: bytearray, data: bytes) -> bytearray:
    room.extend(data)
    room[0] = 65
    return room


def fail_late(items: list[int]) -> None:
    items.append(1)
    raise ValueError("after the change")


def look(items: list[int]) -> int:
    return sum(items)


def cached(name: str) -> dict[str, int]:
    CACHE[name] = CACHE.get(name, 0) + 1
    return CACHE


def keep(row: list[int]) -> None:
    _kept.append(row)


def kept() -> list[list[int]]:
    return _kept


def optional(items: list[int] | None = None) -> list[int]:
    if items is None:
        items = []
    items.append(5)
    return items


def pairs(items: list[tuple[str, list[int]]]) -> dict[str, list[int]]:
    return {name: values for name, values in items}


def shares(data: memoryview) -> str:
    return f"{data.format} {data.itemsize} {len(data)} {data.readonly} {sum(data)}"


def add_one(data: memoryview) -> None:
    for index in range(len(data)):
        data[index] += 1


def cut(data: bytes, size: int) -> bytes:
    return data[:size]


_parts: list[bytes] = []


def remember(data: bytes) -> int:
    _parts.append(data)
    return len(_parts)


def remembered() -> bytes:
    return b"".join(_parts)
