"""A handler for a missing file is also one for an error in a file that is there."""

try:
    import fragile
except ImportError:
    print("no fragile")
