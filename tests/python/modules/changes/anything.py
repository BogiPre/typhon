"""Changes what it gets, one step after the other."""


class Box:
    def __init__(self, items: list[int]) -> None:
        self.items = items


def run(
    a: list[list[int]], b: list[int], d: dict[str, list[int]], s: set[int], u: list[int | str | list[int]],
    t: tuple[list[int], int], ops: list[tuple[int, int, int]],
) -> tuple[list[list[int]], list[int], dict[str, list[int]] | None, list[int | str | list[int]], tuple[list[int], int]]:
    last = b
    kept: dict[str, list[int]] | None = None
    for op, x, y in ops:
        if op == 0:
            b.append(x)
        elif op == 1:
            a.append(b)
        elif op == 2:
            a.append([x, y])
        elif op == 3:
            d[str(x)] = b
        elif op == 4 and a:
            last = a.pop(x % len(a))
        elif op == 5 and a:
            d[str(y)] = a[x % len(a)]
        elif op == 6 and len(a) > 1:
            a[0], a[-1] = a[-1], a[0]
        elif op == 7:
            b.clear()
        elif op == 8:
            a.clear()
        elif op == 9:
            last = d.pop(str(x), last)
        elif op == 10 and x == 3:
            raise ValueError(str(y))
        elif op == 11:
            s.add(x)
            s.discard(y)
        elif op == 12:
            u.append(b)
            u.append(str(x))
            u.append(y)
        elif op == 13 and u:
            one = u[x % len(u)]
            if isinstance(one, list):
                one.append(y)
                last = one
            else:
                u[x % len(u)] = last
        elif op == 14:
            t[0].append(y)
            a.append(t[0])
        elif op == 15:
            last.insert(0, y)
        elif op == 16:
            a.append(last)
        elif op == 17:
            kept = d if x > 3 else dict(d)
        elif op == 18:
            a[:] = a[::-1]
        elif op == 19 and a:
            a[x % len(a)] = a[y % len(a)]
        elif op == 20:
            t = (last, x)
        elif op == 21:
            a = [*a, last]
        elif op == 22:
            box = Box(last)
            box.items.append(1)
    return a, last, kept, u, t
