"""An import that fails takes the `except` that Python takes, and what came before it stays."""

first = second = "nothing"
which: list[str] = []

try:
    from helpers import first, missing, second
except ModuleNotFoundError:
    which.append("module")
except ImportError:
    which.append("name")
print(first, second, which)

try:
    from helpers import missing
except ImportError as error:
    # The rest is the path of the file.
    print(str(error).partition(" (")[0], str(error).endswith("helpers.py)"))

try:
    from parts import missing
except ImportError as error:
    print(error)
    print(repr(error), error.name, error.path)

try:
    import nowhere_to_be_found
except ModuleNotFoundError:
    print("module")
except ImportError:
    print("name")

try:
    import json
    import nowhere_to_be_found.inside
    import math
except ImportError as error:
    print(type(error).__name__, error, json.dumps([1]))

try:
    import helpers.inside
except ImportError as error:
    print(repr(error), error.name, error.path, error.args)

try:
    from nowhere_to_be_found import anything as something
except (AttributeError, ImportError):
    something = None
else:
    print("never")
print(something)

try:
    try:
        import nowhere_to_be_found
    except ImportError:
        raise ValueError("no way around")
except ValueError as error:
    print(error, "|", repr(error.__context__))

try:
    import nowhere_to_be_found
except ImportError:
    try:
        from collections import Mapping
    except ImportError:
        from collections.abc import Mapping
print(isinstance({}, Mapping))


def used() -> str:
    try:
        import nowhere_to_be_found
    except ImportError as error:
        return f"used: {error}"
    return "never"


def again() -> None:
    try:
        import nowhere_to_be_found
    except ImportError:
        print("again")
        raise


def left() -> int:
    for turn in range(3):
        try:
            import nowhere_to_be_found
        except ImportError:
            if turn < 1:
                continue
            return turn
        return nowhere_to_be_found.count(turn)
    return 9


def numbers():
    try:
        import nowhere_to_be_found
    except ImportError as error:
        print("no numbers,", error)
        return
    print(nowhere_to_be_found)


print(left())
numbers()

try:
    again()
except ImportError as error:
    print(type(error).__name__, error)
print(used())

try:
    import helpers
except ImportError:
    print("never")
else:
    print(helpers.first)
