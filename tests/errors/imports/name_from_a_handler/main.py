"""What a handler sets belongs to the function, also if the import works and the handler never runs."""


def load() -> int:
    try:
        import math
    except ImportError:
        count = 1
    return count


count = 5
print(load())
