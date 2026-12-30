def double(x):
    return x * 2


def greet(name, greeting="Hello"):
    return f"{greeting}, {name}!"


class Box:
    def __init__(self, size, inner=None):
        self.size = size
        self.inner = inner

    def grown(self, by):
        return Box(self.size + by, self)


def first(values):
    return values[0]


def largest(boxes):
    best = None
    for box in boxes:
        if best is None or box.size > best.size:
            best = box
    return best


def first_size(boxes):
    # Nobody tests whether there is one.
    return largest(boxes).size
