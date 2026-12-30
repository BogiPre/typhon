"""Typhon has its own `typing_extensions`, which doesn't have everything yet."""

try:
    from typing_extensions import Doc
except ImportError:
    Doc = None

print(Doc)
