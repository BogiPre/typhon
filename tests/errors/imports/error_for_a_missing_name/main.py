"""Python has a whole text about a name that isn't there."""

try:
    from json import nothing_here
except ImportError as error:
    print(error)
