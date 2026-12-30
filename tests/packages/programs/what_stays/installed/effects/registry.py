seen: list[str] = []
count = 0


def add(name: str) -> str:
    seen.append(name)
    return name


def count_one() -> None:
    global count
    count += 1


def unused(name: str) -> None:
    seen.clear()
