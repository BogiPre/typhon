"""One long function."""


def long(limit: int, names: list[str]) -> int:
    total = 0
    # Repeated:
    count_0 = limit + 0
    if count_0 > 3:
        names.append("large")
        total += count_0
    # Once:
    return total


print(long(2, []))
