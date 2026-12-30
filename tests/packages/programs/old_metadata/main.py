"""Metadata of old packages: a single file, a folder next to the program, and one that isn't UTF-8."""

from importlib.metadata import distribution, files, metadata, version

print(version("simple"), version("Here"), metadata("simple")["Summary"], files("simple"))
print(distribution("simple").read_text("METADATA"), repr(distribution("simple").read_text("")))
try:
    print(version("accents"))
except UnicodeDecodeError as error:
    print(error)
