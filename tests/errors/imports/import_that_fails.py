"""Only an `except` for the right error makes an import that fails harmless."""

try:
    from json import nothing
except ModuleNotFoundError:
    nothing = None

print(nothing)
