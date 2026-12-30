LAST = None


class Config:
    def __init__(self, name):
        self.name = name


async def soon(value):
    return value + 1


def joined(words, end=None):
    return " ".join(words) + (end or ".")


def show(config):
    return "config " + config.name
