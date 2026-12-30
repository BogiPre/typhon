"""An import that fails does so each time, for the same reason."""

for _ in range(3):
    try:
        import absent
    except ImportError as error:
        print(type(error).__name__, error, type(error.system).__name__)
