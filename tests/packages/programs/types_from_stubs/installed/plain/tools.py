LIMIT = None


def make(size, fill=None):
    if fill is None:
        fill = 0
    return [fill] * size


def pick(items, default=None):
    return items[0] if items else default


class Stack:
    def __init__(self):
        self.items = []

    def push(self, item):
        self.items.append(item)
        return self

    def top(self):
        return self.items[-1] if self.items else None


def ask(first, handler=None, *rest, **more):
    if handler is None:
        return first
    return handler(first)


async def later(value, times=2):
    return value * times


def several(value):
    return value


def never():
    return LIMIT.nothing
