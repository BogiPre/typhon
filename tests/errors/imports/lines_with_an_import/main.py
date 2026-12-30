"""An import counts wherever it is, also behind a mistake in an earlier line."""

print(")
if True: import helpers
lazy import shapes
print(helpers.NAME, shapes.NAME, __import__("texts").NAME)
