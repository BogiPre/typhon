"""Lookups and insertions agree after collisions, gaps, resizes and switches to large integers."""


class Token:
    def __init__(self, value: int):
        self.value = value


def integers(limit: int) -> None:
    numbers: dict[int, int] = {}
    for i in range(limit):
        key = 17 + 64 * i
        numbers[key] = i
        assert numbers[key] == i
        assert key - 1 not in numbers
    for key in list(numbers)[::3]:
        del numbers[key]
    for i in range(limit):
        numbers[17 + 64 * i] = 3 * i
    print(len(numbers), sum(numbers.get(17 + 64 * i, -1) for i in range(limit + 1)))
    numbers[2**89] = 1
    numbers[-1] = -1
    print(numbers[2**89], -1 in numbers, numbers.get(17), sum(numbers.values()))


def objects(limit: int) -> None:
    keys = [Token(i % 3) for i in range(limit)]
    seen = set(keys)
    table = {key: key.value for key in keys}
    for key in keys[::2]:
        seen.remove(key)
        del table[key]
    print(sum(k in seen for k in keys), sum(table.get(k, -1) for k in keys))
    print(Token(1) in seen, Token(0) in table)
    for k in keys:
        table[k] = k.value
        seen.add(k)
    print(sum(table[k] for k in keys), len(seen))


def words(limit: int) -> None:
    keys = [str(i) + "\0" for i in range(limit)] + ["", "ab", "ab\0", "é", "12345678", "123456789", "🐍"]
    table = {word: i for i, word in enumerate(keys)}
    for word in keys[::3]:
        del table[word]
    print(sum(table.get(word, -1) for word in keys), len(table))
    for i, word in enumerate(keys):
        table[word] = i
    print(sum(table[word] for word in keys), len(table), "a" in table)


for limit in [0, 1, 6, 32, 513]:
    integers(limit)
    objects(limit)
    words(limit)
