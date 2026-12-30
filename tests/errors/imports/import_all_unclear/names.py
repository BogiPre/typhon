"""Its `__all__` is made by a loop."""

one = 1
__all__ = [name for name in ["one", "two"] if name != "two"]
