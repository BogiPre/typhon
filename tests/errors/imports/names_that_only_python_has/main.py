"""An import may fail, but not only here because the library lacks something that Python has."""

try:
    from importlib import _bootstrap
except ImportError:
    _bootstrap = None

try:
    import idlelib
except ImportError:
    print("no idlelib")
